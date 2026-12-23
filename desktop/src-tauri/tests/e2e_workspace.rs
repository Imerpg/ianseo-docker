use ianseo_docker_desktop_lib::backup::{
    archive_active_competitions_for_reset, restore_local_backup_file, scan_local_backups,
    stage_ianseo_file_for_import,
};
use ianseo_docker_desktop_lib::config::{
    generate_strong_password, load_settings_from_workspace, save_settings_to_workspace,
    EnvSettings, DEFAULT_PASSWORD_LEN,
};
use ianseo_docker_desktop_lib::workspace::{
    deploy_embedded_stack, inspect_workspace, list_stack_backups, restore_stack_backup,
    validate_existing_workspace, STACK_FILES,
};
use std::fs;
use std::path::PathBuf;
use tempfile::TempDir;

fn real_embedded_stack_dir() -> PathBuf {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let generated = manifest_dir.join("resources").join("stack");
    if generated.is_dir() {
        generated
    } else {
        manifest_dir
            .parent()
            .and_then(|p| p.parent())
            .expect("repo root")
            .to_path_buf()
    }
}

#[test]
fn end_to_end_workspace_deploy_env_adopt_rollback_and_backups() {
    let stack_src = real_embedded_stack_dir();
    let workspace = TempDir::new().unwrap();

    // 1. Deploy the real repository stack (Dockerfile, docker-compose.yml, web/*)
    let report = deploy_embedded_stack(&stack_src, workspace.path()).unwrap();
    assert_eq!(report.files_written, STACK_FILES.len());
    assert!(workspace.path().join("docker-compose.yml").is_file());
    assert!(workspace.path().join("web/web_prep.sh").is_file());

    // Ensure embedded shell scripts have Unix LF endings (never CRLF)
    let prep = fs::read_to_string(workspace.path().join("web/web_prep.sh")).unwrap();
    assert!(!prep.contains('\r'), "web_prep.sh must use LF line endings");

    // 2. Save CSPRNG-hardened .env preserving comments from .env.example
    let settings = EnvSettings {
        web_port: 8080,
        web_bind_address: "0.0.0.0".to_string(),
        mysql_password: generate_strong_password(DEFAULT_PASSWORD_LEN),
        mysql_root_password: generate_strong_password(DEFAULT_PASSWORD_LEN),
        ianseo_modules: "GUIDE".to_string(),
        ..Default::default()
    };
    save_settings_to_workspace(workspace.path(), &settings).unwrap();
    let (reloaded, has_env) = load_settings_from_workspace(workspace.path()).unwrap();
    assert!(has_env);
    assert_eq!(reloaded.web_port, 8080);
    assert_eq!(reloaded.ianseo_modules, "GUIDE");
    assert!(!reloaded.security_warnings().high_risk);

    // 3. Adopt existing workspace without modifying .env or backups
    let adopted = validate_existing_workspace(workspace.path(), Some(&stack_src)).unwrap();
    assert!(adopted.is_valid_stack);
    assert!(adopted.has_env);
    assert!(!adopted.stack_update_available);

    // 4. Simulate a local stack modification followed by sync + rollback via .app-backup/
    let dockerfile_path = workspace.path().join("Dockerfile");
    let original_dockerfile = fs::read_to_string(&dockerfile_path).unwrap();
    fs::write(&dockerfile_path, format!("{original_dockerfile}# local-custom-marker\n")).unwrap();

    let insp_dirty = inspect_workspace(workspace.path(), Some(&stack_src));
    assert!(insp_dirty.stack_update_available);

    let sync_report = deploy_embedded_stack(&stack_src, workspace.path()).unwrap();
    assert!(sync_report.backup_dir.is_some());
    let stack_backups = list_stack_backups(workspace.path());
    assert_eq!(stack_backups.len(), 1);

    restore_stack_backup(workspace.path(), &stack_backups[0].name).unwrap();
    let restored_dockerfile = fs::read_to_string(&dockerfile_path).unwrap();
    assert!(restored_dockerfile.contains("# local-custom-marker"));

    // 5. Stage a valid .ianseo archive, inspect local overview, archive on full reset, then restore
    let drop_dir = TempDir::new().unwrap();
    let sample_ianseo = drop_dir.path().join("TOUR2026.ianseo");
    fs::write(&sample_ianseo, [0x78u8, 0x9C, 0x03, 0x00, 0x00, 0x00, 0x00, 0x01]).unwrap();
    stage_ianseo_file_for_import(workspace.path(), &sample_ianseo).unwrap();

    let overview = scan_local_backups(workspace.path(), false, None, None);
    assert_eq!(overview.competitions.len(), 1);

    let archived_reset = archive_active_competitions_for_reset(workspace.path())
        .unwrap()
        .expect("reset archive dir");
    assert!(archived_reset.join("TOUR2026.ianseo").is_file());

    // Copy back from history/archived simulation
    fs::create_dir_all(workspace.path().join("backups/archived")).unwrap();
    fs::copy(
        archived_reset.join("TOUR2026.ianseo"),
        workspace
            .path()
            .join("backups/archived/TOUR2026_deleted_20260601-120000.ianseo"),
    )
    .unwrap();
    let restored = restore_local_backup_file(
        workspace.path(),
        "archived",
        "TOUR2026_deleted_20260601-120000.ianseo",
    )
    .unwrap();
    assert_eq!(restored.file_name().unwrap(), "TOUR2026.ianseo");
}
