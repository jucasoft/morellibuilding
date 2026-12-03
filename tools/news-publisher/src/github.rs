use crate::config::AppConfig;
use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use serde::Deserialize;
use serde_json::{Value, json};
use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use ureq::Agent;

const API_BASE: &str = "https://api.github.com";
const USER_AGENT: &str = "MorelliBuilding-NewsPublisher/1.0";

#[derive(Debug, Clone)]
pub struct DeviceFlowStart {
    pub device_code: String,
    pub user_code: String,
    pub verification_uri: String,
    pub expires_in: u64,
    pub interval: u64,
}

#[derive(Debug, Clone)]
pub struct OAuthLoginSuccess {
    pub access_token: String,
    pub username: String,
}

pub fn open_in_browser(url: &str) {
    #[cfg(target_os = "windows")]
    {
        let _ = Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", url])
            .spawn();
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = Command::new("xdg-open").arg(url).spawn();
    }
}

/// Avvia il GitHub OAuth Device Flow (non richiede client_secret, standard ufficiale per app desktop).
pub fn start_device_flow(client_id: &str) -> Result<DeviceFlowStart, String> {
    let cid = client_id.trim();
    if cid.is_empty() {
        return Err(
            "Manca il Client ID della GitHub OAuth App (impostalo in Configurazione Avanzata o a compile-time)."
                .into(),
        );
    }
    let agent = build_agent();
    let resp = agent
        .post("https://github.com/login/device/code")
        .header("Accept", "application/json")
        .header("User-Agent", USER_AGENT)
        .send_json(json!({
            "client_id": cid,
            "scope": "repo"
        }))
        .map_err(|e| format!("Avvio login GitHub fallito: {e}"))?;

    let val = check_status(resp, "Avvio login browser GitHub")?;
    if let Some(err) = val.get("error").and_then(|v| v.as_str()) {
        let desc = val
            .get("error_description")
            .and_then(|v| v.as_str())
            .unwrap_or(err);
        return Err(format!("GitHub ha rifiutato il Device Flow: {desc}"));
    }

    let device_code = val
        .get("device_code")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "device_code mancante nella risposta GitHub.".to_string())?
        .to_string();
    let user_code = val
        .get("user_code")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "user_code mancante nella risposta GitHub.".to_string())?
        .to_string();
    let verification_uri = val
        .get("verification_uri")
        .and_then(|v| v.as_str())
        .unwrap_or("https://github.com/login/device")
        .to_string();
    let expires_in = val.get("expires_in").and_then(|v| v.as_u64()).unwrap_or(900);
    let interval = val.get("interval").and_then(|v| v.as_u64()).unwrap_or(5);

    Ok(DeviceFlowStart {
        device_code,
        user_code,
        verification_uri,
        expires_in,
        interval,
    })
}

/// Attende che l'utente completi l'autorizzazione nel browser (polling rispettoso di interval/slow_down).
pub fn poll_device_flow(
    client_id: &str,
    flow: &DeviceFlowStart,
    cancel: Arc<AtomicBool>,
) -> Result<OAuthLoginSuccess, String> {
    let agent = build_agent();
    let deadline = Instant::now() + Duration::from_secs(flow.expires_in);
    let mut wait_secs = flow.interval.max(5);

    while Instant::now() < deadline {
        for _ in 0..(wait_secs * 5) {
            if cancel.load(Ordering::Relaxed) {
                return Err("Accesso annullato.".to_string());
            }
            std::thread::sleep(Duration::from_millis(200));
        }

        let resp = agent
            .post("https://github.com/login/oauth/access_token")
            .header("Accept", "application/json")
            .header("User-Agent", USER_AGENT)
            .send_json(json!({
                "client_id": client_id.trim(),
                "device_code": flow.device_code,
                "grant_type": "urn:ietf:params:oauth:grant-type:device_code"
            }))
            .map_err(|e| format!("Errore rete durante attesa login GitHub: {e}"))?;

        let val = check_status(resp, "Verifica autorizzazione GitHub")?;

        if let Some(token) = val.get("access_token").and_then(|v| v.as_str()) {
            let username = fetch_username_with_token(&agent, token)
                .unwrap_or_else(|_| "utente GitHub".to_string());
            return Ok(OAuthLoginSuccess {
                access_token: token.to_string(),
                username,
            });
        }

        if let Some(err) = val.get("error").and_then(|v| v.as_str()) {
            match err {
                "authorization_pending" => continue,
                "slow_down" => {
                    wait_secs += 5;
                    continue;
                }
                "expired_token" => {
                    return Err("Codice scaduto: riprova cliccando 'Accedi con GitHub'.".into());
                }
                "access_denied" => {
                    return Err("Autorizzazione negata dall'utente nel browser.".into());
                }
                other => {
                    let desc = val
                        .get("error_description")
                        .and_then(|v| v.as_str())
                        .unwrap_or(other);
                    return Err(format!("Errore login GitHub: {desc}"));
                }
            }
        }
    }

    Err("Tempo scaduto per l'autorizzazione nel browser. Riprova.".into())
}

