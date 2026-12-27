<?php
/**
 * ianseo_backup.php — Native per-competition backup & auto-import engine for Ianseo.
 *
 * Uses Ianseo's built-in export_tournament() and tour_import() functions to keep
 * portable .ianseo archives in /backups/competitions/ in sync with MySQL.
 *
 * Usage:
 *   php ianseo_backup.php export [--force] [--quiet-unchanged] [--no-archive] [--reason=LABEL]
 *   php ianseo_backup.php import [--force] [--quiet-unchanged] [--file=NAME.ianseo]
 *   php ianseo_backup.php status
 */

declare(strict_types=1);

if (PHP_SAPI !== 'cli') {
    http_response_code(403);
    exit(1);
}

// ------------------------------------------------------------
//  CLI arguments & environment
// ------------------------------------------------------------
$command = $argv[1] ?? '';
$flags = [
    'force' => false,
    'quiet-unchanged' => false,
    'no-archive' => false,
    'json' => false,
    'reason' => '',
    'file' => '',
    'code' => '',
];

for ($i = 2; $i < $argc; $i++) {
    $arg = $argv[$i];
    if ($arg === '--force') {
        $flags['force'] = true;
    } elseif ($arg === '--quiet-unchanged') {
        $flags['quiet-unchanged'] = true;
    } elseif ($arg === '--no-archive') {
        $flags['no-archive'] = true;
    } elseif ($arg === '--json') {
        $flags['json'] = true;
    } elseif (str_starts_with($arg, '--reason=')) {
        $flags['reason'] = preg_replace('/[^A-Za-z0-9_-]/', '', substr($arg, 9)) ?? '';
    } elseif (str_starts_with($arg, '--file=')) {
        $flags['file'] = basename(substr($arg, 7));
    } elseif (str_starts_with($arg, '--code=')) {
        $flags['code'] = trim(substr($arg, 7));
    } else {
        fwrite(STDERR, gmdate('Y-m-d\TH:i:s\Z') . " [ERROR] ianseo_backup: unknown option: {$arg}\n");
        exit(2);
    }
}

if (!in_array($command, ['export', 'import', 'status'], true)) {
    fwrite(STDERR, "Usage: ianseo-backup <export|import|status> [--force] [--quiet-unchanged] [--no-archive] [--json] [--reason=LABEL] [--file=NAME.ianseo] [--code=CODE]\n");
    exit(2);
}

$installDir   = rtrim(getenv('IANSEO_INSTALL_DIR') ?: '/var/www/html/ianseo', '/');
$backupRoot   = rtrim(getenv('IANSEO_BACKUP_ROOT') ?: '/backups', '/');
$withPictures = (getenv('IANSEO_BACKUP_PICTURES') !== '0');
$keepHistory  = max(0, (int) (getenv('IANSEO_BACKUP_KEEP') !== false ? getenv('IANSEO_BACKUP_KEEP') : 10));
$allowOverwrite = (getenv('IANSEO_IMPORT_OVERWRITE') === '1');
$memoryLimit  = getenv('IANSEO_BACKUP_MEMORY_LIMIT') ?: '512M';

// Configure PHP runtime before bootstrapping Ianseo (which calls session_start())
ini_set('memory_limit', $memoryLimit);
set_time_limit(0);
ini_set('session.use_cookies', '0');
ini_set('session.use_only_cookies', '0');
ini_set('session.save_path', sys_get_temp_dir());

// ------------------------------------------------------------
//  Logging helper (matches web_prep.sh notify() format)
// ------------------------------------------------------------
function log_msg(string $level, string $detail, string $context = 'ianseo_backup'): void
{
    $ts = gmdate('Y-m-d\TH:i:s\Z');
    $line = "{$ts} [{$level}] {$context}: {$detail}\n";
    if ($level === 'WARN' || $level === 'ERROR') {
        fwrite(STDERR, $line);
    } else {
        fwrite(STDOUT, $line);
    }
}

// ------------------------------------------------------------
//  Filesystem & ownership helpers
// ------------------------------------------------------------
$rootUid = null;
$rootGid = null;
$runningAsRoot = function_exists('posix_geteuid') && posix_geteuid() === 0;

if (is_dir($backupRoot)) {
    $u = @fileowner($backupRoot);
    $g = @filegroup($backupRoot);
    if ($u !== false && $g !== false) {
        $rootUid = $u;
        $rootGid = $g;
    }
}

