<p align="center">
  <img src="assets/logo.svg" width="260" alt="Logo Ianseo Docker">
</p>

<h1 align="center">Ianseo Docker</h1>

<p align="center">
  Déployez, sauvegardez et gérez <a href="https://ianseo.net">Ianseo</a> (compétitions de tir à l’arc) sur votre ordinateur sans terminal grâce au <strong>launcher de bureau</strong> ou via <strong>Docker Compose</strong> (PHP 8.3, Apache, MySQL 9.7).
</p>

<p align="center">
  <a href="https://github.com/Imerpg/ianseo-docker/releases/latest"><img src="https://img.shields.io/github/v/release/Imerpg/ianseo-docker?label=launcher&color=0b63c9" alt="Dernière version du launcher"></a>
  <a href="https://github.com/Imerpg/ianseo-docker/actions/workflows/ci.yml"><img src="https://github.com/Imerpg/ianseo-docker/actions/workflows/ci.yml/badge.svg" alt="Statut CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/licence-GPL--3.0-blue.svg" alt="Licence GNU GPL v3.0"></a>
</p>

<p align="center">
  <a href="https://github.com/Imerpg/ianseo-docker/releases/latest"><strong>Télécharger le launcher</strong></a> ·
  <a href="#mise-à-jour-du-launcher-directement-dans-lapplication">Mise à jour intégrée</a> ·
  <a href="#démarrage-rapide-ligne-de-commande">Ligne de commande</a> ·
  <a href="#modules-custom-ianseomodules">18 modules tiers</a> ·
  <a href="#sauvegarde-et-import-automatique">Sauvegardes</a> ·
  <a href="#dépannage">Dépannage</a>
</p>

---

## Launcher de bureau *(recommandé — sans terminal)*

L’application de bureau **Ianseo Docker** (en français, thème **Clair / Sombre / Auto**) pilote toute votre installation Ianseo sans ligne de commande : premier déploiement guidé, ouverture automatique de Docker, partage Wi-Fi par QR code pour les arbitres, sauvegardes automatiques et mises à jour en un clic.

### Télécharger et installer