fn fetch_username_with_token(agent: &Agent, token: &str) -> Result<String, String> {
    let resp = agent
        .get(&format!("{API_BASE}/user"))
        .header("Authorization", &format!("Bearer {token}"))
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .header("User-Agent", USER_AGENT)
        .call()
        .map_err(|e| format!("Lettura profilo utente: {e}"))?;
    let val = check_status(resp, "Lettura profilo utente")?;
    Ok(val
        .get("login")
        .and_then(|v| v.as_str())
        .unwrap_or("utente")
        .to_string())
}

#[derive(Debug, Clone)]
pub struct RepoFile {
    /// Percorso relativo nel repository (es. "src/content/news/2026-05-10-titolo.md")
    pub repo_path: String,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct RemoteNewsItem {
    pub name: String,
    pub path: String,
    pub sha: String,
    pub size: u64,
}

#[derive(Debug, Clone)]
pub struct CommitEntry {
    pub short_sha: String,
    pub date: String,
    pub author: String,
    pub message: String,
    pub html_url: String,
}

#[derive(Debug, Clone)]
pub struct PublishResult {
    pub commit_sha: String,
    pub commit_url: String,
    pub files_committed: Vec<String>,
    pub local_saved: bool,
}

fn build_agent() -> Agent {
    let config = Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(45)))
        .http_status_as_error(false)
        .build();
    config.into()
}

fn check_status(resp: ureq::http::Response<ureq::Body>, action: &str) -> Result<Value, String> {
    let status = resp.status().as_u16();
    let text = resp
        .into_body()
        .read_to_string()
        .unwrap_or_else(|_| String::new());

    if (200..300).contains(&status) {
        if text.trim().is_empty() {
            return Ok(Value::Null);
        }
        serde_json::from_str(&text)
            .map_err(|e| format!("{action}: risposta JSON non valida ({e})"))
    } else {
        let msg = serde_json::from_str::<Value>(&text)
            .ok()
            .and_then(|v| v.get("message").and_then(|m| m.as_str()).map(String::from))
            .unwrap_or_else(|| text.chars().take(240).collect());
        Err(format!("{action} fallita (HTTP {status}): {msg}"))
    }
}

fn get_json(agent: &Agent, cfg: &AppConfig, url: &str, action: &str) -> Result<Value, String> {
    let resp = agent
        .get(url)
        .header("Authorization", &format!("Bearer {}", cfg.github_token.trim()))
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .header("User-Agent", USER_AGENT)
        .call()
        .map_err(|e| format!("{action}: errore di rete ({e})"))?;
    check_status(resp, action)
}

