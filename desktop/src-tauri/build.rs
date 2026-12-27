use std::fs;
use std::path::{Path, PathBuf};

/// Files from the repository root embedded inside the desktop app bundle
/// so non-technical users never need Git or a manual ZIP download.
const STACK_FILES: &[&str] = &[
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

fn main() {
    let manifest_dir = PathBuf::from(
        std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR must be set"),
    );
    let repo_root = manifest_dir
        .parent()
        .and_then(Path::parent)
        .expect("desktop/src-tauri must live inside repository root");
    let target_stack_dir = manifest_dir.join("resources").join("stack");

    if target_stack_dir.exists() {
        fs::remove_dir_all(&target_stack_dir)
            .expect("failed to clean generated resources/stack directory");
    }
    fs::create_dir_all(&target_stack_dir)
        .expect("failed to create resources/stack directory");

    for rel in STACK_FILES {
        let src = repo_root.join(rel);
        println!("cargo:rerun-if-changed={}", src.display());

        let raw = fs::read_to_string(&src)
            .unwrap_or_else(|e| panic!("failed to read stack file {}: {e}", src.display()));
        // Normalize CRLF -> LF so Linux containers never choke on Windows line endings.
        let normalized = raw.replace("\r\n", "\n");

        let dst = target_stack_dir.join(rel);
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent)
                .unwrap_or_else(|e| panic!("failed to create dir {}: {e}", parent.display()));
        }
        fs::write(&dst, normalized)
            .unwrap_or_else(|e| panic!("failed to write embedded stack file {}: {e}", dst.display()));
    }

    tauri_build::build();
}