function sync_backup_ownership(string $path): void
{
    global $runningAsRoot, $rootUid, $rootGid;
    if (!$runningAsRoot || $rootUid === null || $rootGid === null) {
        return;
    }
    @chown($path, $rootUid);
    @chgrp($path, $rootGid);
}

function ensure_dir(string $dir): bool
{
    if (is_dir($dir)) {
        return true;
    }
    if (!@mkdir($dir, 0755, true) && !is_dir($dir)) {
        log_msg('ERROR', "cannot create directory {$dir}");
        return false;
    }
    @chmod($dir, 0755);
    sync_backup_ownership($dir);
    return true;
}

function atomic_write(string $targetPath, string $content): bool
{
    $dir = dirname($targetPath);
    if (!ensure_dir($dir)) {
        return false;
    }
    $tmpPath = $dir . '/.' . basename($targetPath) . '.tmp.' . getmypid() . '.' . mt_rand(1000, 9999);
    $written = @file_put_contents($tmpPath, $content, LOCK_EX);
    if ($written === false || $written !== strlen($content)) {
        @unlink($tmpPath);
        log_msg('ERROR', "failed to write temporary file for {$targetPath}");
        return false;
    }
    @chmod($tmpPath, 0644);
    sync_backup_ownership($tmpPath);
    if (!@rename($tmpPath, $targetPath)) {
        @unlink($tmpPath);
        log_msg('ERROR', "failed to move temporary file into {$targetPath}");
        return false;
    }
    return true;
}

function safe_code_base(string $toCode): string
{
    $clean = preg_replace('/[^A-Za-z0-9._-]/', '_', trim($toCode)) ?? '';
    $clean = ltrim($clean, '.');
    if ($clean === '') {
        return 'comp_' . substr(hash('sha256', $toCode), 0, 12);
    }
    return $clean;
}

function canonical_filename(string $toCode): string
{
    return safe_code_base($toCode) . '.ianseo';
}

function load_state(string $statePath): array
{
    $default = ['version' => 1, 'competitions' => []];
    if (!is_file($statePath)) {
        return $default;
    }
    $raw = @file_get_contents($statePath);
    if ($raw === false || trim($raw) === '') {
        return $default;
    }
    $decoded = json_decode($raw, true);
    if (!is_array($decoded) || !isset($decoded['competitions']) || !is_array($decoded['competitions'])) {
        log_msg('WARN', "state file {$statePath} is corrupted — rebuilding state");
        return $default;
    }
    return [
        'version' => 1,
        'competitions' => $decoded['competitions'],
    ];
}

function save_state(string $statePath, array $state): bool
{
    ksort($state['competitions'], SORT_STRING);
    $payload = [
        'version' => 1,
        'competitions' => (object) $state['competitions'],
    ];
    $json = json_encode($payload, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE);
    if ($json === false) {
        log_msg('ERROR', 'failed to encode sync state JSON');
        return false;
    }
    return atomic_write($statePath, $json . "\n");
}

function prune_history(string $historyDir, string $safeBase, int $keep): void
{
    if ($keep <= 0 || !is_dir($historyDir)) {
        return;
    }
    $pattern = $historyDir . '/' . $safeBase . '_*.ianseo';
    $files = glob($pattern) ?: [];
    if (count($files) <= $keep) {
        return;
    }
    // Sort newest first by modification time, then name descending
    usort($files, static function (string $a, string $b): int {
        $mtimeDiff = (@filemtime($b) ?: 0) <=> (@filemtime($a) ?: 0);
        return $mtimeDiff !== 0 ? $mtimeDiff : strcmp($b, $a);
    });
    foreach (array_slice($files, $keep) as $oldFile) {
        @unlink($oldFile);
    }
}

/**
 * Validate and extract metadata from a .ianseo archive without modifying the DB.
 *
 * @return array{ok:bool,error?:string,to_code?:string,to_name?:string,to_db_version?:string}
 */