fn post_json(
    agent: &Agent,
    cfg: &AppConfig,
    url: &str,
    body: Value,
    action: &str,
) -> Result<Value, String> {
    let resp = agent
        .post(url)
        .header("Authorization", &format!("Bearer {}", cfg.github_token.trim()))
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .header("User-Agent", USER_AGENT)
        .send_json(body)
        .map_err(|e| format!("{action}: errore di rete ({e})"))?;
    check_status(resp, action)
}

fn patch_json(
    agent: &Agent,
    cfg: &AppConfig,
    url: &str,
    body: Value,
    action: &str,
) -> Result<Value, String> {
    let resp = agent
        .patch(url)
        .header("Authorization", &format!("Bearer {}", cfg.github_token.trim()))
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .header("User-Agent", USER_AGENT)
        .send_json(body)
        .map_err(|e| format!("{action}: errore di rete ({e})"))?;
    check_status(resp, action)
}

fn repo_url(cfg: &AppConfig, suffix: &str) -> String {
    format!(
        "{API_BASE}/repos/{}/{}{suffix}",
        cfg.github_owner.trim(),
        cfg.github_repo.trim()
    )
}

pub fn test_connection(cfg: &AppConfig) -> Result<String, String> {
    if !cfg.is_github_ready() {
        return Err("Compila Owner, Repository, Branch e Token GitHub prima di verificare.".into());
    }
    let agent = build_agent();
    let repo = get_json(&agent, cfg, &repo_url(cfg, ""), "Verifica repository")?;
    let full_name = repo
        .get("full_name")
        .and_then(|v| v.as_str())
        .unwrap_or("repository");
    let can_push = repo
        .get("permissions")
        .and_then(|p| p.get("push"))
        .and_then(|v| v.as_bool())
        .unwrap_or(true);

    let branch_url = repo_url(cfg, &format!("/branches/{}", cfg.github_branch.trim()));
    let _branch = get_json(&agent, cfg, &branch_url, "Verifica branch")?;

    if !can_push {
        return Err(format!(
            "Connesso a {full_name}, ma il token non ha permessi di scrittura (Contents: Read & Write)."
        ));
    }

    Ok(format!(
        "Connessione OK: {full_name} (branch `{}` pronto per commit Git).",
        cfg.github_branch.trim()
    ))
}

#[derive(Deserialize)]
struct GitHubContentItem {
    name: String,
    path: String,
    sha: String,
    size: u64,
    #[serde(rename = "type")]
    item_type: String,
}

pub fn list_news(cfg: &AppConfig) -> Result<Vec<RemoteNewsItem>, String> {
    if !cfg.is_github_ready() {
        return Err("Configura prima GitHub nella scheda Configurazione.".into());
    }
    let agent = build_agent();
    let url = repo_url(
        cfg,
        &format!("/contents/src/content/news?ref={}", cfg.github_branch.trim()),
    );
    let val = get_json(&agent, cfg, &url, "Lettura cartella src/content/news")?;
    let items: Vec<GitHubContentItem> = serde_json::from_value(val)
        .map_err(|e| format!("Formato elenco news non valido: {e}"))?;

    let mut news: Vec<RemoteNewsItem> = items
        .into_iter()
        .filter(|i| i.item_type == "file" && i.name.ends_with(".md"))
        .map(|i| RemoteNewsItem {
            name: i.name,
            path: i.path,
            sha: i.sha,
            size: i.size,
        })
        .collect();

    news.sort_by(|a, b| b.name.cmp(&a.name));
    Ok(news)
}

pub fn fetch_news_content(cfg: &AppConfig, repo_path: &str) -> Result<String, String> {
    let agent = build_agent();
    let url = repo_url(
        cfg,
        &format!("/contents/{repo_path}?ref={}", cfg.github_branch.trim()),
    );
    let val = get_json(&agent, cfg, &url, "Scaricamento articolo")?;
    let encoded = val
        .get("content")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "Contenuto del file non presente nella risposta GitHub.".to_string())?;
    let clean_b64: String = encoded.chars().filter(|c| !c.is_whitespace()).collect();
    let bytes = BASE64
        .decode(clean_b64)
        .map_err(|e| format!("Errore decodifica Base64: {e}"))?;
    String::from_utf8(bytes).map_err(|e| format!("Il file non è UTF-8 valido: {e}"))
}