Téléchargez l’installeur correspondant à votre système sur la page **[GitHub Releases](https://github.com/Imerpg/ianseo-docker/releases/latest)** :

| Système | Fichier à télécharger | Remarque |
| --- | --- | --- |
| **Windows 10 / 11 (x64)** | `Ianseo.Docker_*_x64-setup.exe` *(recommandé)* ou `*_fr-FR.msi` | Installeur en français (peut installer Docker Desktop en 1 clic si absent) |
| **Ubuntu / Debian** | `Ianseo.Docker_*_amd64.deb` *(recommandé)* ou `*.AppImage` | Double-clic pour installer (installation assistée de `docker.io` incluse) |
| **Fedora / RHEL** | `Ianseo.Docker-*.x86_64.rpm` | Paquet RPM x86_64 |
| **macOS** | Compilation locale via [`desktop/RELEASE.md`](desktop/RELEASE.md) | Ou utilisation directe en [ligne de commande](#démarrage-rapide-ligne-de-commande) |

> **Vous utilisez déjà `ianseo-docker` en ligne de commande ?**  
> Le launcher peut ouvrir votre dossier existant dès le premier démarrage en conservant intégralement vos compétitions, votre fichier `.env` et vos volumes Docker.

### Mise à jour du launcher directement dans l’application

Vous n’avez besoin d’installer le launcher **qu’une seule fois** : il se met ensuite à jour **directement depuis l’application**, sans jamais couper Ianseo ni vos compétitions en cours.

- **Automatique et discret** : dès qu’une connexion Internet est disponible, le launcher vérifie et télécharge la nouvelle version en arrière-plan *(indépendamment du Mode compétition hors-ligne d’Ianseo)*.
- **Sécurisé par signature cryptographique (Ed25519)** : chaque mise à jour est vérifiée avant installation.
- **Zéro interruption** : lorsqu’une version est prête, une pastille bleue apparaît sur l’icône **`!`** *(en bas à droite de la barre latérale, à côté du numéro de version)* ainsi qu’une notification discrète. Il suffit de cliquer sur **Installer / Redémarrer** — vos conteneurs Ianseo restent actifs pendant le redémarrage du launcher.
- **Contrôle manuel** : cliquez à tout moment sur l’icône **`!`** (*Plus sur l’app*) pour cliquer sur **Vérifier**, consulter les notes de version ou activer/désactiver le téléchargement automatique.

### Aperçu de l’interface

| Section | Ce que vous pouvez y faire |
| --- | --- |
| **Accueil** | Démarrer, redémarrer ou arrêter Ianseo en un clic, ouvrir Ianseo dans le navigateur, afficher/agrandir le **QR code Wi-Fi** pour les tablettes et arbitres, consulter le nombre de compétitions sauvegardées. |
| **Sauvegardes** | Régler la fréquence et le nombre de versions conservées (pilules segmentées), sauvegarder tout ou une seule compétition, importer un fichier `.ianseo`, déplier l’historique d’une compétition pour restaurer une version précise, ou purger les archives en fin de saison (**Nettoyer**, conforme RGPD). |
| **Mise à jour** | Activer/désactiver le **Mode compétition hors-ligne** *(version figée par défaut pour un démarrage instantané sans Internet)* et lancer une mise à jour officielle d’Ianseo à la demande. |
| **Réglages** | **Accès réseau** (Wi-Fi tablettes ou local uniquement, port web avec vérification, ouverture/fermeture auto de Docker, changement de dossier), **Sauvegarde auto**, **Modules tiers** (catalogue recherchable des 18 modules `IanseoModules` avec interrupteurs) et **Base de données** (identifiants protégés et rotation sécurisée des mots de passe). |
| **Avancé** | **Version & serveur** (installer une version `AAAAMMJJ` précise, reconstruire la stack, restaurer un instantané `.app-backup/`), **Base SQL** (export/restauration complète `.sql`), **Journaux** (console en direct filtrable + export de rapport anonymisé), **Paramètres système**, **Réinitialisation** guidée et **Désinstallation** *(avec option pour supprimer également Docker et ses dépendances tout en conservant `./backups`)*. |
| **Centre d’activité** | Bouton **Activité** en bas de la barre latérale : suivi en direct des opérations, console CLI stylisée (Docker BuildKit / Compose) avec bouton **Copier**, et historique complet recherchable. |

<details>
<summary>Premier lancement (Windows SmartScreen), prérequis Docker, désinstallation et retour en arrière</summary>

- **Windows SmartScreen** *(tant que la signature SignPath OSS n’est pas encore active)* : cliquez sur **Informations complémentaires** puis **Exécuter quand même**.
- **Docker absent ou fermé** : le launcher détecte automatiquement Docker sur Windows, Linux et **WSL 2**, propose de le démarrer (avec option *Toujours démarrer automatiquement*) ou de l’installer avec approbation explicite.
- **Désinstallation propre** : dans le désinstalleur Windows (`*-setup.exe`) comme dans l’application (**Avancé → Désinstallation**, utile aussi sous Linux), une case à cocher optionnelle *(décochée par défaut)* permet de supprimer également Docker et toutes ses dépendances (conteneurs, volumes, images Ianseo et données/distros WSL Docker) tout en conservant vos sauvegardes `./backups/`.
- **Retour en arrière (rollback)** : réinstallez simplement un bundle d’une release précédente depuis [GitHub Releases](https://github.com/Imerpg/ianseo-docker/releases) — vos fichiers `.env`, volumes Docker et `./backups/` ne sont jamais effacés. Pour les fichiers serveur (`Dockerfile`, `docker-compose.yml`, Apache), utilisez **Avancé → Version & serveur → Points de restauration (`.app-backup/`)**.
- **Développement & packaging** : voir [`desktop/RELEASE.md`](desktop/RELEASE.md).

</details>

---

## Démarrage rapide *(ligne de commande)*

Toutes les commandes Docker Compose ci-dessous sont 100 % compatibles avec le launcher de bureau.

### Prérequis (mode CLI)

- **Windows / macOS** : [Docker Desktop](https://www.docker.com/products/docker-desktop/) en cours d’exécution.
- **Linux (Ubuntu / Debian)** :
  ```sh
  sudo apt update && sudo apt install -y docker.io docker-compose-v2
  sudo systemctl enable --now docker
  ```

### 1. Récupérer le dépôt

```sh
git clone https://github.com/Imerpg/ianseo-docker.git
cd ianseo-docker
```

<details>
<summary>Alternative sans Git (archive ZIP)</summary>

1. Sur GitHub, cliquez sur **Code** puis **Download ZIP**.
2. Extrayez l’archive et ouvrez un terminal dans le dossier extrait.

<img src="assets/download-from-github.png" width="360" alt="Menu GitHub montrant le bouton Code puis l'option Download ZIP">

</details>

### 2. Configurer l’environnement *(recommandé avant déploiement réseau)*

Par défaut, la stack démarre en écoute locale stricte (`127.0.0.1`) avec version figée (`IANSEO_AUTO_UPDATE=0`). Pour partager sur le Wi-Fi du club, personnaliser les mots de passe ou changer le port :

```sh
# PowerShell, macOS, Linux
cp .env.example .env
```

```bat
:: Windows (CMD)
copy .env.example .env
```

> **Sécurité :** personnalisez `MYSQL_PASSWORD` et `MYSQL_ROOT_PASSWORD` avant de passer `WEB_BIND_ADDRESS=0.0.0.0` sur un réseau Wi-Fi partagé (privilégiez un réseau Wi-Fi privé dédié à la compétition, car l’accès local s’effectue en HTTP).

### 3. Lancer la stack

```sh
docker compose up -d --build --wait
```

Docker construit l’image, télécharge Ianseo *(avec vérification SHA-256 pour `20250210`)*, initialise MySQL et attend que le serveur soit prêt *(2 à 5 min au premier lancement)*.  
Ouvrez ensuite **[http://localhost/](http://localhost/)** *(redirection automatique vers `/ianseo/`)*.

---

## Configuration (`.env`)

| Variable | Défaut | Description |
| --- | --- | --- |
| `IANSEO_VERSION` | `20250210` | Version d’Ianseo à installer (`AAAAMMJJ`) |
| `IANSEO_ZIP_SHA256` | *(auto pour `20250210`)* | Empreinte SHA-256 attendue pour `Ianseo_<IANSEO_VERSION>.zip` |
| `IANSEO_AUTO_UPDATE` | `0` | Mise à jour auto au démarrage (`0` = version figée / hors-ligne, `1` = vérifier au démarrage) |
| `WEB_PORT` | `80` | Port HTTP exposé sur l’hôte |
| `WEB_BIND_ADDRESS` | `127.0.0.1` | Interface d’écoute (`127.0.0.1` local uniquement, `0.0.0.0` réseau local Wi-Fi/tablettes) |
| `MYSQL_DATABASE` | `ianseo` | Nom de la base de données |
| `MYSQL_USER` | `ianseo` | Utilisateur applicatif MySQL |
| `MYSQL_PASSWORD` | `ianseo` | Mot de passe applicatif MySQL |
| `MYSQL_ROOT_PASSWORD` | `ianseo_root` | Mot de passe administrateur MySQL |
| `IANSEO_MODULES` | `none` | Modules Custom : `none`, `all` ou liste séparée par des virgules (ex. `GUIDE,THEME,POULES`) |
| `IANSEO_MODULES_LANG` | `fr` | Langue des modules (`fr` ou `en`) |
| `IANSEO_BACKUP_ENABLED` | `1` | Sauvegarde automatique des compétitions en `.ianseo` (`1` = oui, `0` = non) |
| `IANSEO_BACKUP_DIR` | `./backups` | Dossier hôte monté dans `/backups` (compétitions, historique, archives) |
| `IANSEO_BACKUP_INTERVAL` | `300` | Intervalle de vérification périodique en secondes (`0` = arrêt / pré-maj / manuel uniquement) |
| `IANSEO_BACKUP_KEEP` | `10` | Nombre de snapshots horodatés conservés par compétition dans `backups/history/` |
| `IANSEO_AUTO_IMPORT` | `1` | Import automatique au démarrage des `.ianseo` absents en base (`1` = oui, `0` = non) |
| `IANSEO_IMPORT_OVERWRITE` | `0` | Réimporter automatiquement une compétition existante si son `.ianseo` change (`0` = prudent par défaut) |
| `IANSEO_UI_OVERLAY` | `1` | Surcouche visuelle Apache écran-seulement qui survit aux mises à jour (`0` = désactiver ; auto-désactivée si le module `THEME` est actif) |

Les options avancées (`DB_HOST`, `MYSQL_SSL_SKIP`, `IANSEO_UPDATE_FORCE`, `IANSEO_BACKUP_PICTURES`, etc.) sont documentées dans [`.env.example`](.env.example).

---

## Commandes courantes

| Action | Commande |
| --- | --- |
| Suivre les journaux en direct | `docker compose logs -f` |
| Mettre à jour Ianseo *(avec `IANSEO_AUTO_UPDATE=1`)* | `docker compose restart web` |
| Mettre à jour la stack `ianseo-docker` | `git pull` puis `docker compose up -d --build --wait` |
| Lancer une sauvegarde manuelle des compétitions | `docker compose exec web ianseo-backup export` |
| Restaurer un seul fichier `.ianseo` ciblé | `docker compose exec web ianseo-backup import --force --file=CODE.ianseo` |
| Vérifier l’état de synchronisation des sauvegardes | `docker compose exec web ianseo-backup status` |
| Arrêter les conteneurs *(données conservées + sauvegarde finale)* | `docker compose down` |
| Réinitialiser les volumes *(compétitions réimportées depuis `./backups`)* | `docker compose down -v` puis `docker compose up -d --build --wait` |

Les données et fichiers web résident dans les volumes Docker persistants `db_volume` et `web_volume`, et les sauvegardes portables dans `./backups` sur votre machine.

---

## Modules Custom (`IanseoModules`)

Les **18 modules communautaires** [Steph-Krs/IanseoModules](https://github.com/Steph-Krs/IanseoModules#modules-disponibles) sont **désactivés par défaut** (`IANSEO_MODULES=none`).

- **Activation à la carte** : activez-les un par un depuis le launcher (**Réglages → Modules tiers**) ou via `IANSEO_MODULES` dans `.env` (`all`, `GUIDE`, ou `GUIDE,THEME,POULES`).
- **Intégrité vérifiée** : l’archive est téléchargée depuis un commit épinglé, vérifiée par **SHA-256** et extraite sans exécuter de script distant, tout en préservant vos fichiers `module.json`.
- **Nettoyage automatique** : désactiver un module supprime proprement son dossier de `Modules/Custom/` sans laisser d’entrées orphelines dans Ianseo.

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

## Sauvegarde et import automatique

Toutes vos compétitions sont exportées automatiquement au **format natif `.ianseo`** *(photos, logos et drapeaux inclus par défaut)* dans `./backups` :

```text
backups/
├── competitions/     # 1 fichier <CodeCompetition>.ianseo par compétition active
├── history/          # Historique horodaté (rotation configurable via IANSEO_BACKUP_KEEP)
├── archived/         # Compétitions supprimées dans Ianseo (conservées sans être réimportées)
└── .sync_state.json  # Empreintes SHA-256 pour détecter uniquement les vrais changements
```

- **Sauvegardes intelligentes** : déclenchées périodiquement *(toutes les 5 min par défaut)*, obligatoirement avant chaque mise à jour d’Ianseo et à l’arrêt propre du conteneur. Une compétition n’est réexportée que si ses données ont changé en base.
- **Import prudent au démarrage** :
  - Compétition déjà présente et inchangée → ignorée *(démarrage rapide)*.
  - Compétition absente en base *(après `down -v`, migration ou dépôt dans `backups/competitions/`)* → importée automatiquement.
  - Compétition déjà présente en base → protégée par défaut (`IANSEO_IMPORT_OVERWRITE=0`). Pour restaurer une version précise, utilisez **Sauvegardes** dans le launcher ou `ianseo-backup import --force --file=CODE.ianseo` *(un snapshot de sécurité bloquant dans `backups/history/` est toujours créé avant écrasement)*.
- **Suppression sécurisée** : une compétition supprimée dans Ianseo est archivée dans `backups/archived/` afin de ne pas réapparaître au redémarrage suivant.

<details>
<summary>Sauvegarde / restauration complète de la base MySQL (mysqldump)</summary>

Également disponible sans terminal dans le launcher (**Avancé → Base SQL**) :

```sh
# Exporter l’intégralité de la base MySQL (compétitions + réglages globaux + modules)
docker compose exec -T db sh -c 'MYSQL_PWD="$MYSQL_PASSWORD" mysqldump -u"$MYSQL_USER" --single-transaction --routines --triggers "$MYSQL_DATABASE"' > backup_ianseo.sql

# Restaurer un dump SQL complet
docker compose exec -T db sh -c 'MYSQL_PWD="$MYSQL_PASSWORD" mysql -u"$MYSQL_USER" "$MYSQL_DATABASE"' < backup_ianseo.sql
```

</details>

---

## Sécurité, confidentialité et RGPD

- **100 % local, zéro télémétrie** : toutes les données *(archers, mineurs, licences, photos, feuilles de marque, sauvegardes `.ianseo` et dumps `.sql`)* restent strictement sur votre ordinateur.
- **Purge RGPD en fin de saison** : le bouton **Nettoyer** dans **Sauvegardes** supprime définitivement `backups/history/`, `backups/archived/` ainsi que les dumps temporaires `pre-reset-*.sql` / `pre-restore-*.sql`, sans toucher aux compétitions actives.
- **Durcissement intégré** : `no-new-privileges:true` sur les conteneurs, `/ianseo/Update/` restreint à `localhost`, protection anti zip-bomb sur les imports `.ianseo`, mots de passe masqués dans les journaux et rapports de diagnostic (`0600`), vérification **SHA-256** et mises à jour du launcher signées **Ed25519**.
- Sur un PC partagé, pensez à activer le chiffrement du disque (*BitLocker*, *FileVault* ou *LUKS*).

---

## Dépannage

- **Port `80` déjà utilisé** : changez le port dans **Réglages → Accès réseau** *(ou définissez `WEB_PORT=8080` dans `.env` puis `docker compose up -d --wait`)*.
- **Tablettes / arbitres ne se connectent pas sur le Wi-Fi** : activez **Réseau local (Wi-Fi / tablettes)** dans **Réglages → Accès réseau** *(après personnalisation des mots de passe MySQL)*, scannez le QR code affiché sur l’**Accueil**, et autorisez le port dans le pare-feu sur votre réseau privé.
- **Erreur MySQL `Access denied` après changement de mot de passe** : MySQL n’applique `.env` qu’à la création initiale du volume. Utilisez **Réglages → Base de données → Changer les mots de passe** pour une rotation synchronisée sans perte de données.
- **Conteneur bloqué ou erreur au démarrage** : consultez **Avancé → Journaux** *(avec export de rapport anonymisé `.txt`)* ou exécutez `docker compose ps` et `docker compose logs web`.

---

## Contribution & Licence

Les issues et pull requests sont les bienvenues sur [GitHub](https://github.com/Imerpg/ianseo-docker/issues).

Distribué sous licence **GNU GPL v3.0** ([LICENSE](LICENSE)). Le code source complet correspondant (*Corresponding Source*) de chaque version publiée est accessible sur ce dépôt via les tags `desktop-v*`.  
Projet indépendant basé sur [Ianseo](https://ianseo.net) et compatible avec [IanseoModules](https://github.com/Steph-Krs/IanseoModules) — non affilié officiellement à Ianseo ou World Archery.
