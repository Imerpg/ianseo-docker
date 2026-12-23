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
pub struct EnvSettings {
    pub ianseo_version: String,
    pub web_port: u16,
    pub web_bind_address: String,
    pub mysql_database: String,
    pub mysql_user: String,
    pub mysql_password: String,
    pub mysql_root_password: String,
    pub ianseo_auto_update: bool,
    pub ianseo_modules: String,
    pub ianseo_modules_lang: String,
    pub ianseo_backup_enabled: bool,
    pub ianseo_backup_dir: String,
    pub ianseo_backup_interval: u64,
    pub ianseo_backup_keep: u32,
    pub ianseo_auto_import: bool,
    pub ianseo_import_overwrite: bool,
}

impl Default for EnvSettings {
    fn default() -> Self {
        Self {
            ianseo_version: "20250210".to_string(),
            web_port: 80,
            web_bind_address: "0.0.0.0".to_string(),
            mysql_database: "ianseo".to_string(),
            mysql_user: "ianseo".to_string(),
            mysql_password: "ianseo".to_string(),
            mysql_root_password: "ianseo_root".to_string(),
            ianseo_auto_update: true,
            ianseo_modules: "none".to_string(),
            ianseo_modules_lang: "fr".to_string(),
            ianseo_backup_enabled: true,
            ianseo_backup_dir: "./backups".to_string(),
            ianseo_backup_interval: 300,
            ianseo_backup_keep: 10,
            ianseo_auto_import: true,
            ianseo_import_overwrite: true,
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

    pub fn validate(&self) -> Result<(), String> {
        if self.ianseo_version.len() != 8 || !self.ianseo_version.chars().all(|c| c.is_ascii_digit())
        {
            return Err(
                "La version d'Ianseo doit être au format AAAAMMJJ (8 chiffres, ex. 20250210)."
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
        validate_password_value("Le mot de passe applicatif MySQL", &self.mysql_password)?;
        validate_password_value("Le mot de passe administrateur MySQL", &self.mysql_root_password)?;
        if self.ianseo_backup_dir.trim().is_empty() {
            return Err("Le dossier de sauvegarde ne peut pas être vide.".to_string());
        }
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
            (
                "IANSEO_AUTO_UPDATE",
                if self.ianseo_auto_update { "1" } else { "0" }.to_string(),
            ),
            ("IANSEO_MODULES", self.ianseo_modules.clone()),
            ("IANSEO_MODULES_LANG", self.ianseo_modules_lang.clone()),
            (
                "IANSEO_BACKUP_ENABLED",
                if self.ianseo_backup_enabled { "1" } else { "0" }.to_string(),
            ),
            ("IANSEO_BACKUP_DIR", self.ianseo_backup_dir.clone()),
            (
                "IANSEO_BACKUP_INTERVAL",
                self.ianseo_backup_interval.to_string(),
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

    pub fn secret_values(&self) -> Vec<String> {
        let mut out = Vec::new();
        for candidate in [&self.mysql_password, &self.mysql_root_password] {
            if candidate.len() >= 4 && candidate != "ianseo" && candidate != "ianseo_root" {
                out.push(candidate.clone());
            }
        }
        out
    }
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
            ianseo_auto_update: get_bool("IANSEO_AUTO_UPDATE", defaults.ianseo_auto_update),
            ianseo_modules: get_str("IANSEO_MODULES", defaults.ianseo_modules),
            ianseo_modules_lang: get_str("IANSEO_MODULES_LANG", defaults.ianseo_modules_lang),
            ianseo_backup_enabled: get_bool(
                "IANSEO_BACKUP_ENABLED",
                defaults.ianseo_backup_enabled,
            ),
            ianseo_backup_dir: get_str("IANSEO_BACKUP_DIR", defaults.ianseo_backup_dir),
            ianseo_backup_interval: self
                .get("IANSEO_BACKUP_INTERVAL")
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(defaults.ianseo_backup_interval),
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

fn write_private_file(path: &Path, data: &[u8]) -> Result<(), String> {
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
}
