use rand::rngs::OsRng;
use rand::seq::SliceRandom;
use rand::Rng;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::net::IpAddr;
use std::path::{Path, PathBuf};

/// Default length for generated MySQL passwords (~145 bits of entropy with SAFE_ALPHABET).
pub const DEFAULT_PASSWORD_LEN: usize = 24;

/// Characters guaranteed safe across `.env`, Docker Compose variable interpolation
/// (no `$`), POSIX shells, PHP `var_export`, and MySQL statements.
const UPPER: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ";
const LOWER: &[u8] = b"abcdefghijklmnopqrstuvwxyz";
const DIGITS: &[u8] = b"0123456789";
const SYMBOLS: &[u8] = b"-_.@+";
const SAFE_ALPHABET: &[u8] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_.@+";

const FORBIDDEN_ENV_CHARS: &[char] = &['$', '\'', '"', '\\', '`', '#', ';', '\n', '\r', ' ', '\t'];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CustomModuleInfo {
    pub id: String,
    pub label: String,
    pub description: String,
    pub readme_url: String,
}

/// Complete catalog of Steph-Krs/IanseoModules matching `.env.example`.
pub fn custom_modules_catalog() -> Vec<CustomModuleInfo> {
    let entries: &[(&str, &str, &str, &str)] = &[
        (
            "AUTH",
            "Authentification & inscriptions",
            "Multi-comptes, inscriptions en ligne et gestion sur place",
            "https://github.com/Steph-Krs/IanseoModules/blob/main/AUTH/README_AUTH_FR.md",
        ),
        (
            "AUTO_SEND",
            "Envoi automatique",
            "Envoi automatique des résultats et gestion planifiée ISK-NG",
            "https://github.com/Steph-Krs/IanseoModules/blob/main/AUTO_SEND/README_AUTO_SEND_FR.md",
        ),
        (
            "CONTROLE_TXT",
            "Contrôle du TXT (FFTA)",
            "Vérification du fichier de résultats FFTA avant dépôt",
            "https://github.com/Steph-Krs/IanseoModules/blob/main/CONTROLE_TXT/README_CONTROLE_TXT_FR.md",
        ),
        (
            "EXPORT_LISTE",
            "Export liste participants",
            "Export CSV des participants enrichi (agrément et club)",
            "https://github.com/Steph-Krs/IanseoModules/blob/main/EXPORT_LISTE/README_EXPORT_LISTE.md",
        ),
        (
            "GFX",
            "Habillage vidéo",
            "Régie et habillage live à l’écran des finales filmées (OBS, vMix, CasparCG)",
            "https://github.com/Steph-Krs/IanseoModules/blob/main/GFX/README_GFX_FR.md",
        ),
        (
            "GUIDE",
            "Guide interactif",
            "Aide et guide pas-à-pas intégré sur toutes les pages d’Ianseo",
            "https://github.com/Steph-Krs/IanseoModules/blob/main/GUIDE/README_GUIDE_FR.md",
        ),
        (
            "LITE_MONITOR",
            "Moniteur ISK Lite",
            "Écrans Résultats et Contrôle du terrain pour les compétitions ISK Lite",
            "https://github.com/Steph-Krs/IanseoModules/blob/main/LITE_MONITOR/README_LITE_MONITOR_FR.md",
        ),
        (
            "OCR",
            "Lecture feuilles de marque (OCR)",
            "Reconnaissance par caméra des feuilles de marque imprimées",
            "https://github.com/Steph-Krs/IanseoModules/blob/main/OCR/README_OCR_FR.md",
        ),
        (
            "POULES",
            "Poules & commentateur",
            "Enjeux live, classements temps réel et vue commentateur Round Robin",
            "https://github.com/Steph-Krs/IanseoModules/blob/main/POULES/README_POULES_FR.md",
        ),
        (
            "PRONO",
            "Pronostics en direct",
            "Animation de pronostics à points volée par volée pendant la compétition",
            "https://github.com/Steph-Krs/IanseoModules/blob/main/PRONO/README_PRONO.md",
        ),
        (
            "REPARTITION_EPREUVES",
            "Répartition des épreuves",
            "Attribution des cibles en masse pour les grandes compétitions",
            "https://github.com/Steph-Krs/IanseoModules/blob/main/REPARTITION_EPREUVES/README_REPARTITION_EPREUVES.md",
        ),
        (
            "SCORECARD_SPLITTER",
            "Découpage feuilles de marque",
            "Feuilles de marque regroupées en PDF par club ou par archer",
            "https://github.com/Steph-Krs/IanseoModules/blob/main/SCORECARD_SPLITTER/README_SCORECARD_SPLITTER_FR.md",
        ),
        (
            "SELEC",
            "Sélection Équipe de France",
            "Calcul des classements d’une épreuve de sélection nationale",
            "https://github.com/Steph-Krs/IanseoModules/blob/main/SELEC/README_SELEC.md",
        ),
        (
            "SYNCHRO_FFTA",
            "Passerelle FFTA",
            "Synchronisation et dépôt de résultats avec l’extranet FFTA",
            "https://github.com/Steph-Krs/IanseoModules/blob/main/SYNCHRO_FFTA/README_SYNCHRO_FFTA.md",
        ),
        (
            "THEME",
            "Thème & mode sombre",
            "Mode sombre et palettes de couleurs pour l’interface Ianseo",
            "https://github.com/Steph-Krs/IanseoModules/blob/main/THEME/README_THEME_FR.md",
        ),
        (
            "TIRAGE",
            "Tirage au sort en direct",
            "Écran public animé, régie et vue commentateurs pour tirage au sort",
            "https://github.com/Steph-Krs/IanseoModules/blob/main/TIRAGE/README_TIRAGE_FR.md",
        ),
        (
            "TNM",
            "Trophée National des Mixtes",
            "Spécificités et gestion du Trophée National des Mixtes",
            "https://github.com/Steph-Krs/IanseoModules/blob/main/TNM/README_TNM.md",
        ),
        (
            "TRAINING",
            "Entraînement",
            "Création rapide d’entraînements, duels simulés et suivi des archers",
            "https://github.com/Steph-Krs/IanseoModules/blob/main/TRAINING/README_TRAINING_FR.md",
        ),
    ];

    entries
        .iter()
        .map(|(id, label, desc, url)| CustomModuleInfo {
            id: (*id).to_string(),
            label: (*label).to_string(),
            description: (*desc).to_string(),
            readme_url: (*url).to_string(),
        })
        .collect()
}

