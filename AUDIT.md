# Audit Technique, Sécurité, Performance, UX/UI & Accessibilité — Ianseo Docker

**Date de l'audit :** 27 décembre 2026  
**Périmètre analysé :** Intégralité du dépôt `ianseo-docker` (`Dockerfile`, `docker-compose.yml`, `.env.example`, `web/*`, `web/overlay/*`, `.github/workflows/*`, application de bureau Tauri v2 + Svelte 5 `desktop/`).  
**Référentiels :** Heuristiques de Nielsen, WCAG 2.2 niveau AA, OWASP Top 10 (2021), RGPD, bonnes pratiques Rust / Tauri v2 / Svelte 5 / Docker.

---

## 0. Phase 1 — Découverte & périmètre d'exécution

### Synthèse de l'application
- **But :** Déployer, configurer, sauvegarder, mettre à jour et administrer localement **[Ianseo](https://ianseo.net)** (logiciel PHP/MySQL de gestion de compétitions de tir à l'arc) sans terminal, via une pile Docker Compose et une application de bureau visuelle en français.
- **Utilisateurs cibles :** Bénévoles de clubs de tir à l'arc, organisateurs de compétitions, greffes/arbitres (non techniques au quotidien) + profils avancés/administrateurs pour le diagnostic, les dumps SQL et les réglages `.env`.
- **Stack technique :**
  - **Conteneurs (`Dockerfile`, `docker-compose.yml`) :** `php:8.3-apache-bookworm`, `mysql:9.7`, Apache (`mod_headers`, `mod_deflate`, `mod_expires`, `mod_rewrite`, `mod_substitute`), surcouche UI écran-seulement (`web/overlay/overlay.css`, `overlay.js`), scripts Bash (`web/web_prep.sh`, `web/ianseo-backup.sh`), moteur CLI PHP (`web/ianseo_backup.php`).
  - **Application de bureau (`desktop/`) :** Tauri v2 (`0.2.0`), backend Rust (edition 2021, `tokio`, `serde`, `tauri-plugin-updater`, `tauri-plugin-dialog`, `tauri-plugin-opener`), frontend Svelte 5 (runes `$state`/`$derived`/`$effect`), TypeScript 5.7, Vite 6, CSS natif (`desktop/src/app.css`), `qrcode`.
  - **CI/CD (`.github/workflows/`) :** Lint (`shellcheck`, `php -l`, `hadolint`, `docker compose config`), smoke test Docker end-to-end, `svelte-check`, `vite build`, `cargo clippy -D warnings`, `cargo test`, release multi-OS Windows/Linux signée Ed25519.
- **Parcours clés :**
  1. **Premier lancement (`Wizard.svelte`) :** Nouvelle installation ou adoption d'un dossier `ianseo-docker` existant → diagnostic/installation Docker → choix accès réseau (LAN/local) & port → génération de mots de passe CSPRNG → build & démarrage initial.
  2. **Exploitation jour de compétition (`Dashboard.svelte`, `Update.svelte`) :** Démarrer/arrêter/redémarrer Ianseo, ouvrir dans le navigateur, partager l'accès Wi-Fi aux tablettes/arbitres via QR code agrandissable, figer la version en mode compétition hors-ligne.
  3. **Sauvegardes & reprise (`Backups.svelte`) :** Configurer la fréquence et la rétention, sauvegarder en 1 clic (global ou par compétition `.ianseo`), importer, déplier l'historique par compétition et restaurer une version ciblée, purger en fin de saison (RGPD).
  4. **Administration & dépannage (`Settings.svelte`, `Advanced.svelte`, `Logs.svelte`, `Reset.svelte`, `ActivityCenter.svelte`, `AppUpdate.svelte`) :** Modules communautaires `IanseoModules` (18 modules), rotation des mots de passe MySQL, export/restauration `.sql`, journaux temps réel et rapport de diagnostic anonymisé, rollback `.app-backup/`, réinitialisation sécurisée, mise à jour signée de l'app.

### Ce qui a été exécuté vs limites factuelles de l'environnement d'audit
- **Vérifié en exécution réelle :**
  - Lecture exhaustive de 100 % des fichiers sources du dépôt (21 653 lignes).
  - `php -l web/ianseo_backup.php` : **OK** (0 erreur de syntaxe).
  - `docker compose config -q` : **OK**.
  - `npm ci` (0 vulnérabilité sur 82 paquets), `npm run check` (`svelte-check` : **0 erreur, 0 avertissement**), `npm run build` (**OK** en 3,42 s : JS `255,21 kB` / `81,81 kB` gzip, CSS `40,17 kB` / `7,44 kB` gzip, SVG `29,73 kB`).
  - **Parcours complet de l'interface bureau dans le navigateur** (build de production `desktop/dist` servi via un serveur d'audit temporaire hors dépôt avec bouchon IPC Tauri v2, **aucun fichier du dépôt modifié** et **aucune donnée réelle utilisée**) : tous les écrans explorés en **desktop `1080×760`**, **taille minimale configurée Tauri `680×580`**, et **mobile/étroit `390×844`**, en **thème Clair et Sombre**, avec captures et mesures DOM/accessibilité.
  - Calcul mathématique exact des ratios de contraste WCAG 2.2 sur l'ensemble des tokens CSS.
- **Non exécutable dans cet environnement (constat transparent, rien d'inventé) :**
  - **Stack Docker Ianseo (`web` + `db`) en direct :** le `docker compose up -d --build` lancé sur le port 8080 a échoué dans cette sandbox à l'étape `Dockerfile:15` (`install-php-extensions imagick`), car `curl` à l'intérieur du conteneur de build a rencontré `curl: (60) SSL certificate problem: unable to get local issuer certificate` lors du téléchargement de `PHP-Parser` par `make install` d'`imagick`. En conséquence, le rendu visuel effectif d'Ianseo et de sa surcouche Apache (`web/overlay/overlay.css` + `overlay.js`) a été audité **statiquement par analyse de code** et non en capture navigateur live.
  - **Compilation / exécution `cargo test` et `cargo clippy` :** les bibliothèques système GTK/WebKit (`webkit2gtk-4.1`, `gtk+-3.0`) ne sont pas installées sur la VM ; l'audit Rust repose sur la lecture intégrale de tous les fichiers `.rs` et des tests existants.
  - **Binaire natif Tauri (fenêtre OS, `CloseRequested`, dialogues natifs OS, `pkexec`/UAC) :** audité par analyse de code Rust/JS.

---

## 1. Synthèse

### Verdict global : **Solide sur la sécurité opérationnelle et la simplicité métier, mais plusieurs défauts critiques (RGPD, intégrité des versions, accessibilité modale/cibles) et une dette structurelle croissante à corriger avant une diffusion large.**

Le projet démontre un vrai soin produit pour un public associatif non technique : zéro jargon sur les écrans principaux, sauvegardes atomiques `.ianseo` avec snapshot pré-restauration bloquant, mode compétition hors-ligne par défaut, masquage automatique des secrets dans les journaux, signature Ed25519 pour l'auto-updater, et une suite CI déjà riche.

Toutefois, l'audit met en évidence **4 problèmes Critiques** et **12 problèmes Majeurs** factuels — dont un écart grave de conformité RGPD (le bouton « Nettoyer » promet de supprimer l'historique mais laisse intact `backups/history/`), un blocage silencieux de la mise à jour auto de l'application pour 99 % des utilisateurs, des failles de sécurité/intégrité sur la pile Docker/PHP, des non-conformités WCAG 2.2 AA mesurées, et un polling Docker trop coûteux pour un PC portable sur batterie en gymnase.

### Points forts
1. **Conception orientée sûreté des données de compétition :** écritures atomiques (`atomic_write` en PHP, `write_env_atomic` avec `0600`/NTFS ACL en Rust), snapshot `pre-import`/`pre-restore` obligatoire et bloquant avant tout écrasement, protection par défaut contre la perte de `.sync_state.json`, archivage des compétitions supprimées.
2. **Hygiène sécurité déjà avancée sur plusieurs volets :** épinglage par commit + SHA-256 pour `IanseoModules`, `Require local` sur `/ianseo/Update/`, blocage des endpoints dangereux (`info.php`, `Install/`, `config.inc.php`), `MYSQL_PWD` transmis par env et non en arguments CLI, générateur CSPRNG (`OsRng`) 24 caractères (~145 bits), masquage des secrets dans les logs et rapports.
3. **Architecture UX lisible au quotidien :** séparation claire Accueil / Sauvegardes / Mise à jour vs Réglages et Avancé, centre d'activité avec historique persistant, thème Clair/Sombre/Auto, gestion d'erreurs traduite en français avec actions de remédiation (`ErrorCard`).
4. **Qualité de base propre :** 0 erreur `svelte-check`, 0 vulnérabilité `npm audit`, 0 erreur syntaxe PHP, tests Rust unitaires et d'intégration pertinents sur `config`, `backup`, `workspace`, `logs`, `errors`, `docker` (mock).

