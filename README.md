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

Une application visuelle **Ianseo Docker** (Windows 10/11, macOS, Ubuntu/Debian) couvre l’ensemble du cycle de vie d’Ianseo sans aucune commande :

- **Assistant de premier lancement** : vérification de Docker, choix du port libre, accès réseau local (tablettes/arbitres + QR code) et génération automatique de mots de passe forts.
- **Migration transparente** : possibilité d’ouvrir un dossier `ianseo-docker` existant en conservant intégralement vos compétitions, réglages `.env` et volumes Docker.
- **Gestion quotidienne** : Démarrer, Arrêter, Redémarrer, Ouvrir Ianseo, Mise à jour avec progression en direct et mode hors-ligne, Sauvegardes `.ianseo` + SQL complet, Journaux filtrables/exportables, Réglages `.env` & Modules Custom, et Réinitialisation avec double confirmation.

### Télécharger l’installeur
Rendez-vous sur la page **[GitHub Releases](https://github.com/Imerpg/ianseo-docker/releases)** :
- **Windows 10 / 11** : fichier `*-setup.exe` (recommandé) ou `.msi`
- **macOS** : fichier `.dmg` (`aarch64` pour Apple Silicon M1–M4, `x64` pour Intel)
- **Ubuntu / Debian** : paquet `.deb` (double-clic pour installer) ou `.AppImage`

<details>
<summary>Premier lancement (Windows SmartScreen / macOS Gatekeeper) et retour en arrière</summary>

- **Windows SmartScreen** *(tant que la signature SignPath OSS n’est pas encore active)* : cliquez sur **Informations complémentaires** puis **Exécuter quand même**.
- **macOS** *(si la version n’est pas notarisée Apple)* : ouvrez **Réglages Système → Confidentialité et sécurité** puis cliquez sur **Ouvrir quand même**.
- **Retour en arrière (rollback)** : réinstallez simplement une version antérieure depuis [GitHub Releases](https://github.com/Imerpg/ianseo-docker/releases) — vos réglages `.env`, vos volumes Docker et `./backups/` restent intacts. Pour les fichiers serveur, l’onglet **Mise à jour** permet de restaurer un instantané `.app-backup/` en un clic.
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

Le projet démarre avec des valeurs par défaut en local. Pour personnaliser les identifiants, le port ou les modules :

```sh
# PowerShell, macOS, Linux
cp .env.example .env
```

```bat
:: Windows (CMD)
copy .env.example .env
```

> **Sécurité :** modifiez impérativement `MYSQL_PASSWORD` et `MYSQL_ROOT_PASSWORD` avant toute exposition sur un réseau partagé.

### 3. Lancer la stack

```sh
docker compose up -d --build --wait
```

Docker construit l'image, télécharge Ianseo, initialise MySQL et attend que l'application réponde (2 à 5 min au premier lancement).  
Ouvrez ensuite **[http://localhost/](http://localhost/)** (redirection automatique vers `/ianseo/`).

---

## Configuration (`.env`)

| Variable | Défaut | Description |
| --- | --- | --- |
| `IANSEO_VERSION` | `20250210` | Version d'Ianseo à installer (`AAAAMMJJ`) |
| `IANSEO_AUTO_UPDATE` | `1` | Mise à jour auto au démarrage (`1` = oui, `0` = figer la version / mode hors-ligne) |
| `WEB_PORT` | `80` | Port HTTP exposé sur l'hôte |
| `WEB_BIND_ADDRESS` | `0.0.0.0` | Interface d'écoute (`0.0.0.0` réseau local, `127.0.0.1` local uniquement) |
| `MYSQL_DATABASE` | `ianseo` | Nom de la base de données |
| `MYSQL_USER` | `ianseo` | Utilisateur applicatif MySQL |
| `MYSQL_PASSWORD` | `ianseo` | Mot de passe applicatif MySQL |
| `MYSQL_ROOT_PASSWORD` | `ianseo_root` | Mot de passe administrateur MySQL |
| `IANSEO_MODULES` | `none` | Modules Custom : `none`, `all` ou un nom de module (ex. `GUIDE`) |
| `IANSEO_MODULES_LANG` | `fr` | Langue de l'installeur de modules (`fr` ou `en`) |
| `IANSEO_BACKUP_ENABLED` | `1` | Sauvegarde automatique des compétitions en `.ianseo` (`1` = oui, `0` = non) |
| `IANSEO_BACKUP_DIR` | `./backups` | Dossier hôte monté dans `/backups` (compétitions, historique, archives) |
| `IANSEO_BACKUP_INTERVAL` | `300` | Intervalle de vérification périodique en secondes (`0` = arrêt/pré-maj/manuel uniquement) |
| `IANSEO_BACKUP_KEEP` | `10` | Nombre de snapshots horodatés conservés par compétition dans `backups/history/` |
| `IANSEO_AUTO_IMPORT` | `1` | Import automatique au démarrage des `.ianseo` absents ou modifiés (`1` = oui, `0` = non) |
| `IANSEO_IMPORT_OVERWRITE` | `1` | Réimporter si un `.ianseo` a changé sur le disque (avec snapshot préalable dans `history/`) |

Les options avancées (`DB_HOST`, `MYSQL_SSL_SKIP`, `IANSEO_UPDATE_FORCE`, `IANSEO_BACKUP_PICTURES`, etc.) sont documentées dans [.env.example](.env.example).

---

## Commandes courantes

| Action | Commande |
| --- | --- |
| Suivre les journaux | `docker compose logs -f` |
| Mettre à jour Ianseo _(auto-update au démarrage)_ | `docker compose restart web` |
| Mettre à jour `ianseo-docker` | `git pull` puis `docker compose up -d --build --wait` |
| Lancer une sauvegarde manuelle des compétitions | `docker compose exec web ianseo-backup export` |
| Vérifier l'état de synchronisation des sauvegardes | `docker compose exec web ianseo-backup status` |
| Arrêter les conteneurs _(données conservées + sauvegarde finale)_ | `docker compose down` |
| Réinitialiser les volumes _(compétitions réimportées depuis `./backups`)_ | `docker compose down -v` puis `docker compose up -d --build --wait` |

Les données et fichiers sont stockés dans les volumes Docker persistants `db_volume` et `web_volume`, et les sauvegardes portables des compétitions dans `./backups` sur l'hôte.

---

## Modules Custom (`IanseoModules`)

Les modules communautaires [Steph-Krs/IanseoModules](https://github.com/Steph-Krs/IanseoModules#modules-disponibles) sont **désactivés par défaut** (`IANSEO_MODULES=none`).

- Pour les installer au premier démarrage, renseignez `IANSEO_MODULES=all` (ou un module précis, ex. `GUIDE`) dans `.env`.
- L'installeur est téléchargé depuis un commit épinglé, contrôlé par empreinte SHA-256 et exécuté sous `www-data`.
- Pour changer votre sélection ultérieurement, modifiez `IANSEO_MODULES` dans `.env` puis lancez `docker compose up -d --wait` (l'installeur détecte automatiquement le changement). Pour forcer une réinstallation complète :
  ```sh
  docker compose exec web rm -rf /var/www/html/ianseo/Modules/Custom/_shared /var/www/html/ianseo/Modules/Custom/.installed_modules
  docker compose restart web
  ```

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

- **Sauvegardes intelligentes** : déclenchées périodiquement (toutes les 5 min par défaut), avant une mise à jour automatique d'Ianseo et à l'arrêt propre du conteneur. Une compétition n'est réexportée que si ses données ont changé en base.
- **Import au démarrage (idempotent)** :
  - **Compétition déjà présente et fichier `.ianseo` inchangé** → ignorée (démarrage rapide).
  - **Compétition absente en base** (ex. après `docker compose down -v`, crash ou migration sur un autre PC, ou nouveau `.ianseo` déposé dans `backups/competitions/`) → importée automatiquement.
  - **Compétition présente mais `.ianseo` modifié sur le disque** → réimportée automatiquement après un snapshot de sécurité de la base actuelle dans `backups/history/` (désactivable avec `IANSEO_IMPORT_OVERWRITE=0`).
- **Compétitions supprimées** : si vous supprimez une compétition dans Ianseo, son `.ianseo` est déplacé vers `backups/archived/` pour éviter qu'elle ne revienne au prochain redémarrage tout en gardant une copie récupérable.

### Commandes manuelles

```sh
# Exporter immédiatement toutes les compétitions modifiées (--force pour tout réexporter)
docker compose exec web ianseo-backup export

# Importer immédiatement les fichiers nouveaux ou modifiés de ./backups/competitions/
docker compose exec web ianseo-backup import

# Afficher l'état de synchronisation (in-sync, db-modified, file-modified, pending-import)
docker compose exec web ianseo-backup status
```

<details>
<summary>Sauvegarde / restauration complète de la base MySQL (mysqldump)</summary>

Si vous souhaitez également sauvegarder l'intégralité de la base MySQL (incluant les réglages globaux et tables de modules custom) :

```sh
docker compose exec -T db sh -c 'MYSQL_PWD="$MYSQL_PASSWORD" mysqldump -u"$MYSQL_USER" --single-transaction --routines --triggers "$MYSQL_DATABASE"' > backup_ianseo.sql
```

Pour restaurer un dump SQL complet :

```sh
docker compose exec -T db sh -c 'MYSQL_PWD="$MYSQL_PASSWORD" mysql -u"$MYSQL_USER" "$MYSQL_DATABASE"' < backup_ianseo.sql
```

</details>

---

## Dépannage

- **Port `80` déjà utilisé (`port already in use`)** : définissez `WEB_PORT=8080` dans `.env`, relancez `docker compose up -d --wait`, puis accédez à `http://localhost:8080/`.
- **Accès depuis le réseau local (tablettes / arbitres)** : utilisez `http://<IP_LOCALE>/ianseo/` (avec `WEB_BIND_ADDRESS=0.0.0.0`) et autorisez le port dans le pare-feu de l'hôte.
- **Erreur MySQL `Access denied` après changement de mot de passe** : les mots de passe ne sont appliqués qu'à la création initiale de `db_volume`. Conservez l'ancien mot de passe, modifiez-le dans MySQL, ou réinitialisez avec `docker compose down -v` si aucune donnée n'est à conserver.
- **Conteneur bloqué ou erreur d'installation** : vérifiez `docker compose ps` (statut `healthy` attendu) et les logs via `docker compose logs web`.

---

## Contribution & Licence

Les issues et pull requests sont les bienvenues sur [GitHub](https://github.com/Imerpg/ianseo-docker/issues).

Distribué sous licence **GNU GPL v3.0** ([LICENSE](LICENSE)).  
Projet indépendant basé sur [Ianseo](https://ianseo.net) et compatible avec [IanseoModules](https://github.com/Steph-Krs/IanseoModules) — non affilié officiellement à Ianseo ou World Archery.