/// Sentinel returned to the frontend in `DashboardSnapshot.settings` instead of cleartext secrets.
pub const MASKED_SECRET: &str = "__IANSEO_SECRET_MASKED__";

fn default_db_host() -> String {
    "db".to_string()
}

fn default_true() -> bool {
    true
}

fn default_ianseo_url() -> String {
    "http://localhost/ianseo/Update/index-action.php".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct EnvSettings {
    pub ianseo_version: String,
    #[serde(default)]
    pub ianseo_zip_sha256: String,
    pub web_port: u16,
    pub web_bind_address: String,
    pub mysql_database: String,
    pub mysql_user: String,
    pub mysql_password: String,
    pub mysql_root_password: String,
    #[serde(default = "default_db_host")]
    pub db_host: String,
    #[serde(default = "default_true")]
    pub mysql_ssl_skip: bool,
    pub ianseo_auto_update: bool,
    #[serde(default = "default_ianseo_url")]
    pub ianseo_url: String,
    #[serde(default)]
    pub ianseo_update_user: String,
    #[serde(default)]
    pub ianseo_update_pass: String,
    #[serde(default)]
    pub ianseo_update_force: bool,
    pub ianseo_modules: String,
    pub ianseo_modules_lang: String,
    #[serde(default = "default_true")]
    pub ianseo_ui_overlay: bool,
    pub ianseo_backup_enabled: bool,
    pub ianseo_backup_dir: String,
    pub ianseo_backup_interval: u64,
    #[serde(default = "default_true")]
    pub ianseo_backup_pictures: bool,
    pub ianseo_backup_keep: u32,
    pub ianseo_auto_import: bool,
    pub ianseo_import_overwrite: bool,
}

impl Default for EnvSettings {
    fn default() -> Self {
        Self {
            ianseo_version: "20250210".to_string(),
            ianseo_zip_sha256: String::new(),
            web_port: 80,
            web_bind_address: "127.0.0.1".to_string(),
            mysql_database: "ianseo".to_string(),
            mysql_user: "ianseo".to_string(),
            mysql_password: "ianseo".to_string(),
            mysql_root_password: "ianseo_root".to_string(),
            db_host: default_db_host(),
            mysql_ssl_skip: true,
            ianseo_auto_update: false,
            ianseo_url: default_ianseo_url(),
            ianseo_update_user: String::new(),
            ianseo_update_pass: String::new(),
            ianseo_update_force: false,
            ianseo_modules: "none".to_string(),
            ianseo_modules_lang: "fr".to_string(),
            ianseo_ui_overlay: true,
            ianseo_backup_enabled: true,
            ianseo_backup_dir: "./backups".to_string(),
            ianseo_backup_interval: 300,
            ianseo_backup_pictures: true,
            ianseo_backup_keep: 10,
            ianseo_auto_import: true,
            ianseo_import_overwrite: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SecurityWarnings {
    pub uses_default_mysql_password: bool,
    pub uses_default_root_password: bool,
    pub exposed_on_lan: bool,
    pub high_risk: bool,
}

impl EnvSettings {
    pub fn security_warnings(&self) -> SecurityWarnings {
        let uses_default_mysql_password = self.mysql_password == "ianseo";
        let uses_default_root_password = self.mysql_root_password == "ianseo_root";
        let exposed_on_lan = self.web_bind_address != "127.0.0.1" && self.web_bind_address != "::1";
        let high_risk = exposed_on_lan && (uses_default_mysql_password || uses_default_root_password);
        SecurityWarnings {
            uses_default_mysql_password,
            uses_default_root_password,
            exposed_on_lan,
            high_risk,
        }
    }

    /// Return a copy whose non-empty secret fields are replaced with `MASKED_SECRET`
    /// so routine dashboard snapshots never transmit cleartext passwords into the webview.
    pub fn with_redacted_secrets(&self) -> Self {
        let mut copy = self.clone();
        if !copy.mysql_password.is_empty() {
            copy.mysql_password = MASKED_SECRET.to_string();
        }
        if !copy.mysql_root_password.is_empty() {
            copy.mysql_root_password = MASKED_SECRET.to_string();
        }
        if !copy.ianseo_update_pass.is_empty() {
            copy.ianseo_update_pass = MASKED_SECRET.to_string();
        }
        copy
    }

    /// Restore real secrets from `current` whenever a redacted sentinel is submitted back.
    pub fn resolve_masked_secrets(&mut self, current: &Self) {
        if self.mysql_password == MASKED_SECRET {
            self.mysql_password = current.mysql_password.clone();
        }
        if self.mysql_root_password == MASKED_SECRET {
            self.mysql_root_password = current.mysql_root_password.clone();
        }
        if self.ianseo_update_pass == MASKED_SECRET {
            self.ianseo_update_pass = current.ianseo_update_pass.clone();
        }
    }

    pub fn mysql_credentials_differ(&self, other: &Self) -> bool {
        self.mysql_database != other.mysql_database
            || self.mysql_user != other.mysql_user
            || self.mysql_password != other.mysql_password
            || self.mysql_root_password != other.mysql_root_password
            || self.db_host != other.db_host
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.ianseo_version.len() != 8 || !self.ianseo_version.chars().all(|c| c.is_ascii_digit())
        {
            return Err(
                "La version d'Ianseo doit être au format AAAAMMJJ (8 chiffres, ex. 20250210)."
                    .to_string(),
            );
        }
        let sha = self.ianseo_zip_sha256.trim();
        if !sha.is_empty() && (sha.len() != 64 || !sha.chars().all(|c| c.is_ascii_hexdigit())) {
            return Err(
                "L'empreinte SHA-256 doit être vide ou contenir exactement 64 caractères hexadécimaux."
                    .to_string(),
            );
        }
        if self.web_port == 0 {
            return Err("Le port web doit être compris entre 1 et 65535.".to_string());
        }
        if self.web_bind_address.parse::<IpAddr>().is_err() {
            return Err(
                "L'adresse d'écoute réseau doit être une adresse IP valide (0.0.0.0 ou 127.0.0.1)."
                    .to_string(),
            );
        }
        validate_identifier("Le nom de la base de données", &self.mysql_database)?;
        validate_identifier("Le nom d'utilisateur MySQL", &self.mysql_user)?;
        validate_identifier("L'hôte de la base de données", &self.db_host)?;
        validate_password_value("Le mot de passe applicatif MySQL", &self.mysql_password)?;
        validate_password_value("Le mot de passe administrateur MySQL", &self.mysql_root_password)?;
        if !self.ianseo_update_pass.is_empty() {
            validate_password_value(
                "Le mot de passe développeur Ianseo",
                &self.ianseo_update_pass,
            )?;
        }
        if self.ianseo_modules_lang != "fr" && self.ianseo_modules_lang != "en" {
            return Err("La langue des modules complémentaires doit être « fr » ou « en ».".to_string());
        }
        let modules_valid = !self.ianseo_modules.trim().is_empty()
            && self.ianseo_modules.split(',').all(|part| {
                !part.is_empty() && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            });
        if !modules_valid {
            return Err(
                "La sélection de modules complémentaires est invalide (utilisez none, all ou des identifiants séparés par des virgules)."
                    .to_string(),
            );
        }
        if self.ianseo_backup_dir.trim().is_empty() {
            return Err("Le dossier de sauvegarde ne peut pas être vide.".to_string());
        }
        validate_internal_ianseo_url(&self.ianseo_url)?;
        Ok(())
    }

    pub fn to_kv_pairs(&self) -> Vec<(&'static str, String)> {
        vec![
            ("IANSEO_VERSION", self.ianseo_version.clone()),
            ("WEB_PORT", self.web_port.to_string()),
            ("WEB_BIND_ADDRESS", self.web_bind_address.clone()),
            ("MYSQL_DATABASE", self.mysql_database.clone()),
            ("MYSQL_USER", self.mysql_user.clone()),
            ("MYSQL_PASSWORD", self.mysql_password.clone()),
            ("MYSQL_ROOT_PASSWORD", self.mysql_root_password.clone()),
            ("DB_HOST", self.db_host.clone()),
            (
                "MYSQL_SSL_SKIP",
                if self.mysql_ssl_skip { "1" } else { "0" }.to_string(),
            ),
            (
                "IANSEO_AUTO_UPDATE",
                if self.ianseo_auto_update { "1" } else { "0" }.to_string(),
            ),
            ("IANSEO_URL", self.ianseo_url.clone()),
            (
                "IANSEO_UPDATE_FORCE",
                if self.ianseo_update_force { "1" } else { "0" }.to_string(),
            ),
            ("IANSEO_MODULES", self.ianseo_modules.clone()),
            ("IANSEO_MODULES_LANG", self.ianseo_modules_lang.clone()),
            (
                "IANSEO_UI_OVERLAY",
                if self.ianseo_ui_overlay { "1" } else { "0" }.to_string(),
            ),
            (
                "IANSEO_BACKUP_ENABLED",
                if self.ianseo_backup_enabled { "1" } else { "0" }.to_string(),
            ),
            ("IANSEO_BACKUP_DIR", self.ianseo_backup_dir.clone()),
            (
                "IANSEO_BACKUP_INTERVAL",
                self.ianseo_backup_interval.to_string(),
            ),
            (
                "IANSEO_BACKUP_PICTURES",
                if self.ianseo_backup_pictures { "1" } else { "0" }.to_string(),
            ),
            ("IANSEO_BACKUP_KEEP", self.ianseo_backup_keep.to_string()),
            (
                "IANSEO_AUTO_IMPORT",
                if self.ianseo_auto_import { "1" } else { "0" }.to_string(),
            ),
            (
                "IANSEO_IMPORT_OVERWRITE",
                if self.ianseo_import_overwrite {
                    "1"
                } else {
                    "0"
                }
                .to_string(),
            ),
        ]
    }

    pub fn optional_kv_pairs(&self) -> Vec<(&'static str, String)> {
        vec![
            ("IANSEO_ZIP_SHA256", self.ianseo_zip_sha256.trim().to_string()),
            ("IANSEO_UPDATE_USER", self.ianseo_update_user.trim().to_string()),
            ("IANSEO_UPDATE_PASS", self.ianseo_update_pass.clone()),
        ]
    }

    pub fn secret_values(&self) -> Vec<String> {
        let mut out = Vec::new();
        for candidate in [
            &self.mysql_password,
            &self.mysql_root_password,
            &self.ianseo_update_pass,
        ] {
            if candidate.len() >= 4
                && candidate != "ianseo"
                && candidate != "ianseo_root"
                && candidate != MASKED_SECRET
            {
                out.push(candidate.clone());
            }
        }
        out
    }

    /// Plain-text configuration summary safe for diagnostic reports (all secrets redacted).
    pub fn redacted_summary(&self) -> String {
        format!(
            "IANSEO_VERSION={}\nWEB_PORT={}\nWEB_BIND_ADDRESS={}\nMYSQL_DATABASE={}\nMYSQL_USER={}\nMYSQL_PASSWORD=[MASQUÉ]\nMYSQL_ROOT_PASSWORD=[MASQUÉ]\nDB_HOST={}\nMYSQL_SSL_SKIP={}\nIANSEO_AUTO_UPDATE={}\nIANSEO_UPDATE_FORCE={}\nIANSEO_MODULES={}\nIANSEO_MODULES_LANG={}\nIANSEO_UI_OVERLAY={}\nIANSEO_BACKUP_ENABLED={}\nIANSEO_BACKUP_DIR={}\nIANSEO_BACKUP_INTERVAL={}\nIANSEO_BACKUP_PICTURES={}\nIANSEO_BACKUP_KEEP={}\nIANSEO_AUTO_IMPORT={}\nIANSEO_IMPORT_OVERWRITE={}",
            self.ianseo_version,
            self.web_port,
            self.web_bind_address,
            self.mysql_database,
            self.mysql_user,
            self.db_host,
            if self.mysql_ssl_skip { "1" } else { "0" },
            if self.ianseo_auto_update { "1" } else { "0" },
            if self.ianseo_update_force { "1" } else { "0" },
            self.ianseo_modules,
            self.ianseo_modules_lang,
            if self.ianseo_ui_overlay { "1" } else { "0" },
            if self.ianseo_backup_enabled { "1" } else { "0" },
            self.ianseo_backup_dir,
            self.ianseo_backup_interval,
            if self.ianseo_backup_pictures { "1" } else { "0" },
            self.ianseo_backup_keep,
            if self.ianseo_auto_import { "1" } else { "0" },
            if self.ianseo_import_overwrite { "1" } else { "0" },
        )
    }
}

/// Strictly restrict `IANSEO_URL` to local container endpoints (`http://localhost/...` or
/// `http://127.0.0.1/...`) without characters that could inject `curl --config` directives.
fn validate_internal_ianseo_url(raw: &str) -> Result<(), String> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.chars().any(|c| c.is_control() || c.is_whitespace() || c == '"' || c == '\'' || c == '\\')
    {
        return Err(
            "L'URL interne de mise à jour contient des caractères non autorisés (espaces, guillemets ou retours à la ligne)."
                .to_string(),
        );
    }
    let parsed = tauri::Url::parse(trimmed)
        .map_err(|_| "L'URL interne de mise à jour est invalide.".to_string())?;
    if parsed.scheme() != "http" {
        return Err(
            "L'URL interne de mise à jour doit utiliser http:// sur localhost ou 127.0.0.1."
                .to_string(),
        );
    }
    match parsed.host_str() {
        Some("localhost") | Some("127.0.0.1") => {}
        _ => {
            return Err(
                "L'URL interne de mise à jour doit cibler exclusivement localhost ou 127.0.0.1."
                    .to_string(),
            );
        }
    }
    if !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.query().is_some()
        || parsed.fragment().is_some()
    {
        return Err(
            "L'URL interne de mise à jour ne doit contenir ni identifiants, ni paramètres de requête, ni fragment."
                .to_string(),
        );
    }
    let path = parsed.path();
    if !path.starts_with("/ianseo/Update/")
        || path.contains("..")
        || !path
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '/' | '-'))
    {
        return Err(
            "L'URL interne de mise à jour doit pointer vers /ianseo/Update/ (ex. http://localhost/ianseo/Update/index-action.php)."
                .to_string(),
        );
    }
    Ok(())
}

/// Validate a user-supplied file path for export/import commands (rejects empty paths, control
/// characters, parent traversal, dotfiles, and unexpected extensions).
pub fn validate_user_file_path(
    raw: &str,
    allowed_extensions: &[&str],
    label: &str,
) -> Result<PathBuf, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().any(|c| c.is_control() || c == '\0') {
        return Err(format!("{label} : chemin de fichier invalide."));
    }
    let path = PathBuf::from(trimmed);
    if path
        .components()
        .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err(format!(
            "{label} : le chemin ne doit pas contenir de segment parent (« .. »)."
        ));
    }
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| format!("{label} : nom de fichier manquant."))?;
    if file_name.starts_with('.') {
        return Err(format!(
            "{label} : l'écriture vers un fichier caché (« {file_name} ») est refusée."
        ));
    }
    if !allowed_extensions.is_empty() {
        let ext_ok = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| {
                allowed_extensions
                    .iter()
                    .any(|allowed| e.eq_ignore_ascii_case(allowed))
            })
            .unwrap_or(false);
        if !ext_ok {
            let exts = allowed_extensions
                .iter()
                .map(|e| format!(".{e}"))
                .collect::<Vec<_>>()
                .join(", ");
            return Err(format!(
                "{label} : extension attendue ({exts})."
            ));
        }
    }
    Ok(path)
}

