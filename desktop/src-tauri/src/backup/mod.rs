use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

use crate::workspace::resolve_backup_dir;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CompetitionSyncRow {
    pub code: String,
    pub state: String,
    pub file_name: String,
    pub size_display: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct BackupStatusSummary {
    pub pictures_enabled: Option<bool>,
    pub history_keep: Option<u32>,
    pub history_count: Option<usize>,
    pub archived_count: Option<usize>,
    pub overwrite_enabled: Option<bool>,
    pub competitions: Vec<CompetitionSyncRow>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LocalBackupFile {
    pub file_name: String,
    pub full_path: String,
    pub size_bytes: u64,
    pub modified_at: String,
    pub category: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BackupOverview {
    pub backup_root: String,
    pub container_running: bool,
    pub live_status: Option<BackupStatusSummary>,
    pub competitions: Vec<LocalBackupFile>,
    pub history: Vec<LocalBackupFile>,
    pub archived: Vec<LocalBackupFile>,
    pub sql_backups: Vec<LocalBackupFile>,
    pub notice: Option<String>,
}

/// Parse structured JSON stdout from `ianseo-backup status --json`.
/// Safely handles competition codes or filenames containing whitespace.
pub fn parse_ianseo_backup_status_json(raw: &str) -> Option<BackupStatusSummary> {
    let trimmed = raw.trim();
    if !trimmed.starts_with('{') {
        return None;
    }
    serde_json::from_str::<BackupStatusSummary>(trimmed).ok()
}

/// Parse the stdout of `docker compose exec -T web ianseo-backup status` produced by
/// `web/ianseo_backup.php` (legacy tabular fallback when `--json` is unavailable).
pub fn parse_ianseo_backup_status(raw: &str) -> BackupStatusSummary {
    if let Some(parsed) = parse_ianseo_backup_status_json(raw) {
        return parsed;
    }

    let mut summary = BackupStatusSummary::default();
    let mut in_table = false;

    for line in raw.replace("\r\n", "\n").lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("Pictures") {
            if let Some((_, val)) = rest.split_once(':') {
                summary.pictures_enabled = Some(val.trim().eq_ignore_ascii_case("enabled"));
            }
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("History keep") {
            if let Some((_, val)) = rest.split_once(':') {
                let first_num = val.split_whitespace().next().and_then(|s| s.parse::<u32>().ok());
                summary.history_keep = first_num;
                if let Some(paren_start) = val.find('(') {
                    let count_num = val[paren_start + 1..]
                        .split_whitespace()
                        .next()
                        .and_then(|s| s.parse::<usize>().ok());
                    summary.history_count = count_num;
                }
            }
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("Archived") {
            if let Some((_, val)) = rest.split_once(':') {
                summary.archived_count = val
                    .split_whitespace()
                    .next()
                    .and_then(|s| s.parse::<usize>().ok());
            }
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("Overwrite") {
            if let Some((_, val)) = rest.split_once(':') {
                summary.overwrite_enabled = Some(val.trim().to_ascii_lowercase().starts_with("enabled"));
            }
            continue;
        }

        if trimmed.starts_with("----") {
            in_table = true;
            continue;
        }
        if !in_table {
            continue;
        }

        let parts: Vec<&str> = trimmed.split_whitespace().collect();
        if parts.len() >= 4 {
            let code = parts[0].to_string();
            let state = parts[1].to_string();
            let file_name = parts[2].to_string();
            let size_display = parts[3..].join(" ");
            summary.competitions.push(CompetitionSyncRow {
                code,
                state,
                file_name,
                size_display,
            });
        }
    }

    summary
}

fn scan_directory_files(dir: &Path, category: &str, ext: &str) -> Vec<LocalBackupFile> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let matches_ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case(ext))
            .unwrap_or(false);
        if !matches_ext {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        let modified_at = meta
            .modified()
            .ok()
            .map(|t| DateTime::<Utc>::from(t).format("%Y-%m-%d %H:%M UTC").to_string())
            .unwrap_or_default();
        let file_name = entry.file_name().to_string_lossy().to_string();
        files.push(LocalBackupFile {
            file_name,
            full_path: path.display().to_string(),
            size_bytes: meta.len(),
            modified_at,
            category: category.to_string(),
        });
    }
    files.sort_by(|a, b| b.modified_at.cmp(&a.modified_at).then(a.file_name.cmp(&b.file_name)));
    files
}

fn scan_archived_files(archived_dir: &Path) -> Vec<LocalBackupFile> {
    let mut files = scan_directory_files(archived_dir, "archived", "ianseo");
    let Ok(entries) = fs::read_dir(archived_dir) else {
        return files;
    };
    for entry in entries.flatten() {
        let sub = entry.path();
        if !sub.is_dir() {
            continue;
        }
        let sub_name = entry.file_name().to_string_lossy().to_string();
        if !sub_name.starts_with("reset_") && !sub_name.starts_with("pre-sql-restore_") {
            continue;
        }
        for mut nested in scan_directory_files(&sub, "archived", "ianseo") {
            nested.file_name = format!("{sub_name}/{}", nested.file_name);
            files.push(nested);
        }
    }
    files.sort_by(|a, b| b.modified_at.cmp(&a.modified_at).then(a.file_name.cmp(&b.file_name)));
    files
}

/// Inspect the host backup directory (`competitions/`, `history/`, `archived/`, and `.sql` files).
pub fn scan_local_backups(
    workspace_dir: &Path,
    container_running: bool,
    live_status: Option<BackupStatusSummary>,
    notice: Option<String>,
) -> BackupOverview {
    let root = resolve_backup_dir(workspace_dir);
    let competitions = scan_directory_files(&root.join("competitions"), "competitions", "ianseo");
    let history = scan_directory_files(&root.join("history"), "history", "ianseo");
    let archived = scan_archived_files(&root.join("archived"));
    let sql_backups = scan_directory_files(&root, "sql", "sql");

    BackupOverview {
        backup_root: root.display().to_string(),
        container_running,
        live_status,
        competitions,
        history,
        archived,
        sql_backups,
        notice,
    }
}

fn validate_safe_file_name(name: &str) -> Result<(), String> {
    if name.trim().is_empty()
        || name.contains('/')
        || name.contains('\\')
        || name.contains("..")
        || name.starts_with('.')
    {
        return Err("Nom de fichier invalide.".to_string());
    }
    Ok(())
}

fn validate_restore_relative_path(category: &str, rel_name: &str) -> Result<(PathBuf, String), String> {
    if category == "archived" && rel_name.contains('/') {
        let parts: Vec<&str> = rel_name.split('/').collect();
        if parts.len() != 2 {
            return Err("Chemin d'archive invalide.".to_string());
        }
        let sub = parts[0];
        let base = parts[1];
        if (!sub.starts_with("reset_") && !sub.starts_with("pre-sql-restore_"))
            || validate_safe_file_name(sub).is_err()
            || validate_safe_file_name(base).is_err()
        {
            return Err("Chemin d'archive invalide.".to_string());
        }
        return Ok((PathBuf::from(sub).join(base), base.to_string()));
    }
    validate_safe_file_name(rel_name)?;
    Ok((PathBuf::from(rel_name), rel_name.to_string()))
}

/// Verify that a file looks like a valid `.ianseo` archive (PHP `gzcompress()` uses zlib header).
pub fn validate_ianseo_archive(path: &Path) -> Result<(), String> {
    if !path.is_file() {
        return Err("Le fichier .ianseo sélectionné est introuvable.".to_string());
    }
    let has_ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("ianseo"))
        .unwrap_or(false);
    if !has_ext {
        return Err("Veuillez sélectionner un fichier au format .ianseo.".to_string());
    }
    let file = File::open(path).map_err(|e| format!("Impossible de lire le fichier .ianseo : {e}"))?;
    let mut header = Vec::with_capacity(4);
    file.take(4)
        .read_to_end(&mut header)
        .map_err(|e| format!("Impossible de lire le fichier .ianseo : {e}"))?;
    if header.len() < 4 {
        return Err("Le fichier .ianseo est vide ou incomplet.".to_string());
    }
    // PHP gzcompress() outputs a standard zlib header (CMF=0x78, FLG check: (cmf*256+flg)%31 == 0).
    let cmf = header[0];
    let flg = header[1];
    let valid_zlib = cmf == 0x78 && (((cmf as u16) * 256 + (flg as u16)) % 31 == 0);
    if !valid_zlib {
        return Err(
            "Ce fichier ne semble pas être une archive .ianseo valide (flux compressé non reconnu)."
                .to_string(),
        );
    }
    Ok(())
}

/// Copy an external `.ianseo` file into `<backup_dir>/competitions/` so `ianseo-backup import`
/// (or startup auto-import) loads it cleanly into MySQL.
pub fn stage_ianseo_file_for_import(workspace_dir: &Path, source_file: &Path) -> Result<PathBuf, String> {
    validate_ianseo_archive(source_file)?;
    let file_name = source_file
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| "Nom de fichier .ianseo invalide.".to_string())?;
    validate_safe_file_name(file_name)?;

    let comp_dir = resolve_backup_dir(workspace_dir).join("competitions");
    fs::create_dir_all(&comp_dir)
        .map_err(|e| format!("Impossible de créer le dossier backups/competitions : {e}"))?;

    let target = comp_dir.join(file_name);
    fs::copy(source_file, &target)
        .map_err(|e| format!("Impossible de copier le fichier .ianseo : {e}"))?;
    Ok(target)
}

/// Derive a clean target filename when restoring a timestamped file from `history/` or `archived/`.
/// Example: `CITEST01_20260601-120000_pre-import.ianseo` -> `CITEST01.ianseo`.
pub fn restored_competition_filename(snapshot_name: &str) -> String {
    let stem = snapshot_name
        .strip_suffix(".ianseo")
        .or_else(|| snapshot_name.strip_suffix(".IANSEO"))
        .unwrap_or(snapshot_name);

    let base = if let Some(idx) = stem.find("_deleted_") {
        &stem[..idx]
    } else {
        // Look for `_YYYYMMDD-HHMMSS` timestamp suffix created by ianseo_backup.php
        let bytes = stem.as_bytes();
        let mut found = None;
        for i in 0..bytes.len().saturating_sub(15) {
            if bytes[i] == b'_'
                && bytes[i + 9] == b'-'
                && bytes[i + 1..i + 9].iter().all(u8::is_ascii_digit)
                && bytes[i + 10..i + 16].iter().all(u8::is_ascii_digit)
            {
                found = Some(i);
                break;
            }
        }
        match found {
            Some(idx) if idx > 0 => &stem[..idx],
            _ => stem,
        }
    };

    format!("{base}.ianseo")
}

/// Restore a file from `history/` or `archived/` (including `archived/reset_*/*`) into `competitions/`.
pub fn restore_local_backup_file(
    workspace_dir: &Path,
    category: &str,
    file_name: &str,
) -> Result<PathBuf, String> {
    if category != "history" && category != "archived" {
        return Err("Catégorie de sauvegarde non reconnue (history ou archived attendu).".to_string());
    }
    let (rel_path, base_name) = validate_restore_relative_path(category, file_name)?;

    let root = resolve_backup_dir(workspace_dir);
    let src = root.join(category).join(rel_path);
    validate_ianseo_archive(&src)?;

    let comp_dir = root.join("competitions");
    fs::create_dir_all(&comp_dir)
        .map_err(|e| format!("Impossible de préparer backups/competitions : {e}"))?;

    let target_name = restored_competition_filename(&base_name);
    let dst = comp_dir.join(target_name);
    fs::copy(&src, &dst)
        .map_err(|e| format!("Impossible de restaurer la sauvegarde {file_name} : {e}"))?;
    Ok(dst)
}

/// Move active competition backups and `.sync_state.json` into `backups/archived/<prefix>_<ts>/`.
pub fn archive_active_competitions_with_prefix(
    workspace_dir: &Path,
    prefix: &str,
) -> Result<Option<PathBuf>, String> {
    let root = resolve_backup_dir(workspace_dir);
    let comp_dir = root.join("competitions");
    let state_file = root.join(".sync_state.json");

    let comp_files: Vec<PathBuf> = fs::read_dir(&comp_dir)
        .ok()
        .map(|entries| {
            entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.is_file()
                        && p.extension()
                            .and_then(|e| e.to_str())
                            .map(|ext| ext.eq_ignore_ascii_case("ianseo"))
                            .unwrap_or(false)
                })
                .collect()
        })
        .unwrap_or_default();

    if comp_files.is_empty() && !state_file.is_file() {
        return Ok(None);
    }

    let archive_dir = root
        .join("archived")
        .join(format!("{prefix}_{}", Utc::now().format("%Y%m%d-%H%M%S")));
    fs::create_dir_all(&archive_dir)
        .map_err(|e| format!("Impossible de créer le dossier d'archive : {e}"))?;

    for file in comp_files {
        if let Some(name) = file.file_name() {
            let dst = archive_dir.join(name);
            fs::rename(&file, &dst)
                .or_else(|_| fs::copy(&file, &dst).and_then(|_| fs::remove_file(&file)))
                .map_err(|e| format!("Impossible d'archiver {} : {e}", file.display()))?;
        }
    }

    if state_file.is_file() {
        let dst = archive_dir.join(".sync_state.json");
        let _ = fs::rename(&state_file, &dst).or_else(|_| {
            fs::copy(&state_file, &dst).and_then(|_| fs::remove_file(&state_file))
        });
    }

    Ok(Some(archive_dir))
}