function inspect_ianseo_file(string $filePath): array
{
    if (!is_file($filePath) || !is_readable($filePath)) {
        return ['ok' => false, 'error' => 'file is missing or not readable'];
    }
    $size = @filesize($filePath);
    if ($size === false || $size <= 0) {
        return ['ok' => false, 'error' => 'file is empty'];
    }
    $maxCompressedBytes = 128 * 1024 * 1024;
    if ($size > $maxCompressedBytes) {
        return ['ok' => false, 'error' => 'archive exceeds 128 MB safety limit'];
    }
    $compressed = @file_get_contents($filePath);
    if ($compressed === false) {
        return ['ok' => false, 'error' => 'failed to read file'];
    }
    $maxUncompressedBytes = 256 * 1024 * 1024;
    $raw = @gzuncompress($compressed, $maxUncompressedBytes);
    if ($raw === false || $raw === '') {
        return ['ok' => false, 'error' => 'invalid, corrupted, or oversized gzip stream'];
    }
    // Ianseo's export_tournament() stores RecAreas rows as stdClass objects
    $gara = @unserialize($raw, ['allowed_classes' => ['stdClass']]);
    if (!is_array($gara) || !isset($gara['Tournament']) || !is_array($gara['Tournament'])) {
        return ['ok' => false, 'error' => 'invalid Ianseo archive structure'];
    }
    $toCode = trim((string) ($gara['Tournament']['ToCode'] ?? ''));
    if ($toCode === '') {
        return ['ok' => false, 'error' => 'missing Tournament.ToCode in archive'];
    }
    return [
        'ok' => true,
        'to_code' => $toCode,
        'to_name' => (string) ($gara['Tournament']['ToName'] ?? ''),
        'to_db_version' => trim((string) ($gara['Tournament']['ToDbVersion'] ?? '')),
    ];
}

function fix_media_permissions(string $installDir): void
{
    global $runningAsRoot;
    if (!$runningAsRoot) {
        return;
    }
    $photosDir = $installDir . '/TV/Photos';
    if (!is_dir($photosDir)) {
        return;
    }
    $pw = function_exists('posix_getpwnam') ? @posix_getpwnam('www-data') : false;
    if ($pw === false) {
        return;
    }
    $uid = $pw['uid'];
    $gid = $pw['gid'];

    @chown($photosDir, $uid);
    @chgrp($photosDir, $gid);
    @chmod($photosDir, 0755);

    $iterator = new RecursiveIteratorIterator(
        new RecursiveDirectoryIterator($photosDir, FilesystemIterator::SKIP_DOTS),
        RecursiveIteratorIterator::SELF_FIRST
    );
    foreach ($iterator as $item) {
        $p = $item->getPathname();
        @chown($p, $uid);
        @chgrp($p, $gid);
        @chmod($p, $item->isDir() ? 0755 : 0644);
    }
}

// ------------------------------------------------------------
//  Bootstrap Ianseo
// ------------------------------------------------------------
if (!is_file($installDir . '/config.php') || !is_file($installDir . '/Common/config.inc.php')) {
    log_msg('ERROR', "Ianseo is not configured yet in {$installDir}");
    exit(1);
}

$_SERVER['PHP_SELF'] = '/ianseo/cli_backup.php';
$_SERVER['SCRIPT_NAME'] = '/ianseo/cli_backup.php';
$_SERVER['SCRIPT_FILENAME'] = $installDir . '/index.php';
$_SERVER['REMOTE_ADDR'] = '';
$SKIP_AUTH = true;

// Suppress any stray output during Ianseo bootstrap
ob_start();
require_once $installDir . '/config.php';
if (is_file($installDir . '/Common/UpdateDb-check.php')) {
    require_once 'Common/UpdateDb-check.php';
}
require_once 'Common/Fun_Export.php';
require_once 'Common/Fun_TourDelete.php';
if (session_status() === PHP_SESSION_ACTIVE) {
    session_write_close();
}
ob_end_clean();

$CFG->TRACE_QUERRIES = false;

// Ensure uncaught exceptions / fatal errors are always logged despite Ianseo's config.php setting display_errors=off
set_exception_handler(static function (Throwable $e): void {
    log_msg('ERROR', 'unhandled ' . get_class($e) . ': ' . $e->getMessage() . ' at ' . basename($e->getFile()) . ':' . $e->getLine());
    exit(1);
});

register_shutdown_function(static function (): void {
    $err = error_get_last();
    if ($err !== null && in_array($err['type'], [E_ERROR, E_PARSE, E_CORE_ERROR, E_COMPILE_ERROR, E_USER_ERROR], true)) {
        log_msg('ERROR', 'fatal PHP error: ' . $err['message'] . ' at ' . basename($err['file']) . ':' . $err['line']);
    }
});

$compDir     = $backupRoot . '/competitions';
$historyDir  = $backupRoot . '/history';
$archivedDir = $backupRoot . '/archived';
$statePath   = $backupRoot . '/.sync_state.json';

if ($command !== 'status') {
    if (!ensure_dir($backupRoot) || !ensure_dir($compDir) || !ensure_dir($historyDir) || !ensure_dir($archivedDir)) {
        exit(1);
    }
}

