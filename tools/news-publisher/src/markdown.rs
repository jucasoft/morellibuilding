use chrono::Local;

pub const CATEGORIES: [&str; 4] = ["News", "Immobili", "Progetti", "Eventi"];

#[derive(Debug, Clone)]
pub struct NewsDraft {
    pub title: String,
    pub date: String, // YYYY-MM-DD
    pub summary: String,
    pub category: String,
    pub featured: bool,
    pub draft: bool,
    pub location: String,
    pub cover_image_url: String,
    pub cover_alt: String,
    pub gallery_urls: Vec<String>,
    pub attachment_label: String,
    pub attachment_url: String,
    pub body: String,
    /// Se valorizzato, aggiorna questo path esistente (es. "src/content/news/2025-12-18-slug.md")
    pub existing_repo_path: Option<String>,
}

impl Default for NewsDraft {
    fn default() -> Self {
        Self {
            title: String::new(),
            date: Local::now().format("%Y-%m-%d").to_string(),
            summary: String::new(),
            category: "News".to_string(),
            featured: false,
            draft: false,
            location: "Bologna".to_string(),
            cover_image_url: String::new(),
            cover_alt: String::new(),
            gallery_urls: Vec::new(),
            attachment_label: String::new(),
            attachment_url: String::new(),
            body: String::new(),
            existing_repo_path: None,
        }
    }
}

impl NewsDraft {
    pub fn validate(&self) -> Result<(), String> {
        if self.title.trim().is_empty() {
            return Err("Il titolo è obbligatorio.".to_string());
        }
        if self.date.trim().len() != 10
            || chrono::NaiveDate::parse_from_str(self.date.trim(), "%Y-%m-%d").is_err()
        {
            return Err("La data deve essere nel formato YYYY-MM-DD (es. 2026-05-10).".to_string());
        }
        if self.summary.trim().is_empty() {
            return Err("Il riassunto breve (summary) è obbligatorio.".to_string());
        }
        if !CATEGORIES.contains(&self.category.as_str()) {
            return Err("Categoria non valida.".to_string());
        }
        Ok(())
    }

    pub fn target_repo_path(&self) -> String {
        if let Some(existing) = &self.existing_repo_path {
            if !existing.trim().is_empty() {
                return existing.clone();
            }
        }
        let slug = slugify(&self.title);
        format!("src/content/news/{}-{}.md", self.date.trim(), slug)
    }

    pub fn to_markdown(&self) -> String {
        let mut out = String::new();
        out.push_str("---\n");
        out.push_str(&format!("title: {}\n", yaml_quote(self.title.trim())));
        out.push_str(&format!("date: {}\n", yaml_quote(self.date.trim())));
        out.push_str(&format!("summary: {}\n", yaml_quote(self.summary.trim())));
        out.push_str(&format!("category: {}\n", yaml_quote(self.category.trim())));
        if self.featured {
            out.push_str("featured: true\n");
        }
        if self.draft {
            out.push_str("draft: true\n");
        }
        if !self.location.trim().is_empty() {
            out.push_str(&format!("location: {}\n", yaml_quote(self.location.trim())));
        }
        if !self.cover_image_url.trim().is_empty() {
            out.push_str(&format!(
                "coverImage: {}\n",
                yaml_quote(self.cover_image_url.trim())
            ));
            let alt = if self.cover_alt.trim().is_empty() {
                self.title.trim()
            } else {
                self.cover_alt.trim()
            };
            out.push_str(&format!("coverAlt: {}\n", yaml_quote(alt)));
        }
        let clean_gallery: Vec<&str> = self
            .gallery_urls
            .iter()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .collect();
        if !clean_gallery.is_empty() {
            out.push_str("gallery:\n");
            for item in clean_gallery {
                out.push_str(&format!("  - {}\n", yaml_quote(item)));
            }
        }
        if !self.attachment_url.trim().is_empty() {
            let label = if self.attachment_label.trim().is_empty() {
                "Scarica documento allegato"
            } else {
                self.attachment_label.trim()
            };
            out.push_str("attachment:\n");
            out.push_str(&format!("  label: {}\n", yaml_quote(label)));
            out.push_str(&format!(
                "  url: {}\n",
                yaml_quote(self.attachment_url.trim())
            ));
        }
        out.push_str("---\n\n");
        out.push_str(self.body.trim());
        out.push('\n');
        out
    }