### Risques majeurs
1. **Non-conformité RGPD & promesse trompeuse (`Critique`) :** le bouton « Nettoyer » (`Backups.svelte:1209`) affirme supprimer définitivement l'historique et les archives (données d'archers, mineurs, photos), mais `purge_archived_and_safety_dumps` (`backup/mod.rs:415-450`) ne touche jamais à `backups/history/`.
2. **Sécurité & intégrité de la chaîne d'installation (`Critique`) :** aucune vérification SHA-256 pour toute version d'Ianseo ≠ `20250210` (`web_prep.sh:54-56`), SSRF / injection `--config` via `IANSEO_URL` modifiable librement (`web_prep.sh:526`), conteneur `web` et `tour_import()` exécutés en `root` sans `no-new-privileges` et vulnérables aux bombes de décompression `gzuncompress()`.
3. **Mises à jour de l'application silencieusement désactivées (`Majeur`) :** `App.svelte:304` conditionne la vérification/téléchargement auto de l'app bureau à `ianseoAutoUpdate !== false`, alors que ce réglage est `false` par défaut (mode compétition hors-ligne).
4. **Accessibilité WCAG 2.2 AA & ergonomie fenêtre minimale (`Critique / Majeur`) :** absence de gestion/piège de focus dans les modales `aria-modal="true"`, cibles tactiles/clic `< 24×24 px`, contrastes hover en mode sombre `< 4,5:1` (`3,63:1`), `InfoTip` tronqué hors écran à `680×580` (taille min Tauri), débordement horizontal à `390×844`.
5. **Performance & autonomie PC portable (`Majeur`) :** le polling toutes les 7,5 s lance 5 sous-processus `docker` séquentiels + 3 lectures `.env` + 11 SHA-256 disque, et l'ouverture de `Sauvegardes` sérialise toutes les compétitions avec photos en RAM (`export_tournament()`).

---

## 2. Notes par axe (sur 10)

| Axe | Note | Justification synthétique |
| --- | :---: | --- |
| **UX (Parcours & Heuristiques de Nielsen)** | **6,8 / 10** | Très bonne clarté métier sur l'Accueil et le Wizard, remédiations guidées efficaces. Pénalisé par : promesse fausse sur « Nettoyer » (`history/`), mise à jour auto de l'app bloquée par le mode hors-ligne Ianseo, réglages de sauvegarde dupliqués avec deux UX incohérentes (`Sauvegardes` vs `Réglages → Sauvegarde auto`), erreurs silencieusement avalées (`catch {}`), et incohérence d'unités (`KB` vs `Ko`). |
| **UI (Hiérarchie, cohérence, responsive)** | **6,5 / 10** | Design system sobre, lisible et moderne en `1080×760` clair. Pénalisé par : `InfoTip` tronqué hors écran à `680×580`, barre supérieure repliée de `289 px` (~50 % de la hauteur min `580 px`), débordement horizontal à `390×844` sur Sauvegardes, logo sur bloc blanc brut en mode sombre, chevauchement des infobulles footer sur « Activité », double barre d'actions dans Base de données, et `app.css` encombré de classes mortes. |
| **Accessibilité (WCAG 2.2 AA)** | **5,2 / 10** | Bonne base de contrastes en mode clair (hors bordures subtiles), focus visible global et respect `prefers-reduced-motion`. **Non conforme AA** en l'état : modales `aria-modal` sans focus initial ni focus trap, `radiogroup` sans navigation flèches, `tablist` sans `tabpanel`, `InfoTip` non lié via `aria-describedby`/`aria-controls`, 3 types de contrôles `< 24×24 px` (SC 2.5.8), 3 états `:hover` en mode sombre à `3,63–4,38:1` (< `4,5:1`), saut de titres `h1 → h3` / pages sans `h1`. |
| **Code & Architecture** | **6,6 / 10** | Code lisible, idiomatique, bien typé (0 erreur `svelte-check`), bon socle de tests Rust métier. Pénalisé par : 4 fichiers monolithiques (`commands/mod.rs` 2 893 L, `app.css` 2 824 L, `docker/mod.rs` 2 009 L, `Backups.svelte` 1 228 L), bugs réels d'état (`purge-backups`/`backup-sql`/`restore-sql` désynchronisés de `state.rs`), 0 test frontend / PHP, couplage fort empêchant `cargo test` sans WebKitGTK, et duplications CSS/TS. |
| **Sécurité & RGPD** | **6,0 / 10** | Excellent réflexe sur le masquage des logs, `0600`/ACL `.env`, Ed25519 et SHA-256 modules. Pénalisé par : bug RGPD `backups/history/` non purgé, absence de SHA-256 pour Ianseo ≠ `20250210`, injection `--config`/SSRF sur `IANSEO_URL`, conteneur `web` + `tour_import()` en `root` sans `no-new-privileges` ni garde-fou zip-bomb, secrets MySQL renvoyés en clair à la WebView toutes les 7,5 s, HTTP clair sur le LAN sans alerte dédiée. |
| **Performance** | **6,0 / 10** | Bundle frontend léger (`81,8 kB` gzip), OPcache + `mod_deflate` + `mod_expires` bien configurés. Pénalisé par : polling toutes les 7,5 s exécutant 5 appels `docker` séquentiels + 11 SHA-256 disque, `ianseo-backup status` ré-exportant toutes les compétitions avec photos à chaque ouverture d'onglet, lecture complète en RAM des `.sql`/`.ianseo` pour inspecter 2 à 4 096 octets, et build local d'extensions PHP sans image précompilée. |
| **Note globale pondérée** | **6,2 / 10** | Base très prometteuse, déjà utilisable, nécessitant un sprint ciblé de stabilisation sécurité/RGPD, accessibilité AA et performance avant déploiement massif. |

---

## 3. Problèmes détaillés par gravité

> **Légende des qualifications :** `[Fait constaté]` = observé directement dans le code, les mesures DOM ou les captures ; `[Risque / Hypothèse]` = conséquence probable en conditions réelles ; `[Préférence]` = choix ergonomique/stylistique discutable.

---

### CRITIQUE

#### C-01 — RGPD : Le bouton « Nettoyer » affirme purger l'historique mais laisse intact `backups/history/`
- **Axe :** Sécurité / RGPD & UX
- **Nature :** `[Fait constaté]`
- **Preuve :**
  - UI (`desktop/src/components/Backups.svelte:1209`) : *« Supprimer définitivement l’historique et les archives ? Les compétitions actuelles restent intactes. »* (vérifié en capture `step_30_shot_1.png`).
  - Documentation (`README.md:247`) : *« purger en fin de saison les anciennes archives et dumps (`backups/history/`, `backups/archived/`, `pre-reset-*.sql`, `pre-restore-*.sql`) via le bouton **Nettoyer** »*.
  - Docstring Rust (`desktop/src-tauri/src/commands/mod.rs:1762`) : *`/// Remove archived competitions, history snapshots, and automatic pre-reset/pre-restore SQL dumps`*.
  - Implémentation réelle (`desktop/src-tauri/src/backup/mod.rs:415-450`) : `purge_archived_and_safety_dumps()` ne parcourt **que** `root.join("archived")` (lignes 419-431) et les fichiers `pre-reset-*.sql` / `pre-restore-*.sql` à la racine (lignes 433-447). **`root.join("history")` n'est jamais ouvert ni nettoyé.**
