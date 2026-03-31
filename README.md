# Fuvi Clan Desktop (React + Rust)

Migration du projet `fuvi clan` (Next.js + Flask/Python) vers une application desktop Tauri:
- Frontend: React + TypeScript (Vite)
- Backend: Rust (commandes Tauri, jobs asynchrones)

## Fonctionnalites migrees

- Verification et upload des cookies Deezer/Fuvi
- Liste des playlists Deezer et Fuvi
- Split Deezer par annee ou decennie (etat puis execution)
- Bridge Deezer -> Fuvi (etat puis execution)
- Telechargement MP3 des playlists Fuvi (etat puis execution)
- Choix du dossier local de telechargement depuis l'interface
- Suppression Deezer multi-selection (etat puis execution)
- Journalisation des jobs avec statut et resultats

## Demarrage

```bash
npm run tauri dev
```

Build frontend uniquement:

```bash
npm run build
```

Verification backend Rust:

```bash
cd src-tauri
cargo check
```

## Fichiers de travail

L'application stocke ses donnees dans le dossier `app_data_dir` Tauri, sous:

- `fuvi-clan/www.deezer.com_cookies.json`
- `fuvi-clan/music.fuvi-clan.com_cookies.json`
- `fuvi-clan/downloads/`

Tu peux uploader les cookies depuis l'interface dans la section `Cookies`.

## Notes techniques

- Les actions lourdes tournent en jobs background Rust pour ne pas bloquer l'UI.
- Le workflow reste en 2 etapes: preview (dry-run) puis confirmation.
- Les appels Deezer/Fuvi sont faits directement depuis Rust via `reqwest`.
