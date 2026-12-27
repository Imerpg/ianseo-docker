use chrono::Utc;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};

use crate::config::{load_settings_from_workspace, EnvDocument};

pub const STACK_FILES: &[&str] = &[
    "Dockerfile",
    "docker-compose.yml",
    ".env.example",
    "web/web_prep.sh",
    "web/ianseo-backup.sh",
    "web/ianseo_backup.php",
    "web/ianseo.conf",
    "web/ianseo-overlay.conf",
    "web/overlay/overlay.css",
    "web/overlay/overlay.js",
    "web/php.ini",
];

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AppPreferences {
    pub workspace_path: Option<String>,
    pub adopted_existing: bool,
    pub custom_docker_path: Option<String>,
    pub deployed_stack_hash: Option<String>,
    #[serde(default = "default_true")]
    pub auto_update_app: bool,
    #[serde(default)]
    pub auto_start_docker_consent: bool,
    #[serde(default)]
    pub stop_docker_on_exit: bool,
}

impl Default for AppPreferences {
    fn default() -> Self {
        Self {
            workspace_path: None,
            adopted_existing: false,
            custom_docker_path: None,
            deployed_stack_hash: None,
            auto_update_app: true,
            auto_start_docker_consent: false,
            stop_docker_on_exit: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceInspection {
    pub path: String,
    pub exists: bool,
    pub is_valid_stack: bool,
    pub has_env: bool,
    pub is_git_repo: bool,
    pub compose_project_name: String,
    pub backup_competition_count: usize,
    pub stack_update_available: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DeployReport {
    pub target_dir: String,
    pub files_written: usize,
    pub backup_dir: Option<String>,
    pub stack_hash: String,
}

/// Default working folder for fresh desktop installations.
/// Uses the `ianseo-docker` basename so Docker Compose volume names stay
/// consistent with standard CLI installations (`ianseo-docker_db_volume`, etc.).
pub fn default_workspace_dir() -> PathBuf {
    dirs::document_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("ianseo-docker")
}

pub fn preferences_file_path() -> PathBuf {
    dirs::config_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("ianseo-docker-desktop")
        .join("preferences.json")
}

pub fn load_preferences_from(path: &Path) -> AppPreferences {
    if !path.is_file() {
        return AppPreferences::default();
    }
    fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str::<AppPreferences>(&raw).ok())
        .unwrap_or_default()
}

pub fn save_preferences_to(path: &Path, prefs: &AppPreferences) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Impossible de créer le dossier de préférences : {e}"))?;
    }
    let json = serde_json::to_string_pretty(prefs)
        .map_err(|e| format!("Erreur de sérialisation des préférences : {e}"))?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, format!("{json}\n"))
        .map_err(|e| format!("Impossible d'écrire les préférences : {e}"))?;
    fs::rename(&tmp, path)
        .map_err(|e| format!("Impossible d'enregistrer les préférences : {e}"))?;
    Ok(())
}

/// Normalize a directory name the same way Docker Compose computes its default
/// project name (lowercase ASCII alphanumeric, `-`, and `_`, trimming leading non-alnum).
pub fn normalize_compose_project_name(name: &str) -> String {
    let cleaned: String = name
        .to_ascii_lowercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect();
    let trimmed = cleaned.trim_start_matches(|c: char| !c.is_ascii_alphanumeric());
    if trimmed.is_empty() {
        "ianseo-docker".to_string()
    } else {
        trimmed.to_string()
    }
}