fn validate_identifier(label: &str, value: &str) -> Result<(), String> {
    if value.is_empty() || value.len() > 64 {
        return Err(format!("{label} doit contenir entre 1 et 64 caractères."));
    }
    if !value
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return Err(format!(
            "{label} ne doit contenir que des lettres, chiffres, tirets ou underscores."
        ));
    }
    Ok(())
}

pub fn validate_password_value(label: &str, value: &str) -> Result<(), String> {
    if value.is_empty() {
        return Err(format!("{label} ne peut pas être vide."));
    }
    if value.contains(MASKED_SECRET) {
        return Err(format!(
            "{label} contient le marqueur interne masqué : saisissez un nouveau mot de passe complet."
        ));
    }
    if let Some(bad) = value.chars().find(|c| FORBIDDEN_ENV_CHARS.contains(c)) {
        return Err(format!(
            "{label} contient un caractère non pris en charge ('{bad}'). Évitez $, guillemets, #, ; et espaces."
        ));
    }
    Ok(())
}

/// Generate a cryptographically secure random password safe for `.env`, Docker Compose,
/// PHP, and MySQL.
pub fn generate_strong_password(len: usize) -> String {
    let target_len = len.max(12);
    let mut rng = OsRng;
    let mut chars = Vec::with_capacity(target_len);

    chars.push(UPPER[rng.gen_range(0..UPPER.len())] as char);
    chars.push(LOWER[rng.gen_range(0..LOWER.len())] as char);
    chars.push(DIGITS[rng.gen_range(0..DIGITS.len())] as char);
    chars.push(SYMBOLS[rng.gen_range(0..SYMBOLS.len())] as char);

    for _ in 4..target_len {
        chars.push(SAFE_ALPHABET[rng.gen_range(0..SAFE_ALPHABET.len())] as char);
    }

    chars.shuffle(&mut rng);
    chars.into_iter().collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum EnvLine {
    Raw(String),
    Entry { key: String, value: String },
}

/// Lossless `.env` document preserving comments, blank lines, ordering, and unknown keys.
#[derive(Debug, Clone)]
pub struct EnvDocument {
    lines: Vec<EnvLine>,
}

impl EnvDocument {
    pub fn parse(content: &str) -> Self {
        let mut lines = Vec::new();
        for raw_line in content.replace("\r\n", "\n").lines() {
            let trimmed = raw_line.trim_start();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                lines.push(EnvLine::Raw(raw_line.to_string()));
                continue;
            }
            if let Some((k, v)) = raw_line.split_once('=') {
                let key = k.trim();
                if !key.is_empty()
                    && key
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '_')
                {
                    let cleaned = unquote_env_value(v.trim());
                    lines.push(EnvLine::Entry {
                        key: key.to_string(),
                        value: cleaned,
                    });
                    continue;
                }
            }
            lines.push(EnvLine::Raw(raw_line.to_string()));
        }
        Self { lines }
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.lines.iter().rev().find_map(|line| match line {
            EnvLine::Entry { key: k, value } if k == key => Some(value.as_str()),
            _ => None,
        })
    }

    pub fn set(&mut self, key: &str, value: impl Into<String>) {
        let val = value.into();
        for line in &mut self.lines {
            if let EnvLine::Entry { key: k, value: v } = line {
                if k == key {
                    *v = val;
                    return;
                }
            }
        }
        self.lines.push(EnvLine::Entry {
            key: key.to_string(),
            value: val,
        });
    }

    pub fn to_map(&self) -> HashMap<String, String> {
        let mut map = HashMap::new();
        for line in &self.lines {
            if let EnvLine::Entry { key, value } = line {
                map.insert(key.clone(), value.clone());
            }
        }
        map
    }

    pub fn to_settings(&self) -> EnvSettings {
        let defaults = EnvSettings::default();
        let get_str = |k: &str, def: String| {
            self.get(k)
                .map(|s| s.to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or(def)
        };
        let get_bool = |k: &str, def: bool| match self.get(k) {
            Some("1") | Some("true") | Some("TRUE") => true,
            Some("0") | Some("false") | Some("FALSE") => false,
            _ => def,
        };

        EnvSettings {
            ianseo_version: get_str("IANSEO_VERSION", defaults.ianseo_version),
            ianseo_zip_sha256: self.get("IANSEO_ZIP_SHA256").unwrap_or("").to_string(),
            web_port: self
                .get("WEB_PORT")
                .and_then(|s| s.parse::<u16>().ok())
                .filter(|&p| p > 0)
                .unwrap_or(defaults.web_port),
            web_bind_address: get_str("WEB_BIND_ADDRESS", defaults.web_bind_address),
            mysql_database: get_str("MYSQL_DATABASE", defaults.mysql_database),
            mysql_user: get_str("MYSQL_USER", defaults.mysql_user),
            mysql_password: get_str("MYSQL_PASSWORD", defaults.mysql_password),
            mysql_root_password: get_str("MYSQL_ROOT_PASSWORD", defaults.mysql_root_password),
            db_host: get_str("DB_HOST", defaults.db_host),
            mysql_ssl_skip: get_bool("MYSQL_SSL_SKIP", defaults.mysql_ssl_skip),
            ianseo_auto_update: get_bool("IANSEO_AUTO_UPDATE", defaults.ianseo_auto_update),
            ianseo_url: get_str("IANSEO_URL", defaults.ianseo_url),
            ianseo_update_user: self.get("IANSEO_UPDATE_USER").unwrap_or("").to_string(),
            ianseo_update_pass: self.get("IANSEO_UPDATE_PASS").unwrap_or("").to_string(),
            ianseo_update_force: get_bool("IANSEO_UPDATE_FORCE", defaults.ianseo_update_force),
            ianseo_modules: get_str("IANSEO_MODULES", defaults.ianseo_modules),
            ianseo_modules_lang: get_str("IANSEO_MODULES_LANG", defaults.ianseo_modules_lang),
            ianseo_ui_overlay: get_bool("IANSEO_UI_OVERLAY", defaults.ianseo_ui_overlay),
            ianseo_backup_enabled: get_bool(
                "IANSEO_BACKUP_ENABLED",
                defaults.ianseo_backup_enabled,
            ),
            ianseo_backup_dir: get_str("IANSEO_BACKUP_DIR", defaults.ianseo_backup_dir),
            ianseo_backup_interval: self
                .get("IANSEO_BACKUP_INTERVAL")
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(defaults.ianseo_backup_interval),
            ianseo_backup_pictures: get_bool(
                "IANSEO_BACKUP_PICTURES",
                defaults.ianseo_backup_pictures,
            ),
            ianseo_backup_keep: self
                .get("IANSEO_BACKUP_KEEP")
                .and_then(|s| s.parse::<u32>().ok())
                .unwrap_or(defaults.ianseo_backup_keep),
            ianseo_auto_import: get_bool("IANSEO_AUTO_IMPORT", defaults.ianseo_auto_import),
            ianseo_import_overwrite: get_bool(
                "IANSEO_IMPORT_OVERWRITE",
                defaults.ianseo_import_overwrite,
            ),
        }
    }

    pub fn apply_settings(&mut self, settings: &EnvSettings) {
        for (key, value) in settings.to_kv_pairs() {
            self.set(key, value);
        }
        for (key, value) in settings.optional_kv_pairs() {
            if !value.is_empty() || self.get(key).is_some() {
                self.set(key, value);
            }
        }
    }

    pub fn render(&self) -> String {
        let mut out = String::new();
        for line in &self.lines {
            match line {
                EnvLine::Raw(text) => {
                    out.push_str(text);
                    out.push('\n');
                }
                EnvLine::Entry { key, value } => {
                    out.push_str(key);
                    out.push('=');
                    out.push_str(value);
                    out.push('\n');
                }
            }
        }
        out
    }
}

