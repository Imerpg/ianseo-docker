#requires -Version 5.1
<#
.SYNOPSIS
    Nettoie les conteneurs/volumes/images Ianseo et desinstalle Docker Desktop
    ainsi que ses dependances Windows (distros WSL Docker et donnees Docker),
    tout en preservant le dossier backups/ de l'utilisateur.
#>
param(
    [string]$WorkspacePath = "",
    [switch]$SkipComposeDown,
    [switch]$RemovePreferences,
    [switch]$OutputUtf8
)

$ErrorActionPreference = "Continue"

if ($OutputUtf8) {
    try {
        [Console]::OutputEncoding = [System.Text.Encoding]::UTF8
    } catch {
        # Ignore console encoding errors in non-interactive hosts
    }
}

function Write-Step {
    param([string]$Message)
    Write-Output "[ianseo-uninstall] $Message"
}

function Resolve-WorkspacePath {
    param([string]$ExplicitPath)

    if (-not [string]::IsNullOrWhiteSpace($ExplicitPath)) {
        return $ExplicitPath.Trim()
    }

    $prefsPath = Join-Path (Join-Path $env:APPDATA "ianseo-docker-desktop") "preferences.json"
    if (Test-Path -LiteralPath $prefsPath) {
        try {
            $prefs = Get-Content -LiteralPath $prefsPath -Raw -Encoding UTF8 | ConvertFrom-Json
            if ($prefs -and -not [string]::IsNullOrWhiteSpace($prefs.workspacePath)) {
                return $prefs.workspacePath.Trim()
            }
        } catch {
            Write-Step "Impossible de lire preferences.json : $($_.Exception.Message)"
        }
    }

    $docs = [Environment]::GetFolderPath("MyDocuments")
    if (-not [string]::IsNullOrWhiteSpace($docs)) {
        return Join-Path $docs "ianseo-docker"
    }

    return ""
}

function Find-DockerCli {
    $cmd = Get-Command "docker.exe" -ErrorAction SilentlyContinue
    if ($cmd -and (Test-Path -LiteralPath $cmd.Source)) {
        return $cmd.Source
    }

    $candidates = @()
    if (-not [string]::IsNullOrWhiteSpace($env:ProgramFiles)) {
        $candidates += Join-Path $env:ProgramFiles "Docker\Docker\resources\bin\docker.exe"
    }
    if (-not [string]::IsNullOrWhiteSpace($env:LocalAppData)) {
        $candidates += Join-Path $env:LocalAppData "Docker\Docker\resources\bin\docker.exe"
    }

    foreach ($path in $candidates) {
        if (Test-Path -LiteralPath $path) {
            return $path
        }
    }
    return $null
}

function Find-DockerDesktopUninstaller {
    $directCandidates = @()
    if (-not [string]::IsNullOrWhiteSpace($env:ProgramFiles)) {
        $directCandidates += Join-Path $env:ProgramFiles "Docker\Docker\Docker Desktop Installer.exe"
    }
    if (-not [string]::IsNullOrWhiteSpace($env:LocalAppData)) {
        $directCandidates += Join-Path $env:LocalAppData "Docker\Docker\Docker Desktop Installer.exe"
    }

    foreach ($exe in $directCandidates) {
        if (Test-Path -LiteralPath $exe) {
            return @{
                FilePath  = $exe
                Arguments = "uninstall"
            }
        }
    }

    $regRoots = @(
        "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*",
        "HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*",
        "HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*"
    )

    foreach ($root in $regRoots) {
        $entries = Get-ItemProperty -Path $root -ErrorAction SilentlyContinue | Where-Object {
            $_.DisplayName -like "Docker Desktop*"
        }
        foreach ($entry in $entries) {
            $raw = $entry.QuietUninstallString
            if ([string]::IsNullOrWhiteSpace($raw)) {
                $raw = $entry.UninstallString
            }
            if ([string]::IsNullOrWhiteSpace($raw)) {
                continue
            }
            $trimmed = $raw.Trim()
            if ($trimmed -match '^"([^"]+)"\s*(.*)$') {
                $file = $Matches[1]
                $args = $Matches[2].Trim()
                if (Test-Path -LiteralPath $file) {
                    if ([string]::IsNullOrWhiteSpace($args) -and $file -like "*Docker Desktop Installer.exe") {
                        $args = "uninstall"
                    }
                    return @{
                        FilePath  = $file
                        Arguments = $args
                    }
                }
            } elseif ($trimmed -match '^(\S+)\s*(.*)$') {
                $file = $Matches[1]
                $args = $Matches[2].Trim()
                if ($file -ieq "msiexec" -or $file -ieq "msiexec.exe" -or (Test-Path -LiteralPath $file)) {
                    return @{
                        FilePath  = $file
                        Arguments = $args
                    }
                }
            }
        }
    }

    return $null
}

