# Morelli Building & Real Estate — Sito Statico Astro

Nuovo sito istituzionale statico per **Morelli Building & Real Estate** (Bologna, dal 1992), realizzato con **Astro**.

## Caratteristiche principali

- **100% statico e portabile** (`output: 'static'`, `build.format: 'directory'`): genera HTML/CSS/asset statici in `dist/`, pronti sia per **Firebase Hosting** sia per il successivo caricamento via **FTP su Register.it** senza dipendenze server-side.
- **Sezione News basata su Markdown** (`src/content/news/*.md`): progettata per essere alimentata via commit GitHub dall'applicazione in Rust (vedi [docs/NEWS_PUBLISHING_CONTRACT.md](docs/NEWS_PUBLISHING_CONTRACT.md)).
- **Nessun form di contatti**: recapiti diretti chiari e immediati (telefono, email, PEC, sedi a Bologna).

## Sviluppo locale

```bash
npm install
npm run dev
```

Build di produzione statica:

```bash
npm run build
npm run preview
```

## Deploy su Firebase Hosting (fase attuale)

1. Copia `.firebaserc.example` in `.firebaserc` e inserisci il tuo `project-id` Firebase.
2. Compila e pubblica:

```bash
npm run build
firebase deploy --only hosting
```

## Deploy futuro via FTP su Register.it

1. Esegui `npm run build`.
2. Carica via FTP/SFTP l'intero contenuto della cartella `dist/` nella webroot dello spazio Register.it (es. `public_html/` o `httpdocs/`).
3. Il file `dist/.htaccess` è già incluso per la gestione della pagina `404.html`, compressione gzip e cache statica.