fn unquote_env_value(raw: &str) -> String {
    if raw.len() >= 2
        && ((raw.starts_with('"') && raw.ends_with('"'))
            || (raw.starts_with('\'') && raw.ends_with('\'')))
    {
        raw[1..raw.len() - 1].to_string()
    } else {
        raw.to_string()
    }
}

/// Load settings from `<workspace>/.env` if present, otherwise fall back to `.env.example`
/// or `EnvSettings::default()`.
pub fn load_settings_from_workspace(workspace_dir: &Path) -> Result<(EnvSettings, bool), String> {
    let env_path = workspace_dir.join(".env");
    if env_path.is_file() {
        let content = fs::read_to_string(&env_path)
            .map_err(|e| format!("Impossible de lire le fichier .env : {e}"))?;
        let doc = EnvDocument::parse(&content);
        return Ok((doc.to_settings(), true));
    }

    let example_path = workspace_dir.join(".env.example");
    if example_path.is_file() {
        let content = fs::read_to_string(&example_path)
            .map_err(|e| format!("Impossible de lire .env.example : {e}"))?;
        let doc = EnvDocument::parse(&content);
        return Ok((doc.to_settings(), false));
    }

    Ok((EnvSettings::default(), false))
}

/// Persist settings losslessly into `<workspace>/.env` using `.env` (or `.env.example`)
/// as template, writing atomically with restrictive permissions (`0600` on Unix) and
/// keeping a `.env.bak` backup of any prior `.env`.
pub fn save_settings_to_workspace(
    workspace_dir: &Path,
    settings: &EnvSettings,
) -> Result<PathBuf, String> {
    settings.validate()?;

    let env_path = workspace_dir.join(".env");
    let template_source = if env_path.is_file() {
        fs::read_to_string(&env_path)
            .map_err(|e| format!("Impossible de lire .env existant : {e}"))?
    } else {
        let example_path = workspace_dir.join(".env.example");
        if example_path.is_file() {
            fs::read_to_string(&example_path).unwrap_or_default()
        } else {
            String::new()
        }
    };

    let mut doc = EnvDocument::parse(&template_source);
    doc.apply_settings(settings);
    write_env_atomic(&env_path, &doc.render())?;
    Ok(env_path)
}

