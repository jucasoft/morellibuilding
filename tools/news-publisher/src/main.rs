#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod config;
mod github;
mod markdown;

use config::AppConfig;
use eframe::egui::{self, Color32, CornerRadius, RichText, Stroke, Vec2};
use github::{CommitEntry, DeviceFlowStart, OAuthLoginSuccess, PublishResult, RemoteNewsItem, RepoFile};
use markdown::{CATEGORIES, NewsDraft, sanitize_filename};
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

const NAVY: Color32 = Color32::from_rgb(14, 34, 82);
const GOLD: Color32 = Color32::from_rgb(184, 147, 90);
const PAPER: Color32 = Color32::from_rgb(249, 248, 245);
const SUCCESS_BG: Color32 = Color32::from_rgb(232, 245, 236);
const SUCCESS_FG: Color32 = Color32::from_rgb(20, 92, 46);
const ERROR_BG: Color32 = Color32::from_rgb(253, 236, 236);
const ERROR_FG: Color32 = Color32::from_rgb(156, 28, 28);
const INFO_BG: Color32 = Color32::from_rgb(235, 240, 250);

#[derive(PartialEq, Eq, Clone, Copy)]
enum Tab {
    Editor,
    Archive,
    Settings,
}

#[derive(Debug, Clone)]
struct PendingUpload {
    local_path: PathBuf,
    repo_path: String,
    web_url: String,
}

enum WorkerEvent {
    ConnectionChecked(Result<String, String>),
    ArchiveLoaded(Result<(Vec<RemoteNewsItem>, Vec<CommitEntry>), String>),
    ArticleFetched(Result<(String, String), String>),
    Published(Result<PublishResult, String>),
    Deleted(Result<String, String>),
    DeviceFlowStarted(Result<DeviceFlowStart, String>),
    DeviceFlowFinished(Result<OAuthLoginSuccess, String>),
}

struct MorelliPublisherApp {
    tab: Tab,
    config: AppConfig,
    show_token: bool,

    // Stato login browser (OAuth Device Flow)
    active_device_flow: Option<DeviceFlowStart>,
    device_flow_cancel: Option<Arc<AtomicBool>>,
    pending_copy_code: Option<String>,

    draft: NewsDraft,
    commit_message: String,
    cover_upload: Option<PendingUpload>,
    gallery_uploads: Vec<PendingUpload>,
    attachment_upload: Option<PendingUpload>,
    show_md_preview: bool,

    remote_news: Vec<RemoteNewsItem>,
    commits: Vec<CommitEntry>,
    confirm_delete_path: Option<(String, String)>,

    busy: bool,
    busy_label: String,
    status_ok: Option<String>,
    status_err: Option<String>,
    last_commit_url: Option<String>,

    tx: Sender<WorkerEvent>,
    rx: Receiver<WorkerEvent>,
}