// ------------------------------------------------------------
//  DB helper
// ------------------------------------------------------------
/**
 * @return array<string, array{id:int, name:string}>
 */
function fetch_db_competitions(): array
{
    $list = [];
    $q = safe_r_sql('SELECT ToId, ToCode, ToName FROM Tournament ORDER BY ToId ASC');
    if (!$q) {
        return $list;
    }
    while ($r = safe_fetch($q)) {
        $code = trim((string) $r->ToCode);
        if ($code === '') {
            continue;
        }
        $list[$code] = [
            'id' => (int) $r->ToId,
            'name' => (string) ($r->ToName ?? ''),
        ];
    }
    return $list;
}

/**
 * Compute a lightweight, schema-agnostic SHA-256 fingerprint of all MySQL tables
 * using `CHECKSUM TABLE`. Used to fast-path `status` when nothing changed in DB
 * since the last export/import, avoiding full `export_tournament()` serialization
 * of archer photos on every UI refresh.
 */
function compute_db_tables_checksum(bool $refresh = false): string
{
    static $cached = null;
    if (!$refresh && $cached !== null) {
        return $cached;
    }
    try {
        $tables = [];
        $q = @safe_r_sql(
            "SELECT TABLE_NAME AS table_name FROM information_schema.TABLES WHERE TABLE_SCHEMA = DATABASE() AND TABLE_TYPE = 'BASE TABLE'"
        );
        if (!$q) {
            $cached = '';
            return $cached;
        }
        while ($row = @safe_fetch($q)) {
            $name = isset($row->table_name) ? (string) $row->table_name : '';
            if ($name !== '' && preg_match('/^[A-Za-z0-9_]+$/', $name)) {
                $tables[] = '`' . $name . '`';
            }
        }
        if (count($tables) === 0) {
            $cached = '';
            return $cached;
        }
        sort($tables, SORT_STRING);
        $cq = @safe_r_sql('CHECKSUM TABLE ' . implode(', ', $tables));
        if (!$cq) {
            $cached = '';
            return $cached;
        }
        $parts = [];
        while ($r = @safe_fetch($cq)) {
            $tbl = (string) ($r->Table ?? '');
            $chk = $r->Checksum ?? null;
            if ($tbl === '' || $chk === null || $chk === '') {
                // Never treat a NULL/missing table checksum as stable; fall back to exact export_tournament()
                $cached = '';
                return $cached;
            }
            $parts[] = $tbl . '=' . (string) $chk;
        }
        if (count($parts) !== count($tables)) {
            $cached = '';
            return $cached;
        }
        sort($parts, SORT_STRING);
        $cached = hash('sha256', implode("\n", $parts));
        return $cached;
    } catch (Throwable $e) {
        $cached = '';
        return $cached;
    }
}

