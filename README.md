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

## Démarrage rapide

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

Les options avancées (`DB_HOST`, `MYSQL_SSL_SKIP`, `IANSEO_UPDATE_FORCE`, etc.) sont documentées dans [.env.example](.env.example).

---

## Commandes courantes

| Action | Commande |
| --- | --- |
| Suivre les journaux | `docker compose logs -f` |
| Mettre à jour Ianseo _(auto-update au démarrage)_ | `docker compose restart web` |
| Mettre à jour `ianseo-docker` | `git pull` puis `docker compose up -d --build --wait` |
| Arrêter les conteneurs _(données conservées)_ | `docker compose down` |
| Réinitialiser complètement _(supprime les données)_ | `docker compose down -v` puis `docker compose up -d --build --wait` |

Les données et fichiers sont stockés dans les volumes Docker persistants `db_volume` et `web_volume`.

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

## Sauvegarde et restauration de la base de données

Avant une compétition ou une mise à jour majeure, sauvegardez la base :

```sh
docker compose exec -T db sh -c 'MYSQL_PWD="$MYSQL_PASSWORD" mysqldump -u"$MYSQL_USER" --single-transaction --routines --triggers "$MYSQL_DATABASE"' > backup_ianseo.sql
```

Pour restaurer une sauvegarde :

```sh
docker compose exec -T db sh -c 'MYSQL_PWD="$MYSQL_PASSWORD" mysql -u"$MYSQL_USER" "$MYSQL_DATABASE"' < backup_ianseo.sql
```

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