impl MorelliPublisherApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let mut visuals = egui::Visuals::light();
        visuals.panel_fill = PAPER;
        visuals.window_fill = Color32::WHITE;
        visuals.selection.bg_fill = Color32::from_rgb(219, 229, 248);
        visuals.selection.stroke = Stroke::new(1.0_f32, NAVY);
        visuals.widgets.inactive.bg_fill = Color32::WHITE;
        visuals.widgets.inactive.corner_radius = CornerRadius::same(5);
        visuals.widgets.hovered.corner_radius = CornerRadius::same(5);
        visuals.widgets.active.corner_radius = CornerRadius::same(5);
        cc.egui_ctx.set_visuals(visuals);

        let config = AppConfig::load();
        let initial_tab = if config.is_github_ready() {
            Tab::Editor
        } else {
            Tab::Settings
        };
        let (tx, rx) = mpsc::channel();

        Self {
            tab: initial_tab,
            config,
            show_token: false,
            active_device_flow: None,
            device_flow_cancel: None,
            pending_copy_code: None,
            draft: NewsDraft::default(),
            commit_message: String::new(),
            cover_upload: None,
            gallery_uploads: Vec::new(),
            attachment_upload: None,
            show_md_preview: false,
            remote_news: Vec::new(),
            commits: Vec::new(),
            confirm_delete_path: None,
            busy: false,
            busy_label: String::new(),
            status_ok: None,
            status_err: None,
            last_commit_url: None,
            tx,
            rx,
        }
    }

    fn reset_editor(&mut self) {
        self.draft = NewsDraft::default();
        self.commit_message.clear();
        self.cover_upload = None;
        self.gallery_uploads.clear();
        self.attachment_upload = None;
        self.status_ok = None;
        self.status_err = None;
    }

    fn cancel_device_flow(&mut self) {
        if let Some(flag) = self.device_flow_cancel.take() {
            flag.store(true, Ordering::Relaxed);
        }
        self.active_device_flow = None;
        self.busy = false;
        self.busy_label.clear();
    }

    fn trigger_browser_login(&mut self) {
        let client_id = self.config.effective_client_id().to_string();
        if client_id.is_empty() {
            self.status_err = Some(
                "Per usare il login da browser inserisci prima il Client ID della GitHub OAuth App nella sezione 'Impostazioni tecniche' qui sotto (si fa una sola volta)."
                    .to_string(),
            );
            self.status_ok = None;
            return;
        }
        let _ = self.config.save();
        self.busy = true;
        self.busy_label = "Richiesta codice di accesso a GitHub...".to_string();
        self.status_ok = None;
        self.status_err = None;
        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = github::start_device_flow(&client_id);
            let _ = tx.send(WorkerEvent::DeviceFlowStarted(res));
        });
    }

    fn poll_worker(&mut self) {
        while let Ok(ev) = self.rx.try_recv() {
            match ev {
                WorkerEvent::DeviceFlowStarted(res) => match res {
                    Ok(flow) => {
                        self.pending_copy_code = Some(flow.user_code.clone());
                        github::open_in_browser(&flow.verification_uri);
                        self.active_device_flow = Some(flow.clone());
                        self.busy = true;
                        self.busy_label =
                            "In attesa che tu completi l'accesso nel browser...".to_string();

                        let cancel = Arc::new(AtomicBool::new(false));
                        self.device_flow_cancel = Some(cancel.clone());
                        let client_id = self.config.effective_client_id().to_string();
                        let tx = self.tx.clone();
                        thread::spawn(move || {
                            let res = github::poll_device_flow(&client_id, &flow, cancel);
                            let _ = tx.send(WorkerEvent::DeviceFlowFinished(res));
                        });
                    }
                    Err(e) => {
                        self.busy = false;
                        self.busy_label.clear();
                        self.status_err = Some(e);
                        self.status_ok = None;
                    }
                },
                WorkerEvent::DeviceFlowFinished(res) => {
                    self.busy = false;
                    self.busy_label.clear();
                    self.active_device_flow = None;
                    self.device_flow_cancel = None;
                    match res {
                        Ok(login) => {
                            self.config.github_token = login.access_token;
                            self.config.github_user = login.username.clone();
                            let _ = self.config.save();
                            self.status_ok = Some(format!(
                                "Accesso effettuato con successo come @{}! Ora puoi scrivere e pubblicare le news.",
                                login.username
                            ));
                            self.status_err = None;
                            if self.config.is_github_ready() {
                                self.tab = Tab::Editor;
                            }
                        }
                        Err(e) => {
                            self.status_err = Some(e);
                            self.status_ok = None;
                        }
                    }
                }
                WorkerEvent::ConnectionChecked(res) => {
                    self.busy = false;
                    self.busy_label.clear();
                    match res {
                        Ok(msg) => {
                            self.status_ok = Some(msg);
                            self.status_err = None;
                        }
                        Err(e) => {
                            self.status_err = Some(e);
                            self.status_ok = None;
                        }
                    }
                }
                WorkerEvent::ArchiveLoaded(res) => {
                    self.busy = false;
                    self.busy_label.clear();
                    match res {
                        Ok((news, commits)) => {
                            self.remote_news = news;
                            self.commits = commits;
                            self.status_ok = Some(format!(
                                "Archivio aggiornato: {} news e {} commit Git.",
                                self.remote_news.len(),
                                self.commits.len()
                            ));
                            self.status_err = None;
                        }
                        Err(e) => {
                            self.status_err = Some(e);
                            self.status_ok = None;
                        }
                    }
                }
                WorkerEvent::ArticleFetched(res) => {
                    self.busy = false;
                    self.busy_label.clear();
                    match res {
                        Ok((path, content)) => {
                            self.draft = NewsDraft::from_markdown(path.clone(), &content);
                            self.cover_upload = None;
                            self.gallery_uploads.clear();
                            self.attachment_upload = None;
                            self.commit_message = format!("news: aggiorna {}", self.draft.title);
                            self.tab = Tab::Editor;
                            self.status_ok = Some(format!("Caricato `{path}` nell'editor."));
                            self.status_err = None;
                        }
                        Err(e) => {
                            self.status_err = Some(e);
                            self.status_ok = None;
                        }
                    }
                }
                WorkerEvent::Published(res) => {
                    self.busy = false;
                    self.busy_label.clear();
                    match res {
                        Ok(pub_res) => {
                            let short_sha: String = pub_res.commit_sha.chars().take(7).collect();
                            let local_note = if pub_res.local_saved {
                                " + salvato in locale"
                            } else {
                                ""
                            };
                            self.status_ok = Some(format!(
                                "Pubblicato su GitHub! Commit Git `{short_sha}` ({} file{local_note}).",
                                pub_res.files_committed.len()
                            ));
                            self.last_commit_url = Some(pub_res.commit_url);
                            self.status_err = None;
                            self.cover_upload = None;
                            self.gallery_uploads.clear();
                            self.attachment_upload = None;
                        }
                        Err(e) => {
                            self.status_err = Some(e);
                            self.status_ok = None;
                        }
                    }
                }
                WorkerEvent::Deleted(res) => {
                    self.busy = false;
                    self.busy_label.clear();
                    match res {
                        Ok(msg) => {
                            self.status_ok = Some(msg);
                            self.status_err = None;
                            self.confirm_delete_path = None;
                            self.trigger_refresh_archive();
                        }
                        Err(e) => {
                            self.status_err = Some(e);
                            self.status_ok = None;
                        }
                    }
                }
            }
        }
    }

    fn trigger_test_connection(&mut self) {
        self.busy = true;
        self.busy_label = "Verifica connessione GitHub...".to_string();
        self.status_ok = None;
        self.status_err = None;
        let cfg = self.config.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = github::test_connection(&cfg);
            let _ = tx.send(WorkerEvent::ConnectionChecked(res));
        });
    }

    fn trigger_refresh_archive(&mut self) {
        self.busy = true;
        self.busy_label = "Caricamento news e storico commit Git da GitHub...".to_string();
        let cfg = self.config.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = (|| -> Result<(Vec<RemoteNewsItem>, Vec<CommitEntry>), String> {
                let news = github::list_news(&cfg)?;
                let commits = github::list_commits(&cfg, 20)?;
                Ok((news, commits))
            })();
            let _ = tx.send(WorkerEvent::ArchiveLoaded(res));
        });
    }

    fn trigger_fetch_article(&mut self, repo_path: String) {
        self.busy = true;
        self.busy_label = format!("Scaricamento {repo_path}...");
        let cfg = self.config.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = github::fetch_news_content(&cfg, &repo_path).map(|c| (repo_path, c));
            let _ = tx.send(WorkerEvent::ArticleFetched(res));
        });
    }

    fn trigger_delete_article(&mut self, repo_path: String, sha: String) {
        self.busy = true;
        self.busy_label = format!("Eliminazione {repo_path}...");
        let cfg = self.config.clone();
        let tx = self.tx.clone();
        let msg = format!("news: rimuovi {repo_path}");
        thread::spawn(move || {
            let res = github::delete_news(&cfg, &repo_path, &sha, &msg);
            let _ = tx.send(WorkerEvent::Deleted(res));
        });
    }

    fn trigger_publish(&mut self) {
        if let Err(e) = self.draft.validate() {
            self.status_err = Some(e);
            self.status_ok = None;
            return;
        }
        if !self.config.is_github_ready() {
            self.status_err = Some(
                "Effettua prima l'accesso con GitHub nella scheda Accesso / Impostazioni."
                    .to_string(),
            );
            self.tab = Tab::Settings;
            return;
        }

        let mut files: Vec<RepoFile> = Vec::new();
        let md_path = self.draft.target_repo_path();
        let md_content = self.draft.to_markdown();
        files.push(RepoFile {
            repo_path: md_path.clone(),
            bytes: md_content.into_bytes(),
        });

        let mut uploads_to_read: Vec<PendingUpload> = Vec::new();
        if let Some(c) = &self.cover_upload {
            uploads_to_read.push(c.clone());
        }
        uploads_to_read.extend(self.gallery_uploads.iter().cloned());
        if let Some(a) = &self.attachment_upload {
            uploads_to_read.push(a.clone());
        }

        for up in uploads_to_read {
            match fs::read(&up.local_path) {
                Ok(bytes) => files.push(RepoFile {
                    repo_path: up.repo_path,
                    bytes,
                }),
                Err(e) => {
                    self.status_err = Some(format!(
                        "Impossibile leggere il file '{}': {e}",
                        up.local_path.display()
                    ));
                    return;
                }
            }
        }

        let commit_msg = if self.commit_message.trim().is_empty() {
            let verb = if self.draft.existing_repo_path.is_some() {
                "aggiorna"
            } else {
                "pubblica"
            };
            format!("news: {verb} {}", self.draft.title.trim())
        } else {
            self.commit_message.trim().to_string()
        };

        self.busy = true;
        self.busy_label = format!("Commit Git e push su GitHub ({} file)...", files.len());
        self.status_ok = None;
        self.status_err = None;
        self.last_commit_url = None;

        let cfg = self.config.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = github::publish_atomic(&cfg, &files, &commit_msg);
            let _ = tx.send(WorkerEvent::Published(res));
        });
    }

    fn make_upload(&self, local_path: PathBuf) -> PendingUpload {
        let orig = local_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("allegato.bin");
        let clean = sanitize_filename(orig);
        let date_prefix = if self.draft.date.trim().len() == 10 {
            self.draft.date.trim()
        } else {
            "media"
        };
        let filename = format!("{date_prefix}-{clean}");
        PendingUpload {
            local_path,
            repo_path: format!("public/uploads/news/{filename}"),
            web_url: format!("/uploads/news/{filename}"),
        }
    }

    fn render_header(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("header_bar")
            .frame(egui::Frame::new().fill(NAVY).inner_margin(egui::Margin::symmetric(18, 12)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new("MORELLI BUILDING & REAL ESTATE")
                                .color(Color32::WHITE)
                                .strong()
                                .size(17.0),
                        );
                        let subtitle = if !self.config.github_user.is_empty()
                            && !self.config.github_token.is_empty()
                        {
                            format!("News Publisher · Connesso come @{}", self.config.github_user)
                        } else if !self.config.github_token.is_empty() {
                            "News Publisher · Connesso a GitHub".to_string()
                        } else {
                            "News Publisher · Accesso richiesto".to_string()
                        };
                        ui.label(RichText::new(subtitle).color(GOLD).size(12.0));
                    });

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let tab_btn = |ui: &mut egui::Ui, label: &str, active: bool| {
                            let bg = if active { GOLD } else { Color32::from_rgb(24, 52, 116) };
                            let fg = if active { NAVY } else { Color32::WHITE };
                            ui.add(
                                egui::Button::new(RichText::new(label).color(fg).strong())
                                    .fill(bg)
                                    .min_size(Vec2::new(124.0, 32.0)),
                            )
                        };

                        if tab_btn(ui, "Accesso", self.tab == Tab::Settings).clicked() {
                            self.tab = Tab::Settings;
                        }
                        if tab_btn(ui, "Archivio & Git", self.tab == Tab::Archive).clicked() {
                            self.tab = Tab::Archive;
                            if self.remote_news.is_empty()
                                && self.config.is_github_ready()
                                && !self.busy
                            {
                                self.trigger_refresh_archive();
                            }
                        }
                        if tab_btn(ui, "Scrivi News", self.tab == Tab::Editor).clicked() {
                            self.tab = Tab::Editor;
                        }
                    });
                });
            });
    }

    fn render_status_bar(&mut self, ui: &mut egui::Ui) {
        if self.busy {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(RichText::new(&self.busy_label).strong().color(NAVY));
            });
            ui.add_space(6.0);
        }

        if let Some(ok) = &self.status_ok {
            egui::Frame::new()
                .fill(SUCCESS_BG)
                .stroke(Stroke::new(1.0_f32, Color32::from_rgb(154, 214, 173)))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(egui::Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(ok).color(SUCCESS_FG).strong());
                        if let Some(url) = &self.last_commit_url {
                            ui.hyperlink_to("Apri commit su GitHub ->", url);
                        }
                    });
                });
            ui.add_space(8.0);
        }

        if let Some(err) = &self.status_err {
            egui::Frame::new()
                .fill(ERROR_BG)
                .stroke(Stroke::new(1.0_f32, Color32::from_rgb(235, 168, 168)))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(egui::Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    ui.label(RichText::new(err).color(ERROR_FG).strong());
                });
            ui.add_space(8.0);
        }
    }

    fn render_editor_tab(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let heading = if let Some(p) = &self.draft.existing_repo_path {
                format!("Modifica articolo esistente: {p}")
            } else {
                "Nuova News / Proposta Immobiliare".to_string()
            };
            ui.label(RichText::new(heading).size(18.0).strong().color(NAVY));

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Nuova bozza vuota").clicked() {
                    self.reset_editor();
                }
                ui.checkbox(&mut self.show_md_preview, "Anteprima file .md");
            });
        });
        ui.separator();
        ui.add_space(6.0);

        egui::Grid::new("meta_grid")
            .num_columns(2)
            .spacing([14.0, 10.0])
            .min_col_width(130.0)
            .show(ui, |ui| {
                ui.label(RichText::new("Titolo *").strong());
                ui.add(
                    egui::TextEdit::singleline(&mut self.draft.title)
                        .desired_width(f32::INFINITY)
                        .hint_text("Es. Prestigioso appartamento in affitto nel centro storico"),
                );
                ui.end_row();

                ui.label(RichText::new("Data & Categoria *").strong());
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.draft.date)
                            .desired_width(110.0)
                            .hint_text("YYYY-MM-DD"),
                    );
                    egui::ComboBox::from_id_salt("category_combo")
                        .selected_text(&self.draft.category)
                        .show_ui(ui, |ui| {
                            for cat in CATEGORIES {
                                ui.selectable_value(
                                    &mut self.draft.category,
                                    cat.to_string(),
                                    cat,
                                );
                            }
                        });
                    ui.label("Località:");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.draft.location)
                            .desired_width(220.0)
                            .hint_text("Bologna, Centro Storico"),
                    );
                    ui.checkbox(&mut self.draft.featured, "In evidenza");
                    ui.checkbox(&mut self.draft.draft, "Bozza (non pubblicare)");
                });
                ui.end_row();

                ui.label(RichText::new("Riassunto breve *").strong());
                ui.add(
                    egui::TextEdit::multiline(&mut self.draft.summary)
                        .desired_rows(2)
                        .desired_width(f32::INFINITY)
                        .hint_text(
                            "Breve estratto visibile nelle card della home e nei risultati Google.",
                        ),
                );
                ui.end_row();

                ui.label(RichText::new("Immagine copertina").strong());
                ui.horizontal(|ui| {
                    if ui.button("Scegli immagine...").clicked() {
                        if let Some(path) = rfd::FileDialog::new()
                            .add_filter("Immagini", &["jpg", "jpeg", "png", "webp"])
                            .pick_file()
                        {
                            let up = self.make_upload(path);
                            self.draft.cover_image_url = up.web_url.clone();
                            self.cover_upload = Some(up);
                        }
                    }
                    ui.add(
                        egui::TextEdit::singleline(&mut self.draft.cover_image_url)
                            .desired_width(320.0)
                            .hint_text("/uploads/news/copertina.jpg"),
                    );
                    if !self.draft.cover_image_url.is_empty() && ui.button("Rimuovi").clicked() {
                        self.draft.cover_image_url.clear();
                        self.cover_upload = None;
                    }
                });
                ui.end_row();

                ui.label(RichText::new("Galleria & PDF").strong());
                ui.horizontal_wrapped(|ui| {
                    if ui.button("+ Aggiungi foto galleria").clicked() {
                        if let Some(paths) = rfd::FileDialog::new()
                            .add_filter("Immagini", &["jpg", "jpeg", "png", "webp"])
                            .pick_files()
                        {
                            for p in paths {
                                let up = self.make_upload(p);
                                self.draft.gallery_urls.push(up.web_url.clone());
                                self.gallery_uploads.push(up);
                            }
                        }
                    }
                    if !self.draft.gallery_urls.is_empty() {
                        ui.label(format!("{} foto", self.draft.gallery_urls.len()));
                        if ui.button("Svuota galleria").clicked() {
                            self.draft.gallery_urls.clear();
                            self.gallery_uploads.clear();
                        }
                    }

                    ui.separator();

                    if ui.button("+ Allega Brochure PDF").clicked() {
                        if let Some(path) = rfd::FileDialog::new()
                            .add_filter("Documenti PDF", &["pdf"])
                            .pick_file()
                        {
                            let up = self.make_upload(path);
                            self.draft.attachment_url = up.web_url.clone();
                            if self.draft.attachment_label.trim().is_empty() {
                                self.draft.attachment_label =
                                    "Scarica la brochure (PDF)".to_string();
                            }
                            self.attachment_upload = Some(up);
                        }
                    }
                    if !self.draft.attachment_url.is_empty() {
                        ui.label(&self.draft.attachment_url);
                        if ui.button("Rimuovi PDF").clicked() {
                            self.draft.attachment_url.clear();
                            self.draft.attachment_label.clear();
                            self.attachment_upload = None;
                        }
                    }
                });
                ui.end_row();
            });

        ui.add_space(10.0);

        ui.horizontal(|ui| {
            ui.label(RichText::new("Testo articolo (Markdown)").strong());
            if ui.small_button("H2 Titolo").clicked() {
                self.draft.body.push_str("\n## Sezione\n");
            }
            if ui.small_button("Grassetto").clicked() {
                self.draft.body.push_str("**testo**");
            }
            if ui.small_button("Elenco puntato").clicked() {
                self.draft.body.push_str("\n- Punto 1\n- Punto 2\n");
            }
        });

        ui.add_space(4.0);
        if self.show_md_preview {
            ui.columns(2, |cols| {
                cols[0].add(
                    egui::TextEdit::multiline(&mut self.draft.body)
                        .desired_rows(12)
                        .desired_width(f32::INFINITY)
                        .font(egui::TextStyle::Monospace),
                );
                let mut preview = self.draft.to_markdown();
                cols[1].add_enabled(
                    false,
                    egui::TextEdit::multiline(&mut preview)
                        .desired_rows(12)
                        .desired_width(f32::INFINITY)
                        .font(egui::TextStyle::Monospace),
                );
            });
        } else {
            ui.add(
                egui::TextEdit::multiline(&mut self.draft.body)
                    .desired_rows(12)
                    .desired_width(f32::INFINITY)
                    .hint_text("Scrivi qui il corpo della news..."),
            );
        }

        ui.add_space(10.0);
        ui.separator();
        ui.add_space(8.0);

        ui.horizontal(|ui| {
            ui.label(RichText::new("File target:").strong());
            ui.monospace(self.draft.target_repo_path());
        });

        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Nota di salvataggio:").strong());
            ui.add(
                egui::TextEdit::singleline(&mut self.commit_message)
                    .desired_width(380.0)
                    .hint_text("Opzionale (default: news: pubblica <titolo>)"),
            );

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let publish_btn = egui::Button::new(
                    RichText::new("Pubblica News")
                        .color(Color32::WHITE)
                        .strong()
                        .size(15.0),
                )
                .fill(NAVY)
                .min_size(Vec2::new(200.0, 38.0));

                if ui.add_enabled(!self.busy, publish_btn).clicked() {
                    self.trigger_publish();
                }
            });
        });
    }

    fn render_archive_tab(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Archivio News & Storico Modifiche")
                    .size(18.0)
                    .strong()
                    .color(NAVY),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add_enabled(!self.busy, egui::Button::new("Aggiorna elenco"))
                    .clicked()
                {
                    self.trigger_refresh_archive();
                }
            });
        });
        ui.separator();
        ui.add_space(6.0);

        if let Some((del_path, del_sha)) = self.confirm_delete_path.clone() {
            egui::Frame::new()
                .fill(ERROR_BG)
                .stroke(Stroke::new(1.0_f32, ERROR_FG))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(egui::Margin::same(10))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("Confermi l'eliminazione di `{del_path}`?"))
                                .color(ERROR_FG)
                                .strong(),
                        );
                        if ui.button("Sì, elimina").clicked() {
                            self.trigger_delete_article(del_path, del_sha);
                        }
                        if ui.button("Annulla").clicked() {
                            self.confirm_delete_path = None;
                        }
                    });
                });
            ui.add_space(8.0);
        }

        ui.label(RichText::new("Articoli pubblicati").strong().color(NAVY));
        ui.add_space(4.0);
        if self.remote_news.is_empty() {
            ui.label("Nessun articolo caricato. Clicca 'Aggiorna elenco'.");
        } else {
            let news_snapshot = self.remote_news.clone();
            egui::Grid::new("remote_news_grid")
                .striped(true)
                .spacing([12.0, 6.0])
                .show(ui, |ui| {
                    for item in news_snapshot {
                        ui.monospace(&item.name);
                        ui.label(format!("{} B", item.size));
                        if ui.add_enabled(!self.busy, egui::Button::new("Modifica")).clicked() {
                            self.trigger_fetch_article(item.path.clone());
                        }
                        if ui.add_enabled(!self.busy, egui::Button::new("Elimina")).clicked() {
                            self.confirm_delete_path = Some((item.path.clone(), item.sha.clone()));
                        }
                        ui.end_row();
                    }
                });
        }

        ui.add_space(16.0);
        ui.separator();
        ui.add_space(8.0);

        ui.label(RichText::new("Cronologia Commit Git (Storicizzazione)").strong().color(NAVY));
        ui.add_space(4.0);
        if self.commits.is_empty() {
            ui.label("Nessun commit caricato.");
        } else {
            egui::Grid::new("commits_grid")
                .striped(true)
                .spacing([14.0, 6.0])
                .show(ui, |ui| {
                    ui.label(RichText::new("SHA").strong());
                    ui.label(RichText::new("Data (UTC)").strong());
                    ui.label(RichText::new("Autore").strong());
                    ui.label(RichText::new("Messaggio").strong());
                    ui.end_row();

                    for c in &self.commits {
                        ui.hyperlink_to(RichText::new(&c.short_sha).monospace(), &c.html_url);
                        ui.label(&c.date);
                        ui.label(&c.author);
                        ui.label(&c.message);
                        ui.end_row();
                    }
                });
        }
    }

    fn render_settings_tab(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        ui.label(
            RichText::new("Accesso a GitHub")
                .size(20.0)
                .strong()
                .color(NAVY),
        );
        ui.label(
            "Accedi con il tuo account GitHub dal browser: nessun token da copiare manualmente.",
        );
        ui.add_space(10.0);

        // Card principale di accesso semplice per utenti non tecnici
        egui::Frame::new()
            .fill(Color32::WHITE)
            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(214, 210, 200)))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(egui::Margin::same(18))
            .show(ui, |ui| {
                if !self.config.github_token.trim().is_empty() && self.active_device_flow.is_none() {
                    ui.horizontal(|ui| {
                        let user_label = if self.config.github_user.is_empty() {
                            "Account GitHub collegato".to_string()
                        } else {
                            format!("Connesso come @{}", self.config.github_user)
                        };
                        ui.label(RichText::new(user_label).size(16.0).strong().color(SUCCESS_FG));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("Disconnetti account").clicked() {
                                self.config.github_token.clear();
                                self.config.github_user.clear();
                                let _ = self.config.save();
                                self.status_ok = Some("Account disconnesso.".to_string());
                                self.status_err = None;
                            }
                            if ui
                                .add_enabled(!self.busy, egui::Button::new("Verifica accesso"))
                                .clicked()
                            {
                                self.trigger_test_connection();
                            }
                        });
                    });
                } else if let Some(flow) = self.active_device_flow.clone() {
                    egui::Frame::new()
                        .fill(INFO_BG)
                        .stroke(Stroke::new(1.0_f32, NAVY))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(egui::Margin::same(14))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new("Completa l'accesso nel browser appena aperto:")
                                    .strong()
                                    .color(NAVY),
                            );
                            ui.add_space(6.0);
                            ui.label("1. Nella pagina GitHub incolla questo codice (già copiato negli appunti):");
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(&flow.user_code)
                                        .monospace()
                                        .size(28.0)
                                        .strong()
                                        .color(NAVY),
                                );
                                if ui.button("Copia codice").clicked() {
                                    ctx.copy_text(flow.user_code.clone());
                                }
                                if ui.button("Riapri browser").clicked() {
                                    github::open_in_browser(&flow.verification_uri);
                                }
                            });
                            ui.add_space(6.0);
                            ui.label("2. Clicca 'Continue' e poi 'Authorize'. Questa finestra si collegherà automaticamente.");
                            ui.add_space(8.0);
                            if ui.button("Annulla accesso").clicked() {
                                self.cancel_device_flow();
                            }
                        });
                } else {
                    let login_btn = egui::Button::new(
                        RichText::new("Accedi con GitHub (apre il browser)")
                            .color(Color32::WHITE)
                            .strong()
                            .size(15.0),
                    )
                    .fill(NAVY)
                    .min_size(Vec2::new(290.0, 42.0));

                    if ui.add_enabled(!self.busy, login_btn).clicked() {
                        self.trigger_browser_login();
                    }
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(
                            "Si aprirà la pagina ufficiale di GitHub: inserisci il codice mostrato e clicca Autorizza.",
                        )
                        .size(12.5)
                        .color(Color32::from_rgb(95, 108, 128)),
                    );
                }
            });

        ui.add_space(16.0);

        // Impostazioni repository (semplici o pre-compilate)
        egui::CollapsingHeader::new(
            RichText::new("Impostazioni tecniche (Repository & OAuth App — per l'amministratore)")
                .strong()
                .color(NAVY),
        )
        .default_open(
            self.config.github_owner.trim().is_empty()
                || self.config.effective_client_id().is_empty(),
        )
        .show(ui, |ui| {
            ui.add_space(6.0);
            egui::Grid::new("settings_grid")
                .num_columns(2)
                .spacing([14.0, 10.0])
                .min_col_width(175.0)
                .show(ui, |ui| {
                    ui.label(RichText::new("GitHub Owner / Org *").strong());
                    ui.add(
                        egui::TextEdit::singleline(&mut self.config.github_owner)
                            .desired_width(340.0)
                            .hint_text("es. tuo-username-github"),
                    );
                    ui.end_row();

                    ui.label(RichText::new("Nome Repository *").strong());
                    ui.add(
                        egui::TextEdit::singleline(&mut self.config.github_repo)
                            .desired_width(340.0)
                            .hint_text("morellibuilding"),
                    );
                    ui.end_row();

                    ui.label(RichText::new("Branch *").strong());
                    ui.add(
                        egui::TextEdit::singleline(&mut self.config.github_branch)
                            .desired_width(180.0)
                            .hint_text("main"),
                    );
                    ui.end_row();

                    ui.label(RichText::new("GitHub OAuth Client ID *").strong());
                    ui.add(
                        egui::TextEdit::singleline(&mut self.config.oauth_client_id)
                            .desired_width(340.0)
                            .hint_text("Ov23li... (OAuth App con Device Flow attivo)"),
                    );
                    ui.end_row();

                    ui.label(RichText::new("Cartella repo locale (opz.)").strong());
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.config.local_repo_path)
                                .desired_width(340.0)
                                .hint_text("Es. C:\\VCS\\morellibuilding"),
                        );
                        if ui.button("Sfoglia...").clicked() {
                            if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                                self.config.local_repo_path = dir.display().to_string();
                            }
                        }
                    });
                    ui.end_row();
                });

            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui.button("Salva impostazioni").clicked() {
                    match self.config.save() {
                        Ok(path) => {
                            self.status_ok =
                                Some(format!("Impostazioni salvate in {}", path.display()));
                            self.status_err = None;
                        }
                        Err(e) => {
                            self.status_err = Some(e);
                            self.status_ok = None;
                        }
                    }
                }
            });

            ui.add_space(10.0);
            egui::CollapsingHeader::new("Alternativa: inserisci Token manuale (solo esperti)")
                .default_open(false)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.config.github_token)
                                .password(!self.show_token)
                                .desired_width(340.0)
                                .hint_text("github_pat_..."),
                        );
                        ui.checkbox(&mut self.show_token, "Mostra");
                        if ui.button("Salva token").clicked() {
                            let _ = self.config.save();
                            self.trigger_test_connection();
                        }
                    });
                });

            ui.add_space(10.0);
            egui::Frame::new()
                .fill(Color32::WHITE)
                .stroke(Stroke::new(1.0_f32, Color32::from_rgb(227, 223, 214)))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(egui::Margin::same(10))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new("Setup amministratore (1 sola volta prima di consegnare l'app)")
                            .strong()
                            .color(NAVY),
                    );
                    ui.label("1. Su GitHub vai su Settings -> Developer settings -> OAuth Apps -> New OAuth App.");
                    ui.label("2. Spunta 'Enable Device Flow' e copia il Client ID (non serve alcun Client Secret).");
                    ui.label("3. Puoi incollare il Client ID qui sopra oppure compilarlo direttamente nell'EXE tramite le variabili MORELLI_GITHUB_OWNER, MORELLI_GITHUB_REPO e MORELLI_GITHUB_CLIENT_ID.");
                });
        });
    }
}

impl eframe::App for MorelliPublisherApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_worker();

        if let Some(code) = self.pending_copy_code.take() {
            ctx.copy_text(code);
        }

        if self.busy {
            ctx.request_repaint_after(std::time::Duration::from_millis(80));
        }

        self.render_header(ctx);

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(PAPER).inner_margin(egui::Margin::same(18)))
            .show(ctx, |ui| {
                self.render_status_bar(ui);
                egui::ScrollArea::vertical().show(ui, |ui| match self.tab {
                    Tab::Editor => self.render_editor_tab(ui),
                    Tab::Archive => self.render_archive_tab(ui),
                    Tab::Settings => self.render_settings_tab(ctx, ui),
                });
            });
    }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Morelli Building — News Publisher")
            .with_inner_size([1020.0, 740.0])
            .with_min_inner_size([820.0, 600.0]),
        ..Default::default()
    };

    eframe::run_native(
        "Morelli Building — News Publisher",
        options,
        Box::new(|cc| Ok(Box::new(MorelliPublisherApp::new(cc)))),
    )
}