// ------------------------------------------------------------
//  Command: export
// ------------------------------------------------------------
if ($command === 'export') {
    $state = load_state($statePath);
    $dbComps = fetch_db_competitions();
    $targetCode = $flags['code'];
    if ($targetCode !== '') {
        if (!isset($dbComps[$targetCode])) {
            log_msg('ERROR', "competition '{$targetCode}' not found in MySQL database");
            exit(1);
        }
        $dbComps = [$targetCode => $dbComps[$targetCode]];
    }

    $exported = 0;
    $unchanged = 0;
    $archived = 0;
    $errors = 0;
    $stateDirty = false;
    $reason = $flags['reason'];
    $reasonSuffix = $reason !== '' ? "_{$reason}" : '';

    foreach ($dbComps as $rawCode => $info) {
        $toCode = (string) $rawCode;
        try {
            $gara = export_tournament($info['id'], $withPictures);
            if (!is_array($gara) || empty($gara['Tournament'])) {
                log_msg('ERROR', "export_tournament() returned invalid data for '{$toCode}' (ToId={$info['id']})");
                $errors++;
                continue;
            }

            $serialized = serialize($gara);
            $dataSha = hash('sha256', $serialized);
            $canonicalName = canonical_filename($toCode);
            $canonicalPath = $compDir . '/' . $canonicalName;
            $safeBase = safe_code_base($toCode);

            $prev = $state['competitions'][$toCode] ?? null;
            $prevFileName = is_array($prev) ? (string) ($prev['file'] ?? $canonicalName) : $canonicalName;
            $prevFilePath = $compDir . '/' . $prevFileName;

            $sameData = is_array($prev)
                && (($prev['data_sha256'] ?? '') === $dataSha)
                && (($prev['with_pictures'] ?? null) === $withPictures);

            $fileExistsOnDisk = is_file($prevFilePath) && filesize($prevFilePath) > 0;

            if (!$flags['force'] && $sameData && $fileExistsOnDisk) {
                $diskSha = hash_file('sha256', $prevFilePath);
                if ($diskSha !== false && ($prev['file_sha256'] ?? '') !== $diskSha) {
                    log_msg('INFO', "preserving externally modified competitions/{$prevFileName} for '{$toCode}' (DB unchanged — will be imported on next import/restart)");
                }
                $unchanged++;
                continue;
            }

            $compressed = gzcompress($serialized, 9);
            if ($compressed === false) {
                log_msg('ERROR', "gzcompress() failed for '{$toCode}'");
                $errors++;
                continue;
            }

            // If a previous custom-named file exists for the same ToCode, move it into history
            if ($prevFileName !== $canonicalName && is_file($prevFilePath)) {
                $movedHist = $historyDir . '/' . $safeBase . '_' . gmdate('Ymd-His') . '_replaced.ianseo';
                if (@rename($prevFilePath, $movedHist)) {
                    sync_backup_ownership($movedHist);
                }
            }

            if (!atomic_write($canonicalPath, $compressed)) {
                $errors++;
                continue;
            }

            // Save timestamped history snapshot & enforce retention
            if ($keepHistory > 0) {
                $histPath = $historyDir . '/' . $safeBase . '_' . gmdate('Ymd-His') . $reasonSuffix . '.ianseo';
                if (is_file($histPath)) {
                    $histPath = $historyDir . '/' . $safeBase . '_' . gmdate('Ymd-His') . '_' . mt_rand(100, 999) . $reasonSuffix . '.ianseo';
                }
                if (atomic_write($histPath, $compressed)) {
                    prune_history($historyDir, $safeBase, $keepHistory);
                }
            }

            $fileSha = hash('sha256', $compressed);
            $state['competitions'][$toCode] = [
                'file' => $canonicalName,
                'file_sha256' => $fileSha,
                'data_sha256' => $dataSha,
                'db_tables_checksum' => compute_db_tables_checksum(),
                'with_pictures' => $withPictures,
                'updated_at' => gmdate('Y-m-d\TH:i:s\Z'),
                'last_action' => $reason !== '' ? "export:{$reason}" : 'export',
            ];
            $stateDirty = true;
            $exported++;

            $sizeKb = round(strlen($compressed) / 1024, 1);
            $reasonTag = $reason !== '' ? " [{$reason}]" : '';
            log_msg('OK', "exported competition '{$toCode}' ({$sizeKb} KB) -> competitions/{$canonicalName}{$reasonTag}");
        } catch (Throwable $e) {
            log_msg('ERROR', "failed to export competition '{$toCode}': " . $e->getMessage());
            $errors++;
        }
    }

    // Archive competitions that were tracked previously but deleted from Ianseo
    if (!$flags['no-archive'] && $targetCode === '') {
        foreach (array_keys($state['competitions']) as $rawTrackedCode) {
            $trackedCode = (string) $rawTrackedCode;
            if (isset($dbComps[$trackedCode])) {
                continue;
            }
            $tracked = $state['competitions'][$trackedCode];
            $trackedFile = $compDir . '/' . (string) ($tracked['file'] ?? canonical_filename($trackedCode));
            if (is_file($trackedFile)) {
                // Never archive a file that was externally modified on disk since last sync
                $diskSha = hash_file('sha256', $trackedFile);
                if ($diskSha !== false && ($tracked['file_sha256'] ?? '') !== '' && $diskSha !== $tracked['file_sha256']) {
                    log_msg(
                        'WARN',
                        "preserving externally modified backup '{$trackedCode}' (not archiving despite absence in DB)"
                    );
                    continue;
                }
                $safeBase = safe_code_base($trackedCode);
                $archiveName = $safeBase . '_deleted_' . gmdate('Ymd-His') . '.ianseo';
                $archivePath = $archivedDir . '/' . $archiveName;
                if (@rename($trackedFile, $archivePath)) {
                    sync_backup_ownership($archivePath);
                    log_msg('INFO', "archived deleted competition '{$trackedCode}' -> archived/{$archiveName}");
                    $archived++;
                } else {
                    log_msg('WARN', "could not archive deleted competition file {$trackedFile}");
                }
            }
            unset($state['competitions'][$trackedCode]);
            $stateDirty = true;
        }
    }

    if ($stateDirty || (!is_file($statePath) && count($dbComps) > 0)) {
        if (!save_state($statePath, $state)) {
            $errors++;
        }
    }

    if ($exported > 0 || $archived > 0 || $errors > 0 || !$flags['quiet-unchanged']) {
        $level = $errors > 0 ? 'WARN' : 'INFO';
        log_msg($level, "export summary: exported={$exported}, unchanged={$unchanged}, archived={$archived}, errors={$errors}");
    }

    exit($errors > 0 ? 1 : 0);
}