function Invoke-ProcessWithTimeout {
    param(
        [string]$FilePath,
        [string[]]$ArgumentList,
        [string]$WorkingDirectory = "",
        [int]$TimeoutSeconds = 120
    )

    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $FilePath
    $psi.Arguments = ($ArgumentList | ForEach-Object {
        if ($_ -match '[\s"]') {
            '"' + ($_ -replace '"', '\"') + '"'
        } else {
            $_
        }
    }) -join " "
    if (-not [string]::IsNullOrWhiteSpace($WorkingDirectory) -and (Test-Path -LiteralPath $WorkingDirectory)) {
        $psi.WorkingDirectory = $WorkingDirectory
    }
    $psi.UseShellExecute = $false
    $psi.CreateNoWindow = $true
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true

    $proc = New-Object System.Diagnostics.Process
    $proc.StartInfo = $psi
    $null = $proc.Start()
    $exited = $proc.WaitForExit($TimeoutSeconds * 1000)
    if (-not $exited) {
        try { $proc.Kill() } catch {}
        return -1
    }
    return $proc.ExitCode
}

$exitCode = 0
$wsPath = Resolve-WorkspacePath -ExplicitPath $WorkspacePath
$dockerCli = Find-DockerCli

# 1. Clean Ianseo Compose containers, volumes, networks and images (backups/ is NEVER deleted)
if (-not $SkipComposeDown -and $dockerCli -and -not [string]::IsNullOrWhiteSpace($wsPath)) {
    $composeFile = Join-Path $wsPath "docker-compose.yml"
    if (Test-Path -LiteralPath $composeFile) {
        Write-Step "Verification du moteur Docker pour nettoyer la stack Ianseo..."
        $infoCode = Invoke-ProcessWithTimeout -FilePath $dockerCli -ArgumentList @("info") -TimeoutSeconds 15
        if ($infoCode -eq 0) {
            Write-Step "Suppression des conteneurs, volumes et images Ianseo (backups/ conserve)..."
            $downCode = Invoke-ProcessWithTimeout -FilePath $dockerCli -ArgumentList @("compose", "down", "-v", "--rmi", "all", "--remove-orphans") -WorkingDirectory $wsPath -TimeoutSeconds 180
            if ($downCode -ne 0) {
                Write-Step "Avertissement : docker compose down a retourne le code $downCode (suite du nettoyage)."
            }
        } else {
            Write-Step "Le moteur Docker ne repond pas ; poursuite de la desinstallation de Docker Desktop."
        }
    }
}

# 2. Gracefully stop Docker Desktop before running its uninstaller
if ($dockerCli) {
    Write-Step "Arret propre de Docker Desktop..."
    $null = Invoke-ProcessWithTimeout -FilePath $dockerCli -ArgumentList @("desktop", "stop") -TimeoutSeconds 25
}

$dockerProcs = @(
    "Docker Desktop",
    "com.docker.backend",
    "com.docker.proxy",
    "com.docker.build",
    "vpnkit",
    "docker-scout"
)
foreach ($procName in $dockerProcs) {
    $running = Get-Process -Name $procName -ErrorAction SilentlyContinue
    if ($running) {
        try {
            $running | Stop-Process -Force -ErrorAction SilentlyContinue
        } catch {
            # Ignore processes that already exited
        }
    }
}
Start-Sleep -Seconds 2

