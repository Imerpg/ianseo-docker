#!/bin/bash

# ============================================================
#  ianseo-backup — CLI wrapper for Ianseo competition backup/import
#    Uses flock to serialize concurrent export/import runs.
#
#  Usage:
#    ianseo-backup export [--force] [--quiet-unchanged] [--no-archive] [--reason=LABEL]
#    ianseo-backup import [--force] [--quiet-unchanged]
#    ianseo-backup status
# ============================================================

set -euo pipefail

INSTALL_DIR="${IANSEO_INSTALL_DIR:-/var/www/html/ianseo}"
PHP_ENGINE="/usr/local/lib/ianseo/ianseo_backup.php"
LOCK_FILE="/tmp/ianseo-backup.lock"
LOCK_WAIT="${IANSEO_BACKUP_LOCK_WAIT:-60}"
DB_HOST="${DB_HOST:-db}"
MYSQL_SSL_SKIP="${MYSQL_SSL_SKIP:-1}"

log_msg()
{
    local level="$1"
    local detail="$2"
    local ts
    ts="$(date -u +"%Y-%m-%dT%H:%M:%SZ")"
    local line="${ts} [${level}] ianseo-backup: ${detail}"
    if [ "$level" = "WARN" ] || [ "$level" = "ERROR" ]; then
        printf '%s\n' "$line" >&2
    else
        printf '%s\n' "$line"
    fi
}

usage()
{
    cat << 'EOF'
Usage: ianseo-backup <export|import|status> [options]

Commands:
  export   Export all competitions that changed in MySQL to /backups/competitions/*.ianseo
  import   Import missing or modified /backups/competitions/*.ianseo archives into MySQL
  status   Show synchronization status between MySQL and /backups/competitions

Options:
  --force            Export/import even when checksums are unchanged
  --quiet-unchanged  Suppress INFO logs when nothing changed
  --no-archive       (export) Do not archive competitions missing from DB
  --reason=LABEL     (export) Tag history snapshot filename and logs
  --code=CODE        (export) Target a single competition code in MySQL
  --file=NAME.ianseo (import) Target a single archive inside /backups/competitions/
  --json             (status) Emit machine-readable JSON output
  -h, --help         Show this help message
EOF
}

if [ $# -eq 0 ] || [ "${1:-}" = "-h" ] || [ "${1:-}" = "--help" ]; then
    usage
    exit 0
fi

if [ ! -f "$PHP_ENGINE" ]; then
    log_msg "ERROR" "backup engine not found at ${PHP_ENGINE}"
    exit 1
fi

if [ ! -f "${INSTALL_DIR}/Common/config.inc.php" ]; then
    log_msg "WARN" "Ianseo is not configured yet (${INSTALL_DIR}/Common/config.inc.php missing)"
    exit 1
fi

# Verify MySQL is reachable before acquiring the lock / invoking PHP
if [ -n "${MYSQL_USER:-}" ] && [ -n "${MYSQL_PASSWORD:-}" ]; then
    MYSQL_SSL_ARGS=()
    if [ "$MYSQL_SSL_SKIP" = "1" ]; then
        MYSQL_SSL_ARGS+=(--skip-ssl)
    fi
    if ! MYSQL_PWD="${MYSQL_PASSWORD}" mysqladmin ping \
        --connect-timeout=3 -h "${DB_HOST}" -u "${MYSQL_USER}" \
        ${MYSQL_SSL_ARGS[@]+"${MYSQL_SSL_ARGS[@]}"} > /dev/null 2>&1; then
        log_msg "WARN" "database server ${DB_HOST} is not reachable — skipping ${1}"
        exit 1
    fi
fi

# Serialize concurrent runs (periodic loop, shutdown hook, manual exec)
exec 9>"$LOCK_FILE"
if ! flock -w "$LOCK_WAIT" 9; then
    log_msg "WARN" "another backup/import process is still running (lock timeout after ${LOCK_WAIT}s)"
    exit 1
fi

exec php "$PHP_ENGINE" "$@"