/// Resolve the effective Docker Compose project name for a workspace directory,
/// honoring `COMPOSE_PROJECT_NAME` in `.env` if explicitly set.
pub fn resolve_compose_project_name(dir: &Path) -> String {
    let env_path = dir.join(".env");
    if let Ok(raw) = fs::read_to_string(env_path) {
        let doc = EnvDocument::parse(&raw);
        if let Some(explicit) = doc.get("COMPOSE_PROJECT_NAME") {
            let trimmed = explicit.trim();
            if !trimmed.is_empty() {
                return normalize_compose_project_name(trimmed);
            }
        }
    }
    let base = dir
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("ianseo-docker");
    normalize_compose_project_name(base)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StackHashCacheEntry {
    pub workspace_dir: PathBuf,
    pub fingerprint: Vec<(u64, u128)>,
    pub hash: String,
}

fn stack_files_fingerprint(root: &Path) -> Option<Vec<(u64, u128)>> {
    let mut fp = Vec::with_capacity(STACK_FILES.len());
    for rel in STACK_FILES {
        let meta = fs::metadata(root.join(rel)).ok()?;
        let modified = meta
            .modified()
            .ok()?
            .duration_since(std::time::UNIX_EPOCH)
            .ok()?
            .as_nanos();
        fp.push((meta.len(), modified));
    }
    Some(fp)
}

/// Compute a deterministic SHA-256 hash over the canonical stack files in `root`.
pub fn compute_stack_hash(root: &Path) -> Result<String, String> {
    let mut hasher = Sha256::new();
    for rel in STACK_FILES {
        let path = root.join(rel);
        let bytes = fs::read(&path)
            .map_err(|e| format!("Fichier stack manquant ou illisible ({rel}) : {e}"))?;
        hasher.update(rel.as_bytes());
        hasher.update(b"\0");
        hasher.update(&bytes);
        hasher.update(b"\0");
    }
    Ok(hex::encode(hasher.finalize()))
}

/// Compute or reuse a cached stack hash keyed by `(workspace_dir, file lengths & mtimes)`.
pub fn compute_stack_hash_cached(
    root: &Path,
    cached: Option<&StackHashCacheEntry>,
) -> Result<(String, Option<StackHashCacheEntry>), String> {
    if let Some(fp) = stack_files_fingerprint(root) {
        if let Some(entry) = cached {
            if entry.workspace_dir == root && entry.fingerprint == fp {
                return Ok((entry.hash.clone(), None));
            }
        }
        let hash = compute_stack_hash(root)?;
        let next_cache = StackHashCacheEntry {
            workspace_dir: root.to_path_buf(),
            fingerprint: fp,
            hash: hash.clone(),
        };
        return Ok((hash, Some(next_cache)));
    }
    Ok((compute_stack_hash(root)?, None))
}

pub fn resolve_backup_dir_from_setting(workspace_dir: &Path, raw_dir: &str) -> PathBuf {
    let candidate = PathBuf::from(raw_dir);
    if candidate.is_absolute() {
        candidate
    } else {
        workspace_dir.join(candidate)
    }
}

pub fn count_backup_competitions_in_dir(backup_dir: &Path) -> usize {
    let comp_dir = backup_dir.join("competitions");
    let Ok(entries) = fs::read_dir(comp_dir) else {
        return 0;
    };
    entries
        .flatten()
        .filter(|entry| {
            entry
                .path()
                .extension()
                .and_then(|e| e.to_str())
                .map(|ext| ext.eq_ignore_ascii_case("ianseo"))
                .unwrap_or(false)
        })
        .count()
}

pub fn count_backup_competitions(workspace_dir: &Path) -> usize {
    let backup_dir = resolve_backup_dir(workspace_dir);
    count_backup_competitions_in_dir(&backup_dir)
}

pub fn resolve_backup_dir(workspace_dir: &Path) -> PathBuf {
    let raw_dir = load_settings_from_workspace(workspace_dir)
        .map(|(s, _)| s.ianseo_backup_dir)
        .unwrap_or_else(|_| "./backups".to_string());
    resolve_backup_dir_from_setting(workspace_dir, &raw_dir)
}

pub fn inspect_workspace(dir: &Path, embedded_stack_root: Option<&Path>) -> WorkspaceInspection {
    let embedded_hash = embedded_stack_root.and_then(|p| compute_stack_hash(p).ok());
    inspect_workspace_with_hash(dir, embedded_hash.as_deref())
}

pub fn inspect_workspace_with_hash(
    dir: &Path,
    embedded_stack_hash: Option<&str>,
) -> WorkspaceInspection {
    let backup_dir = resolve_backup_dir(dir);
    let (insp, _) = inspect_workspace_fast(dir, embedded_stack_hash, &backup_dir, None);
    insp
}

pub fn inspect_workspace_fast(
    dir: &Path,
    embedded_stack_hash: Option<&str>,
    backup_dir: &Path,
    cached_hash: Option<&StackHashCacheEntry>,
) -> (WorkspaceInspection, Option<StackHashCacheEntry>) {
    let exists = dir.is_dir();
    let is_valid_stack = exists
        && dir.join("docker-compose.yml").is_file()
        && dir.join("Dockerfile").is_file();
    let has_env = exists && dir.join(".env").is_file();
    let is_git_repo = exists && dir.join(".git").exists();
    let compose_project_name = resolve_compose_project_name(dir);
    let backup_competition_count = if exists {
        count_backup_competitions_in_dir(backup_dir)
    } else {
        0
    };

    let mut updated_cache = None;
    let stack_update_available = match (is_valid_stack, embedded_stack_hash) {
        (true, Some(bundled)) => match compute_stack_hash_cached(dir, cached_hash) {
            Ok((local, new_entry)) => {
                updated_cache = new_entry;
                local != bundled
            }
            Err(_) => false,
        },
        _ => false,
    };

    (
        WorkspaceInspection {
            path: dir.display().to_string(),
            exists,
            is_valid_stack,
            has_env,
            is_git_repo,
            compose_project_name,
            backup_competition_count,
            stack_update_available,
        },
        updated_cache,
    )
}

const MAX_STACK_BACKUPS: usize = 5;

fn prune_stack_backups(workspace_dir: &Path) {
    let backups = list_stack_backups(workspace_dir);
    for old in backups.into_iter().skip(MAX_STACK_BACKUPS) {
        let _ = fs::remove_dir_all(&old.path);
    }
}

/// Deploy (or update) the bundled `ianseo-docker` stack files into `target_dir`.
/// Never touches `.env`, `.env.bak`, or `backups/`. If any stack file already exists
/// with different content, a complete timestamped snapshot of all existing stack files
/// is saved into `.app-backup/` so multi-hop rollbacks stay consistent.
pub fn deploy_embedded_stack(
    embedded_stack_root: &Path,
    target_dir: &Path,
) -> Result<DeployReport, String> {
    fs::create_dir_all(target_dir).map_err(|e| {
        format!(
            "Impossible de créer le dossier d'installation ({}) : {e}",
            target_dir.display()
        )
    })?;
    fs::create_dir_all(target_dir.join("backups")).map_err(|e| {
        format!(
            "Impossible de préparer le dossier de sauvegardes ({}) : {e}",
            target_dir.join("backups").display()
        )
    })?;

    // Check first whether any existing stack file will be overwritten.
    let mut needs_backup = false;
    let mut pending_files: Vec<(&str, Vec<u8>)> = Vec::with_capacity(STACK_FILES.len());
    for &rel in STACK_FILES {
        let src = embedded_stack_root.join(rel);
        let dst = target_dir.join(rel);
        let new_bytes = fs::read(&src).map_err(|e| {
            format!("Fichier interne de la stack introuvable ({rel}) : {e}")
        })?;
        if dst.is_file() {
            let existing_bytes = fs::read(&dst).unwrap_or_default();
            if existing_bytes == new_bytes {
                continue;
            }
            needs_backup = true;
        }
        pending_files.push((rel, new_bytes));
    }

    let mut backup_dir: Option<PathBuf> = None;
    if needs_backup {
        let bkp_root = target_dir
            .join(".app-backup")
            .join(Utc::now().format("%Y%m%d-%H%M%S").to_string());
        for &rel in STACK_FILES {
            let dst = target_dir.join(rel);
            if !dst.is_file() {
                continue;
            }
            let existing_bytes = fs::read(&dst)
                .map_err(|e| format!("Impossible de lire l'ancien fichier {rel} : {e}"))?;
            let bkp_file = bkp_root.join(rel);
            if let Some(parent) = bkp_file.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("Impossible de créer la sauvegarde locale : {e}"))?;
            }
            fs::write(&bkp_file, &existing_bytes)
                .map_err(|e| format!("Impossible de sauvegarder l'ancien fichier {rel} : {e}"))?;
        }
        backup_dir = Some(bkp_root);
        prune_stack_backups(target_dir);
    }

    let mut files_written = 0usize;
    for (rel, new_bytes) in pending_files {
        let dst = target_dir.join(rel);
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Impossible de créer le dossier {} : {e}", parent.display()))?;
        }
        fs::write(&dst, &new_bytes)
            .map_err(|e| format!("Impossible d'écrire {rel} : {e}"))?;

        #[cfg(unix)]
        if rel.ends_with(".sh") {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&dst, fs::Permissions::from_mode(0o755));
        }

        files_written += 1;
    }

    let stack_hash = compute_stack_hash(target_dir)?;
    Ok(DeployReport {
        target_dir: target_dir.display().to_string(),
        files_written,
        backup_dir: backup_dir.map(|p| p.display().to_string()),
        stack_hash,
    })
}

