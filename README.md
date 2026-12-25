<p align="center">
  <img src="assets/logo.svg" width="300" alt="Logo Ianseo Docker">
</p>

<h1 align="center">Ianseo Docker</h1>

<p align="center">
  Déploiement conteneurisé et automatisé d'<a href="https://ianseo.net">Ianseo</a> (gestion de compétitions de tir à l'arc) avec PHP 8.3, Apache et MySQL 9.7.
</p>

<p align="center">
  <a href="https://github.com/Imerpg/ianseo-docker/actions/workflows/ci.yml"><img src="https://github.com/Imerpg/ianseo-docker/actions/workflows/ci.yml/badge.svg" alt="Statut CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/licence-GPL--3.0-blue.svg" alt="Licence GNU GPL v3.0"></a>
</p>

---

## Prérequis

- **Windows / macOS** : [Docker Desktop](https://www.docker.com/products/docker-desktop/) (statut _Running_).
- **Linux (Debian/Ubuntu)** : Docker Engine et Docker Compose v2 :
  ```sh
  sudo apt update && sudo apt install -y docker.io docker-compose-v2
  sudo systemctl enable --now docker
  ```

---

## Application de bureau _(recommandé — sans terminal)_

Une application visuelle **Ianseo Docker** (Windows 10/11 et Ubuntu/Debian en release officielle ; macOS compilable depuis les sources) couvre l’ensemble du cycle de vie d’Ianseo sans aucune commande ni jargon technique :

- **Assistant de premier lancement** : vérification (ou installation assistée) de Docker, choix automatique d’un port libre, accès réseau local pour tablettes/arbitres et génération automatique de mots de passe forts.
- **Migration transparente** : ouverture d’un dossier `ianseo-docker` existant en conservant intégralement vos compétitions, réglages `.env` et volumes Docker.
- **Utilisation quotidienne simplifiée** :
  - **Accueil** : démarrage / arrêt / redémarrage en un clic, lien direct vers Ianseo, accès Wi-Fi tablettes & arbitres (QR code agrandissable) et compteur de compétitions sauvegardées.
  - **Sauvegardes** : export manuel, import `.ianseo`, historique simplifié (*Auto* / *Manuelle* en heure locale), restauration ciblée d’une seule compétition et bouton **Nettoyer** (RGPD).
  - **Mise à jour** : interrupteur **Mode compétition hors-ligne** (version figée par défaut) et mise à jour d’Ianseo avec suivi dans une notification discrète en bas à droite (avec console en direct).
- **Réglages** _(menu déroulant)_ : **Accès réseau**, **Sauvegarde auto**, **Modules tiers** (activation à la carte de 1 à 18 modules `IanseoModules`), et **Base de données** (rotation sécurisée des mots de passe).
- **Avancé** _(menu ☰)_ : **Version & serveur** (installer une version précise d’Ianseo, reconstruire l’environnement, restaurer un instantané `.app-backup/`), **Base SQL** (export/import `.sql`), **Journaux** (console colorée filtrable et rapport d’aide masquant les mots de passe), **Paramètres système** et **Réinitialisation** sécurisée.
- **Confort & confidentialité** : thème **Clair / Sombre / Auto** accessible en un clic en bas à gauche, mises à jour signées de l’application (icône `!` à côté de la version) et fermeture propre avec confirmation.

### Télécharger l’installeur
Rendez-vous sur la page **[GitHub Releases](https://github.com/Imerpg/ianseo-docker/releases)** :
- **Windows 10 / 11** : fichier `*-setup.exe` (recommandé) ou `.msi`
- **Ubuntu / Debian** : paquet `.deb` (double-clic pour installer) ou `.AppImage`
- **macOS** : installeur `.dmg` précompilé à venir — en attendant, il est possible de compiler localement via [`desktop/RELEASE.md`](desktop/RELEASE.md) ou d’utiliser la méthode Docker Compose ci-dessous.

<details>
<summary>Premier lancement (Windows SmartScreen) et retour en arrière</summary>

- **Windows SmartScreen** *(tant que la signature SignPath OSS n’est pas encore active)* : cliquez sur **Informations complémentaires** puis **Exécuter quand même**.
- **Retour en arrière (rollback)** : réinstallez simplement une version antérieure depuis [GitHub Releases](https://github.com/Imerpg/ianseo-docker/releases) — vos réglages `.env`, vos volumes Docker et `./backups/` restent intacts. Pour les fichiers serveur, l’onglet **Avancé → Version & serveur** permet de restaurer un instantané `.app-backup/` en un clic.
- **Compiler depuis les sources / publier une release** : voir [`desktop/RELEASE.md`](desktop/RELEASE.md).

</details>

---

## Démarrage rapide _(ligne de commande)_

Toutes les commandes Docker Compose ci-dessous restent 100 % compatibles avec l’application de bureau.

### 1. Récupérer le dépôt

```sh
git clone https://github.com/Imerpg/ianseo-docker.git
cd ianseo-docker
```

<details>
<summary>Alternative sans Git (archive ZIP)</summary>

1. Sur GitHub, cliquez sur **Code** puis **Download ZIP**.
2. Extrayez l'archive et ouvrez un terminal dans le dossier extrait.

<img src="assets/download-from-github.png" width="360" alt="Menu GitHub montrant le bouton Code puis l'option Download ZIP">

</details>

### 2. Configurer l'environnement _(recommandé avant déploiement réseau)_

Le projet démarre par défaut en écoute locale stricte (`127.0.0.1`) avec version figée (`IANSEO_AUTO_UPDATE=0`). Pour activer le partage réseau local, personnaliser les mots de passe ou choisir un port :

```sh
# PowerShell, macOS, Linux
cp .env.example .env
```

```bat
:: Windows (CMD)
copy .env.example .env
```

> **Sécurité :** modifiez impérativement `MYSQL_PASSWORD` et `MYSQL_ROOT_PASSWORD` avant de passer `WEB_BIND_ADDRESS=0.0.0.0` sur un réseau partagé. La page `/ianseo/Update/` est restreinte à l'intérieur du conteneur (`Require local`).

### 3. Lancer la stack

```sh
docker compose up -d --build --wait
```

Docker construit l'image, télécharge Ianseo (avec vérification SHA-256 par défaut pour `20250210`), initialise MySQL et attend que l'application réponde (2 à 5 min au premier lancement).  
Ouvrez ensuite **[http://localhost/](http://localhost/)** (redirection automatique vers `/ianseo/`).

---

## Configuration (`.env`)

| Variable | Défaut | Description |
| --- | --- | --- |
| `IANSEO_VERSION` | `20250210` | Version d'Ianseo à installer (`AAAAMMJJ`) |
| `IANSEO_ZIP_SHA256` | _(auto pour `20250210`)_ | Empreinte SHA-256 attendue pour `Ianseo_<IANSEO_VERSION>.zip` |
| `IANSEO_AUTO_UPDATE` | `0` | Mise à jour auto au démarrage (`0` = version figée / hors-ligne, `1` = vérifier au démarrage) |
| `WEB_PORT` | `80` | Port HTTP exposé sur l'hôte |
| `WEB_BIND_ADDRESS` | `127.0.0.1` | Interface d'écoute (`127.0.0.1` local uniquement par défaut, `0.0.0.0` réseau local) |
| `MYSQL_DATABASE` | `ianseo` | Nom de la base de données |
| `MYSQL_USER` | `ianseo` | Utilisateur applicatif MySQL |
| `MYSQL_PASSWORD` | `ianseo` | Mot de passe applicatif MySQL |
| `MYSQL_ROOT_PASSWORD` | `ianseo_root` | Mot de passe administrateur MySQL |
| `IANSEO_MODULES` | `none` | Modules Custom : `none`, `all` ou une liste séparée par des virgules (ex. `GUIDE,THEME,POULES`) |
| `IANSEO_MODULES_LANG` | `fr` | Langue des modules (`fr` ou `en`) |
| `IANSEO_BACKUP_ENABLED` | `1` | Sauvegarde automatique des compétitions en `.ianseo` (`1` = oui, `0` = non) |
| `IANSEO_BACKUP_DIR` | `./backups` | Dossier hôte monté dans `/backups` (compétitions, historique, archives) |
| `IANSEO_BACKUP_INTERVAL` | `300` | Intervalle de vérification périodique en secondes (`0` = arrêt/pré-maj/manuel uniquement) |
| `IANSEO_BACKUP_KEEP` | `10` | Nombre de snapshots horodatés conservés par compétition dans `backups/history/` |
| `IANSEO_AUTO_IMPORT` | `1` | Import automatique au démarrage des `.ianseo` absents en base (`1` = oui, `0` = non) |
| `IANSEO_IMPORT_OVERWRITE` | `0` | Réimporter automatiquement une compétition déjà présente si son `.ianseo` change (`0` = prudent par défaut) |
| `IANSEO_UI_OVERLAY` | `1` | Surcouche visuelle Apache écran-seulement qui survit aux mises à jour (`0` = désactiver ; auto-désactivée si le module `THEME` est actif) |

Les options avancées (`DB_HOST`, `MYSQL_SSL_SKIP`, `IANSEO_UPDATE_FORCE`, `IANSEO_BACKUP_PICTURES`, etc.) sont documentées dans [.env.example](.env.example).

---

## Commandes courantes

| Action | Commande |
| --- | --- |
| Suivre les journaux | `docker compose logs -f` |
| Mettre à jour Ianseo _(avec `IANSEO_AUTO_UPDATE=1`)_ | `docker compose restart web` |
| Mettre à jour `ianseo-docker` | `git pull` puis `docker compose up -d --build --wait` |
| Lancer une sauvegarde manuelle des compétitions | `docker compose exec web ianseo-backup export` |
| Restaurer un seul fichier `.ianseo` ciblé | `docker compose exec web ianseo-backup import --force --file=CODE.ianseo` |
| Vérifier l'état de synchronisation des sauvegardes | `docker compose exec web ianseo-backup status` |
| Arrêter les conteneurs _(données conservées + sauvegarde finale)_ | `docker compose down` |
| Réinitialiser les volumes _(compétitions réimportées depuis `./backups`)_ | `docker compose down -v` puis `docker compose up -d --build --wait` |

Les données et fichiers sont stockés dans les volumes Docker persistants `db_volume` et `web_volume`, et les sauvegardes portables des compétitions dans `./backups` sur l'hôte.

---

## Modules Custom (`IanseoModules`)

Les **18 modules** communautaires [Steph-Krs/IanseoModules](https://github.com/Steph-Krs/IanseoModules#modules-disponibles) sont **désactivés par défaut** (`IANSEO_MODULES=none`).

- **Activation à la carte** : renseignez `IANSEO_MODULES=all`, un seul module (`GUIDE`) ou plusieurs modules séparés par des virgules (`GUIDE,THEME,POULES`) dans `.env` — ou activez-les un par un dans l'application de bureau (**Réglages → Modules tiers**).
- **Intégrité vérifiée** : l'archive du dépôt est téléchargée depuis un commit épinglé, contrôlée par empreinte **SHA-256** et extraite directement (sans exécuter de script distant), tout en préservant les fichiers `module.json` existants.
- **Nettoyage automatique** : lorsque vous désactivez des modules ou repassez à `IANSEO_MODULES=none`, les dossiers retirés sont supprimés automatiquement de `Modules/Custom/` sans laisser de traces dans le menu d'Ianseo.

<details>
<summary>Voir les 18 modules disponibles</summary>

| Identifiant | Module | Documentation |
| --- | --- | --- |
| `AUTH` | Authentification & inscriptions en ligne | [README](https://github.com/Steph-Krs/IanseoModules/blob/main/AUTH/README_AUTH_FR.md) |
| `AUTO_SEND` | Envoi automatique & ISK-NG planifié | [README](https://github.com/Steph-Krs/IanseoModules/blob/main/AUTO_SEND/README_AUTO_SEND_FR.md) |
| `CONTROLE_TXT` | Contrôle du TXT (FFTA) | [README](https://github.com/Steph-Krs/IanseoModules/blob/main/CONTROLE_TXT/README_CONTROLE_TXT_FR.md) |
| `EXPORT_LISTE` | Export CSV des participants | [README](https://github.com/Steph-Krs/IanseoModules/blob/main/EXPORT_LISTE/README_EXPORT_LISTE.md) |
| `GFX` | Habillage vidéo (OBS, vMix, CasparCG) | [README](https://github.com/Steph-Krs/IanseoModules/blob/main/GFX/README_GFX_FR.md) |
| `GUIDE` | Guide interactif intégré | [README](https://github.com/Steph-Krs/IanseoModules/blob/main/GUIDE/README_GUIDE_FR.md) |
| `LITE_MONITOR` | Moniteur ISK Lite | [README](https://github.com/Steph-Krs/IanseoModules/blob/main/LITE_MONITOR/README_LITE_MONITOR_FR.md) |
| `OCR` | Lecture des feuilles de marque (OCR) | [README](https://github.com/Steph-Krs/IanseoModules/blob/main/OCR/README_OCR_FR.md) |
| `POULES` | Poules & vue commentateur | [README](https://github.com/Steph-Krs/IanseoModules/blob/main/POULES/README_POULES_FR.md) |
| `PRONO` | Pronostics en direct | [README](https://github.com/Steph-Krs/IanseoModules/blob/main/PRONO/README_PRONO.md) |
| `REPARTITION_EPREUVES` | Répartition des épreuves | [README](https://github.com/Steph-Krs/IanseoModules/blob/main/REPARTITION_EPREUVES/README_REPARTITION_EPREUVES.md) |
| `SCORECARD_SPLITTER` | Découpage feuilles de marque (PDF/ZIP) | [README](https://github.com/Steph-Krs/IanseoModules/blob/main/SCORECARD_SPLITTER/README_SCORECARD_SPLITTER_FR.md) |
| `SELEC` | Sélection Équipe de France | [README](https://github.com/Steph-Krs/IanseoModules/blob/main/SELEC/README_SELEC.md) |
| `SYNCHRO_FFTA` | Passerelle extranet FFTA | [README](https://github.com/Steph-Krs/IanseoModules/blob/main/SYNCHRO_FFTA/README_SYNCHRO_FFTA.md) |
| `THEME` | Thème & mode sombre Ianseo | [README](https://github.com/Steph-Krs/IanseoModules/blob/main/THEME/README_THEME_FR.md) |
| `TIRAGE` | Tirage au sort en direct | [README](https://github.com/Steph-Krs/IanseoModules/blob/main/TIRAGE/README_TIRAGE_FR.md) |
| `TNM` | Trophée National des Mixtes | [README](https://github.com/Steph-Krs/IanseoModules/blob/main/TNM/README_TNM.md) |
| `TRAINING` | Entraînement & suivi des archers | [README](https://github.com/Steph-Krs/IanseoModules/blob/main/TRAINING/README_TRAINING_FR.md) |

</details>

---

## Sauvegarde et import automatique des compétitions

Toutes les compétitions sont automatiquement exportées au **format natif `.ianseo`** (avec photos, logos et drapeaux) dans le dossier `./backups` sur votre machine :

```text
backups/
├── competitions/     # 1 fichier <CodeCompetition>.ianseo par compétition active
├── history/          # Historique horodaté (rotation configurable via IANSEO_BACKUP_KEEP)
├── archived/         # Compétitions supprimées dans Ianseo (conservées sans être réimportées)
└── .sync_state.json  # Empreintes SHA-256 pour détecter les changements
```

### Fonctionnement automatique

- **Sauvegardes intelligentes** : déclenchées périodiquement (toutes les 5 min par défaut), obligatoirement avant une mise à jour d'Ianseo et à l'arrêt propre du conteneur. Une compétition n'est réexportée que si ses données ont changé en base.
- **Import au démarrage (prudent et idempotent)** :
  - **Compétition déjà présente et fichier `.ianseo` inchangé** → ignorée (démarrage rapide).
  - **Compétition absente en base** (ex. après `docker compose down -v`, crash ou migration sur un autre PC, ou nouveau `.ianseo` déposé dans `backups/competitions/`) → importée automatiquement.
  - **Compétition déjà présente en base** → protégée par défaut (`IANSEO_IMPORT_OVERWRITE=0`) même si `.sync_state.json` est perdu ou corrompu. Pour restaurer volontairement un seul fichier, utilisez l'onglet **Sauvegardes** ou `ianseo-backup import --force --file=CODE.ianseo` (un snapshot préalable bloquant dans `backups/history/` est toujours exigé).
- **Compétitions supprimées** : si vous supprimez une compétition dans Ianseo, son `.ianseo` est déplacé vers `backups/archived/` pour éviter qu'elle ne revienne au prochain redémarrage. L'archivage est automatiquement désactivé si `IANSEO_AUTO_IMPORT=0` ou si l'import de démarrage a échoué.

### Commandes manuelles

```sh
# Exporter immédiatement toutes les compétitions modifiées (--force pour tout réexporter)
docker compose exec web ianseo-backup export

# Importer immédiatement les nouvelles compétitions de ./backups/competitions/
docker compose exec web ianseo-backup import

# Restaurer une seule compétition précise (crée d'abord un snapshot de sécurité)
docker compose exec web ianseo-backup import --force --file=MONCODE.ianseo

# Afficher l'état de synchronisation (in-sync, db-modified, file-modified, pending-import)
docker compose exec web ianseo-backup status
```

<details>
<summary>Sauvegarde / restauration complète de la base MySQL (mysqldump)</summary>

Si vous souhaitez également sauvegarder l'intégralité de la base MySQL (incluant les réglages globaux et tables de modules custom — également disponible sans commande dans **Avancé → Base SQL** de l'application de bureau) :

```sh
docker compose exec -T db sh -c 'MYSQL_PWD="$MYSQL_PASSWORD" mysqldump -u"$MYSQL_USER" --single-transaction --routines --triggers "$MYSQL_DATABASE"' > backup_ianseo.sql
```

Pour restaurer un dump SQL complet :

```sh
docker compose exec -T db sh -c 'MYSQL_PWD="$MYSQL_PASSWORD" mysql -u"$MYSQL_USER" "$MYSQL_DATABASE"' < backup_ianseo.sql
```

</details>

---

## Confidentialité et RGPD

- Toutes vos données (archers, mineurs, licences, photos, feuilles de marque, sauvegardes `.ianseo` et dumps `.sql`) restent **strictement locales** sur votre machine.
- Sur un ordinateur partagé, veillez à chiffrer le disque (BitLocker, FileVault, LUKS) et à purger en fin de saison les anciennes archives et dumps (`backups/history/`, `backups/archived/`, `pre-reset-*.sql`, `pre-restore-*.sql`) via le bouton **Nettoyer** dans l'onglet **Sauvegardes** de l'application de bureau.

---

## Dépannage

- **Port `80` déjà utilisé (`port already in use`)** : définissez `WEB_PORT=8080` dans `.env`, relancez `docker compose up -d --wait`, puis accédez à `http://localhost:8080/`.
- **Accès depuis le réseau local (tablettes / arbitres)** : passez `WEB_BIND_ADDRESS=0.0.0.0` dans `.env` (après avoir personnalisé les mots de passe MySQL), utilisez `http://<IP_LOCALE>/ianseo/` et autorisez le port dans le pare-feu de l'hôte.
- **Erreur MySQL `Access denied` après changement de mot de passe** : les mots de passe ne sont appliqués qu'à la création initiale de `db_volume`. Utilisez la rotation sécurisée dans l'application de bureau (**Réglages → Base de données**), ou réinitialisez avec `docker compose down -v` si aucune donnée n'est à conserver.
- **Conteneur bloqué ou erreur d'installation** : vérifiez `docker compose ps` (statut `healthy` attendu) et les logs via `docker compose logs web`.

---

## Contribution & Licence

Les issues et pull requests sont les bienvenues sur [GitHub](https://github.com/Imerpg/ianseo-docker/issues).

Distribué sous licence **GNU GPL v3.0** ([LICENSE](LICENSE)). Le code source complet correspondant (*Corresponding Source*) de chaque version publiée est accessible dans ce dépôt GitHub aux tags `desktop-v*`.  
Projet indépendant basé sur [Ianseo](https://ianseo.net) et compatible avec [IanseoModules](https://github.com/Steph-Krs/IanseoModules) — non affilié officiellement à Ianseo ou World Archery.