// ------------------------------------------------------------
//  Command: import
// ------------------------------------------------------------
if ($command === 'import') {
    $state = load_state($statePath);
    $dbComps = fetch_db_competitions();
    $currentDbVersion = trim((string) GetParameter('DBUpdate'));

    if ($flags['file'] !== '') {
        $targetName = $flags['file'];
        if (
            $targetName === '.'
            || $targetName === '..'
            || str_contains($targetName, '/')
            || str_contains($targetName, '\\')
            || !str_ends_with(strtolower($targetName), '.ianseo')
        ) {
            log_msg('ERROR', "invalid --file target '{$targetName}'");
            exit(2);
        }
        $targetPath = $compDir . '/' . $targetName;
        if (!is_file($targetPath)) {
            log_msg('ERROR', "requested archive not found: {$targetPath}");
            exit(1);
        }
        $files = [$targetPath];
    } else {
        $files = glob($compDir . '/*.ianseo') ?: [];
        sort($files, SORT_STRING);
    }

    if (count($files) === 0) {
        if (!$flags['quiet-unchanged']) {
            log_msg('INFO', "no .ianseo backups found in {$compDir} — nothing to import");
        }
        exit(0);
    }

    $imported = 0;
    $updated = 0;
    $skipped = 0;
    $errors = 0;
    $stateDirty = false;
    $importedCodes = [];

    // Inspect all .ianseo files first and resolve any duplicate ToCode deterministically
    /** @var array<string, array{path:string,mtime:int,to_code:string,to_name:string,to_db_version:string}> $candidates */
    $candidates = [];
    foreach ($files as $filePath) {
        $base = basename($filePath);
        $meta = inspect_ianseo_file($filePath);
        if (!$meta['ok']) {
            log_msg('ERROR', "skipping invalid backup '{$base}': {$meta['error']}");
            $errors++;
            continue;
        }
        $toCode = (string) $meta['to_code'];
        $mtime = @filemtime($filePath) ?: 0;
        if (isset($candidates[$toCode])) {
            $prevCand = $candidates[$toCode];
            if ($mtime > $prevCand['mtime'] || ($mtime === $prevCand['mtime'] && strcmp($base, basename($prevCand['path'])) > 0)) {
                log_msg('WARN', "duplicate backup for '{$toCode}': using newer '{$base}', ignoring '" . basename($prevCand['path']) . "'");
                $candidates[$toCode] = [
                    'path' => $filePath,
                    'mtime' => $mtime,
                    'to_code' => $toCode,
                    'to_name' => (string) $meta['to_name'],
                    'to_db_version' => (string) $meta['to_db_version'],
                ];
            } else {
                log_msg('WARN', "duplicate backup for '{$toCode}': keeping '" . basename($prevCand['path']) . "', ignoring '{$base}'");
            }
        } else {
            $candidates[$toCode] = [
                'path' => $filePath,
                'mtime' => $mtime,
                'to_code' => $toCode,
                'to_name' => (string) $meta['to_name'],
                'to_db_version' => (string) $meta['to_db_version'],
            ];
        }
    }

    foreach ($candidates as $rawCode => $cand) {
        $toCode = (string) $rawCode;
        $filePath = $cand['path'];
        $fileName = basename($filePath);
        try {
            $fileSha = hash_file('sha256', $filePath);
            if ($fileSha === false) {
                log_msg('ERROR', "cannot hash '{$fileName}'");
                $errors++;
                continue;
            }

            $existsInDb = isset($dbComps[$toCode]);
            $prev = $state['competitions'][$toCode] ?? null;

            // Already in DB and backup file hasn't moved -> skip
            if ($existsInDb && !$flags['force'] && is_array($prev) && (($prev['file_sha256'] ?? '') === $fileSha)) {
                $skipped++;
                continue;
            }

            // Never silently overwrite an existing DB competition when sync state is missing/corrupted
            if ($existsInDb && !$flags['force'] && !is_array($prev)) {
                log_msg(
                    'WARN',
                    "competition '{$toCode}' already exists in DB with no sync state (.sync_state.json missing or corrupted) — preserving DB version; use --force to overwrite from '{$fileName}'"
                );
                $skipped++;
                continue;
            }

            // Exists in DB, file changed, and overwrite explicitly disabled
            if ($existsInDb && !$allowOverwrite && !$flags['force']) {
                log_msg('WARN', "competition '{$toCode}' already exists in DB and IANSEO_IMPORT_OVERWRITE=0 — skipping modified '{$fileName}'");
                $skipped++;
                continue;
            }

            // Check Ianseo DB version compatibility before touching DB (string comparison matching Fun_TourDelete.php)
            if ($cand['to_db_version'] !== '' && $currentDbVersion !== '' && strcmp($cand['to_db_version'], $currentDbVersion) > 0) {
                log_msg(
                    'ERROR',
                    "cannot import '{$fileName}' ('{$toCode}'): archive DB version '{$cand['to_db_version']}' > current DB version '{$currentDbVersion}'"
                );
                $errors++;
                continue;
            }

            // Mandatory safety net: snapshot existing DB competition to history/ before replacing it.
            // Abort overwrite if the pre-import snapshot cannot be safely persisted.
            if ($existsInDb) {
                $snapshotOk = false;
                $existingGara = export_tournament($dbComps[$toCode]['id'], $withPictures);
                if (is_array($existingGara) && !empty($existingGara['Tournament'])) {
                    $snapCompressed = gzcompress(serialize($existingGara), 9);
                    if ($snapCompressed !== false) {
                        $safeBase = safe_code_base($toCode);
                        $snapName = $safeBase . '_' . gmdate('Ymd-His') . '_pre-import.ianseo';
                        $snapPath = $historyDir . '/' . $snapName;
                        if (atomic_write($snapPath, $snapCompressed)) {
                            $snapshotOk = true;
                            log_msg('INFO', "saved pre-import snapshot of existing '{$toCode}' -> history/{$snapName}");
                            if ($keepHistory > 0) {
                                prune_history($historyDir, $safeBase, $keepHistory);
                            }
                        }
                    }
                }
                if (!$snapshotOk) {
                    log_msg(
                        'ERROR',
                        "pre-import safety snapshot failed for existing competition '{$toCode}' — aborting overwrite from '{$fileName}' to prevent data loss"
                    );
                    $errors++;
                    continue;
                }
            }

            $newTourId = tour_import($filePath);
            if (!$newTourId) {
                log_msg('ERROR', "tour_import() failed for '{$fileName}' ('{$toCode}')");
                $errors++;
                continue;
            }

            fix_media_permissions($installDir);

            // Compute post-import DB fingerprint so the next periodic backup won't needlessly re-export
            $postGara = export_tournament((int) $newTourId, $withPictures);
            $postDataSha = is_array($postGara) ? hash('sha256', serialize($postGara)) : '';

            $state['competitions'][$toCode] = [
                'file' => $fileName,
                'file_sha256' => $fileSha,
                'data_sha256' => $postDataSha,
                'db_tables_checksum' => '',
                'with_pictures' => $withPictures,
                'updated_at' => gmdate('Y-m-d\TH:i:s\Z'),
                'last_action' => $existsInDb ? 'reimport' : 'import',
            ];
            $importedCodes[] = $toCode;
            $stateDirty = true;

            if ($existsInDb) {
                $updated++;
                log_msg('OK', "re-imported modified competition '{$toCode}' from competitions/{$fileName} (ToId={$newTourId})");
            } else {
                $imported++;
                log_msg('OK', "imported competition '{$toCode}' from competitions/{$fileName} (ToId={$newTourId})");
            }
        } catch (Throwable $e) {
            log_msg('ERROR', "failed to import '{$fileName}' ('{$toCode}'): " . $e->getMessage());
            $errors++;
        }
    }

    if ($stateDirty) {
        if (count($importedCodes) > 0) {
            $postImportChecksum = compute_db_tables_checksum(true);
            foreach ($importedCodes as $importedCode) {
                if (isset($state['competitions'][$importedCode])) {
                    $state['competitions'][$importedCode]['db_tables_checksum'] = $postImportChecksum;
                }
            }
        }
        if (!save_state($statePath, $state)) {
            $errors++;
        }
    }

    if ($imported > 0 || $updated > 0 || $errors > 0 || !$flags['quiet-unchanged']) {
        $level = $errors > 0 ? 'WARN' : 'INFO';
        log_msg($level, "import summary: imported={$imported}, updated={$updated}, skipped={$skipped}, errors={$errors}");
    }

    exit($errors > 0 ? 1 : 0);
}