pub fn list_commits(cfg: &AppConfig, limit: usize) -> Result<Vec<CommitEntry>, String> {
    if !cfg.is_github_ready() {
        return Err("Configura prima GitHub nella scheda Configurazione.".into());
    }
    let agent = build_agent();
    let url = repo_url(
        cfg,
        &format!(
            "/commits?path=src/content/news&sha={}&per_page={limit}",
            cfg.github_branch.trim()
        ),
    );
    let val = get_json(&agent, cfg, &url, "Lettura storico commit Git")?;
    let arr = val
        .as_array()
        .ok_or_else(|| "Risposta commit non valida.".to_string())?;

    let mut out = Vec::new();
    for item in arr {
        let sha = item.get("sha").and_then(|v| v.as_str()).unwrap_or("");
        let short_sha: String = sha.chars().take(7).collect();
        let commit = item.get("commit");
        let message = commit
            .and_then(|c| c.get("message"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .lines()
            .next()
            .unwrap_or("")
            .to_string();
        let author = commit
            .and_then(|c| c.get("author"))
            .and_then(|a| a.get("name"))
            .and_then(|v| v.as_str())
            .unwrap_or("—")
            .to_string();
        let date = commit
            .and_then(|c| c.get("author"))
            .and_then(|a| a.get("date"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .chars()
            .take(16)
            .collect::<String>()
            .replace('T', " ");
        let html_url = item
            .get("html_url")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();

        out.push(CommitEntry {
            short_sha,
            date,
            author,
            message,
            html_url,
        });
    }
    Ok(out)
}

/// Crea un singolo commit Git atomico su GitHub (Markdown + eventuali immagini/PDF)
/// utilizzando la GitHub Git Data API (nessun git.exe richiesto sul PC).
pub fn publish_atomic(
    cfg: &AppConfig,
    files: &[RepoFile],
    commit_message: &str,
) -> Result<PublishResult, String> {
    if !cfg.is_github_ready() {
        return Err("Configura prima Owner, Repository, Branch e Token GitHub.".into());
    }
    if files.is_empty() {
        return Err("Nessun file da pubblicare.".into());
    }

    let agent = build_agent();
    let branch = cfg.github_branch.trim();

    // 1. Leggi HEAD del branch
    let ref_url = repo_url(cfg, &format!("/git/ref/heads/{branch}"));
    let ref_val = get_json(&agent, cfg, &ref_url, "Lettura HEAD branch")?;
    let head_sha = ref_val
        .get("object")
        .and_then(|o| o.get("sha"))
        .and_then(|v| v.as_str())
        .ok_or_else(|| "Impossibile leggere lo SHA di HEAD.".to_string())?
        .to_string();

    // 2. Leggi il base tree del commit HEAD
    let commit_url = repo_url(cfg, &format!("/git/commits/{head_sha}"));
    let commit_val = get_json(&agent, cfg, &commit_url, "Lettura commit HEAD")?;
    let base_tree_sha = commit_val
        .get("tree")
        .and_then(|t| t.get("sha"))
        .and_then(|v| v.as_str())
        .ok_or_else(|| "Impossibile leggere il base tree del branch.".to_string())?
        .to_string();

    // 3. Crea un Git Blob per ogni file (Markdown, immagini, PDF)
    let blobs_url = repo_url(cfg, "/git/blobs");
    let mut tree_entries = Vec::with_capacity(files.len());
    let mut committed_paths = Vec::with_capacity(files.len());

    for file in files {
        let blob_body = json!({
            "content": BASE64.encode(&file.bytes),
            "encoding": "base64"
        });
        let blob_val = post_json(
            &agent,
            cfg,
            &blobs_url,
            blob_body,
            &format!("Creazione blob Git per {}", file.repo_path),
        )?;
        let blob_sha = blob_val
            .get("sha")
            .and_then(|v| v.as_str())
            .ok_or_else(|| format!("SHA blob mancante per {}", file.repo_path))?;

        tree_entries.push(json!({
            "path": file.repo_path,
            "mode": "100644",
            "type": "blob",
            "sha": blob_sha
        }));
        committed_paths.push(file.repo_path.clone());
    }

    // 4. Crea il nuovo Git Tree
    let trees_url = repo_url(cfg, "/git/trees");
    let tree_val = post_json(
        &agent,
        cfg,
        &trees_url,
        json!({
            "base_tree": base_tree_sha,
            "tree": tree_entries
        }),
        "Creazione Git tree",
    )?;
    let new_tree_sha = tree_val
        .get("sha")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "SHA del nuovo tree mancante.".to_string())?;

    // 5. Crea il commit Git
    let commits_url = repo_url(cfg, "/git/commits");
    let new_commit_val = post_json(
        &agent,
        cfg,
        &commits_url,
        json!({
            "message": commit_message,
            "tree": new_tree_sha,
            "parents": [head_sha]
        }),
        "Creazione commit Git",
    )?;
    let new_commit_sha = new_commit_val
        .get("sha")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "SHA del nuovo commit mancante.".to_string())?
        .to_string();

    // 6. Aggiorna il riferimento del branch (push atomico)
    let update_ref_url = repo_url(cfg, &format!("/git/refs/heads/{branch}"));
    let _ = patch_json(
        &agent,
        cfg,
        &update_ref_url,
        json!({
            "sha": new_commit_sha,
            "force": false
        }),
        "Aggiornamento branch (push commit)",
    )?;

    // 7. Se configurata una cartella locale del repo, salva anche in locale
    let mut local_saved = false;
    if !cfg.local_repo_path.trim().is_empty() {
        save_to_local_repo(Path::new(cfg.local_repo_path.trim()), files)?;
        local_saved = true;
    }

    let web_commit_url = format!(
        "https://github.com/{}/{}/commit/{new_commit_sha}",
        cfg.github_owner.trim(),
        cfg.github_repo.trim()
    );

    Ok(PublishResult {
        commit_sha: new_commit_sha,
        commit_url: web_commit_url,
        files_committed: committed_paths,
        local_saved,
    })
}

pub fn delete_news(
    cfg: &AppConfig,
    repo_path: &str,
    sha: &str,
    commit_message: &str,
) -> Result<String, String> {
    if !cfg.is_github_ready() {
        return Err("Configura prima GitHub.".into());
    }
    let agent = build_agent();
    let url = repo_url(cfg, &format!("/contents/{repo_path}"));
    let resp = agent
        .delete(&url)
        .force_send_body()
        .header("Authorization", &format!("Bearer {}", cfg.github_token.trim()))
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .header("User-Agent", USER_AGENT)
        .send_json(json!({
            "message": commit_message,
            "sha": sha,
            "branch": cfg.github_branch.trim()
        }))
        .map_err(|e| format!("Eliminazione news: errore di rete ({e})"))?;

    let val = check_status(resp, "Eliminazione news")?;
    let commit_sha = val
        .get("commit")
        .and_then(|c| c.get("sha"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .chars()
        .take(7)
        .collect::<String>();
    Ok(format!("Articolo eliminato con commit Git `{commit_sha}`."))
}

pub fn save_to_local_repo(local_root: &Path, files: &[RepoFile]) -> Result<(), String> {
    if !local_root.exists() {
        return Err(format!(
            "La cartella locale '{}' non esiste.",
            local_root.display()
        ));
    }
    for file in files {
        let dest = local_root.join(&file.repo_path);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Errore creazione cartella locale: {e}"))?;
        }
        fs::write(&dest, &file.bytes)
            .map_err(|e| format!("Errore salvataggio locale {}: {e}", dest.display()))?;
    }
    Ok(())
}
