<p align="center">
  <img src="assets/logo.svg" width="400" alt="Logo Ianseo Docker">
</p>

# Ianseo Docker

> **Une solution clé en main pour déployer Ianseo en 3 étapes, même sans compétences en informatique !**

Ianseo Docker est un outil qui installe automatiquement **Ianseo** (le logiciel de référence pour la gestion de compétitions de tir à l'arc) sur votre ordinateur, **sans aucune configuration manuelle**.

Tout fonctionne dans des conteneurs (des environnements isolés) grâce à Docker, ce qui garantit que votre ordinateur reste propre et que l'application fonctionne du premier coup.

> **En bref :** Docker s'occupe de l'installation, et Ianseo est prêt à l'emploi en quelques minutes.

> ⚠️ **Projet en évolution :** si quelque chose ne fonctionne pas (notamment sur les modules Custom), n'hésitez pas à
> [ouvrir une issue](https://github.com/Imerpg/ianseo-docker/issues) ou à proposer
> une **pull request** avec votre correction. Toute contribution est la bienvenue !

---

## Table des matières

- [Prérequis](#prérequis)
- [Installation rapide (3 étapes)](#installation-rapide-3-étapes)
- [Première utilisation](#première-utilisation)
- [Mise à jour](#mise-à-jour)
- [Modules Custom (optionnel)](#modules-custom-optionnel)
- [Questions fréquentes (FAQ)](#questions-fréquentes-faq)
- [Dépannage](#dépannage)
- [Contribuer](#contribuer)
- [À propos d'Ianseo](#à-propos-dianseo)
- [Licence et crédits](#licence-et-crédits)

---

## Prérequis

### 🐳 Installer Docker

Docker est indispensable pour exécuter cet installateur.

#### Sur Windows 10/11

1. Téléchargez Docker Desktop depuis le [site officiel de Docker](https://www.docker.com/products/docker-desktop/).
2. Installez-le en suivant les instructions (conservez les options par défaut).
3. Redémarrez votre ordinateur si nécessaire.
4. Lancez Docker Desktop (attendez que le statut indique _Running_).

#### Sur macOS

1. Téléchargez Docker Desktop depuis le [site officiel de Docker](https://www.docker.com/products/docker-desktop/).
2. Installez l'application puis lancez-la.

#### Sur Linux (Ubuntu/Debian)

Ouvrez un terminal et exécutez :

```sh
sudo apt update && sudo apt install docker.io docker-compose-v2 -y
sudo systemctl enable --now docker
```

Pour vérifier que Docker est correctement installé, tapez :

```sh
docker --version
```

---

## Installation rapide (3 étapes)

### 1️⃣ Télécharger le projet

Ouvrez un terminal et exécutez :

```sh
git clone https://github.com/Imerpg/ianseo-docker.git ianseo-docker
cd ianseo-docker
```

_Si vous ne souhaitez pas utiliser Git :_

1. Sur GitHub, cliquez sur le bouton vert **Code**, puis sur **Download ZIP**.
2. Décompressez l'archive dans le dossier de votre choix.
3. Ouvrez un terminal dans ce dossier :
   - **Windows** : clic droit dans le dossier → _Ouvrir dans le Terminal_ (ou tapez `powershell` dans la barre d'adresse de l'Explorateur).
   - **macOS** : clic droit sur le dossier → _Nouveau terminal au dossier_.

<img src="assets/download-from-github.png" width="400" alt="Menu GitHub montrant le bouton vert Code puis l'option Download ZIP">

### 2️⃣ Configurer (recommandé avant mise en réseau)

Pour un test local rapide, le projet démarre directement avec ses valeurs par défaut (sans créer de `.env`).

Pour personnaliser la configuration (notamment les mots de passe ou les modules Custom) :

1. Copiez le fichier d'exemple :

   **Windows (Invite de commandes / CMD) :**
   ```bat
   copy .env.example .env
   ```

   **PowerShell, macOS et Linux :**
   ```sh
   cp .env.example .env
   ```

2. Éditez le fichier `.env` avec un éditeur de texte :
   - `IANSEO_VERSION` : version d'Ianseo à installer (format `AAAAMMJJ`, ex. `20250210`).
   - `WEB_PORT` : port d'accès web (par défaut `80`).
   - `WEB_BIND_ADDRESS` : interface réseau (`0.0.0.0` pour autoriser le réseau local/tablettes, `127.0.0.1` pour limiter à cet ordinateur).
   - `MYSQL_ROOT_PASSWORD` : mot de passe administrateur de la base de données.
   - `MYSQL_DATABASE` : nom de la base de données (par défaut `ianseo`).
   - `MYSQL_USER` : nom d'utilisateur de la base de données (par défaut `ianseo`).
   - `MYSQL_PASSWORD` : mot de passe utilisateur de la base de données.
   - `IANSEO_MODULES` : modules Custom à installer (`none` par défaut, `all` pour tous, ou le nom d'un module, ex. `GUIDE`). Voir [Modules Custom](#modules-custom-optionnel).
   - `IANSEO_MODULES_LANG` : langue de l'installeur de modules (`fr` ou `en`).

> 🔐 **Sécurité :** Avant le premier démarrage sur un réseau partagé (Wi-Fi de compétition, serveur), remplacez impérativement `MYSQL_ROOT_PASSWORD` et `MYSQL_PASSWORD` par des mots de passe forts.

### 3️⃣ Démarrer Ianseo

Dans le terminal, lancez :

```sh
docker compose up -d --build --wait
```

Docker réalise automatiquement les opérations suivantes et attend que l'application soit réellement prête :

1. Construction de l'environnement PHP/Apache.
2. Téléchargement d'Ianseo et initialisation de la base de données MySQL.
3. Installation des modules Custom (si activés dans `.env`).
4. Configuration automatique et démarrage de l'application.

_Durée estimée au premier démarrage : 2 à 5 minutes selon votre connexion et votre ordinateur._  
Pour suivre le détail en temps réel dans un autre terminal : `docker compose logs -f`.

> ✅ **Mise à jour automatique :** Ianseo vérifie et applique automatiquement sa dernière version à chaque démarrage du conteneur.

---

## Première utilisation

### Accéder à Ianseo

Une fois la commande précédente terminée sans erreur, ouvrez votre navigateur web à l'adresse :

**[http://localhost/](http://localhost/)** (redirection automatique vers **[http://localhost/ianseo/](http://localhost/ianseo/)**)

---

## Mise à jour

### Mettre à jour Ianseo uniquement

Ianseo vérifie les mises à jour à chaque démarrage. Un simple redémarrage suffit :

```sh
docker compose restart web
```

### Mettre à jour `ianseo-docker` (configuration / image Docker)

Récupérez les derniers changements puis reconstruisez les conteneurs :

```sh
git pull
docker compose up -d --build --wait
```

---

## Modules Custom (optionnel)

Les modules du dépôt [IanseoModules](https://github.com/Steph-Krs/IanseoModules) sont **désactivés par défaut** (`IANSEO_MODULES=none`).

> ⚠️ **Fonctionnalité avancée :** l'installeur de modules est téléchargé depuis un commit épinglé de `Steph-Krs/IanseoModules`, vérifié par empreinte SHA-256 et exécuté sans privilèges `root` (`www-data`). Si un module pose problème, merci d'ouvrir une issue.

- Pour activer tous les modules ou un module précis, créez `.env` (étape 2) et définissez par exemple `IANSEO_MODULES=all` ou `IANSEO_MODULES=GUIDE`.
- Les modules ne sont installés qu'une fois : ils ne sont pas écrasés aux redémarrages suivants.
- Ensuite, chaque module se met à jour depuis Ianseo : page d'administration du module → **Vérifier / Mettre à jour** (compte Root).
- Pour forcer une réinstallation complète des modules, supprimez le dossier `_shared` dans le conteneur puis redémarrez :

```sh
docker compose exec web rm -rf /var/www/html/ianseo/Modules/Custom/_shared
docker compose restart web
```

- Description de chaque module : [README du dépôt IanseoModules](https://github.com/Steph-Krs/IanseoModules#modules-disponibles).

---

## Questions fréquentes (FAQ)

### Q : Je reçois l'erreur « port already in use »

R : Le port `80` est déjà utilisé par une autre application. Modifiez la variable `WEB_PORT` dans `.env` :

```env
WEB_PORT=8080
```

Puis relancez `docker compose up -d --wait` et accédez à [http://localhost:8080/ianseo/](http://localhost:8080/ianseo/).

### Q : Comment accéder à Ianseo depuis une tablette ou un autre PC sur le réseau local ?

R : Par défaut, `WEB_BIND_ADDRESS=0.0.0.0` autorise l'accès sur le réseau local.
1. Trouvez l'adresse IP locale de l'ordinateur hôte (`ipconfig` sur Windows, `ip a` sur Linux, Préférences Réseau sur macOS — ex. `192.168.1.42`).
2. Sur la tablette connectée au même réseau, ouvrez `http://192.168.1.42/ianseo/` (en ajoutant `:8080` si vous avez changé `WEB_PORT`).
3. Vérifiez que le pare-feu de l'ordinateur autorise le port choisi.

### Q : Comment arrêter Ianseo ?

R : Dans le dossier du projet, exécutez :

```sh
docker compose down
```

### Q : Comment redémarrer Ianseo ?

R :

```sh
docker compose restart
```

### Q : Où sont stockées mes données ?

R : La base de données et les fichiers sont enregistrés dans des volumes Docker persistants (`db_volume` et `web_volume`). Ils sont conservés même après `docker compose down`.

### Q : Comment réinitialiser complètement l'installation ?

R : ⚠️ **Attention : cette action supprime définitivement toutes vos données.**

```sh
docker compose down -v
docker compose up -d --build --wait
```

---

## Dépannage

### Docker n'est pas reconnu ou ne répond pas

- **Windows / macOS :** Vérifiez que Docker Desktop est bien lancé et affiche le statut _Running_.
- **Linux :** Assurez-vous que votre utilisateur appartient au groupe `docker` :

```sh
sudo usermod -aG docker $USER
```

_Déconnectez-vous puis reconnectez-vous pour appliquer ce changement._

### L'accès à `http://localhost/ianseo/` échoue

1. Vérifiez l'état des conteneurs : `docker compose ps` (les services `web` et `db` doivent être `healthy`).
2. Consultez les journaux : `docker compose logs -f`.

### Erreur MySQL `Access denied` après modification du mot de passe dans `.env`

Les mots de passe MySQL ne sont appliqués qu'à la **première création** du volume `db_volume`. Si vous changez `MYSQL_PASSWORD` après un premier démarrage, la base conserve l'ancien mot de passe.
- S'il n'y a aucune donnée à conserver, réinitialisez les volumes (`docker compose down -v` puis `docker compose up -d --wait`).
- Sinon, rétablissez l'ancien mot de passe dans `.env` ou modifiez le mot de passe directement dans MySQL avant de mettre à jour `.env`.

### Erreur de téléchargement d'Ianseo (`failed to download Ianseo_...zip`)

1. Vérifiez que l'ordinateur dispose d'un accès Internet.
2. Vérifiez que la date `IANSEO_VERSION` dans `.env` correspond bien à une release officielle existante sur [ianseo.net](https://ianseo.net).

### Un module Custom ne s'installe pas ou ne fonctionne pas

1. Vérifiez que `IANSEO_MODULES` n'est pas à `none` dans `.env`.
2. Consultez les journaux (`docker compose logs web`) et cherchez les lignes `install_modules`.
3. Vérifiez que le conteneur a accès à GitHub.
4. Si le problème persiste, [ouvrez une issue](https://github.com/Imerpg/ianseo-docker/issues) en joignant les journaux.

---

## Contribuer

Vos retours sont précieux. Si quelque chose ne fonctionne pas, vous pouvez :

1. **Forker** le dépôt sur GitHub.
2. Créer une branche et y faire votre correction.
3. Ouvrir une **pull request** en décrivant le problème et votre solution.

Pour un simple signalement, une [issue](https://github.com/Imerpg/ianseo-docker/issues) suffit.

---

## À propos d'Ianseo

### Qu'est-ce qu'Ianseo ?

Ianseo est le logiciel open source de référence pour l'organisation et la gestion des compétitions de tir à l'arc. Utilisé à l'échelle internationale, il est conforme aux règlements officiels de World Archery.

Fonctionnalités principales :

- Gestion des inscriptions et des tireurs
- Planification des départs et cibles
- Saisie et calcul automatique des scores
- Édition des résultats, classements et feuilles de marque

Site officiel : [ianseo.net](https://ianseo.net)

### Pourquoi utiliser cette version Docker ?

L'installation classique d'Ianseo nécessite l'administration d'un serveur web (Apache/Nginx), la configuration d'une base de données MySQL et la gestion de modules PHP. Cet installateur encapsule l'ensemble de ces dépendances pour un déploiement immédiat.

---

## Licence et crédits

Ce projet est distribué sous licence **GNU GPL v3.0**. Consultez le fichier `LICENSE` pour plus de détails.

### Crédits

- **Ianseo** : Développé par l'équipe Ianseo et soutenu par World Archery.
- **Ianseo Docker** : Proposé par [Imerpg](https://github.com/Imerpg) pour simplifier le déploiement.
- **Modules Custom** : [IanseoModules](https://github.com/Steph-Krs/IanseoModules) par @Steph-Krs.

_Note : Ce projet est une initiative indépendante et n'est ni affilié ni officiel auprès de l'équipe Ianseo ou de World Archery._