pub fn write_env_atomic(target: &Path, content: &str) -> Result<(), String> {
    let parent = target
        .parent()
        .ok_or_else(|| "Chemin .env invalide (dossier parent introuvable).".to_string())?;
    fs::create_dir_all(parent)
        .map_err(|e| format!("Impossible de créer le dossier de configuration : {e}"))?;

    if target.is_file() {
        let backup_path = parent.join(".env.bak");
        if let Ok(prev) = fs::read(target) {
            let _ = write_private_file(&backup_path, &prev);
        }
    }

    let suffix: u32 = OsRng.gen();
    let tmp_path = parent.join(format!(".env.tmp.{}.{suffix}", std::process::id()));
    write_private_file(&tmp_path, content.as_bytes())?;

    if let Err(e) = fs::rename(&tmp_path, target) {
        let _ = fs::remove_file(&tmp_path);
        return Err(format!("Impossible d'enregistrer le fichier .env : {e}"));
    }

    Ok(())
}

pub fn write_private_file(path: &Path, data: &[u8]) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        use std::os::unix::fs::PermissionsExt;

        let mut file = fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .mode(0o600)
            .open(path)
            .map_err(|e| format!("Impossible d'écrire {} : {e}", path.display()))?;
        file.write_all(data)
            .map_err(|e| format!("Erreur d'écriture dans {} : {e}", path.display()))?;
        file.sync_all()
            .map_err(|e| format!("Erreur de synchronisation disque : {e}"))?;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
        Ok(())
    }

    #[cfg(not(unix))]
    {
        let mut file = fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(path)
            .map_err(|e| format!("Impossible d'écrire {} : {e}", path.display()))?;
        file.write_all(data)
            .map_err(|e| format!("Erreur d'écriture dans {} : {e}", path.display()))?;
        file.sync_all()
            .map_err(|e| format!("Erreur de synchronisation disque : {e}"))?;
        drop(file);

        // Restrict NTFS ACLs to the current Windows user (best-effort; never leaks passwords).
        #[cfg(target_os = "windows")]
        if let Ok(username) = std::env::var("USERNAME") {
            let trimmed = username.trim();
            if !trimmed.is_empty() && !trimmed.contains(['/', '\\', '"', ';', '&', '|']) {
                use std::os::windows::process::CommandExt;
                const CREATE_NO_WINDOW: u32 = 0x0800_0000;
                let grant_arg = format!("{trimmed}:(R,W)");
                let _ = std::process::Command::new("icacls")
                    .creation_flags(CREATE_NO_WINDOW)
                    .arg(path)
                    .args(["/inheritance:r", "/grant:r", &grant_arg])
                    .output();
            }
        }
        Ok(())
    }
}

