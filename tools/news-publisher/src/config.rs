use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

/// Valori di default opzionali iniettabili a compile-time (così l'EXE consegnato al cliente
/// può partire già pre-configurato su repo e OAuth App senza fargli compilare nulla).
pub const COMPILETIME_OWNER: Option<&str> = option_env!("MORELLI_GITHUB_OWNER");
pub const COMPILETIME_REPO: Option<&str> = option_env!("MORELLI_GITHUB_REPO");
pub const COMPILETIME_BRANCH: Option<&str> = option_env!("MORELLI_GITHUB_BRANCH");
pub const COMPILETIME_CLIENT_ID: Option<&str> = option_env!("MORELLI_GITHUB_CLIENT_ID");

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub github_owner: String,
    pub github_repo: String,
    pub github_branch: String,
    pub github_token: String,
    #[serde(default)]
    pub oauth_client_id: String,
    #[serde(default)]
    pub github_user: String,
    #[serde(default)]
    pub local_repo_path: String,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            github_owner: COMPILETIME_OWNER.unwrap_or("jucasoft").to_string(),
            github_repo: COMPILETIME_REPO.unwrap_or("morellibuilding").to_string(),
            github_branch: COMPILETIME_BRANCH.unwrap_or("main").to_string(),
            github_token: String::new(),
            oauth_client_id: COMPILETIME_CLIENT_ID.unwrap_or("").to_string(),
            github_user: String::new(),
            local_repo_path: String::new(),
        }
    }
}

impl AppConfig {
    pub fn effective_client_id(&self) -> &str {
        if !self.oauth_client_id.trim().is_empty() {
            self.oauth_client_id.trim()
        } else {
            COMPILETIME_CLIENT_ID.unwrap_or("").trim()
        }
    }

    pub fn is_github_ready(&self) -> bool {
        !self.github_owner.trim().is_empty()
            && !self.github_repo.trim().is_empty()
            && !self.github_branch.trim().is_empty()
            && !self.github_token.trim().is_empty()
    }

    pub fn config_path() -> Result<PathBuf, String> {
        let proj = ProjectDirs::from("com", "MorelliBuilding", "NewsPublisher")
            .ok_or_else(|| "Impossibile determinare la cartella configurazione utente.".to_string())?;
        let dir = proj.config_dir();
        fs::create_dir_all(dir)
            .map_err(|e| format!("Impossibile creare la cartella configurazione: {e}"))?;
        Ok(dir.join("config.json"))
    }

    pub fn load() -> Self {
        let Ok(path) = Self::config_path() else {
            return Self::default();
        };
        let Ok(raw) = fs::read_to_string(path) else {
            return Self::default();
        };
        let mut cfg: Self = serde_json::from_str(&raw).unwrap_or_default();
        if cfg.oauth_client_id.trim().is_empty() {
            if let Some(cid) = COMPILETIME_CLIENT_ID {
                cfg.oauth_client_id = cid.to_string();
            }
        }
        if cfg.github_owner.trim().is_empty() {
            if let Some(owner) = COMPILETIME_OWNER {
                cfg.github_owner = owner.to_string();
            }
        }
        cfg
    }

    pub fn save(&self) -> Result<PathBuf, String> {
        let path = Self::config_path()?;
        let data = serde_json::to_string_pretty(self)
            .map_err(|e| format!("Errore serializzazione configurazione: {e}"))?;
        fs::write(&path, data)
            .map_err(|e| format!("Errore salvataggio configurazione: {e}"))?;
        Ok(path)
    }
}
