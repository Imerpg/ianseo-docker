#!/bin/bash

# ============================================================
#  web_prep.sh — Ianseo preparation and startup script
# ============================================================

set -euo pipefail

# ------------------------------------------------------------
#  notify — single, centralised logging hook
#    Levels: INFO | OK | WARN | ERROR
#    WARN/ERROR are written to stderr; INFO/OK to stdout.
# ------------------------------------------------------------
notify()
{
    local level="$1"
    local context="$2"
    local detail="$3"
    local ts
    ts="$(date -u +"%Y-%m-%dT%H:%M:%SZ")"
    local line="${ts} [${level}] ${context}: ${detail}"

    if [ "$level" = "WARN" ] || [ "$level" = "ERROR" ]; then
        printf '%s\n' "$line" >&2
    else
        printf '%s\n' "$line"
    fi
    # Hook for future: send every level (or filter on ERROR/WARN):
    # curl -sf --connect-timeout 5 --max-time 10 -X POST "$WEBHOOK_URL" \
    #     -d "{\"text\":\"${line}\"}" || true
}

# ------------------------------------------------------------
#  Variables
# ------------------------------------------------------------
: "${IANSEO_VERSION:?IANSEO_VERSION must be set}"

# Validate IANSEO_VERSION format (YYYYMMDD)
if ! [[ "$IANSEO_VERSION" =~ ^[0-9]{8}$ ]]; then
    notify "ERROR" "validation" "IANSEO_VERSION must be in YYYYMMDD format (e.g., 20250210)"
    exit 1
fi
: "${MYSQL_USER:?MYSQL_USER must be set}"
: "${MYSQL_PASSWORD:?MYSQL_PASSWORD must be set}"
: "${MYSQL_DATABASE:?MYSQL_DATABASE must be set}"

if [ "$MYSQL_PASSWORD" = "ianseo" ]; then
    notify "WARN" "security" "MYSQL_PASSWORD is set to the default value — change it in .env before any network deployment"
fi

IANSEO_ZIP="/tmp/Ianseo_${IANSEO_VERSION}.zip"
DEFAULT_IANSEO_20250210_SHA256="a70a4acc1aebb1f9d01860e5e5dc15bcc949cf4488f1c44f72cc1a57d528f341"
IANSEO_ZIP_SHA256="${IANSEO_ZIP_SHA256:-}"
if [ -z "$IANSEO_ZIP_SHA256" ] && [ "$IANSEO_VERSION" = "20250210" ]; then
    IANSEO_ZIP_SHA256="$DEFAULT_IANSEO_20250210_SHA256"