    pub fn from_markdown(repo_path: String, content: &str) -> Self {
        let mut draft = Self::default();
        draft.existing_repo_path = Some(repo_path);
        draft.location.clear();

        let normalized = content.replace("\r\n", "\n");
        if let Some(rest) = normalized.strip_prefix("---\n") {
            if let Some((fm, body)) = rest.split_once("\n---\n") {
                draft.body = body.trim().to_string();
                let mut in_gallery = false;
                let mut in_attachment = false;

                for line in fm.lines() {
                    let trimmed = line.trim();
                    if trimmed.is_empty() {
                        continue;
                    }
                    if in_gallery && line.starts_with("  - ") {
                        draft.gallery_urls.push(unquote(trimmed.trim_start_matches("- ").trim()));
                        continue;
                    }
                    if in_attachment && line.starts_with("  ") {
                        if let Some((k, v)) = trimmed.split_once(':') {
                            match k.trim() {
                                "label" => draft.attachment_label = unquote(v.trim()),
                                "url" => draft.attachment_url = unquote(v.trim()),
                                _ => {}
                            }
                        }
                        continue;
                    }

                    in_gallery = false;
                    in_attachment = false;

                    if let Some((k, v)) = line.split_once(':') {
                        let key = k.trim();
                        let val = unquote(v.trim());
                        match key {
                            "title" => draft.title = val,
                            "date" => draft.date = val,
                            "summary" => draft.summary = val,
                            "category" => {
                                if CATEGORIES.contains(&val.as_str()) {
                                    draft.category = val;
                                }
                            }
                            "featured" => draft.featured = val.eq_ignore_ascii_case("true"),
                            "draft" => draft.draft = val.eq_ignore_ascii_case("true"),
                            "location" => draft.location = val,
                            "coverImage" => draft.cover_image_url = val,
                            "coverAlt" => draft.cover_alt = val,
                            "gallery" => in_gallery = true,
                            "attachment" => in_attachment = true,
                            _ => {}
                        }
                    }
                }
                return draft;
            }
        }

        draft.body = normalized.trim().to_string();
        draft
    }
}

pub fn slugify(input: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in input.chars() {
        let mapped = match ch {
            'à' | 'á' | 'â' | 'ä' | 'À' | 'Á' | 'Â' | 'Ä' => Some('a'),
            'è' | 'é' | 'ê' | 'ë' | 'È' | 'É' | 'Ê' | 'Ë' => Some('e'),
            'ì' | 'í' | 'î' | 'ï' | 'Ì' | 'Í' | 'Î' | 'Ï' => Some('i'),
            'ò' | 'ó' | 'ô' | 'ö' | 'Ò' | 'Ó' | 'Ô' | 'Ö' => Some('o'),
            'ù' | 'ú' | 'û' | 'ü' | 'Ù' | 'Ú' | 'Û' | 'Ü' => Some('u'),
            c if c.is_ascii_alphanumeric() => Some(c.to_ascii_lowercase()),
            _ => None,
        };
        match mapped {
            Some(c) => {
                out.push(c);
                prev_dash = false;
            }
            None => {
                if !prev_dash && !out.is_empty() {
                    out.push('-');
                    prev_dash = true;
                }
            }
        }
    }
    let trimmed = out.trim_matches('-').to_string();
    if trimmed.is_empty() {
        "news".to_string()
    } else {
        trimmed
    }
}

pub fn sanitize_filename(original: &str) -> String {
    let (stem, ext) = match original.rsplit_once('.') {
        Some((s, e)) => (s, Some(e.to_ascii_lowercase())),
        None => (original, None),
    };
    let clean_stem = slugify(stem);
    match ext {
        Some(e) if !e.is_empty() => format!("{clean_stem}.{e}"),
        _ => clean_stem,
    }
}

fn yaml_quote(s: &str) -> String {
    let escaped = s
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', " ");
    format!("\"{escaped}\"")
}

fn unquote(s: &str) -> String {
    let trimmed = s.trim();
    if (trimmed.starts_with('"') && trimmed.ends_with('"'))
        || (trimmed.starts_with('\'') && trimmed.ends_with('\''))
    {
        if trimmed.len() >= 2 {
            return trimmed[1..trimmed.len() - 1]
                .replace("\\\"", "\"")
                .replace("\\\\", "\\");
        }
    }
    trimmed.to_string()
}