# 3. Run the official Docker Desktop uninstaller (requests UAC elevation via Docker Inc. binary)
$uninstaller = Find-DockerDesktopUninstaller
if ($uninstaller) {
    Write-Step "Lancement du desinstalleur officiel de Docker Desktop (validez la fenetre Windows si demandee)..."
    try {
        $startParams = @{
            FilePath = $uninstaller.FilePath
            Verb     = "RunAs"
            Wait     = $true
            PassThru = $true
        }
        if (-not [string]::IsNullOrWhiteSpace($uninstaller.Arguments)) {
            $startParams["ArgumentList"] = $uninstaller.Arguments
        }
        $proc = Start-Process @startParams
        if ($proc -and $proc.ExitCode -ne 0) {
            Write-Step "Le desinstalleur Docker Desktop s'est termine avec le code $($proc.ExitCode)."
            $exitCode = $proc.ExitCode
            if ($proc.ExitCode -eq 1223 -or $proc.ExitCode -eq 1602) {
                Write-Step "Operation annulee par l'utilisateur ; les donnees Docker Desktop ne sont pas modifiees."
                exit $exitCode
            }
        } else {
            Write-Step "Docker Desktop desinstalle avec succes."
        }
    } catch {
        Write-Step "Desinstallation de Docker Desktop annulee ou impossible : $($_.Exception.Message)"
        exit 1223
    }
} else {
    Write-Step "Docker Desktop n'est pas installe ou est deja supprime."
}

# 4. Unregister Docker Desktop's own WSL 2 distributions ONLY (never touch user Linux distros)
$wslCmd = Get-Command "wsl.exe" -ErrorAction SilentlyContinue
if ($wslCmd) {
    Write-Step "Verification des distributions WSL specifiques a Docker Desktop..."
    $rawDistros = & $wslCmd.Source --list --quiet 2>$null
    $distroNames = @()
    foreach ($line in $rawDistros) {
        $clean = ($line -replace "`0", "").Trim()
        if (-not [string]::IsNullOrWhiteSpace($clean)) {
            $distroNames += $clean
        }
    }

    foreach ($targetDistro in @("docker-desktop", "docker-desktop-data")) {
        if ($distroNames -contains $targetDistro) {
            Write-Step "Suppression de la distribution WSL $targetDistro..."
            & $wslCmd.Source --terminate $targetDistro 2>$null | Out-Null
            & $wslCmd.Source --unregister $targetDistro 2>$null | Out-Null
        }
    }
}

# 5. Clean residual per-user Docker Desktop configuration & cache directories
$userDockerDirs = @()
if (-not [string]::IsNullOrWhiteSpace($env:APPDATA)) {
    $userDockerDirs += Join-Path $env:APPDATA "Docker"
    $userDockerDirs += Join-Path $env:APPDATA "Docker Desktop"
}
if (-not [string]::IsNullOrWhiteSpace($env:LOCALAPPDATA)) {
    $userDockerDirs += Join-Path $env:LOCALAPPDATA "Docker"
}
if (-not [string]::IsNullOrWhiteSpace($env:USERPROFILE)) {
    $userDockerDirs += Join-Path $env:USERPROFILE ".docker"
}

foreach ($dir in $userDockerDirs) {
    if (Test-Path -LiteralPath $dir) {
        Write-Step "Nettoyage du dossier Docker utilisateur : $dir"
        Remove-Item -LiteralPath $dir -Recurse -Force -ErrorAction SilentlyContinue
    }
}

# 6. Optionally remove Ianseo Docker Desktop app preferences (backups/ in workspace is NEVER touched)
if ($RemovePreferences -and -not [string]::IsNullOrWhiteSpace($env:APPDATA)) {
    $prefsDir = Join-Path $env:APPDATA "ianseo-docker-desktop"
    if (Test-Path -LiteralPath $prefsDir) {
        Write-Step "Nettoyage des preferences du launcher : $prefsDir"
        Remove-Item -LiteralPath $prefsDir -Recurse -Force -ErrorAction SilentlyContinue
    }
}

Write-Step "Nettoyage termine. Vos sauvegardes dans backups/ ont ete conservees."
exit $exitCode
