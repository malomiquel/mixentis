# Fuvi Clan Desktop (React + Rust)

Migration du projet `fuvi clan` (Next.js + Flask/Python) vers une application desktop Tauri:
- Frontend: React + TypeScript (Vite)
- Backend: Rust (commandes Tauri, jobs asynchrones)

## Fonctionnalites migrees

- Connexion Deezer via ARL
- Verification et upload des cookies Fuvi/SoundCloud
- Liste des playlists Deezer et Fuvi
- Liste des playlists SoundCloud (via cookies)
- Split Deezer par annee ou decennie (etat puis execution)
- Bridge Deezer -> Fuvi (etat puis execution)
- Telechargement MP3 des playlists Fuvi et Deezer (execution directe)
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

- `fuvi-clan/deezer_arl.txt`
- `fuvi-clan/music.fuvi-clan.com_cookies.json`
- `fuvi-clan/soundcloud.com_cookies.json`
- `fuvi-clan/downloads/`

Tu peux uploader les cookies Fuvi/SoundCloud depuis l'interface et configurer l'ARL Deezer depuis les reglages.

## Notes techniques

- Les actions lourdes tournent en jobs background Rust pour ne pas bloquer l'UI.
- La plupart des workflows restent en 2 etapes: preview (dry-run) puis confirmation.
- Les telechargements Fuvi/Deezer sont lances en execution directe.
- Les appels Deezer/Fuvi sont faits directement depuis Rust via `reqwest`.