// ------------------------------------------------------------
//  Command: status
// ------------------------------------------------------------
$state = load_state($statePath);
$dbComps = fetch_db_competitions();
$compFiles = is_dir($compDir) ? (glob($compDir . '/*.ianseo') ?: []) : [];
$histFiles = is_dir($historyDir) ? (glob($historyDir . '/*.ianseo') ?: []) : [];
$archFiles = is_dir($archivedDir) ? (glob($archivedDir . '/*.ianseo') ?: []) : [];

$fileByCode = [];
foreach ($compFiles as $fp) {
    $meta = inspect_ianseo_file($fp);
    if ($meta['ok']) {
        $fileByCode[(string) $meta['to_code']] = [
            'file' => basename($fp),
            'sha256' => hash_file('sha256', $fp) ?: '',
            'size' => @filesize($fp) ?: 0,
        ];
    }
}

$allCodes = array_unique(array_map('strval', array_merge(array_keys($dbComps), array_keys($fileByCode))));
sort($allCodes, SORT_STRING);

$curDbChecksum = count($dbComps) > 0 ? compute_db_tables_checksum() : '';
$rows = [];

foreach ($allCodes as $rawCode) {
    $code = (string) $rawCode;
    $inDb = isset($dbComps[$code]);
    $hasFile = isset($fileByCode[$code]);
    $prev = $state['competitions'][$code] ?? null;

    if ($inDb && !$hasFile) {
        $status = 'db-only';
    } elseif (!$inDb && $hasFile) {
        $status = 'pending-import';
    } else {
        $fileChanged = !is_array($prev) || (($prev['file_sha256'] ?? '') !== $fileByCode[$code]['sha256']);
        if ($fileChanged) {
            $status = 'file-modified';
        } elseif (
            $curDbChecksum !== ''
            && (($prev['db_tables_checksum'] ?? '') === $curDbChecksum)
            && (($prev['with_pictures'] ?? null) === $withPictures)
        ) {
            // Fast path: no table in MySQL changed since last export/import -> skip full export_tournament()
            $status = 'in-sync';
        } else {
            $gara = export_tournament($dbComps[$code]['id'], $withPictures);
            $curDataSha = is_array($gara) ? hash('sha256', serialize($gara)) : '';
            $status = (($prev['data_sha256'] ?? '') === $curDataSha) ? 'in-sync' : 'db-modified';
        }
    }

    $fname = $hasFile ? $fileByCode[$code]['file'] : '-';
    $fsizeBytes = $hasFile ? (int) $fileByCode[$code]['size'] : null;
    $fsize = $hasFile ? sprintf('%.1f KB', $fileByCode[$code]['size'] / 1024) : '-';
    $rows[] = [
        'code' => $code,
        'state' => $status,
        'fileName' => $fname,
        'sizeDisplay' => $fsize,
        'sizeBytes' => $fsizeBytes,
    ];
}