/// Validate an existing `ianseo-docker` folder for adoption without modifying any file.
pub fn validate_existing_workspace(
    dir: &Path,
    embedded_stack_root: Option<&Path>,
) -> Result<WorkspaceInspection, String> {
    if !dir.is_dir() {
        return Err("Le dossier sélectionné n'existe pas.".to_string());
    }
    let inspection = inspect_workspace(dir, embedded_stack_root);
    if !inspection.is_valid_stack {
        return Err(
            "Ce dossier ne contient pas d'installation ianseo-docker valide (fichiers docker-compose.yml et Dockerfile introuvables)."
                .to_string(),
        );
    }
    Ok(inspection)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct StackBackupEntry {
    pub name: String,
    pub path: String,
    pub file_count: usize,
}

/// List timestamped stack backups created inside `<workspace>/.app-backup/` before stack upgrades.
pub fn list_stack_backups(workspace_dir: &Path) -> Vec<StackBackupEntry> {
    let backup_root = workspace_dir.join(".app-backup");
    let Ok(entries) = fs::read_dir(backup_root) else {
        return Vec::new();
    };
    let mut list = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        let file_count = STACK_FILES
            .iter()
            .filter(|rel| path.join(rel).is_file())
            .count();
        if file_count > 0 {
            list.push(StackBackupEntry {
                name,
                path: path.display().to_string(),
                file_count,
            });
        }
    }
    list.sort_by(|a, b| b.name.cmp(&a.name));
    list
}