fi
INSTALL_DIR="/var/www/html/ianseo"
EXTRACTED_MARKER="$INSTALL_DIR/.ianseo_extracted"
READY_FILE="/tmp/ianseo.ready"
INDEX_PHP="$INSTALL_DIR/Install/index.php"
CONFIG_FILE="$INSTALL_DIR/Common/config.inc.php"
DB_HOST="${DB_HOST:-db}"
MYSQL_SSL_SKIP="${MYSQL_SSL_SKIP:-1}"
IANSEO_URL="${IANSEO_URL:-http://localhost/ianseo/Update/index-action.php}"
if [[ "$IANSEO_URL" == *".."* ]] || ! [[ "$IANSEO_URL" =~ ^http://(localhost|127\.0\.0\.1)(:[0-9]+)?/ianseo/Update/[A-Za-z0-9._/-]*$ ]]; then
    notify "ERROR" "validation" "IANSEO_URL must target container localhost (/ianseo/Update/...) without traversal or special characters"
    exit 1
fi
IANSEO_AUTO_UPDATE="${IANSEO_AUTO_UPDATE:-0}"
IANSEO_UI_OVERLAY="${IANSEO_UI_OVERLAY:-1}"
IANSEO_UPDATE_USER="${IANSEO_UPDATE_USER:-}"
IANSEO_UPDATE_PASS="${IANSEO_UPDATE_PASS:-}"
IANSEO_UPDATE_FORCE="${IANSEO_UPDATE_FORCE:-0}"

IANSEO_MODULES="${IANSEO_MODULES:-none}"
IANSEO_MODULES_LANG="${IANSEO_MODULES_LANG:-fr}"
CUSTOM_DIR="$INSTALL_DIR/Modules/Custom"
MODULES_MARKER="$CUSTOM_DIR/.installed_modules"
# Pinned immutable commit tarball and expected SHA-256 of Steph-Krs/IanseoModules
# (downloads the pinned commit archive directly — never executes remote install.sh or mutable main)
MODULES_TARBALL_REF="${IANSEO_MODULES_REF:-01774ecd34bd8fd5e9545995a3fa3464f411b336}"
MODULES_TARBALL_SHA256="${IANSEO_MODULES_SHA256:-b90a5bfc579c55d250051d362accef55920cbf5796541f201c5ba0a7df1f4872}"
MODULES_TARBALL_URL="https://github.com/Steph-Krs/IanseoModules/archive/${MODULES_TARBALL_REF}.tar.gz"

BACKUP_CMD="/usr/local/bin/ianseo-backup"
IANSEO_BACKUP_ENABLED="${IANSEO_BACKUP_ENABLED:-1}"
IANSEO_BACKUP_INTERVAL="${IANSEO_BACKUP_INTERVAL:-300}"
IANSEO_BACKUP_PICTURES="${IANSEO_BACKUP_PICTURES:-1}"
IANSEO_BACKUP_KEEP="${IANSEO_BACKUP_KEEP:-10}"
IANSEO_AUTO_IMPORT="${IANSEO_AUTO_IMPORT:-1}"
IANSEO_IMPORT_OVERWRITE="${IANSEO_IMPORT_OVERWRITE:-0}"

if ! [[ "$IANSEO_BACKUP_INTERVAL" =~ ^[0-9]+$ ]]; then
    notify "WARN" "validation" "IANSEO_BACKUP_INTERVAL='${IANSEO_BACKUP_INTERVAL}' is not a valid integer — defaulting to 300"
    IANSEO_BACKUP_INTERVAL=300
fi

export IANSEO_BACKUP_PICTURES IANSEO_BACKUP_KEEP IANSEO_IMPORT_OVERWRITE

MYSQL_SSL_ARGS=()
if [ "$MYSQL_SSL_SKIP" = "1" ]; then
    MYSQL_SSL_ARGS+=(--skip-ssl)
fi

NEEDS_PERMISSIONS=0
STARTUP_SYNC_DONE=0
STARTUP_IMPORT_OK=0
API_RESP=""
APACHE_PID=""
BACKUP_LOOP_PID=""

# Ensure readiness marker is absent while initialization is running
rm -f "$READY_FILE"

# ------------------------------------------------------------
#  Helpers
# ------------------------------------------------------------
php_quote()
{
    VAL="$1" php -r 'echo var_export(getenv("VAL"), true);'
}

is_ianseo_installed()
{
    [ -f "$EXTRACTED_MARKER" ] || [ -f "$INSTALL_DIR/index.php" ]
}

ianseo_api_call()
{
    local context="$1"
    shift
    local resp error msg

    resp=$(curl -fsS --connect-timeout 10 --max-time 60 -X POST "$IANSEO_URL" "$@" 2>&1) || {
        notify "ERROR" "$context" "curl failed: ${resp:-no output}"
        return 1
    }

    error=$(printf '%s' "$resp" | jq -r '.error // 1' 2>/dev/null) || error=""
    if [ -z "$error" ]; then
        notify "ERROR" "$context" "invalid JSON: ${resp:0:200}"
        return 1
    fi
    if [ "$error" != "0" ]; then
        msg=$(printf '%s' "$resp" | jq -r '.msg // "no message provided"')
        notify "ERROR" "$context" "${msg}"
        return 1
    fi

    API_RESP="$resp"
    return 0
}

shutdown_apache()
{
    rm -f "$READY_FILE"

    if [ -n "$BACKUP_LOOP_PID" ] && kill -0 "$BACKUP_LOOP_PID" 2>/dev/null; then
        kill -TERM "$BACKUP_LOOP_PID" 2>/dev/null || true
        wait "$BACKUP_LOOP_PID" 2>/dev/null || true
    fi

    if [ "$STARTUP_SYNC_DONE" -eq 1 ] && [ "$IANSEO_BACKUP_ENABLED" = "1" ] && [ -x "$BACKUP_CMD" ] && [ -f "$CONFIG_FILE" ]; then
        notify "INFO" "shutdown" "running final competition backup before stop..."
        local shutdown_export_args=(--quiet-unchanged --reason=shutdown)
        if [ "$STARTUP_IMPORT_OK" -ne 1 ]; then
            shutdown_export_args+=(--no-archive)
        fi
        if ! IANSEO_BACKUP_LOCK_WAIT=15 timeout 20 "$BACKUP_CMD" export "${shutdown_export_args[@]}"; then
            notify "WARN" "shutdown" "final competition backup did not complete"
        fi
    fi

    if [ -n "$APACHE_PID" ] && kill -0 "$APACHE_PID" 2>/dev/null; then
        notify "INFO" "main" "forwarding shutdown signal to Apache (PID ${APACHE_PID})..."
        kill -WINCH "$APACHE_PID" 2>/dev/null || true
        wait "$APACHE_PID" 2>/dev/null || true
    fi
    exit 0
}

trap shutdown_apache SIGTERM SIGINT SIGWINCH

# ------------------------------------------------------------
#  directory_prep
# ------------------------------------------------------------
directory_prep()
{
    notify "INFO" "directory_prep" "preparing installation directory..."
    if ! mkdir -p "$INSTALL_DIR"; then
        notify "ERROR" "directory_prep" "cannot create ${INSTALL_DIR}"
        exit 1
    fi
}

# ------------------------------------------------------------
#  download_ianseo — download only if not already installed
# ------------------------------------------------------------
download_ianseo()
{
    if is_ianseo_installed; then
        notify "OK" "download_ianseo" "Ianseo already installed, skipping download"
        return 0
    fi

    if [ ! -f "$IANSEO_ZIP" ] || [ ! -s "$IANSEO_ZIP" ]; then
        notify "INFO" "download_ianseo" "downloading Ianseo version ${IANSEO_VERSION}..."
        if ! curl -fsSL --connect-timeout 15 --max-time 300 \
            "https://ianseo.net/Release/Ianseo_${IANSEO_VERSION}.zip" -o "$IANSEO_ZIP"; then
            notify "ERROR" "download_ianseo" "failed to download Ianseo_${IANSEO_VERSION}.zip"
            rm -f "$IANSEO_ZIP"
            exit 1
        fi
        if [ ! -s "$IANSEO_ZIP" ]; then
            notify "ERROR" "download_ianseo" "downloaded file is empty or corrupted"
            rm -f "$IANSEO_ZIP"
            exit 1
        fi
        notify "OK" "download_ianseo" "download completed"
    else
        notify "OK" "download_ianseo" "archive already downloaded"
    fi

    if [ -n "$IANSEO_ZIP_SHA256" ]; then
        if ! printf '%s  %s\n' "$IANSEO_ZIP_SHA256" "$IANSEO_ZIP" | sha256sum -c - > /dev/null 2>&1; then
            notify "ERROR" "download_ianseo" "SHA-256 checksum mismatch for ${IANSEO_ZIP}"
            rm -f "$IANSEO_ZIP"
            exit 1
        fi
        notify "OK" "download_ianseo" "archive SHA-256 verified"
    else
        notify "WARN" "download_ianseo" "no SHA-256 checksum configured for Ianseo_${IANSEO_VERSION}.zip — set IANSEO_ZIP_SHA256 in .env to verify integrity"
    fi
}

# ------------------------------------------------------------
#  extract_ianseo_zip — atomic extraction via staging directory
# ------------------------------------------------------------
extract_ianseo_zip()
{
    if is_ianseo_installed; then
        return 0
    fi

    local stage_dir="/tmp/ianseo_extract_$$"
    rm -rf "$stage_dir"
    mkdir -p "$stage_dir"

    notify "INFO" "extract_ianseo_zip" "extracting ${IANSEO_ZIP}..."
    if ! unzip -q "$IANSEO_ZIP" -d "$stage_dir"; then
        notify "ERROR" "extract_ianseo_zip" "unzip failed for ${IANSEO_ZIP}"
        rm -rf "$stage_dir"
        exit 1
    fi

    if ! cp -a "$stage_dir/." "$INSTALL_DIR/"; then
        notify "ERROR" "extract_ianseo_zip" "failed to copy extracted files into ${INSTALL_DIR}"
        rm -rf "$stage_dir"
        exit 1
    fi

    rm -rf "$stage_dir" "$IANSEO_ZIP"
    touch "$EXTRACTED_MARKER"
    NEEDS_PERMISSIONS=1
    notify "OK" "extract_ianseo_zip" "extraction completed"
}

# ------------------------------------------------------------
#  ianseo_tweaks
#    1. Set the database host in Install/index.php (only before
#       config.inc.php exists and only when content changes)
#    2. Fix legacy typo in Common/UpdateDb.inc.php (MD5-guarded)
# ------------------------------------------------------------
ianseo_tweaks()
{
    if [ ! -f "$CONFIG_FILE" ] && [ -f "$INDEX_PHP" ]; then
        notify "INFO" "ianseo_tweaks" "checking database host in ${INDEX_PHP}..."
        # shellcheck disable=SC2016
        if ! INDEX_PHP="$INDEX_PHP" DB_HOST="$DB_HOST" php -r '
            $file = getenv("INDEX_PHP");
            $host = var_export(getenv("DB_HOST"), true);
            $content = file_get_contents($file);
            if ($content === false) { exit(1); }
            $needle = "W_HOST=" . chr(39) . "localhost" . chr(39);
            $updated = str_replace($needle, "W_HOST=" . $host, $content);
            if ($updated !== $content && file_put_contents($file, $updated) === false) { exit(1); }
        '; then
            notify "ERROR" "ianseo_tweaks" "could not set the database host in Install/index.php"
            exit 1
        fi
        notify "OK" "ianseo_tweaks" "Install/index.php checked"
    fi

    local update_db_file="$INSTALL_DIR/Common/UpdateDb.inc.php"
    if [ -f "$update_db_file" ]; then
        local md5
        md5=$(md5sum "$update_db_file" | awk '{ print $1 }')
        if [ "$md5" = "9b97ce0acf64cdd6df6dadfd5e72bead" ]; then
            notify "INFO" "ianseo_tweaks" "applying legacy patch to UpdateDb.inc.php..."
            # shellcheck disable=SC2016
            if ! sed -i 's/if($u=safe_fetch($q))/if($u=safe_fetch($t))/' "$update_db_file"; then
                notify "ERROR" "ianseo_tweaks" "failed to apply the UpdateDb.inc.php patch"
                exit 1
            fi
            notify "OK" "ianseo_tweaks" "patch applied"
        else
            notify "INFO" "ianseo_tweaks" "UpdateDb.inc.php MD5 differs, patch skipped"
        fi
    fi
}

# ------------------------------------------------------------
#  harden_permissions — enforce www-data ownership & strip o+w
#    Runs on fresh install, module install, and after doUpdate()
#    (Ianseo's official updater sets 0666/0777 on updated files).
# ------------------------------------------------------------
harden_permissions()
{
    local force="${1:-0}"

    if [ "$force" -ne 1 ] && [ "$NEEDS_PERMISSIONS" -ne 1 ]; then
        # Still strip any stray world-writable files from prior updates
        if [ -n "$(find "$INSTALL_DIR" -perm -0002 -print -quit 2>/dev/null)" ]; then
            notify "INFO" "harden_permissions" "removing world-writable bits under ${INSTALL_DIR}..."
            chmod -R o-w "$INSTALL_DIR" || true
        else
            notify "INFO" "harden_permissions" "permissions already clean, skipping recursive update"
        fi
        if [ -f "$CONFIG_FILE" ]; then
            chown www-data:www-data "$CONFIG_FILE" && chmod 0640 "$CONFIG_FILE"
        fi
        return 0
    fi

    notify "INFO" "harden_permissions" "adjusting ownership and permissions..."
    if ! chown -R www-data:www-data "$INSTALL_DIR"; then
        notify "ERROR" "harden_permissions" "chown failed on ${INSTALL_DIR}"
        exit 1
    fi
    if ! chmod -R u+wX,g-w,o-w "$INSTALL_DIR"; then
        notify "ERROR" "harden_permissions" "chmod failed on ${INSTALL_DIR}"
        exit 1
    fi
    if [ -f "$CONFIG_FILE" ]; then
        if ! chmod 0640 "$CONFIG_FILE"; then
            notify "ERROR" "harden_permissions" "chmod 0640 failed on ${CONFIG_FILE}"
            exit 1
        fi
    fi
    NEEDS_PERMISSIONS=0
    notify "OK" "harden_permissions" "permissions adjusted"
}

# ------------------------------------------------------------
#  update_ianseo — wait for DB, import initial schema if empty
# ------------------------------------------------------------
update_ianseo()
{
    notify "INFO" "update_ianseo" "checking Ianseo database..."

    local db_ready=0 i
    for i in {1..30}; do
        if MYSQL_PWD="${MYSQL_PASSWORD}" mysqladmin ping -h "${DB_HOST}" -u "${MYSQL_USER}" \
            ${MYSQL_SSL_ARGS[@]+"${MYSQL_SSL_ARGS[@]}"} > /dev/null 2>&1; then
            db_ready=1
            break
        fi
        notify "INFO" "update_ianseo" "waiting for database... (${i}/30)"
        sleep 1
    done
    if [ "$db_ready" -ne 1 ]; then
        notify "ERROR" "update_ianseo" "database server ${DB_HOST} is not reachable"
        exit 1
    fi

    local tables_out
    if ! tables_out=$(MYSQL_PWD="${MYSQL_PASSWORD}" mysql -h "${DB_HOST}" -u "${MYSQL_USER}" \
        ${MYSQL_SSL_ARGS[@]+"${MYSQL_SSL_ARGS[@]}"} \
        "${MYSQL_DATABASE}" -N -e "SHOW TABLES LIKE 'Parameters';" 2>&1); then
        notify "ERROR" "update_ianseo" "failed to query database ${MYSQL_DATABASE}: ${tables_out}"
        exit 1
    fi

    if [ -z "$tables_out" ]; then
        notify "INFO" "update_ianseo" "database is empty, importing initial SQL schema..."
        if [ ! -f "$INSTALL_DIR/Install/install.sql" ]; then
            notify "ERROR" "update_ianseo" "install.sql not found in $INSTALL_DIR/Install/"
            exit 1
        fi
        if ! MYSQL_PWD="${MYSQL_PASSWORD}" mysql -h "${DB_HOST}" -u "${MYSQL_USER}" \
            ${MYSQL_SSL_ARGS[@]+"${MYSQL_SSL_ARGS[@]}"} "${MYSQL_DATABASE}" \
            < "$INSTALL_DIR/Install/install.sql"; then
            notify "ERROR" "update_ianseo" "failed to import install.sql into the database"
            exit 1
        fi
        notify "OK" "update_ianseo" "database installed successfully"
    else
        notify "OK" "update_ianseo" "database already initialized — nothing to do"
    fi
}

# ------------------------------------------------------------
#  generate_config — verify root config.php & write Common/config.inc.php
#    Values are safely escaped via PHP var_export().
# ------------------------------------------------------------
generate_config()
{
    local root_config="$INSTALL_DIR/config.php"
    if [ ! -f "$root_config" ]; then
        notify "ERROR" "generate_config" "Ianseo core ${root_config} is missing — archive extraction appears incomplete"
        exit 1
    fi

    if [ ! -f "$CONFIG_FILE" ]; then
        local php_doc_path php_db_name php_db_host php_db_user php_db_pass tmp_cfg
        php_doc_path="$(php_quote "${INSTALL_DIR}/")"
        php_db_name="$(php_quote "${MYSQL_DATABASE}")"
        php_db_host="$(php_quote "${DB_HOST}")"
        php_db_user="$(php_quote "${MYSQL_USER}")"
        php_db_pass="$(php_quote "${MYSQL_PASSWORD}")"

        notify "INFO" "generate_config" "creating Common/config.inc.php..."
        if ! mkdir -p "$(dirname "$CONFIG_FILE")"; then
            notify "ERROR" "generate_config" "cannot create $(dirname "$CONFIG_FILE")"
            exit 1
        fi

        tmp_cfg="$(dirname "$CONFIG_FILE")/.config.inc.php.tmp.$$"
        (
            umask 027
            cat << EOF > "$tmp_cfg"
<?php
// settings for the READ server
\$CFG->R_HOST = ${php_db_host};
\$CFG->R_USER = ${php_db_user};
\$CFG->R_PASS = ${php_db_pass};

// settings for the WRITE Server
\$CFG->W_HOST = ${php_db_host};
\$CFG->W_USER = ${php_db_user};
\$CFG->W_PASS = ${php_db_pass};

/* DB Name */
\$CFG->DB_NAME = ${php_db_name};

// set the root directory
\$CFG->ROOT_DIR = '/ianseo/';
\$CFG->DOCUMENT_PATH = ${php_doc_path};
?>
EOF
        ) || {
            rm -f "$tmp_cfg"
            notify "ERROR" "generate_config" "failed to write ${CONFIG_FILE}"
            exit 1
        }

        if ! chown www-data:www-data "$tmp_cfg" || ! chmod 0640 "$tmp_cfg" || ! mv -f "$tmp_cfg" "$CONFIG_FILE"; then
            rm -f "$tmp_cfg"
            notify "ERROR" "generate_config" "failed to finalize ${CONFIG_FILE}"
            exit 1
        fi
    fi

    notify "OK" "generate_config" "configuration files ready"
}

# ------------------------------------------------------------
#  showProcess — poll getInfo until finished
# ------------------------------------------------------------
showProcess()
{
    local status finished msg poll=0

    while true; do
        if ! ianseo_api_call "showProcess (getInfo poll ${poll})" -d "act=getInfo"; then
            return 1
        fi

        status=$(printf '%s' "$API_RESP" | jq -r '.status // ""' | sed -e 's/<[^>]*>//g' | tail -n 1)
        finished=$(printf '%s' "$API_RESP" | jq -r '.finished // 0')

        poll=$((poll + 1))
        if [ "$poll" -gt 900 ]; then
            notify "ERROR" "showProcess (getInfo)" "still not finished after 900 polls (~15 min)"
            return 1
        fi

        if [ "$finished" != "0" ]; then
            msg=$(printf '%s' "$API_RESP" | jq -r '.msg // ""')
            if [ -n "$msg" ]; then
                notify "ERROR" "showProcess (final)" "$(printf '%s' "$msg" | sed -e 's/<[^>]*>//g')"
                return 1
            fi
            notify "OK" "showProcess" "progress: ${status}"
            return 0
        fi

        notify "INFO" "showProcess" "${status}"
        sleep 1
    done
}

# ------------------------------------------------------------
#  doUpdate — getFile -> doUpdate -> poll progress
#    Credentials are passed via curl stdin (--config -) so they
#    never appear in /proc/<pid>/cmdline.
# ------------------------------------------------------------
doUpdate()
{
    local force="${1:-0}"
    local update_err

    notify "INFO" "doUpdate" "starting Ianseo update..."

    command -v curl > /dev/null 2>&1 || { notify "ERROR" "doUpdate" "curl is not installed"; return 1; }
    command -v jq   > /dev/null 2>&1 || { notify "ERROR" "doUpdate" "jq is not installed"; return 1; }

    # 1. Prepare the update (creates updating.json)
    if ! ianseo_api_call "doUpdate (getFile)" -d "act=getFile" --data-urlencode "force=${force}"; then
        return 1
    fi

    # 2. Launch the official updater (may take minutes — rely on the poll below)
    local curl_url curl_user curl_pass
    curl_url="${IANSEO_URL//\\/\\\\}"
    curl_url="${curl_url//\"/\\\"}"
    curl_user="${IANSEO_UPDATE_USER//\\/\\\\}"
    curl_user="${curl_user//\"/\\\"}"
    curl_pass="${IANSEO_UPDATE_PASS//\\/\\\\}"
    curl_pass="${curl_pass//\"/\\\"}"

    if ! update_err=$(
        {
            printf 'url = "%s"\n' "$curl_url"
            printf 'request = "POST"\n'
            printf 'data = "act=doUpdate"\n'
            printf 'data-urlencode = "user=%s"\n' "$curl_user"
            printf 'data-urlencode = "pwd=%s"\n' "$curl_pass"
        } | curl -fsS --connect-timeout 10 --max-time 300 --config - 2>&1 > /dev/null
    ); then
        notify "WARN" "doUpdate (trigger)" "updater request returned error (continuing to poll): ${update_err:-no output}"
    fi

    # 3. Follow progress
    if ! showProcess; then
        notify "ERROR" "doUpdate" "progress monitoring failed — update status unknown"
        return 1
    fi

    notify "OK" "doUpdate" "update completed without errors"
    return 0
}

# ------------------------------------------------------------
#  install_modules — install Steph-Krs/IanseoModules (Custom)
#    - skipped if IANSEO_MODULES=none (default)
#    - tracks installed selection in .installed_modules so adding
#      or switching modules in .env works without manual cleanup
#    - downloads the pinned commit tarball directly, verifies its
#      SHA-256 checksum, and copies selected modules preserving
#      any existing module.json (no unverified remote script)
#    - non-fatal: a failure here must not block the container
# ------------------------------------------------------------
install_modules()
{
    local modules_dirs_marker="${CUSTOM_DIR}/.installed_modules_dirs"

    if [ "$IANSEO_MODULES" = "none" ]; then
        if [ -f "$MODULES_MARKER" ] || [ -f "$modules_dirs_marker" ] || [ -d "$CUSTOM_DIR/_shared" ]; then
            notify "INFO" "install_modules" "IANSEO_MODULES=none — removing previously installed custom modules"
            if [ -f "$modules_dirs_marker" ]; then
                local prev_dir
                while IFS= read -r prev_dir; do
                    if [[ "$prev_dir" =~ ^[A-Za-z0-9_]+$ ]] && [ -d "${CUSTOM_DIR}/${prev_dir}" ]; then
                        rm -rf "${CUSTOM_DIR:?}/${prev_dir}"
                    fi
                done < "$modules_dirs_marker"
            fi
            rm -rf "${CUSTOM_DIR}/_shared" "$MODULES_MARKER" "$modules_dirs_marker"
        else
            notify "INFO" "install_modules" "IANSEO_MODULES=none, skipping"
        fi
        return 0
    fi

    if ! [[ "$IANSEO_MODULES" =~ ^[A-Za-z0-9_]+(,[A-Za-z0-9_]+)*$ ]]; then
        notify "WARN" "install_modules" "invalid IANSEO_MODULES value '${IANSEO_MODULES}' — skipping"
        return 0
    fi

    if [ -d "$CUSTOM_DIR/_shared" ] && [ -f "$MODULES_MARKER" ] && [ "$(cat "$MODULES_MARKER")" = "$IANSEO_MODULES" ]; then
        notify "OK" "install_modules" "modules '${IANSEO_MODULES}' already installed, skipping"
        return 0
    fi

    command -v curl      > /dev/null 2>&1 || { notify "WARN" "install_modules" "curl is not installed"; return 0; }
    command -v tar       > /dev/null 2>&1 || { notify "WARN" "install_modules" "tar is not installed"; return 0; }
    command -v sha256sum > /dev/null 2>&1 || { notify "WARN" "install_modules" "sha256sum is not installed"; return 0; }

    notify "INFO" "install_modules" "installing modules '${IANSEO_MODULES}' (${IANSEO_MODULES_LANG}) into ${CUSTOM_DIR}..."
    if ! mkdir -p "$CUSTOM_DIR" || ! chown www-data:www-data "$CUSTOM_DIR"; then
        notify "WARN" "install_modules" "cannot prepare ${CUSTOM_DIR}"
        return 0
    fi

    local work_dir
    work_dir="$(mktemp -d /tmp/ianseo_modules.XXXXXX)"
    local tarball="${work_dir}/modules.tar.gz"

    if ! curl -fsSL --connect-timeout 15 --max-time 120 "$MODULES_TARBALL_URL" -o "$tarball" || [ ! -s "$tarball" ]; then
        notify "WARN" "install_modules" "could not download pinned modules archive (${MODULES_TARBALL_REF})"
        rm -rf "$work_dir"
        return 0
    fi

    if [ -n "$MODULES_TARBALL_SHA256" ]; then
        if ! printf '%s  %s\n' "$MODULES_TARBALL_SHA256" "$tarball" | sha256sum -c - > /dev/null 2>&1; then
            notify "WARN" "install_modules" "SHA-256 checksum mismatch for modules archive — aborting module install"
            rm -rf "$work_dir"
            return 0
        fi
        notify "OK" "install_modules" "modules archive SHA-256 verified"
    fi

    if ! tar -xzf "$tarball" -C "$work_dir"; then
        notify "WARN" "install_modules" "failed to extract modules archive"
        rm -rf "$work_dir"
        return 0
    fi

    local src_dir
    src_dir="$(find "$work_dir" -maxdepth 1 -mindepth 1 -type d -name 'IanseoModules-*' | head -n 1)"
    if [ -z "$src_dir" ] || [ ! -d "$src_dir" ]; then
        notify "WARN" "install_modules" "invalid modules archive layout"
        rm -rf "$work_dir"
        return 0
    fi

    local selected=()
    if [ "$IANSEO_MODULES" = "all" ] || [ "$IANSEO_MODULES" = "tous" ]; then
        local d mod_name
        while IFS= read -r d; do
            mod_name="$(basename "$d")"
            selected+=("$mod_name")
        done < <(find "$src_dir" -maxdepth 1 -mindepth 1 -type d ! -name '_*' ! -name '.*' ! -name 'tests' | sort)
    else
        local requested_list=()
        IFS=',' read -r -a requested_list <<< "$IANSEO_MODULES"
        local req existing already
        for req in "${requested_list[@]}"; do
            [ -z "$req" ] && continue
            if [ ! -d "${src_dir}/${req}" ]; then
                notify "WARN" "install_modules" "unknown module '${req}' in pinned archive — ignoring"
                continue
            fi
            already=0
            for existing in "${selected[@]+"${selected[@]}"}"; do
                if [ "$existing" = "$req" ]; then
                    already=1
                    break
                fi
            done
            if [ "$already" -eq 0 ]; then
                selected+=("$req")
            fi
        done
    fi

    if [ "${#selected[@]}" -eq 0 ]; then
        notify "WARN" "install_modules" "no valid modules found to install for '${IANSEO_MODULES}'"
        rm -rf "$work_dir"
        return 0
    fi

    # Remove previously installed catalog modules that are no longer in `selected`
    local avail_dir avail_name still_wanted s
    while IFS= read -r avail_dir; do
        avail_name="$(basename "$avail_dir")"
        still_wanted=0
        for s in "${selected[@]}"; do
            if [ "$s" = "$avail_name" ]; then
                still_wanted=1
                break
            fi
        done
        if [ "$still_wanted" -eq 0 ] && [ -d "${CUSTOM_DIR}/${avail_name}" ]; then
            rm -rf "${CUSTOM_DIR:?}/${avail_name}"
        fi
    done < <(find "$src_dir" -maxdepth 1 -mindepth 1 -type d ! -name '_*' ! -name '.*' ! -name 'tests' | sort)

    local copy_targets=()
    if [ -d "${src_dir}/_shared" ]; then
        copy_targets+=("_shared")
    fi
    copy_targets+=("${selected[@]}")

    local name keep_json
    for name in "${copy_targets[@]}"; do
        keep_json=""
        if [ -f "${CUSTOM_DIR}/${name}/module.json" ]; then
            keep_json="${work_dir}/${name}.module.json.keep"
            cp "${CUSTOM_DIR}/${name}/module.json" "$keep_json"
        fi
        mkdir -p "${CUSTOM_DIR}/${name}"
        if ! cp -a "${src_dir}/${name}/." "${CUSTOM_DIR}/${name}/"; then
            notify "WARN" "install_modules" "failed to copy module '${name}'"
            rm -rf "$work_dir"
            return 0
        fi
        if [ -n "$keep_json" ] && [ -f "$keep_json" ]; then
            cp "$keep_json" "${CUSTOM_DIR}/${name}/module.json"
        fi
    done

    rm -rf "$work_dir"

    if [ ! -d "$CUSTOM_DIR/_shared" ]; then
        notify "WARN" "install_modules" "extraction finished but ${CUSTOM_DIR}/_shared is missing"
        return 0
    fi

    printf '%s\n' "${selected[@]}" > "$modules_dirs_marker"
    printf '%s\n' "$IANSEO_MODULES" > "$MODULES_MARKER"
    NEEDS_PERMISSIONS=1
    notify "OK" "install_modules" "modules installed (${selected[*]})"
}

# ------------------------------------------------------------
#  backup_before_update — safety backup before doUpdate()
#    Uses --no-archive so an empty DB before startup import
#    never archives existing backup files.
# ------------------------------------------------------------
backup_before_update()
{
    if [ "$IANSEO_BACKUP_ENABLED" != "1" ] || [ ! -x "$BACKUP_CMD" ]; then
        return 0
    fi

    local comp_count
    comp_count=$(MYSQL_PWD="${MYSQL_PASSWORD}" mysql -h "${DB_HOST}" -u "${MYSQL_USER}" \
        ${MYSQL_SSL_ARGS[@]+"${MYSQL_SSL_ARGS[@]}"} \
        "${MYSQL_DATABASE}" -N -e "SELECT COUNT(*) FROM Tournament;" 2>/dev/null || echo "0")

    if [ "${comp_count:-0}" -gt 0 ] 2>/dev/null; then
        notify "INFO" "backup_before_update" "backing up ${comp_count} competition(s) before Ianseo update..."
        if ! "$BACKUP_CMD" export --no-archive --quiet-unchanged --reason=pre-update; then
            notify "ERROR" "backup_before_update" "pre-update competition backup failed — aborting automatic update to protect data"
            return 1
        fi
    fi
    return 0
}

# ------------------------------------------------------------
#  import_competitions — restore missing or modified .ianseo
#    backups from /backups/competitions at container startup
# ------------------------------------------------------------
import_competitions()
{
    if [ "$IANSEO_AUTO_IMPORT" != "1" ]; then
        notify "INFO" "import_competitions" "IANSEO_AUTO_IMPORT=${IANSEO_AUTO_IMPORT}, skipping automatic import (archiving disabled for this run)"
        STARTUP_IMPORT_OK=0
        return 0
    fi

    if [ ! -x "$BACKUP_CMD" ]; then
        notify "WARN" "import_competitions" "${BACKUP_CMD} not found — skipping automatic import"
        STARTUP_IMPORT_OK=0
        return 0
    fi

    notify "INFO" "import_competitions" "checking /backups/competitions for missing or updated competitions..."
    if "$BACKUP_CMD" import; then
        STARTUP_IMPORT_OK=1
    else
        STARTUP_IMPORT_OK=0
        notify "WARN" "import_competitions" "one or more competition backups failed to import — archiving disabled to protect backup files"
    fi
}

# ------------------------------------------------------------
#  backup_loop — periodic background competition export
#    Only writes files when competition data actually changes.
# ------------------------------------------------------------
backup_loop()
{
    local sleep_pid=""
    local export_args=(--quiet-unchanged)
    if [ "$STARTUP_IMPORT_OK" -ne 1 ]; then
        export_args+=(--no-archive)
    fi

    # shellcheck disable=SC2317,SC2329
    _stop_backup_loop()
    {
        if [ -n "$sleep_pid" ]; then
            kill "$sleep_pid" 2>/dev/null || true
        fi
        exit 0
    }
    trap _stop_backup_loop TERM INT

    while true; do
        sleep "$IANSEO_BACKUP_INTERVAL" &
        sleep_pid=$!
        wait "$sleep_pid" 2>/dev/null || exit 0
        sleep_pid=""

        if [ ! -f "$READY_FILE" ]; then
            exit 0
        fi

        if ! "$BACKUP_CMD" export "${export_args[@]}"; then
            notify "WARN" "backup_loop" "periodic competition backup failed"
        fi
    done
}

# ------------------------------------------------------------
#  configure_overlay — toggle the update-resilient Apache UI overlay
#    - active when IANSEO_UI_OVERLAY=1 and Modules/Custom/THEME is absent
# ------------------------------------------------------------
configure_overlay()
{
    if [ ! -f /etc/apache2/conf-available/z-ianseo-overlay.conf ]; then
        return 0
    fi

    if [ "$IANSEO_UI_OVERLAY" = "1" ] && [ ! -d "${CUSTOM_DIR}/THEME" ]; then
        a2enconf z-ianseo-overlay > /dev/null 2>&1 || true
        notify "INFO" "overlay" "Apache UI overlay enabled (screen-only, update-resilient)"
    else
        a2disconf z-ianseo-overlay > /dev/null 2>&1 || true
        if [ -d "${CUSTOM_DIR}/THEME" ]; then
            notify "INFO" "overlay" "Apache UI overlay auto-disabled because Modules/Custom/THEME is installed"
        else
            notify "INFO" "overlay" "Apache UI overlay disabled (IANSEO_UI_OVERLAY=${IANSEO_UI_OVERLAY})"
        fi
    fi
}

# ============================================================
#  Main script
# ============================================================
notify "INFO" "main" "starting web_prep script..."

directory_prep
download_ianseo
extract_ianseo_zip
ianseo_tweaks
install_modules
harden_permissions
update_ianseo
generate_config
configure_overlay

notify "OK" "main" "web_prep script completed"
notify "INFO" "main" "starting application..."

# Start Apache in the background so the update can reach it via HTTP
apache2-foreground &
APACHE_PID=$!

# Wait until the web server answers (max ~30s)
i=0
until curl -fsS --connect-timeout 2 --max-time 5 -o /dev/null "http://localhost/ianseo/"; do
    i=$((i + 1))
    if [ "$i" -ge 30 ]; then
        notify "ERROR" "main (startup)" "web server did not come up after 30s"
        kill "$APACHE_PID" 2>/dev/null || true
        exit 1
    fi
    sleep 1
done
notify "OK" "main (startup)" "web server is up"

# Run the update unless disabled (default: 0, respects pinned IANSEO_VERSION and offline mode)
if [ "$IANSEO_AUTO_UPDATE" = "1" ]; then
    if backup_before_update; then
        if doUpdate "$IANSEO_UPDATE_FORCE"; then
            # Re-harden permissions (official updater sets 0666/0777) and clear OPcache
            harden_permissions 1
            apache2ctl graceful > /dev/null 2>&1 || true
        else
            notify "WARN" "main (update)" "Ianseo update failed — re-hardening permissions and continuing"
            harden_permissions 1
        fi
    else
        notify "WARN" "main (update)" "skipping Ianseo update because pre-update backup failed"
    fi
else
    notify "INFO" "main (update)" "IANSEO_AUTO_UPDATE=${IANSEO_AUTO_UPDATE}, skipping automatic update"
fi

# Import missing or modified competitions from /backups/competitions (after DB schema updates)
import_competitions
STARTUP_SYNC_DONE=1

# Ensure any pre-existing DB competitions are backed up immediately on startup
# Always pass --no-archive here so a skipped/failed import or empty DB never moves backups into archived/
if [ "$IANSEO_BACKUP_ENABLED" = "1" ] && [ -x "$BACKUP_CMD" ]; then
    if ! "$BACKUP_CMD" export --no-archive --quiet-unchanged; then
        notify "WARN" "main (backup)" "initial competition backup failed — container continues anyway"
    fi
fi

# Mark container ready for Docker healthcheck now that updates, imports & permissions are finalized
touch "$READY_FILE"

# Start periodic background backup loop if enabled
if [ "$IANSEO_BACKUP_ENABLED" = "1" ] && [ "$IANSEO_BACKUP_INTERVAL" -gt 0 ] && [ -x "$BACKUP_CMD" ]; then
    backup_loop &
    BACKUP_LOOP_PID=$!
    notify "INFO" "main (backup)" "automatic competition backup active (every ${IANSEO_BACKUP_INTERVAL}s, keep=${IANSEO_BACKUP_KEEP})"
fi

notify "OK" "main" "Ianseo is ready — handing over to Apache"

# Apache stays in the foreground (keeps the container alive)
wait "$APACHE_PID"