if ($flags['json']) {
    $jsonOut = json_encode(
        [
            'backupRoot' => $backupRoot,
            'picturesEnabled' => $withPictures,
            'historyKeep' => $keepHistory,
            'historyCount' => count($histFiles),
            'archivedCount' => count($archFiles),
            'overwriteEnabled' => $allowOverwrite,
            'competitions' => $rows,
        ],
        JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE
    );
    echo ($jsonOut !== false ? $jsonOut : '{}') . "\n";
    exit(0);
}

echo "Ianseo Competition Backup Status\n";
echo "================================\n";
echo "Backup root : {$backupRoot}\n";
echo 'Pictures    : ' . ($withPictures ? 'enabled' : 'disabled') . "\n";
echo "History keep: {$keepHistory} per competition (" . count($histFiles) . " file(s) stored)\n";
echo 'Archived    : ' . count($archFiles) . " file(s)\n";
echo 'Overwrite   : ' . ($allowOverwrite ? 'enabled (with pre-import snapshot)' : 'disabled') . "\n\n";

if (count($rows) === 0) {
    echo "No competitions in database or backups.\n";
    exit(0);
}

printf("%-20s %-18s %-28s %s\n", 'CODE', 'STATE', 'BACKUP FILE', 'SIZE');
printf("%-20s %-18s %-28s %s\n", str_repeat('-', 20), str_repeat('-', 18), str_repeat('-', 28), str_repeat('-', 10));

foreach ($rows as $row) {
    printf("%-20s %-18s %-28s %s\n", $row['code'], $row['state'], $row['fileName'], $row['sizeDisplay']);
}

exit(0);