/// Mask known secret values before displaying or exporting logs/diagnostics.
pub fn redact_secrets(input: &str, secrets: &[String]) -> String {
    let mut output = input.to_string();
    for secret in secrets {
        if secret.len() >= 4 {
            output = output.replace(secret.as_str(), "[MASQUÉ]");
        }
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn lossless_parse_preserves_comments_and_unknown_keys() {
        let raw = "\
# En-tête personnalisé
IANSEO_VERSION=20250210
WEB_PORT=80
# Commentaire conservé
CUSTOM_EXTRA_FLAG=hello_world
MYSQL_PASSWORD=oldpass
";
        let mut doc = EnvDocument::parse(raw);
        let mut settings = doc.to_settings();
        settings.web_port = 8080;
        settings.mysql_password = "NewSafePassword_2026".to_string();
        doc.apply_settings(&settings);

        let rendered = doc.render();
        assert!(rendered.contains("# En-tête personnalisé"));
        assert!(rendered.contains("# Commentaire conservé"));
        assert!(rendered.contains("CUSTOM_EXTRA_FLAG=hello_world"));
        assert!(rendered.contains("WEB_PORT=8080"));
        assert!(rendered.contains("MYSQL_PASSWORD=NewSafePassword_2026"));

        let reparsed = EnvDocument::parse(&rendered);
        assert_eq!(reparsed.get("CUSTOM_EXTRA_FLAG"), Some("hello_world"));
        assert_eq!(reparsed.to_settings().web_port, 8080);
    }

    #[test]
    fn password_generator_meets_security_and_compose_safety() {
        for _ in 0..50 {
            let pwd = generate_strong_password(DEFAULT_PASSWORD_LEN);
            assert_eq!(pwd.len(), DEFAULT_PASSWORD_LEN);
            assert!(pwd.chars().any(|c| c.is_ascii_uppercase()));
            assert!(pwd.chars().any(|c| c.is_ascii_lowercase()));
            assert!(pwd.chars().any(|c| c.is_ascii_digit()));
            assert!(pwd.chars().any(|c| SYMBOLS.contains(&(c as u8))));
            assert!(validate_password_value("pwd", &pwd).is_ok());
            assert!(!pwd.contains('$'));
            assert!(!pwd.contains('#'));
            assert!(!pwd.contains(' '));
        }
    }

    #[test]
    fn validation_rejects_bad_version_and_forbidden_password_chars() {
        let s = EnvSettings {
            ianseo_version: "2025".to_string(),
            ..Default::default()
        };
        assert!(s.validate().is_err());

        let s2 = EnvSettings {
            mysql_password: "bad$password".to_string(),
            ..Default::default()
        };
        assert!(s2.validate().is_err());

        let s3 = EnvSettings {
            web_bind_address: "not-an-ip".to_string(),
            ..Default::default()
        };
        assert!(s3.validate().is_err());
    }

    #[test]
    fn security_warnings_flag_default_passwords_on_lan() {
        let mut s = EnvSettings::default();
        // Safe default binds localhost only
        assert!(!s.security_warnings().exposed_on_lan);
        assert!(!s.security_warnings().high_risk);

        s.web_bind_address = "0.0.0.0".to_string();
        let w = s.security_warnings();
        assert!(w.uses_default_mysql_password);
        assert!(w.uses_default_root_password);
        assert!(w.exposed_on_lan);
        assert!(w.high_risk);

        s.web_bind_address = "127.0.0.1".to_string();
        assert!(!s.security_warnings().high_risk);

        s.web_bind_address = "0.0.0.0".to_string();
        s.mysql_password = generate_strong_password(24);
        s.mysql_root_password = generate_strong_password(24);
        let safe = s.security_warnings();
        assert!(!safe.uses_default_mysql_password);
        assert!(!safe.uses_default_root_password);
        assert!(!safe.high_risk);
    }

    #[test]
    fn atomic_save_sets_permissions_and_creates_backup() {
        let tmp = TempDir::new().unwrap();
        let mut s = EnvSettings {
            web_port: 8080,
            mysql_password: generate_strong_password(24),
            mysql_root_password: generate_strong_password(24),
            ..Default::default()
        };

        let path = save_settings_to_workspace(tmp.path(), &s).unwrap();
        assert!(path.is_file());
        assert!(!tmp.path().join(".env.bak").exists());

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }

        // Second save creates .env.bak
        s.web_port = 8081;
        save_settings_to_workspace(tmp.path(), &s).unwrap();
        let bak = fs::read_to_string(tmp.path().join(".env.bak")).unwrap();
        assert!(bak.contains("WEB_PORT=8080"));
    }

    #[test]
    fn secret_redaction_masks_passwords() {
        let secrets = vec!["SuperSecret_2026@!".to_string()];
        let log = "MYSQL_PWD=SuperSecret_2026@! connection failed";
        assert_eq!(
            redact_secrets(log, &secrets),
            "MYSQL_PWD=[MASQUÉ] connection failed"
        );
    }

    #[test]
    fn advanced_env_fields_validate_and_redact_properly() {
        let mut s = EnvSettings {
            ianseo_zip_sha256: "not-a-sha256".to_string(),
            ..Default::default()
        };
        assert!(s.validate().is_err());

        s.ianseo_zip_sha256 = "a".repeat(64);
        s.ianseo_update_pass = "DevUpdateSecret99".to_string();
        s.ianseo_backup_pictures = false;
        s.mysql_ssl_skip = false;
        s.ianseo_modules = "GUIDE,THEME,POULES".to_string();
        assert!(s.validate().is_ok());

        s.ianseo_modules = "GUIDE,,POULES".to_string();
        assert!(s.validate().is_err());

        s.ianseo_modules = "GUIDE;rm -rf /".to_string();
        assert!(s.validate().is_err());

        s.ianseo_modules = "GUIDE".to_string();
        assert!(s.validate().is_ok());

        assert!(s.secret_values().contains(&"DevUpdateSecret99".to_string()));
        let summary = s.redacted_summary();
        assert!(!summary.contains("DevUpdateSecret99"));
        assert!(summary.contains("MYSQL_PASSWORD=[MASQUÉ]"));
        assert!(summary.contains("IANSEO_BACKUP_PICTURES=0"));

        let catalog = custom_modules_catalog();
        assert_eq!(catalog.len(), 18);
        assert!(catalog.iter().any(|m| m.id == "SYNCHRO_FFTA"));
        assert!(catalog.iter().any(|m| m.id == "GFX"));
        assert!(catalog.iter().any(|m| m.id == "TRAINING"));
        assert!(catalog.iter().any(|m| m.id == "CONTROLE_TXT"));
        assert!(catalog.iter().any(|m| m.id == "LITE_MONITOR"));
        assert!(catalog.iter().any(|m| m.id == "OCR"));
    }

    #[test]
    fn ianseo_url_blocks_external_hosts_and_curl_config_injection() {
        let mut s = EnvSettings::default();
        assert!(s.validate().is_ok());

        s.ianseo_url = "http://127.0.0.1:8080/ianseo/Update/index-action.php".to_string();
        assert!(s.validate().is_ok());

        for bad in [
            "http://evil.example.com/ianseo/Update/index-action.php",
            "https://localhost/ianseo/Update/index-action.php",
            "http://localhost/other/path.php",
            "http://localhost/ianseo/Update/../../etc/passwd",
            "http://localhost/ianseo/Update/index.php\"\noutput=/tmp/pwn",
            "http://localhost/ianseo/Update/index.php -o /tmp/pwn",
            "http://user:pass@localhost/ianseo/Update/index-action.php",
            "http://localhost/ianseo/Update/index-action.php?foo=bar",
            "http://localhost/ianseo/Update/index-action.php#frag",
            "http://localhost/ianseo/Update/%2e%2e/index.php",
        ] {
            s.ianseo_url = bad.to_string();
            assert!(s.validate().is_err(), "expected rejection for: {bad}");
        }
    }

    #[test]
    fn password_validator_blocks_masked_secret_sentinel_and_mutations() {
        assert!(validate_password_value("Mot de passe", MASKED_SECRET).is_err());
        assert!(validate_password_value("Mot de passe", &format!("{MASKED_SECRET}extra")).is_err());
        let s = EnvSettings {
            ianseo_update_pass: format!("{MASKED_SECRET}1"),
            ..Default::default()
        };
        assert!(s.validate().is_err());
    }

    #[test]
    fn redacted_settings_round_trip_preserves_real_secrets() {
        let real = EnvSettings {
            mysql_password: generate_strong_password(24),
            mysql_root_password: generate_strong_password(24),
            ianseo_update_pass: "CustomUpdatePass42".to_string(),
            ianseo_ui_overlay: false,
            ..Default::default()
        };

        let redacted = real.with_redacted_secrets();
        assert_eq!(redacted.mysql_password, MASKED_SECRET);
        assert_eq!(redacted.mysql_root_password, MASKED_SECRET);
        assert_eq!(redacted.ianseo_update_pass, MASKED_SECRET);
        assert!(!redacted.ianseo_ui_overlay);

        let mut submitted = redacted.clone();
        submitted.web_port = 8088;
        submitted.resolve_masked_secrets(&real);
        assert_eq!(submitted.mysql_password, real.mysql_password);
        assert_eq!(submitted.mysql_root_password, real.mysql_root_password);
        assert_eq!(submitted.ianseo_update_pass, real.ianseo_update_pass);
        assert_eq!(submitted.web_port, 8088);
    }

    #[test]
    fn user_file_path_validation_blocks_traversal_dotfiles_and_wrong_ext() {
        assert!(validate_user_file_path("/tmp/report.txt", &["txt", "log"], "Rapport").is_ok());
        assert!(validate_user_file_path("/tmp/dump.SQL", &["sql"], "SQL").is_ok());
        assert!(validate_user_file_path("/tmp/.env", &["txt"], "Rapport").is_err());
        assert!(validate_user_file_path("/tmp/../etc/passwd.txt", &["txt"], "Rapport").is_err());
        assert!(validate_user_file_path("/tmp/report.sh", &["txt", "log"], "Rapport").is_err());
        assert!(validate_user_file_path("   ", &["txt"], "Rapport").is_err());
    }
}
