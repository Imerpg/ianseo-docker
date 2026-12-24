# Guide de développement, packaging et publication — Ianseo Docker Desktop

Ce document décrit comment développer, compiler, signer et publier l’application de bureau **Tauri v2** située dans `desktop/`.

---

## 1. Développement local

### Prérequis
- **Rust** (`rustup`, version `1.77+`) et **Node.js 22+**
- **Docker** (Docker Desktop sur Windows/macOS, ou `docker.io` + `docker-compose-v2` sur Ubuntu/Debian)
- **Windows** : Visual Studio Build Tools (C++) ; WebView2 est intégré dans Windows 10/11
- **macOS** : `xcode-select --install`
- **Ubuntu / Debian** :
  ```sh
  sudo apt update && sudo apt install -y \
    build-essential pkg-config libssl-dev patchelf \
    libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev
  ```

### Lancer en mode développement
```sh
cd desktop
npm install
npm run tauri dev
```

### Vérifications avant PR
```sh
cd desktop
npm run check
npm run build
cd src-tauri
cargo clippy --all-targets -- -D warnings
cargo test
```

### Compiler un installeur local
```sh
cd desktop
npm run tauri build
```
Les bundles générés se trouvent dans `desktop/src-tauri/target/release/bundle/`.

---

## 2. Publier une release multi-OS (GitHub Actions)

Le workflow [`.github/workflows/release-desktop.yml`](../.github/workflows/release-desktop.yml) construit actuellement automatiquement :
- **Windows x64** : `*-setup.exe` (NSIS en français) et `.msi`
- **Linux (`ubuntu-22.04` LTS)** : `.deb` et `.AppImage`
- **macOS (`aarch64` & `x86_64`)** : temporairement commenté dans le workflow en attendant l’ajout de `icon.icns` et de la notarisation Apple (compilable localement via `npm run tauri build`).

Pour déclencher une publication (brouillon sur GitHub Releases) :
1. Incrémenter la version dans `desktop/package.json`, `desktop/src-tauri/Cargo.toml` et `desktop/src-tauri/tauri.conf.json`.
2. Créer et pousser un tag :
   ```sh
   git tag desktop-v0.2.0
   git push origin desktop-v0.2.0
   ```
3. Vérifier le brouillon dans **GitHub → Releases**, puis publier.

---

## 3. Activer la mise à jour automatique signée (Ed25519 — gratuit)

L’auto-updater Tauri v2 vérifie cryptographiquement chaque mise à jour grâce à une paire de clés Ed25519 (`minisign`) indépendante des certificats OS. La clé publique est embarquée dans `desktop/src-tauri/tauri.conf.json` (et surchargeable par `vars.TAURI_UPDATER_PUBKEY`) :

1. Générer la paire de clés (une seule fois, en local) :
   ```sh
   cd desktop
   npx tauri signer generate -w ~/.tauri/ianseo-docker.key
   ```
2. Dans **GitHub → Settings → Secrets and variables → Actions** :
   - **Secret** `TAURI_SIGNING_PRIVATE_KEY` : contenu de `~/.tauri/ianseo-docker.key`
   - **Secret** `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` : mot de passe choisi lors de la génération
   - **Variable** `TAURI_UPDATER_PUBKEY` : contenu de `~/.tauri/ianseo-docker.key.pub` (à synchroniser avec `tauri.conf.json` en cas de rotation)
3. Dès le prochain tag `desktop-v*`, le workflow vérifie la présence d’une clé publique non vide, active `createUpdaterArtifacts: true`, signe les binaires et publie `latest.json` dans la GitHub Release.

---

## 4. Signature de code par OS (recommandations GPL-3.0)

- **Windows (SmartScreen)** : [SignPath.io Foundation](https://signpath.org/) offre gratuitement un certificat de signature reconnu par Windows aux projets Open Source (dont **GPL-3.0**) construits de façon reproductible depuis GitHub Actions.
- **macOS (Gatekeeper & notarisation)** : renseigner les 6 secrets GitHub (`APPLE_CERTIFICATE`, `APPLE_CERTIFICATE_PASSWORD`, `APPLE_SIGNING_IDENTITY`, `APPLE_ID`, `APPLE_PASSWORD`, `APPLE_TEAM_ID`) issus d’un compte Apple Developer Program ; ils sont déjà câblés dans `release-desktop.yml`.
- **Linux (Ubuntu/Debian)** : aucune signature OS bloquante ; le paquet `.deb` construit sur `ubuntu-22.04` assure une compatibilité optimale sur Ubuntu 22.04/24.04 et Debian 12+.

---

## 5. Procédures de retour en arrière (rollback)

| Couche | Procédure |
| --- | --- |
| **Application desktop** | Réinstaller un bundle d’une release précédente : `.env`, volumes Docker et `./backups/` ne sont pas touchés. |
| **Stack `ianseo-docker`** | Onglet **Mise à jour → Retour en arrière des fichiers serveur (`.app-backup/`)** → **Restaurer cette version**. |
| **Compétition individuelle** | Onglet **Sauvegardes → Compétitions (`.ianseo`) → Historique** → **Restaurer**. |
| **Version complète d’Ianseo** | Onglet **Mise à jour** (choisir `IANSEO_VERSION` + figer) puis **Sauvegardes → Base complète (`.sql`)** pour restaurer le dump pris avant mise à jour. |

---

## 6. TODO futur (hors V1)

- [ ] **Image Docker pré-construite / locale** : publier une image multi-arch (`linux/amd64`, `linux/arm64`) sur `ghcr.io/imerpg/ianseo-docker` et/ou supporter l’import d’une image locale (`docker load`) pour réduire le premier démarrage de 2–5 min à ~30 s et fiabiliser les installations hors-ligne, tout en conservant `build: .` en fallback pour les utilisateurs CLI.