- **Impact :** Non-conformité RGPD (principe de limitation de la conservation, données de mineurs, licences et photos conservées jusqu'à 10–200 snapshots par compétition malgré une action explicite de purge) et perte de confiance utilisateur.
- **Solution concrète :** Étendre `purge_archived_and_safety_dumps()` pour supprimer également les fichiers `.ianseo` de `root.join("history")`, et ajouter un test unitaire dédié dans `backup/mod.rs`.

```rust
// Avant (desktop/src-tauri/src/backup/mod.rs:419-431)
let archived_dir = root.join("archived");
if let Ok(entries) = fs::read_dir(&archived_dir) {
    // ... ne traite que archived/
}

// Après
for sub in ["archived", "history"] {
    let dir = root.join(sub);
    if let Ok(entries) = fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_file() {
                if fs::remove_file(&p).is_ok() {
                    removed += 1;
                }
            } else if p.is_dir() && fs::remove_dir_all(&p).is_ok() {
                removed += 1;
            }
        }
    }
}
```
- **Effort :** `S`
- **Vérification :** Ajouter un test dans `desktop/src-tauri/src/backup/mod.rs` créant un fichier dans `competitions/`, un dans `history/`, un dans `archived/` et un `pre-reset-*.sql`, appeler `purge_archived_and_safety_dumps()`, et vérifier que `competitions/` reste intact tandis que `history/`, `archived/` et `pre-reset-*.sql` sont vidés.

---

#### C-02 — Intégrité absente hors Ianseo `20250210` + SSRF et injection `--config` via `IANSEO_URL`
- **Axe :** Sécurité (OWASP A08 Integrity Failures, A10 SSRF)
- **Nature :** `[Fait constaté]` + `[Risque / Hypothèse]`
- **Preuve :**
  - `web/web_prep.sh:54-56` et `220-227` : `IANSEO_ZIP_SHA256` n'est prérempli que si `IANSEO_VERSION="20250210"`. Pour toute autre version, la vérification SHA-256 est silencieusement sautée (`if [ -n "$IANSEO_ZIP_SHA256" ]`).
  - `desktop/src-tauri/src/commands/mod.rs:1367-1370` (`reinstall_ianseo_version`) : met à jour `settings.ianseo_version` sans mettre à jour ni effacer `settings.ianseo_zip_sha256` (soit aucune vérification si vide, soit échec garanti si une empreinte précédente existait).
  - `desktop/src-tauri/src/config/mod.rs:320-324` : `ianseo_url` accepte n'importe quel hôte `http://` ou `https://` ; `web/web_prep.sh:526` injecte `"$IANSEO_URL"` **sans échappement** dans la configuration stdin de `curl --config -` (contrairement à `curl_user`/`curl_pass` échappés lignes 519-522), et envoie `IANSEO_UPDATE_USER` / `IANSEO_UPDATE_PASS` en POST vers cette URL.
- **Impact :**
  1. Toute installation d'une version ≠ `20250210` télécharge et décompresse du code PHP exécuté par Apache sans contrôle d'intégrité.
  2. Une valeur `IANSEO_URL` altérée dans `.env` ou via `Paramètres système` permet d'exfiltrer les identifiants développeur Ianseo (SSRF) ou d'injecter des directives `curl` arbitraires (ex. `output = ...`) si `IANSEO_URL` contient `"` ou un saut de ligne.
- **Solution concrète :**
  1. Restreindre `IANSEO_URL` dans `config/mod.rs:320` et `web/web_prep.sh` à `http://localhost/ianseo/Update/...` ou `http://127.0.0.1/ianseo/Update/...` (sans guillemets, espaces ni retours à la ligne) et échapper `IANSEO_URL` avant `printf 'url = "%s"\n'`.
  2. Dans `web/web_prep.sh:220`, émettre un `[WARN]` explicite (ou exiger `IANSEO_ALLOW_UNVERIFIED_ZIP=1` en mode strict) lorsque `IANSEO_ZIP_SHA256` est absent pour une version non épinglée, et effacer/demander l'empreinte dans `reinstall_ianseo_version`.

```rust
// desktop/src-tauri/src/config/mod.rs (remplacer lignes 320-324)
let parsed_url = self.ianseo_url.trim();
if !(parsed_url.starts_with("http://localhost/") || parsed_url.starts_with("http://127.0.0.1/"))
    || parsed_url.chars().any(|c| c.is_control() || c == '"' || c == '\'' || c == ' ')
{
    return Err(
        "L'URL interne de mise à jour doit pointer vers http://localhost/... ou http://127.0.0.1/... sans caractères spéciaux."
            .to_string(),
    );
}
```
- **Effort :** `S`
- **Vérification :** Tests unitaires dans `config/mod.rs` rejetant `https://evil.example/hook` et `http://localhost/a"\noutput="/tmp/x`; test shell vérifiant le warning/rejet sans SHA-256.

---

#### C-03 — Conteneur `web` et import `.ianseo` (`tour_import()`) exécutés en `root` sans `no-new-privileges` ni protection contre les bombes de décompression
- **Axe :** Sécurité (Principe de moindre privilège, DoS)
- **Nature :** `[Fait constaté]` + `[Risque / Hypothèse]`
- **Preuve :**
  - `docker-compose.yml:63-64` applique `security_opt: [no-new-privileges:true]` au conteneur `db`, mais **`web` (`docker-compose.yml:2-49`) ne définit ni `security_opt: [no-new-privileges:true]` ni `cap_drop`**.
  - `web/ianseo-backup.sh:93` exécute `php /usr/local/lib/ianseo/ianseo_backup.php` en tant que `root` (lorsque appelé par `web_prep.sh` ou `docker compose exec web`).
  - `web/ianseo_backup.php:239-244` appelle `gzuncompress($compressed)` **sans paramètre `$max_length`** puis `tour_import($filePath)` (code tiers Ianseo) en `root` ligne 691.
- **Impact :**
  - Une archive `.ianseo` corrompue ou forgée (quelques centaines de Ko compressés → > 512 Mo décompressés) provoque un OOM fatal dans `ianseo_backup.php` (démarrage bloqué / DoS).
  - Toute faille d'écriture de fichier arbitraire dans `tour_import()` d'Ianseo (extraction photos/logos/blasons) s'exécute actuellement avec l'UID 0 (`root`) dans le conteneur.
- **Solution concrète :**
  1. Ajouter `security_opt: [no-new-privileges:true]` au service `web` dans `docker-compose.yml`.
  2. Passer une limite explicite à `gzuncompress($compressed, 256 * 1024 * 1024)` dans `web/ianseo_backup.php:239` (et rejeter les fichiers compressés > 128 Mo).
  3. Exécuter `tour_import()` sous `www-data` (ou `su -s /bin/sh www-data` dans `ianseo-backup.sh` pour la phase d'import/export après initialisation des droits sur `/backups`).
- **Effort :** `M`
- **Vérification :** `docker compose config` valide `no-new-privileges:true` sur `web` ; test PHP avec un flux zlib dépassant `max_length` retournant proprement `['ok' => false, 'error' => ...]`.

---

#### C-04 — Modales `aria-modal="true"` sans gestion ni piège de focus clavier (WCAG 2.2 AA — SC 2.1.1, 2.4.3)
- **Axe :** Accessibilité (WCAG 2.2 AA) & UX
- **Nature :** `[Fait constaté]`
- **Preuve :**
  - **Modale QR Code** (`desktop/src/components/Dashboard.svelte:305-371`, capture `step_20.png`) : mesuré en navigateur — à l'ouverture, `document.activeElement` reste sur le déclencheur `.qr-frame--button` derrière le backdrop ; presser `Tab` déplace le focus sur le bouton `Aide (?)` de la page masquée en arrière-plan.
  - **Centre d'activité complet** (`desktop/src/components/ActivityCenter.svelte:440-661`, capture `step_48.png`) : cliquer sur « Vue complète » détruit le bouton déclencheur du tiroir et laisse le focus à `document.body` (`null`), et `Tab` peut sortir de l'inspecteur vers l'arrière-plan.
  - **Modale de fermeture** (`desktop/src/App.svelte:934-977`) : aucun focus initial sur un bouton de la modale, aucun piège de focus, et pas de restauration du focus au déclencheur à la fermeture.
- **Impact :** Les utilisateurs au clavier ou lecteur d'écran naviguent à l'aveugle dans des contrôles cachés derrière le voile modal et peuvent déclencher des actions en arrière-plan. Non-conformité WCAG 2.2 AA (SC 2.4.3 Parcours du focus).
- **Solution concrète :** Créer une action Svelte réutilisable `desktop/src/lib/focusTrap.ts` (ou utiliser `<dialog>` natif via `showModal()` qui gère nativement focus trap, inertie de l'arrière-plan et `Escape`), qui :
  1. mémorise `document.activeElement` à l'ouverture,
  2. déplace le focus sur le premier élément focalisable (ou le titre `tabindex="-1"`),
  3. boucle `Tab` / `Shift+Tab` entre le premier et le dernier élément focalisable,
  4. restaure le focus à l'élément déclencheur à la fermeture.
- **Effort :** `S`
- **Vérification :** Test clavier manuel (ou Playwright) sur les 3 modales : à l'ouverture, `activeElement` est dans la modale ; `Tab` en boucle ne quitte jamais la modale ; `Escape` ferme et renvoie le focus au bouton d'origine.

---

### MAJEUR

#### M-01 — La mise à jour automatique de l'application de bureau est bloquée pour 99 % des utilisateurs
- **Axe :** Code / UX
- **Nature :** `[Fait constaté]`
- **Preuve :**
  - `desktop/src/App.svelte:303-304` :
    ```ts
    async function runBackgroundAutoUpdateCheck() {
      if (snapshot?.settings.ianseoAutoUpdate === false) return;
    ```
  - `desktop/src/components/AppUpdate.svelte:80-84` :
    ```ts
    onMount(() => {
      if (!updateInfo && snapshot.settings.ianseoAutoUpdate) {
        handleCheck();
      }
    });
    ```
  - Or `ianseoAutoUpdate` est **`false` par défaut** (`config/mod.rs:220`, `Wizard.svelte:64`, `.env.example:39` = « Mode compétition hors-ligne » recommandé).
- **Impact :** Un utilisateur qui garde le mode compétition hors-ligne d'Ianseo (recommandé) tout en laissant activé « Téléchargement automatique en arrière-plan » (`autoUpdateApp = true`, affiché en vert sur `AppUpdate.svelte:182-192`) **ne reçoit jamais aucune mise à jour automatique de l'application de bureau** (correctifs de sécurité ou bugs) sans cliquer manuellement sur « Vérifier ». Confusion entre *figer la version d'Ianseo* et *bloquer l'updater de l'application de bureau*.
- **Solution concrète :** Découpler `autoUpdateApp` (préférence de l'app de bureau) de `ianseoAutoUpdate` (mise à jour d'Ianseo au démarrage du conteneur). Conditionner `runBackgroundAutoUpdateCheck()` uniquement à `snapshot?.autoUpdateApp !== false` (ou ajouter une mention claire si un vrai mode « hors-ligne global » est souhaité).
- **Effort :** `S`
- **Vérification :** Avec `ianseoAutoUpdate: false` et `autoUpdateApp: true`, vérifier au démarrage que `checkAppUpdate()` est bien appelé et silencieux si l'ordinateur est réellement hors réseau (`status: "offline"`).

---

#### M-02 — Désynchronisation des identifiants d'opération entre `commands/mod.rs` et `state.rs`
- **Axe :** Code / UX
- **Nature :** `[Fait constaté]`
- **Preuve :**
  - `desktop/src-tauri/src/state.rs:70-79` vérifie des chaînes littérales :
    ```rust
    "build" => return StackLifecycleState::Building,
    "update" => return StackLifecycleState::Updating,
    "backup-export" | "backup-import" | "backup-restore" | "backup-purge"
    | "sql-export" | "sql-restore" => { /* ne pas basculer en Starting */ }
    _ => return StackLifecycleState::Starting,
    ```
  - Mais `desktop/src-tauri/src/commands/mod.rs` passe d'autres noms :
    - Ligne `1769` : `try_begin_operation("purge-backups", ...)` (au lieu de `"backup-purge"`)
    - Ligne `1810` : `try_begin_operation("backup-sql", ...)` (au lieu de `"sql-export"`)
    - Ligne `1866` : `try_begin_operation("restore-sql", ...)` (au lieu de `"sql-restore"`)
    - Ligne `2654` : `try_begin_operation("rebuild", ...)` (au lieu de `"build"`)
- **Impact :** Pendant une purge, un export SQL ou une restauration SQL, le tableau de bord et la sidebar font basculer à tort un serveur `healthy` vers l'état `Starting` (« Préparation d'Ianseo… » / « En cours… »), exactement ce que le commentaire `state.rs:75-76` voulait empêcher.
- **Solution concrète :** Remplacer `kind: String` dans `ActiveOperation` par un `enum OperationKind` fortement typé (`Build`, `Start`, `Stop`, `Restart`, `Update`, `Settings`, `BackupExport`, `BackupImport`, `BackupRestore`, `BackupPurge`, `SqlExport`, `SqlRestore`, `Reset`, `RotatePasswords`, `AppUpdate`, `DockerInstall`, `SwitchWorkspace`) afin que le compilateur Rust interdise définitivement ce type de faute de frappe.
- **Effort :** `S`
- **Vérification :** Compilation `cargo clippy --all-targets -- -D warnings` + test unitaire dans `state.rs` couvrant `BackupPurge`, `SqlExport` et `SqlRestore`.

---

#### M-03 — Polling toutes les 7,5 s trop lourd (5 processus `docker` séquentiels + 11 SHA-256 disque + 3 lectures `.env`)
- **Axe :** Performance
- **Nature :** `[Fait constaté]`
- **Preuve :**
  - `desktop/src/App.svelte:421-429` appelle `getDashboardSnapshot()` toutes les 7,5 s (2,5 s en opération active).
  - Chaque appel à `build_dashboard_snapshot()` (`desktop/src-tauri/src/commands/mod.rs:72-153`) exécute **séquentiellement** :
    1. `check_docker()` (`docker/mod.rs:899-997`) : 3 sous-processus (`docker --version`, `docker compose version --short`, `docker info`).
    2. `inspect_workspace_with_hash()` (`workspace/mod.rs:207-241`) : lecture complète et SHA-256 des **11 fichiers stack** (`compute_stack_hash`) + `count_backup_competitions()` (qui appelle `resolve_backup_dir` → lit `.env`).
    3. `load_settings_from_workspace()` (`commands/mod.rs:86`) : 2e lecture/parsing de `.env`.
    4. `resolve_backup_dir()` (`commands/mod.rs:92`) : 3e lecture/parsing de `.env`.
    5. `get_compose_services()` (`commands/mod.rs:110`) : 4e sous-processus (`docker compose ps`).
    6. `has_existing_db_volume()` (`commands/mod.rs:117`) : 5e sous-processus (`docker volume ls`).
- **Impact :** Consommation CPU/disque récurrente, pics antivirus sur Windows (`docker.exe` lancé 40 fois/minute), baisse d'autonomie batterie sur les PC portables utilisés en gymnase, et latence de rafraîchissement.
- **Solution concrète :**
  1. Mettre en cache les diagnostics statiques (`docker --version`, `compose version`, `embedded_stack_hash`, et `stack_update_available` basé sur `mtime` des 11 fichiers, réévalué uniquement sur changement ou action explicite).
  2. Paralléliser les appels Docker dynamiques restants (`docker info`, `compose ps`, `volume ls`) avec `tokio::join!`.
  3. Passer les `EnvSettings` déjà chargés à `resolve_backup_dir_from_settings(&ws, &settings)` pour ne lire `.env` qu'une seule fois.
  4. Espacer le polling au repos (15 s) ou basculer sur `docker events` en streaming.
- **Effort :** `M`
- **Vérification :** Mesurer le temps d'exécution moyen de `build_dashboard_snapshot` avant/après (objectif < 80 ms au repos, <= 2 processus Docker parallèles).

---

#### M-04 — `ianseo-backup status` ré-exporte chaque compétition (photos incluses) en RAM à chaque ouverture de l'onglet Sauvegardes
- **Axe :** Performance
- **Nature :** `[Fait constaté]` + `[Risque / Hypothèse]`
- **Preuve :**
  - `desktop/src/components/Backups.svelte:557-559` appelle `getBackupOverview()` au montage, qui exécute `docker compose exec -T web ianseo-backup status` (`commands/mod.rs:1458`).
  - `web/ianseo_backup.php:796-798` appelle pour **chaque** compétition active :
    ```php
    $gara = export_tournament($dbComps[$code]['id'], $withPictures);
    $curDataSha = is_array($gara) ? hash('sha256', serialize($gara)) : '';
    ```
- **Impact :** Sur un serveur contenant plusieurs compétitions avec photos d'archers/drapeaux (`IANSEO_BACKUP_PICTURES=1`), chaque ouverture ou actualisation de l'onglet « Sauvegardes » génère des dizaines/centaines de Mo de sérialisation PHP, ralentit fortement l'UI (jusqu'à bloquer le verrou `flock` pendant plusieurs secondes) et risque le dépassement de `memory_limit` (`512M`) ou du timeout de 120 s (`docker/mod.rs:1432`).
- **Solution concrète :** Pour la détection de changement dans `status` (et idéalement en pré-filtre dans `export`), utiliser un empreinte SQL légère (ex. `CHECKSUM TABLE` / max timestamps / `COUNT(*)` + hash des tables principales du tournoi ou `ToDbVersion`/dernière modification `Qualification`/`Finals`/`Entries`) ou un cache court TTL, et ne déclencher `export_tournament()` complet que lors de l'export effectif. A minima, passer `--no-pictures` pour le seul `status` (ou comparer sans photos si non modifiées).
- **Effort :** `M`
- **Vérification :** Benchmark `time docker compose exec -T web ianseo-backup status` sur une base de test avec 3 compétitions + photos (objectif < 500 ms).

---

#### M-05 — Secrets MySQL transmis en clair à la WebView à chaque snapshot + absence de retour visuel « Copié »
- **Axe :** Sécurité & UX
- **Nature :** `[Fait constaté]`
- **Preuve :**
  - `desktop/src-tauri/src/commands/mod.rs:140` sérialise `settings: EnvSettings` (contenant `mysqlPassword`, `mysqlRootPassword`, `ianseoUpdatePass` en clair) dans `DashboardSnapshot` renvoyé toutes les 2,5–7,5 s au frontend JS.
  - `desktop/src/components/Dashboard.svelte:265, 348` utilise `{@html qrSvg}` / `{@html qrLargeSvg}` (actuellement généré localement par `qrcode`, donc sûr à ce jour, mais vecteur XSS critique si jamais alimenté par une source moins maîtrisée) et `tauri.conf.json:26` autorise `style-src 'self' 'unsafe-inline'`.
  - `desktop/src/components/Settings.svelte:212-218` : `copyText()` ne fournit aucun feedback visuel (« Copié ✓ ») et laisse le mot de passe en clair indéfiniment dans le presse-papiers.
- **Impact :** Surface d'exposition inutile : les mots de passe root MySQL résident en permanence dans le tas JS de la WebView alors qu'ils ne sont utiles que lorsque l'utilisateur clique sur « Afficher les mots de passe » dans `Réglages → Base de données`.
- **Solution concrète :**
  1. Masquer ou omettre `mysqlPassword`, `mysqlRootPassword`, `ianseoUpdatePass` dans `DashboardSnapshot` (renvoyer uniquement des indicateurs booléens `hasCustomPassword` / `usesDefault*`), et créer une commande dédiée `reveal_database_passwords` appelée uniquement à la demande explicite de l'utilisateur dans `Settings.svelte`.
  2. Remplacer `{@html qrSvg}` par `<img src={qrDataUrl} alt="..." />` via `QRCode.toDataURL(...)` pour éliminer totalement `@html`.
  3. Ajouter un état « Copié ✓ » dans `Settings.svelte` (cohérent avec `Dashboard.svelte` et `Logs.svelte`).
- **Effort :** `M`
- **Vérification :** Inspecter le payload JSON de `get_dashboard_snapshot` : aucun mot de passe en clair ne doit y figurer ; vérifier le rendu QR via `<img>` sans `@html`.

---

#### M-06 — Accessibilité WCAG 2.2 AA : Cibles interactives inférieures à `24×24 px` (SC 2.5.8) et contrastes `:hover` en mode sombre `< 4,5:1` (SC 1.4.3)
- **Axe :** Accessibilité (WCAG 2.2 AA) & UI
- **Nature :** `[Fait constaté]` (mesures DOM & calculs exacts)
- **Preuve :**
  - **Tailles de cible mesurées en navigateur (`< 24×24 px`) :**
    - `.infotip__trigger` (`desktop/src/app.css:922-925`) : **`19 × 19 px`** (utilisé sur tous les écrans).
    - `.status-dot-item--link` (`desktop/src/app.css:283-294`, bouton « Wi-Fi actif » dans la sidebar) : **`173 × 16,2 px`** (hauteur `16,2 px` < `24 px`).
    - `.sonner-toast__close` (`desktop/src/app.css:1092-1095`, capture `step_50.png`) : **`22 × 22 px`**, adjacent au bouton « Sécuriser ».
    - Cases à cocher (`desktop/src/app.css:1705-1709`) : input `16 × 16 px` (mitigé par le `<label class="checkbox-row">` englobant, mais zone visuelle petite).
  - **Contrastes calculés en mode sombre (`desktop/src/app.css:68-86, 106-124`) sur boutons avec texte `#ffffff` :**
    - `.btn-primary:hover` (`#ffffff` sur `--primary-hover: #3587e5`) : **`3,65:1`** (seuil AA = `4,5:1`).
    - `.btn-success:hover` (`#ffffff` sur `--success-hover: #179968`) : **`3,63:1`** (seuil AA = `4,5:1`).
    - `.btn-danger:hover` (`#ffffff` sur `--danger-hover: #de3c2d`) : **`4,38:1`** (seuil AA = `4,5:1`).
    - (Note : en repos, `--primary #2076d8` = `4,52:1`, `--success #128056` = `4,94:1`, `--danger #c72e20` = `5,47:1` passent de justesse ; c'est l'éclaircissement au `:hover` qui fait chuter le contraste sous `4,5:1`.)
- **Impact :** Non-conformité WCAG 2.2 AA (SC 2.5.8 Target Size Minimum et SC 1.4.3 Contrast Minimum), difficultés de pointage sur touchpad/écran tactile et perte de lisibilité au survol en mode sombre.
- **Solution concrète :**
  ```css
  /* desktop/src/app.css — Cibles >= 24px */
  .infotip__trigger { width: 24px; height: 24px; }
  .sonner-toast__close { width: 26px; height: 26px; }
  .status-dot-item--link { min-height: 26px; padding: 3px 4px; margin: -3px -4px; }

  /* Mode sombre : assombrir (ou utiliser texte foncé sur accent clair) au hover pour garder >= 4.5:1 */
  :root[data-theme="dark"] {
    --primary: #1d6ec9;       /* 5.02:1 avec #fff */
    --primary-hover: #1659a6; /* 6.89:1 avec #fff */
    --success: #0f764e;       /* 5.64:1 avec #fff */
    --success-hover: #0b5c3c; /* 7.81:1 avec #fff */
    --danger: #c72e20;        /* 5.47:1 avec #fff */
    --danger-hover: #a52418;  /* 7.36:1 avec #fff */
  }
  ```
- **Effort :** `S`
- **Vérification :** Vérification des bounding boxes DOM (`width >= 24 && height >= 24`) et script de calcul de contraste (`>= 4.5:1`) sur tous les états repos/hover/focus en Clair et Sombre.

---

#### M-07 — Accessibilité WCAG 2.2 AA : Patterns ARIA incomplets (`radiogroup`, `tablist`, `InfoTip`, hiérarchie de titres)
- **Axe :** Accessibilité (WCAG 2.2 AA — SC 1.3.1, 2.1.1, 4.1.2)
- **Nature :** `[Fait constaté]`
- **Preuve :**
  - **`role="radiogroup"` sans flèches clavier ni roving tabindex** (`desktop/src/components/Backups.svelte:753-861`) : vérifié en navigateur — presser `ArrowRight` sur « 5 min » (`aria-checked="true"`) ne change ni le focus ni la sélection (`tabindex` absent sur les boutons `role="radio"`).
  - **`role="tablist"` sans `role="tabpanel"` ni `aria-controls`** (`Backups.svelte:941-984` et `ActivityCenter.svelte:560-597`) : 4 `role="tab"` présents avec `0` `role="tabpanel"` (ce sont des filtres, pas des onglets de panneaux : utiliser `role="group"` + `aria-pressed` comme dans `Logs.svelte:228-280`).
  - **`InfoTip` (`desktop/src/components/InfoTip.svelte:29-49`)** : le popover a `role="tooltip"` mais aucun `id`, et le bouton déclencheur n'a ni `aria-describedby` ni `aria-controls` ; de plus, l'`aria-label` par défaut est simplement `"Aide"` (ambigu quand 4 `InfoTip` coexistent sur une page comme `Sauvegardes`).
  - **Hiérarchie de titres incohérente :**
    - `App.svelte:916-921` (écran de chargement / d'erreur initial, capture `final_step_4.png`) : aucun `<h1>`, le titre d'erreur commence directement en `<h3>` (`ErrorCard.svelte:111`).
    - `Settings.svelte:681` (Base de données, capture `step_38.png`) : saut `<h1>` (« Base de données ») → `<h3>` (« Changement sécurisé des mots de passe MySQL ») sans `<h2>`.
    - `Update.svelte:51` : le `<h1>` est « Mode compétition hors-ligne » alors que l'onglet est « Mise à jour ».
    - `Wizard.svelte:320-333` : le stepper (`<nav aria-label="Étapes de configuration">`) n'utilise pas `aria-current="step"` sur l'étape active.
- **Impact :** Expérience dégradée au clavier et aux lecteurs d'écran (NVDA, VoiceOver, Orca), annonces ARIA incohérentes.
- **Solution concrète :**
  1. Ajouter un gestionnaire `onkeydown` (`ArrowLeft`/`ArrowRight`/`Home`/`End`) + roving `tabindex` (`checked ? 0 : -1`) sur les 3 `radiogroup` de `Backups.svelte`.
  2. Remplacer `role="tablist"`/`role="tab"`/`aria-selected` par `role="group"` + `aria-pressed` dans `Backups.svelte:941` et `ActivityCenter.svelte:560`.
  3. Dans `InfoTip.svelte`, générer un `id` unique (`$props.id()` en Svelte 5) et lier `aria-controls={tipId}` / `aria-describedby={open ? tipId : undefined}`, avec un `label` contextualisé (ex. `Aide : Fréquence des sauvegardes`).
  4. Corriger la hiérarchie de titres (`<h2>` dans `Settings.svelte:681`, `<h1>` de page dans `Update.svelte` et écran d'erreur `App.svelte`), et ajouter `aria-current={step === item.num ? "step" : undefined}` dans `Wizard.svelte:322`.
- **Effort :** `M`
- **Vérification :** Audit clavier complet + inspection de l'arbre d'accessibilité (axe-core / DevTools Accessibility Tree) sur chaque vue : 0 erreur ARIA, 0 saut de niveau de titre.

---

#### M-08 — Responsive cassé à la taille minimale Tauri (`680×580`) et sur mobile/étroit (`390×844`)
- **Axe :** UI / Responsive
- **Nature :** `[Fait constaté]`
- **Preuve :**
  - **Capture `step_54.png` (`680×580`, taille min définie dans `desktop/src-tauri/tauri.conf.json:19-20`) :** ouvrir le `?` de « Fréquence des sauvegardes automatiques » (`x = 457,3 px`) positionne `.infotip__popover` (`width: 280px; left: 0`, `app.css:946-951`) jusqu'à `x = 737,3 px`, **coupant le texte à droite et créant une barre de défilement horizontale**.
  - **Capture `step_52.png` & `step_54.png` (`680×580`) :** le breakpoint `@media (max-width: 740px)` (`app.css:549`) replie toute la sidebar en un en-tête vertical de **`289 px` de haut** (~50 % de la hauteur minimale `580 px`), reléguant le contenu principal sous la ligne de flottaison.
  - **Capture `step_60.png` (`390×844`) :** sur `Sauvegardes`, le groupe de filtres `.filter-group` (`x = 35, w = 368 → right = 403 px`) et le champ recherche débordent de la largeur viewport (`390 px`), générant un scroll horizontal permanent.
- **Impact :** L'application ne respecte pas son propre contrat `minWidth: 680, minHeight: 580` dans `tauri.conf.json` : les infobulles d'aide deviennent illisibles et la moitié de la fenêtre est occupée par la navigation.
- **Solution concrète :**
  1. Calculer dynamiquement l'alignement de `InfoTip.svelte` (via `getBoundingClientRect()` à l'ouverture : basculer en `right: 0` ou repositionner dans le viewport si `rect.left + 280 > window.innerWidth - 12`).
  2. Réduire la hauteur de la barre repliée `< 740px` (compacte sur 1–2 lignes ou menu tiroir hamburger) ou abaisser le breakpoint de collapse sous `680px` avec une sidebar rétrécie (`176px`) entre `640px` et `780px`.
  3. Sur `.filter-group` (`app.css:1767`), autoriser `flex-wrap: wrap` ou `overflow-x: auto; max-width: 100%` en petit viewport pour supprimer tout débordement horizontal.
- **Effort :** `M`
- **Vérification :** Vérifier `document.documentElement.scrollWidth <= window.innerWidth` sur toutes les vues + tous les `InfoTip` ouverts à `1080×760`, `680×580` et `390×844`.

---

#### M-09 — Chemins arbitraires acceptés par plusieurs commandes IPC Tauri (`export_diagnostic_report`, `export_sql_dump`, `restore_sql_dump`, `import_competition_file`)
- **Axe :** Sécurité (Defense in Depth / OWASP A01 Broken Access Control)
- **Nature :** `[Fait constaté]` + `[Risque / Hypothèse]`
- **Preuve :**
  - `desktop/src-tauri/src/commands/mod.rs:2755-2788` (`open_workspace_folder`) canonicalise et vérifie rigoureusement que le chemin reste dans le workspace ou `backup_dir`.
  - En revanche, `export_diagnostic_report` (`commands/mod.rs:990-1024`) écrit dans **n'importe quel** `target_path` (`fs::write(trimmed, report)` avec droits par défaut non `0600`), `export_sql_dump` (`1798-1841`) écrit n'importe où, et `restore_sql_dump` (`1857-1864`) / `import_competition_file` (`1587-1599`) lisent n'importe quel fichier arbitraire passé en argument IPC.
  - En outre, `config/mod.rs:398` exclut de `redact_secrets` les mots de passe par défaut (`"ianseo"`, `"ianseo_root"`) et les mots de passe `< 4` caractères.
- **Impact :** Si un vecteur XSS ou compromission WebView survenait, un script pourrait écraser des fichiers utilisateur (ex. `~/.bashrc`, `~/.ssh/authorized_keys`) via `export_diagnostic_report` ou `export_sql_dump`.
- **Solution concrète :**
  1. Ouvrir les boîtes de dialogue natives (`tauri_plugin_dialog`) **côté Rust** dans les commandes Tauri (ou valider l'extension attendue `.txt`/`.log`/`.sql`/`.ianseo` + rejeter les répertoires sensibles et symlinks) afin que le frontend ne puisse jamais forger un chemin arbitraire hors sélection utilisateur.
  2. Écrire les rapports de diagnostic avec permissions `0600` (via `write_private_file`) car ils contiennent des chemins système et des logs de compétition.
- **Effort :** `M`
- **Vérification :** Test unitaire vérifiant le rejet d'extensions invalides / chemins non autorisés ; contrôle `stat -c %a` = `600` sur les rapports exportés sous Linux.

---

#### M-10 — Build Docker fragile et lent : extensions PHP compilées localement (`imagick`/`intl`) + tags non épinglés (`mysql:9.7`)
- **Axe :** Performance, Fiabilité & Sécurité Supply-Chain
- **Nature :** `[Fait constaté]`
- **Preuve :**
  - `Dockerfile:1, 3, 15-24` : utilise `php:8.3-apache-bookworm` (tag flottant), `mlocati/php-extension-installer:2` (tag flottant), et compile `intl`, `gd`, `imagick` depuis les sources sur le PC de chaque utilisateur.
  - Lors de notre tentative de build en Phase 1, l'étape `install-php-extensions` a dépassé **150 secondes** avant d'échouer sur le téléchargement HTTPS de `PHP-Parser` pendant `make install` d'`imagick`.
  - `docker-compose.yml:52` : utilise `mysql:9.7` (version Innovation Release à durée de vie très courte, ~3 mois, contrairement à `mysql:8.4` LTS supportée jusqu'en 2032).
- **Impact :** Premier démarrage long (2–5 min), sensible aux proxys/pare-feux de clubs/mairies et aux ruptures PECL amont ; risque d'obsolescence rapide de `mysql:9.7` lors de réinstallations ultérieures.
- **Solution concrète :**
  1. Publier une image Docker préconstruite multi-arch (`linux/amd64`, `linux/arm64`) sur `ghcr.io/imerpg/ianseo-docker:latest` (et taguée par version) via GitHub Actions, tout en gardant `build: .` en fallback.
  2. Évaluer la bascule vers `mysql:8.4` LTS (avec note de migration si déjà en 9.x) et épingler les images de base par digest SHA-256 (ou Renovate/Dependabot).
- **Effort :** `L`
- **Vérification :** `docker compose pull && docker compose up -d --wait` doit démarrer en < 30 s sans compilation C/C++ locale.

---

#### M-11 — Architecture monolithique (« God files »), duplication fonctionnelle et absence de tests frontend/PHP
- **Axe :** Code & Maintenabilité
- **Nature :** `[Fait constaté]`
- **Preuve :**
  - Tailles mesurées : `commands/mod.rs` (**2 893 L**), `app.css` (**2 824 L**), `docker/mod.rs` (**2 009 L**), `Backups.svelte` (**1 228 L**), `App.svelte` (**978 L**).
  - Duplications constatées :
    - Réglages de sauvegarde auto présents **à deux endroits** avec deux UX divergentes : pilules segmentées dans `Backups.svelte:734-926` vs champs numériques bruts dans `Settings.svelte:424-508`.
    - Thème sombre CSS dupliqué intégralement (`app.css:57-92` et `94-131`, puis `2756-2768`).
    - Utilitaires dupliqués : `formatSize` (`Backups.svelte:161` / `Advanced.svelte:131`), timestamp prefix (`App.svelte:382` / `Wizard.svelte:123`), `serviceLabel`/`levelLabel` (`Logs.svelte:164` / `ConsoleOutput.svelte:37`).
    - 10 familles de classes CSS mortes (0 usage dans les `.svelte`) : `.subtabs`, `.subtab`, `.banners-stack`, `.lan-box`, `.op-toast--done`, `.data-table`, `.table-wrap`, `.nav-item__dot`, `.modal-dialog--wide`, `.alert-success`.
    - Props morts dans `Dashboard.svelte:29-30` (`onOpenNetworkSettings`, `onOpenSecuritySettings`).
  - **Couverture de tests :** 0 test frontend (ni Vitest ni Playwright), 0 test unitaire PHP sur `ianseo_backup.php` (808 L de logique critique), et impossible de lancer `cargo test` sur les modules métier Rust purs (`config`, `backup`, `network`, `logs`, `errors`) sans installer GTK/WebKit2GTK à cause du crate unique lié à `tauri`.
- **Impact :** Risque élevé de régressions croisées (comme illustré par M-02 et C-01), difficulté d'onboarding et de maintenance, CSS inutilement gonflé.
- **Solution concrète :**
  1. Découper `commands/mod.rs` en sous-modules (`commands/docker.rs`, `commands/backups.rs`, `commands/settings.rs`, `commands/updater.rs`, `commands/logs.rs`, `commands/workspace.rs`) et extraire un crate workspace `ianseo-core` (sans dépendance `tauri`) testable partout via `cargo test -p ianseo-core`.
  2. Unifier les réglages de sauvegarde auto (garder la vue riche dans `Sauvegardes` et un lien ou composant partagé dans `Réglages → Sauvegarde auto`), extraire `desktop/src/lib/format.ts`, et supprimer les classes CSS mortes.
  3. Ajouter Vitest (tests unitaires sur `toasts.svelte.ts`, parsing dates/snapshots, `ConsoleOutput`) et des tests PHP unitaires (ou PHPUnit) sur `ianseo_backup.php`.
- **Effort :** `L`
- **Vérification :** `cargo test -p ianseo-core` passe sans WebKit ; `npm run test` (Vitest) passe en CI ; aucun fichier applicatif > 800 lignes.

---

#### M-12 — Exposition LAN en HTTP non chiffré sans avertissement dédié et absence de `Content-Security-Policy` Apache
- **Axe :** Sécurité (OWASP A02 Cryptographic Failures, A05 Security Misconfiguration) & UX
- **Nature :** `[Fait constaté]` + `[Risque / Hypothèse]`
- **Preuve :**
  - `Wizard.svelte:57, 606` recommande par défaut `WEB_BIND_ADDRESS=0.0.0.0` (« Partager sur le réseau local (recommandé) ») sur `http://<IP>:<PORT>/ianseo/` (en contradiction avec `README.md:83` et `.env.example:18` qui indiquent `127.0.0.1` par défaut sécurisé).
  - Les sessions arbitres, identifiants Ianseo et données personnelles d'archers (mineurs, licences, photos) circulent en HTTP clair sur le Wi-Fi du gymnase ; aucune mention dans le Wizard ni dans `Réglages → Accès réseau` ne recommande un Wi-Fi privé dédié (WPA2/WPA3) plutôt qu'un Wi-Fi public/municipal ouvert.
  - `web/ianseo.conf:11-13` n'inclut ni `Permissions-Policy` ni `Content-Security-Policy` (`frame-ancestors 'self'`).
- **Impact :** Interception de session / vol de données personnelles possible sur un Wi-Fi partagé non chiffré ou public.
- **Solution concrète :**
  1. Ajouter dans `Wizard.svelte` (étape 3) et `Settings.svelte` (Accès réseau) un encart concis : *« Utilisez un réseau Wi-Fi privé dédié à la compétition (évitez les Wi-Fi publics ouverts, car la connexion locale est en HTTP). »*
  2. Ajouter dans `web/ianseo.conf` :
     ```apache
     Header always set Permissions-Policy "geolocation=(), microphone=(), camera=(self)"
     Header always set Content-Security-Policy "frame-ancestors 'self'"
     ```
     (compatibilité préservée avec Ianseo et le module `OCR` qui utilise la caméra).
- **Effort :** `S`
- **Vérification :** `curl -sI http://localhost/ianseo/` retourne `Permissions-Policy` et `Content-Security-Policy: frame-ancestors 'self'`.

---

### MOYEN

#### N-01 — Surcouche sombre Apache (`web/overlay/overlay.css:94-98`) casse `position: fixed` à cause de `filter` sur `<html>`
- **Axe :** UI / UX (Stack Web Ianseo)
- **Nature :** `[Fait constaté]` (spécification CSS Filter Effects)
- **Preuve :** `web/overlay/overlay.css:94-98` applique `filter: invert(0.9) hue-rotate(180deg);` sur `html[data-ianseo-theme="dark"]`, tandis que `#ianseo-overlay-toggle` (`lines 66-70`) utilise `position: fixed; right: 14px; bottom: 14px;`.
- **Impact :** D'après la spec CSS, un `filter` non-`none` sur un ancêtre crée un nouveau *containing block* pour tous les descendants `position: fixed`. En mode sombre Ianseo, le bouton flottant « Thème clair » (et tout élément fixe d'Ianseo) ne reste plus collé à l'écran lors du défilement mais se positionne par rapport au bas de l'élément `<html>`.
- **Solution concrète :** En mode sombre, appliquer `min-height: 100vh` et placer `filter` sur `body > :not(#ianseo-overlay-toggle)` (ou utiliser un pseudo-élément `mix-blend-mode: difference` en overlay fixe `pointer-events: none`) afin que `#ianseo-overlay-toggle` et les éléments fixes restent ancrés au viewport.
- **Effort :** `S`
- **Vérification :** Sur une page longue Ianseo en mode sombre, scroller vers le bas et vérifier que `#ianseo-overlay-toggle` reste visible en bas à droite du viewport.

---

#### N-02 — Lecture intégrale en RAM des fichiers `.sql` et `.ianseo` pour ne vérifier que quelques octets
- **Axe :** Performance
- **Nature :** `[Fait constaté]`
- **Preuve :**
  - `desktop/src-tauri/src/backup/mod.rs:462-464` (`validate_sql_restore_file`) : appelle `fs::read(path)` (tout le fichier SQL en mémoire) pour n'examiner que les 4 096 premiers octets.
  - `desktop/src-tauri/src/backup/mod.rs:256-263` (`validate_ianseo_archive`) : appelle `fs::read(path)` (toute l'archive `.ianseo` avec photos) pour ne vérifier que `bytes[0]` et `bytes[1]` (en-tête zlib 2 octets).
- **Impact :** Pic mémoire inutile et gel temporaire sur un dump SQL de 200+ Mo ou une grosse archive `.ianseo` avec photos haute résolution.
- **Solution concrète :** Utiliser `std::fs::File::open(path)` + `Read::take(4096)` (et `take(4)` pour `.ianseo`) au lieu de `fs::read(path)`.
- **Effort :** `S`
- **Vérification :** Tests unitaires existants `validates_sql_restore_files` et `stage_restore_and_archive_work_and_block_traversal` + test sur fichier synthétique volumineux (RAM constante).

---

#### N-03 — `Logs.svelte` : copies de tableau et `scrollTop` sur chaque ligne reçue (layout thrashing)
- **Axe :** Performance
- **Nature :** `[Fait constaté]`
- **Preuve :** `desktop/src/components/Logs.svelte:100-104` : à chaque événement `onLogEntry`, réalloue `entries = [...entries, entry]` (jusqu'à 5 000 éléments) et appelle `scrollToBottom()` (`await tick()` → `viewportEl.scrollTop = viewportEl.scrollHeight`).
- **Impact :** Lors du `--tail 300` initial ou d'un démarrage verbeux (`web_prep.sh`), 300 mises à jour DOM/layout successives en quelques millisecondes provoquent des saccades perceptibles.
- **Solution concrète :** Regrouper les entrées entrantes dans une file locale vidée par `requestAnimationFrame` (ou toutes les 100 ms) afin d'effectuer 1 seule mise à jour Svelte + 1 seul scroll par frame.
- **Effort :** `S`
- **Vérification :** Émettre 500 événements `log-entry` en rafale et mesurer le temps de rendu (< 50 ms, <= 5 repaints).

---

#### N-04 — Erreurs avalées silencieusement (`catch {}`) et promesses non interceptées dans le frontend
- **Axe :** Code / UX (Heuristique de Nielsen #9 : aide au diagnostic d'erreurs)
- **Nature :** `[Fait constaté]`
- **Preuve :**
  - `desktop/src/App.svelte:265-268` : `applyReadyUpdateNow()` avale l'erreur de `applyDownloadedAppUpdate()` et ferme le toast (`updateDismissed = true`) sans informer l'utilisateur que la mise à jour a échoué.
  - `desktop/src/App.svelte:277-279` : `handleConfirmClose()` avale toute erreur silencieusement.
  - `desktop/src/components/Settings.svelte:181, 188`, `Wizard.svelte:226, 258`, `Dashboard.svelte:205, 296`, `Backups.svelte:708` : appels async (`openExternalUrl`, `openLocalFolder`, `generatePasswords`, `inspectWorkspaceDir`) sans `try/catch` (notamment `openExternalUrl` sur Linux/WSL sans navigateur par défaut).
- **Impact :** Si une action échoue (ex. gestionnaire de fichiers indisponible, échec d'installation de mise à jour), rien ne se passe à l'écran : l'utilisateur pense que le bouton est cassé.
- **Solution concrète :** Afficher un `pushToast({ tone: "warning", ... })` ou renseigner `error = normalizeAppError(e)` sur chaque `catch`, et encapsuler `openExternalUrl`/`openLocalFolder` dans un helper avec feedback toast en cas d'échec.
- **Effort :** `S`
- **Vérification :** Simuler un rejet IPC sur `apply_downloaded_app_update` et `open_workspace_folder` : un toast d'avertissement explicite doit apparaître.

---

#### N-05 — Chevauchements UI & incohérences visuelles constatées en captures
- **Axe :** UI / UX
- **Nature :** `[Fait constaté]`
- **Preuve :**
  1. **Infobulles du pied de sidebar masquant « Activité » (`step_22.png`) :** `.theme-popup` (`App.svelte:583, 616`, `app.css:470-488`) s'ouvre au-dessus (`bottom: calc(100% + 8px)`) directement par-dessus le bouton « Activité ».
  2. **Logo sur fond blanc brut en mode sombre (`step_22.png`) :** `.sidebar__logo-frame` (`app.css:238-245`) impose `background: #ffffff`, créant un bloc blanc très contrasté sur la sidebar sombre `#182028`.
  3. **Double barre d'actions dans Base de données (`step_38.png`) :** lorsque le panneau « Changement sécurisé des mots de passe MySQL » est ouvert pendant que d'autres réglages sont modifiés, deux barres d'actions concurrentes s'affichent (« Appliquer les nouveaux mots de passe » + « Enregistrer et appliquer » sticky), et le bouton « Annuler » interne utilise `.btn-link` au lieu de `.btn-secondary`.
  4. **Barre sticky permanente sur Modules tiers (`step_34.png`, `step_36.png`) :** `.settings-footer` (`Settings.svelte:743`, `app.css:1636-1645`) reste sticky même quand rien n'est modifié (`!isDirty`), masquant le bas des cartes modules (`Poules & commentateur`, `Passerelle FFTA`), tandis que le badge « Non enregistré » reste en haut hors écran après défilement.
  5. **Tablist étirée dans Centre d'activité complet (`step_48.png`) :** `.filter-group` dans `.activity-inspector__filters` (`display: flex; flex-direction: column` sans `align-self: flex-start`) s'étire sur 100 % de la largeur avec un grand vide blanc à droite du bouton « Infos ».
  6. **Débordement vertical de la sidebar (`step_46.png`) :** ouvrir simultanément « Réglages » et « Avancé » à `1080×760` provoque un scroll dans `.nav-rail` qui masque « Accueil » et « Sauvegardes » en haut sans indicateur visuel fort.
- **Impact :** Frictions visuelles, ambiguïté sur quel bouton enregistrer, et finition inégale en mode sombre.
- **Solution concrète :**
  1. Ouvrir `.theme-popup` à droite du bouton (`left: calc(100% + 8px); bottom: 0`) ou vers le haut avec décalage au-dessus d'Activité.
  2. Adapter `.sidebar__logo-frame` en mode sombre (`background: rgba(255, 255, 255, 0.92); padding: 4px 10px` ou variante SVG transparente avec contours clairs).
  3. N'afficher `.settings-footer` en `position: sticky` que lorsque `isDirty` est vrai (ou y déplacer le badge « Modifications non enregistrées ») ; masquer le footer global ou fermer le panneau de rotation quand il est actif, et styler « Annuler » avec `btn btn-secondary`.
  4. Ajouter `align-self: flex-start` sur `.activity-inspector__filters .filter-group`.
  5. Accorder les deux menus dépliables de la sidebar (ouvrir `Réglages` replie `Avancé`, et inversement) pour éviter le débordement vertical à `760 px`.
- **Effort :** `S`
- **Vérification :** Captures avant/après à `1080×760` en Clair et Sombre sur Accueil, Modules tiers, Base de données et Centre d'activité.

---

#### N-06 — `parse_ianseo_backup_status` fragile face aux codes de compétition contenant des espaces + condition de course `apply_port_fix` / `restore_env_backup`
- **Axe :** Code / Fiabilité
- **Nature :** `[Fait constaté]`
- **Preuve :**
  - `desktop/src-tauri/src/backup/mod.rs:106-117` découpe la sortie tabulaire de `ianseo-backup status` avec `trimmed.split_whitespace()`. Si un code compétition (`ToCode`) ou un nom de fichier contient un espace, toutes les colonnes se décalent et l'état/taille sont corrompus.
  - `desktop/src-tauri/src/commands/mod.rs:645-655` (`apply_port_fix`) modifie `.env` **avant** d'acquérir `operation_lock` (via `start_stack`), et `restore_env_backup` (`659-674`) n'acquiert pas `operation_lock` du tout.
  - `desktop/src-tauri/src/commands/mod.rs:371, 397` (`setup_new_workspace` / `adopt_workspace`) réinitialise silencieusement `prefs.stop_docker_on_exit = false`.
- **Impact :** Comportement dégradé sur des noms de fichiers `.ianseo` importés contenant des espaces ; risque de concurrence sur `.env` lors d'actions rapides.
- **Solution concrète :**
  1. Ajouter un drapeau `--json` à `web/ianseo_backup.php status` et parser du JSON structuré côté Rust (avec fallback texte pour rétrocompatibilité des anciennes images).
  2. Acquérir `operation_lock` dans `restore_env_backup` et avant l'écriture `.env` dans `apply_port_fix`.
- **Effort :** `M`
- **Vérification :** Test unitaire Rust avec un code/fichier contenant un espace ; test de concurrence sur `restore_env_backup`.

---

#### N-07 — `IANSEO_UI_OVERLAY` absent de `EnvSettings` (impossible à piloter depuis l'application de bureau)
- **Axe :** Code / UX (Parité CLI ↔ Desktop)
- **Nature :** `[Fait constaté]`
- **Preuve :** `docker-compose.yml:26`, `.env.example:130`, `README.md:129`, `web/web_prep.sh:66` exposent `IANSEO_UI_OVERLAY=1|0`, mais `EnvSettings` (`desktop/src-tauri/src/config/mod.rs:172-205` et `desktop/src/lib/types.ts:60-85`) ne l'inclut pas.
- **Impact :** Un utilisateur de l'application de bureau qui souhaite désactiver la surcouche visuelle Apache (par ex. en cas d'incompatibilité sur un écran spécifique d'Ianseo) est obligé d'éditer `.env` à la main.
- **Solution concrète :** Ajouter `ianseo_ui_overlay: bool` (défaut `true`) à `EnvSettings`, `to_kv_pairs`, `redacted_summary`, `types.ts`, et un interrupteur dans `Réglages → Accès réseau` ou `Avancé → Paramètres système`.
- **Effort :** `S`
- **Vérification :** Modifier le réglage dans l'UI, vérifier `IANSEO_UI_OVERLAY=0` dans `.env` et l'absence d'injection `/ianseo-overlay/overlay.css`.

---

### MINEUR

#### m-01 — Incohérences de micro-copie et d'unités (`KB` vs `Ko`, libellés)
- **Axe :** UX / UI
- **Nature :** `[Fait constaté]`
- **Preuve :**
  - Capture `step_26.png` (`Backups.svelte:330` vs `163`) : les tailles issues de `ianseo_backup.php:803` s'affichent en anglais (`88.0 KB`, `142.5 KB`) juste au-dessus des tailles calculées côté frontend en français (`142.5 Ko`).
  - `Wizard.svelte:689` parle de *« l’onglet Mises à jour »* (pluriel) alors que la sidebar affiche *« Mise à jour »* (singulier, `App.svelte:46`).
  - Les boutons d'enregistrement diffèrent entre `Settings.svelte:745-755` (*« Annuler les modifications »* / *« Enregistrer uniquement »*) et `Advanced.svelte:560-570` (*« Annuler »* / *« Enregistrer »*).
  - Sur `Accueil` (`step_18.png`), le bouton icône « Actualiser » est `.icon-btn--ghost` (sans bordure), contrairement à ses voisins « Redémarrer » et « Arrêter » ; la miniature QR n'a pas de légende visible (« Wi-Fi / Agrandir ») ; sur `ActivityCenter.svelte:233`, `aria-label="Ouvrir le centre d’activité"` masque le compteur non-lu (« 1 ») aux lecteurs d'écran.
- **Impact :** Incohérence visuelle mineure et moindre découvrabilité du clic sur le QR code.
- **Solution concrète :** Formater systématiquement les tailles en français (`Ko`/`Mo`, en remplaçant `KB` → `Ko` ou en utilisant `localFile.sizeBytes` en priorité), harmoniser les libellés et ajouter une courte légende sous le QR code + inclure le compteur non-lu dans l'`aria-label` d'Activité.
- **Effort :** `S`
- **Vérification :** Relecture visuelle sur `Accueil` et `Sauvegardes` : 100 % des tailles en `Ko`/`Mo`.

---

#### m-02 — Requête `GET /favicon.ico` en 404 dans `desktop/index.html`
- **Axe :** Performance / Propreté console
- **Nature :** `[Fait constaté]`
- **Preuve :** Erreur console observée lors de l'audit navigateur : `Failed to load resource: the server responded with a status of 404 (Not Found) — /favicon.ico` ; `desktop/index.html:1-13` ne définit aucun `<link rel="icon">`.
- **Impact :** Erreur réseau 404 systématique en mode dev / preview navigateur.
- **Solution concrète :** Ajouter `<link rel="icon" type="image/svg+xml" href="/src/assets/logo.svg" />` (ou icône dans `desktop/public/favicon.png`) dans `desktop/index.html`.
- **Effort :** `S`
- **Vérification :** 0 erreur console réseau au chargement de l'app.

---

#### m-03 — `logo.svg` dupliqué et lourd (`30 Ko`) + chargement non différé de la librairie `qrcode`
- **Axe :** Performance
- **Nature :** `[Fait constaté]`
- **Preuve :** `assets/logo.svg` (`29 Ko`) et `desktop/src/assets/logo.svg` (`30 Ko`) sont dupliqués ; `desktop/dist/assets/index-*.js` (`255,21 kB`) inclut `qrcode` en bundle synchrone initial même pendant le `Wizard` où aucun QR code n'est affiché.
- **Impact :** Faible en application de bureau locale, mais améliorable facilement.
- **Solution concrète :** Optimiser le SVG (`svgo`) et charger `qrcode` dynamiquement (`const QRCode = await import("qrcode")`) uniquement lorsque `exposedOnLan && selectedLan` est vrai.
- **Effort :** `S`
- **Vérification :** `npm run build` montre un chunk séparé pour `qrcode` et un SVG allégé.

---

#### m-04 — Épinglage des GitHub Actions par SHA et version `actions/checkout`
- **Axe :** Sécurité CI/CD
- **Nature :** `[Fait constaté]`
- **Preuve :** `.github/workflows/ci.yml:13, 22` et `.github/workflows/release-desktop.yml:40, 104` utilisent des tags mutables (`tauri-apps/tauri-action@v0`, `hadolint/hadolint-action@v3.1.0`, `dtolnay/rust-toolchain@stable`).
- **Impact :** Exposition classique aux attaques de type *tag hijacking* sur le workflow de release qui manipule `TAURI_SIGNING_PRIVATE_KEY` et `GITHUB_TOKEN` (`contents: write`).
- **Solution concrète :** Épingler les actions tierces (en priorité `release-desktop.yml`) sur des SHA de commits complets avec commentaire de version.
- **Effort :** `S`
- **Vérification :** Relecture de `.github/workflows/release-desktop.yml` : 0 action tierce sur tag flottant.

---

## 4. Gains rapides (*Quick Wins* — effort `S`, fort impact)

1. **Corriger la purge RGPD `backups/history/` (`C-01`)** — 10 lignes dans `backup/mod.rs` + 1 test. Élimine immédiatement le principal risque légal/RGPD.
2. **Débloquer la mise à jour auto de l'app bureau (`M-01`)** — 2 lignes (`App.svelte:304`, `AppUpdate.svelte:81`). Rétablit les mises à jour de sécurité pour tous les utilisateurs en mode hors-ligne.
3. **Corriger les noms d'opérations dans `commands/mod.rs` / `state.rs` (`M-02`)** — 4 constantes ou un `enum OperationKind`. Supprime les faux états « Préparation d'Ianseo… ».
4. **Corriger cibles `< 24px` + contrastes `:hover` en mode sombre (`M-06`)** — ~15 lignes CSS dans `app.css`. Gain immédiat WCAG 2.2 AA.
5. **Restreindre `IANSEO_URL` à localhost et échapper `curl --config` (`C-02`)** — ~15 lignes (`config/mod.rs`, `web_prep.sh`).
6. **Ajouter `security_opt: [no-new-privileges:true]` au service `web` et `max_length` sur `gzuncompress()` (`C-03`)** — 5 lignes (`docker-compose.yml`, `ianseo_backup.php`).
7. **Lire uniquement l'en-tête (`take(4)` / `take(4096)`) dans `validate_ianseo_archive` et `validate_sql_restore_file` (`N-02`)** — 10 lignes (`backup/mod.rs`).
8. **Repositionner `InfoTip` dans le viewport + `align-self: flex-start` dans ActivityCenter + harmoniser `KB → Ko` (`M-08`, `N-05`, `m-01`)** — correction visuelle immédiate sur `680×580` et `Sauvegardes`.

---

## 5. Plan d'action priorisé

### Phase 1 — Urgent (Sécurité, RGPD, fiabilité critique — 1 à 2 jours)
- [ ] **C-01** : Inclure `backups/history/` dans `purge_archived_and_safety_dumps()` + test unitaire.
- [ ] **C-02** : Verrouiller `IANSEO_URL` sur `localhost`/`127.0.0.1`, échapper la config `curl`, et avertir/encadrer l'absence de SHA-256 pour Ianseo ≠ `20250210` (et nettoyer `ianseo_zip_sha256` dans `reinstall_ianseo_version`).
- [ ] **C-03** : Ajouter `no-new-privileges:true` sur le service `web` (`docker-compose.yml`), borner `gzuncompress()` contre les zip-bombs (`ianseo_backup.php`), et étudier l'exécution de `tour_import()` en `www-data`.
- [ ] **M-01** : Découpler la vérification de mise à jour de l'app de bureau du réglage `ianseoAutoUpdate`.
- [ ] **M-02** : Introduire un `enum OperationKind` partagé entre `state.rs` et `commands/mod.rs`.
- [ ] **C-04** : Implémenter le focus initial, le focus trap et la restauration du focus (ou `<dialog>` natif) sur les 3 modales (`QR`, `Centre d'activité complet`, `Fermeture`).

### Phase 2 — Important (Accessibilité AA, performance terrain, sécurité avancée — 3 à 5 jours)
- [ ] **M-06 & M-07** : Mettre en conformité WCAG 2.2 AA : cibles `>= 24×24 px`, contrastes `:hover` sombre `>= 4,5:1`, navigation flèches sur `radiogroup`, `role="group"`+`aria-pressed` sur les filtres, `aria-describedby` sur `InfoTip`, hiérarchie `h1→h2→h3` stricte et `aria-current="step"`.
- [ ] **M-08 & N-05** : Corriger le responsive à `680×580` (InfoTip auto-positionné, en-tête compact) et `390×844` (filtres `Sauvegardes`), l'alignement des popups footer, le mode sombre du logo, la double barre dans Base de données et le sticky footer sur Modules tiers.
- [ ] **M-03 & M-04** : Optimiser le polling (`build_dashboard_snapshot` avec cache statique + `tokio::join!` + 1 seule lecture `.env`) et éviter `export_tournament()` complet dans `ianseo-backup status`.
- [ ] **M-05 & M-09** : Retirer les mots de passe en clair de `DashboardSnapshot` (chargement à la demande), remplacer `{@html qrSvg}` par `<img>`, confiner/valider les chemins IPC d'export/import, écrire les diagnostics en `0600`.
- [ ] **M-12 & N-01** : Ajouter l'avertissement Wi-Fi privé (HTTP LAN), `Permissions-Policy` + `frame-ancestors` dans `web/ianseo.conf`, et corriger `filter` sur `html` dans `web/overlay/overlay.css`.
- [ ] **N-02, N-03, N-04** : Lecture partielle (`take`) pour validations `.sql`/`.ianseo`, batching `rAF` dans `Logs.svelte`, et gestion visible des erreurs dans tous les appels async frontend.

### Phase 3 — Amélioration & Industrialisation (Dette technique, tests, supply-chain — 1 à 2 semaines)
- [ ] **M-10** : Publier une image Docker multi-arch préconstruite sur GHCR et évaluer la bascule vers `mysql:8.4` LTS + épinglage digest.
- [ ] **M-11** : Découper `commands/mod.rs` et `docker/mod.rs`, extraire un crate métier `ianseo-core` testable sans WebKit, supprimer les classes CSS mortes et factoriser les tokens sombres, unifier les réglages de sauvegarde auto, ajouter Vitest + tests PHP sur `ianseo_backup.php`.
- [ ] **N-06 & N-07** : Ajouter `--json` à `ianseo-backup status`, sécuriser les verrous sur `apply_port_fix`/`restore_env_backup`, exposer `IANSEO_UI_OVERLAY` dans l'UI.
- [ ] **m-01 à m-04** : Harmoniser `Ko`/micro-copie, ajouter un favicon, lazy-loader `qrcode`, épingler les GitHub Actions de `release-desktop.yml` par SHA.

---

*Aucun fichier source de l'application n'a été modifié durant cet audit. Ce plan attend votre validation avant toute intervention sur le code.*