/// Restore a previous set of stack files from `<workspace>/.app-backup/<backup_name>/`.
/// Never modifies `.env` or `backups/`.
pub fn restore_stack_backup(workspace_dir: &Path, backup_name: &str) -> Result<usize, String> {
    if backup_name.trim().is_empty()
        || backup_name.contains('/')
        || backup_name.contains('\\')
        || backup_name.contains("..")
    {
        return Err("Nom de sauvegarde serveur invalide.".to_string());
    }
    let src_dir = workspace_dir.join(".app-backup").join(backup_name);
    if !src_dir.is_dir() {
        return Err("La sauvegarde serveur demandée est introuvable.".to_string());
    }

    let mut restored = 0usize;
    for rel in STACK_FILES {
        let src = src_dir.join(rel);
        if !src.is_file() {
            continue;
        }
        let dst = workspace_dir.join(rel);
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Impossible de créer le dossier {} : {e}", parent.display()))?;
        }
        let bytes = fs::read(&src)
            .map_err(|e| format!("Impossible de lire le fichier sauvegardé {rel} : {e}"))?;
        fs::write(&dst, bytes).map_err(|e| format!("Impossible de restaurer {rel} : {e}"))?;

        #[cfg(unix)]
        if rel.ends_with(".sh") {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&dst, fs::Permissions::from_mode(0o755));
        }
        restored += 1;
    }

    if restored == 0 {
        return Err("Aucun fichier serveur valide trouvé dans cette sauvegarde.".to_string());
    }
    Ok(restored)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn make_fake_embedded_stack(root: &Path, marker: &str) {
        for rel in STACK_FILES {
            let p = root.join(rel);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, format!("# {rel} {marker}\n")).unwrap();
        }
    }

    #[test]
    fn deploy_embedded_stack_creates_files_and_backs_up_on_update() {
        let embedded = TempDir::new().unwrap();
        let target = TempDir::new().unwrap();
        make_fake_embedded_stack(embedded.path(), "v1");

        // Pre-existing .env and backup must remain untouched
        fs::write(target.path().join(".env"), "WEB_PORT=8088\n").unwrap();
        fs::create_dir_all(target.path().join("backups/competitions")).unwrap();
        fs::write(
            target.path().join("backups/competitions/COMP01.ianseo"),
            b"fake-archive",
        )
        .unwrap();

        let report1 = deploy_embedded_stack(embedded.path(), target.path()).unwrap();
        assert_eq!(report1.files_written, STACK_FILES.len());
        assert!(report1.backup_dir.is_none());
        assert_eq!(
            fs::read_to_string(target.path().join(".env")).unwrap(),
            "WEB_PORT=8088\n"
        );
        assert_eq!(count_backup_competitions(target.path()), 1);

        // Second deploy with same content is a no-op
        let report2 = deploy_embedded_stack(embedded.path(), target.path()).unwrap();
        assert_eq!(report2.files_written, 0);
        assert!(report2.backup_dir.is_none());

        // Updated stack backs up previous files before overwriting
        make_fake_embedded_stack(embedded.path(), "v2");
        let report3 = deploy_embedded_stack(embedded.path(), target.path()).unwrap();
        assert_eq!(report3.files_written, STACK_FILES.len());
        let bkp = report3.backup_dir.expect("backup dir should be created");
        assert!(PathBuf::from(bkp).join("Dockerfile").is_file());
        assert_eq!(
            fs::read_to_string(target.path().join(".env")).unwrap(),
            "WEB_PORT=8088\n"
        );
    }

    #[test]
    fn adopt_existing_workspace_validates_and_preserves_project_name() {
        let tmp = TempDir::new().unwrap();
        assert!(validate_existing_workspace(tmp.path(), None).is_err());

        let project_dir = tmp.path().join("Mon_Ianseo-2026");
        fs::create_dir_all(&project_dir).unwrap();
        fs::write(project_dir.join("Dockerfile"), "FROM php:8.3\n").unwrap();
        fs::write(project_dir.join("docker-compose.yml"), "services: {}\n").unwrap();

        let insp = validate_existing_workspace(&project_dir, None).unwrap();
        assert!(insp.is_valid_stack);
        assert_eq!(insp.compose_project_name, "mon_ianseo-2026");

        // Explicit COMPOSE_PROJECT_NAME in .env takes precedence
        fs::write(
            project_dir.join(".env"),
            "COMPOSE_PROJECT_NAME=Club_Tir_Arc\n",
        )
        .unwrap();
        let insp2 = validate_existing_workspace(&project_dir, None).unwrap();
        assert!(insp2.has_env);
        assert_eq!(insp2.compose_project_name, "club_tir_arc");
    }

    #[test]
    fn preferences_round_trip() {
        let tmp = TempDir::new().unwrap();
        let prefs_path = tmp.path().join("prefs.json");
        let prefs = AppPreferences {
            workspace_path: Some("/home/archer/ianseo-docker".to_string()),
            adopted_existing: true,
            custom_docker_path: None,
            deployed_stack_hash: Some("abc123".to_string()),
            auto_update_app: false,
            auto_start_docker_consent: true,
            stop_docker_on_exit: false,
        };
        save_preferences_to(&prefs_path, &prefs).unwrap();
        let loaded = load_preferences_from(&prefs_path);
        assert_eq!(loaded, prefs);

        // Legacy preferences.json without newer keys should keep safe defaults
        let legacy_path = tmp.path().join("legacy.json");
        fs::write(
            &legacy_path,
            r#"{"workspacePath":"/tmp/ws","adoptedExisting":false}"#,
        )
        .unwrap();
        let legacy = load_preferences_from(&legacy_path);
        assert!(legacy.auto_update_app);
        assert!(!legacy.auto_start_docker_consent);
        assert!(!legacy.stop_docker_on_exit);
    }

    #[test]
    fn stack_backup_list_and_restore_rolls_back_cleanly() {
        let embedded = TempDir::new().unwrap();
        let target = TempDir::new().unwrap();
        make_fake_embedded_stack(embedded.path(), "v1");
        deploy_embedded_stack(embedded.path(), target.path()).unwrap();

        make_fake_embedded_stack(embedded.path(), "v2");
        deploy_embedded_stack(embedded.path(), target.path()).unwrap();

        let backups = list_stack_backups(target.path());
        assert_eq!(backups.len(), 1);
        assert!(restore_stack_backup(target.path(), "../evil").is_err());

        let count = restore_stack_backup(target.path(), &backups[0].name).unwrap();
        assert_eq!(count, STACK_FILES.len());
        let dockerfile = fs::read_to_string(target.path().join("Dockerfile")).unwrap();
        assert!(dockerfile.contains("v1"));
    }
}