/// Move active competition backups and `.sync_state.json` into `backups/archived/reset_<ts>/`
/// so a full reset yields a clean empty Ianseo without irreversibly destroying user data.
pub fn archive_active_competitions_for_reset(workspace_dir: &Path) -> Result<Option<PathBuf>, String> {
    archive_active_competitions_with_prefix(workspace_dir, "reset")
}

/// RGPD end-of-season cleanup: remove archived competitions, history snapshots, and old
/// auto-created `pre-reset-*.sql` / `pre-restore-*.sql` dumps without touching active `competitions/`.
pub fn purge_archived_and_safety_dumps(workspace_dir: &Path) -> Result<usize, String> {
    let root = resolve_backup_dir(workspace_dir);
    let mut removed = 0usize;

    for dir_name in ["archived", "history"] {
        let dir = root.join(dir_name);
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

    if let Ok(entries) = fs::read_dir(&root) {
        for entry in entries.flatten() {
            let p = entry.path();
            if !p.is_file() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            if (name.starts_with("pre-reset-") || name.starts_with("pre-restore-"))
                && name.ends_with(".sql")
                && fs::remove_file(&p).is_ok()
            {
                removed += 1;
            }
        }
    }

    Ok(removed)
}

/// Basic validation before piping a `.sql` file into `mysql` (reads at most 4 KiB).
pub fn validate_sql_restore_file(path: &Path) -> Result<(), String> {
    if !path.is_file() {
        return Err("Le fichier de sauvegarde SQL est introuvable.".to_string());
    }
    let meta = fs::metadata(path)
        .map_err(|e| format!("Impossible d'inspecter le fichier SQL : {e}"))?;
    if meta.len() == 0 {
        return Err("Le fichier SQL sélectionné est vide.".to_string());
    }
    let file = File::open(path).map_err(|e| format!("Impossible de lire le fichier SQL : {e}"))?;
    let mut buf = Vec::with_capacity(4096);
    file.take(4096)
        .read_to_end(&mut buf)
        .map_err(|e| format!("Impossible de lire le fichier SQL : {e}"))?;
    let sample = String::from_utf8_lossy(&buf).to_ascii_uppercase();
    let looks_sql = sample.contains("MYSQL")
        || sample.contains("CREATE TABLE")
        || sample.contains("INSERT INTO")
        || sample.contains("DROP TABLE")
        || sample.contains("LOCK TABLES")
        || sample.contains("SET @")
        || sample.contains("SET SQL_MODE")
        || sample.contains("/*!");
    if !looks_sql {
        return Err(
            "Ce fichier ne ressemble pas à une sauvegarde SQL MySQL valide (aucune instruction SQL reconnue)."
                .to_string(),
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn fake_zlib_ianseo_bytes() -> Vec<u8> {
        // Minimal valid zlib header (0x78, 0x9C -> (120*256+156)%31 == 0) + payload
        vec![0x78, 0x9C, 0x03, 0x00, 0x00, 0x00, 0x00, 0x01]
    }

    #[test]
    fn parses_ianseo_backup_status_output() {
        let sample = "\
Ianseo Competition Backup Status
================================
Backup root : /backups
Pictures    : enabled
History keep: 10 per competition (4 file(s) stored)
Archived    : 2 file(s)
Overwrite   : enabled (with pre-import snapshot)

CODE                 STATE              BACKUP FILE                  SIZE
-------------------- ------------------ ---------------------------- ----------
22222222             in-sync            22222222.ianseo              42.5 KB
CITEST01             db-modified        CITEST01.ianseo              128.0 KB
NEWCOMP              pending-import     NEWCOMP.ianseo               15.2 KB
";
        let parsed = parse_ianseo_backup_status(sample);
        assert_eq!(parsed.pictures_enabled, Some(true));
        assert_eq!(parsed.history_keep, Some(10));
        assert_eq!(parsed.history_count, Some(4));
        assert_eq!(parsed.archived_count, Some(2));
        assert_eq!(parsed.overwrite_enabled, Some(true));
        assert_eq!(parsed.competitions.len(), 3);
        assert_eq!(parsed.competitions[0].code, "22222222");
        assert_eq!(parsed.competitions[0].state, "in-sync");
        assert_eq!(parsed.competitions[1].size_display, "128.0 KB");
        assert_eq!(parsed.competitions[2].state, "pending-import");
    }

    #[test]
    fn parses_ianseo_backup_status_json_with_spaces() {
        let sample = r#"{
            "picturesEnabled": true,
            "historyKeep": 10,
            "historyCount": 3,
            "archivedCount": 1,
            "overwriteEnabled": false,
            "competitions": [
                {
                    "code": "CLUB 2026",
                    "state": "in-sync",
                    "fileName": "CLUB 2026.ianseo",
                    "sizeDisplay": "42.5 KB"
                }
            ]
        }"#;
        let parsed = parse_ianseo_backup_status_json(sample).expect("valid JSON status");
        assert_eq!(parsed.pictures_enabled, Some(true));
        assert_eq!(parsed.history_keep, Some(10));
        assert_eq!(parsed.history_count, Some(3));
        assert_eq!(parsed.archived_count, Some(1));
        assert_eq!(parsed.overwrite_enabled, Some(false));
        assert_eq!(parsed.competitions.len(), 1);
        assert_eq!(parsed.competitions[0].code, "CLUB 2026");
        assert_eq!(parsed.competitions[0].file_name, "CLUB 2026.ianseo");
    }

    #[test]
    fn restores_snapshot_filename_cleanly() {
        assert_eq!(
            restored_competition_filename("CITEST01_20260601-143022_pre-import.ianseo"),
            "CITEST01.ianseo"
        );
        assert_eq!(
            restored_competition_filename("COMP_2026_deleted_20260601-143022.ianseo"),
            "COMP_2026.ianseo"
        );
        assert_eq!(
            restored_competition_filename("SIMPLE.ianseo"),
            "SIMPLE.ianseo"
        );
    }

    #[test]
    fn stage_restore_and_archive_work_and_block_traversal() {
        let tmp = TempDir::new().unwrap();
        let src_dir = TempDir::new().unwrap();

        // Reject invalid non-zlib file
        let bad_file = src_dir.path().join("bad.ianseo");
        fs::write(&bad_file, b"plain text not zlib").unwrap();
        assert!(stage_ianseo_file_for_import(tmp.path(), &bad_file).is_err());

        // Stage valid archive
        let good_file = src_dir.path().join("CLUB2026.ianseo");
        fs::write(&good_file, fake_zlib_ianseo_bytes()).unwrap();
        let staged = stage_ianseo_file_for_import(tmp.path(), &good_file).unwrap();
        assert!(staged.is_file());

        // Reject path traversal on restore
        assert!(restore_local_backup_file(tmp.path(), "history", "../secret.ianseo").is_err());

        // Restore from history
        let hist_dir = tmp.path().join("backups/history");
        fs::create_dir_all(&hist_dir).unwrap();
        fs::write(
            hist_dir.join("CLUB2026_20260601-101500_shutdown.ianseo"),
            fake_zlib_ianseo_bytes(),
        )
        .unwrap();
        let restored = restore_local_backup_file(
            tmp.path(),
            "history",
            "CLUB2026_20260601-101500_shutdown.ianseo",
        )
        .unwrap();
        assert_eq!(restored.file_name().unwrap(), "CLUB2026.ianseo");

        // Archive for full reset moves competitions without deleting data
        fs::write(tmp.path().join("backups/.sync_state.json"), "{}").unwrap();
        let archived_dir = archive_active_competitions_for_reset(tmp.path())
            .unwrap()
            .expect("archive dir created");
        assert!(archived_dir.join("CLUB2026.ianseo").is_file());
        assert!(!tmp.path().join("backups/competitions/CLUB2026.ianseo").exists());
    }

    #[test]
    fn purge_removes_history_archived_and_safety_dumps_while_preserving_competitions() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path().join("backups");
        fs::create_dir_all(root.join("competitions")).unwrap();
        fs::create_dir_all(root.join("history")).unwrap();
        fs::create_dir_all(root.join("archived/reset_20260101-120000")).unwrap();

        fs::write(root.join("competitions/ACTIVE.ianseo"), fake_zlib_ianseo_bytes()).unwrap();
        fs::write(
            root.join("history/ACTIVE_20260101-100000_auto.ianseo"),
            fake_zlib_ianseo_bytes(),
        )
        .unwrap();
        fs::write(
            root.join("archived/OLD_deleted_20260101-110000.ianseo"),
            fake_zlib_ianseo_bytes(),
        )
        .unwrap();
        fs::write(
            root.join("archived/reset_20260101-120000/OLD2.ianseo"),
            fake_zlib_ianseo_bytes(),
        )
        .unwrap();
        fs::write(root.join("pre-reset-20260101-120000.sql"), "CREATE TABLE t (id INT);").unwrap();
        fs::write(root.join("manual-keep.sql"), "CREATE TABLE t (id INT);").unwrap();

        let removed = purge_archived_and_safety_dumps(tmp.path()).unwrap();
        assert_eq!(removed, 4);
        assert!(root.join("competitions/ACTIVE.ianseo").is_file());
        assert!(root.join("manual-keep.sql").is_file());
        assert!(fs::read_dir(root.join("history")).unwrap().next().is_none());
        assert!(fs::read_dir(root.join("archived")).unwrap().next().is_none());
        assert!(!root.join("pre-reset-20260101-120000.sql").exists());
    }

    #[test]
    fn validates_sql_restore_files() {
        let tmp = TempDir::new().unwrap();
        let bad = tmp.path().join("notes.sql");
        fs::write(&bad, "Bonjour ceci n'est pas du SQL").unwrap();
        assert!(validate_sql_restore_file(&bad).is_err());

        let good = tmp.path().join("dump.sql");
        fs::write(&good, "-- MySQL dump 10.13\nCREATE TABLE Tournament (ToId INT);\n").unwrap();
        assert!(validate_sql_restore_file(&good).is_ok());
    }
}
