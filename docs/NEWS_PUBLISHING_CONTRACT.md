# Contratto di Pubblicazione News (App Rust → GitHub → Astro)

La sezione `/news/` è generata staticamente da Astro a partire dai file Markdown presenti in `src/content/news/`.
Ogni file `.md` committato su GitHub dall'applicazione Rust viene validato in build tramite Zod (`src/content.config.ts`) e trasformato automaticamente in una pagina statica `/news/<slug>/index.html`.

## 1. Percorsi nel repository

- **Articoli Markdown:** `src/content/news/<YYYY-MM-DD>-<slug>.md`
  - Esempio: `src/content/news/2026-05-10-nuovo-intervento-bologna.md`
  - Lo `<slug>` deve usare solo lettere minuscole ASCII, numeri e trattini (`[a-z0-9-]`).
- **Immagini e allegati (PDF, foto):** `public/uploads/news/<file>`
  - Esempio: `public/uploads/news/2026-05-10-copertina.jpg`
  - Nel frontmatter si referenzia sempre con path assoluto web: `"/uploads/news/2026-05-10-copertina.jpg"`.

## 2. Schema Frontmatter YAML

| Campo | Tipo | Obbligatorio | Default | Note |
| --- | --- | --- | --- | --- |
| `title` | `string` | Sì | — | Titolo della news o proposta |
| `date` | `YYYY-MM-DD` | Sì | — | Data ISO per ordinamento cronologico |
| `summary` | `string` | Sì | — | Estratto mostrato nelle card e meta description |
| `category` | `"News" \| "Immobili" \| "Progetti" \| "Eventi"` | No | `"News"` | Usato anche dal filtro su `/news/` |
| `featured` | `bool` | No | `false` | Flag opzionale per evidenze |
| `draft` | `bool` | No | `false` | Se `true` non viene pubblicato nella build |
| `location` | `string` | No | — | Es. `"Bologna, Centro Storico"` |
| `coverImage` | `string` | No | — | Path sotto `/uploads/news/...` |
| `coverAlt` | `string` | No | `title` | Testo alternativo dell'immagine |
| `gallery` | `string[]` | No | `[]` | Elenco immagini aggiuntive |
| `attachment` | `{ label: string, url: string }` | No | — | Eventuale brochure PDF scaricabile |

Lo schema JSON formale è disponibile in `docs/news.frontmatter.schema.json`.

## 3. Struct Rust di riferimento (`serde`)

```rust
use serde::Serialize;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NewsAttachment {
    pub label: String,
    pub url: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NewsFrontmatter {
    pub title: String,
    pub date: String, // "YYYY-MM-DD"
    pub summary: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category: Option<String>, // "News" | "Immobili" | "Progetti" | "Eventi"
    #[serde(skip_serializing_if = "Option::is_none")]
    pub featured: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub draft: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover_image: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover_alt: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gallery: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attachment: Option<NewsAttachment>,
}
```

Output del file Markdown generato:

```markdown
---
title: "Titolo della notizia"
date: "2026-05-10"
summary: "Breve sintesi della notizia."
category: "News"
location: "Bologna"
coverImage: "/uploads/news/2026-05-10-copertina.jpg"
---

Corpo dell'articolo in Markdown standard.
```
