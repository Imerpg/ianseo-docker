; Custom NSIS hooks for Ianseo Docker Desktop.
; Adds an optional checkbox page during Windows uninstallation allowing the user
; to remove Docker Desktop and all its dependencies (Ianseo containers/volumes/images,
; Docker WSL distros and Docker data) while always preserving ./backups/.

Var IanseoRemoveDockerDialog
Var IanseoRemoveDockerCheckbox
Var IanseoRemoveDockerState
Var IanseoRemoveDockerInitialized
Var IanseoRemoveDockerIntro
Var IanseoRemoveDockerWarn
Var IanseoCleanupScriptCopied
Var IanseoPowerShellExe

; Inserted by Tauri's installer.nsi right before MUI_PAGE_FINISH and MUI_UNPAGE_CONFIRM,
; after $PassiveMode, $UpdateMode, and $InstallerArgs have been declared.
!macro NSIS_HOOK_PREFINISHPAGE
  UninstPage custom un.IanseoUninstallOptionsCreate un.IanseoUninstallOptionsLeave

  Function un.IanseoUninstallOptionsCreate
    ; Never show during silent, passive, or in-app auto-updates (/UPDATE)
    ${If} $PassiveMode = 1
    ${OrIf} $UpdateMode = 1
      Abort
    ${EndIf}

    ; Pre-check once when /REMOVEDOCKER was passed on the command line
    ${If} $IanseoRemoveDockerInitialized <> 1
      StrCpy $IanseoRemoveDockerInitialized 1
      ${GetOptions} $InstallerArgs "/REMOVEDOCKER" $0
      ${IfNot} ${Errors}
        StrCpy $IanseoRemoveDockerState ${BST_CHECKED}
      ${EndIf}
    ${EndIf}

    ${If} $LANGUAGE == 1033
      !insertmacro MUI_HEADER_TEXT "Uninstall Options" "Choose whether to also remove Docker Desktop and its dependencies."
    ${Else}
      !insertmacro MUI_HEADER_TEXT "Options de désinstallation" "Choisissez si vous souhaitez également supprimer Docker et ses dépendances."
    ${EndIf}

    nsDialogs::Create 1018
    Pop $IanseoRemoveDockerDialog
    ${If} $IanseoRemoveDockerDialog == error
      Abort
    ${EndIf}

    ${If} $LANGUAGE == 1033
      ${NSD_CreateLabel} 0 0 100% 26u "By default, only the Ianseo Docker desktop app is uninstalled. Docker Desktop and your competition backups (backups/) are kept."
      Pop $IanseoRemoveDockerIntro

      ${NSD_CreateCheckbox} 0 34u 100% 34u "Also remove Docker Desktop and all dependencies (Ianseo containers, volumes, images, Docker WSL distros, and Docker data)"
      Pop $IanseoRemoveDockerCheckbox

      ${NSD_CreateLabel} 12u 74u 95% 48u "Warning: Checking this option removes Docker Desktop and all Docker containers/volumes on this computer (a Windows administrator confirmation will be requested). Your backups in backups/ are always preserved."
      Pop $IanseoRemoveDockerWarn
    ${Else}
      ${NSD_CreateLabel} 0 0 100% 26u "Par défaut, seul le launcher Ianseo Docker est désinstallé : Docker Desktop et vos sauvegardes de compétitions (backups/) sont conservés."
      Pop $IanseoRemoveDockerIntro

      ${NSD_CreateCheckbox} 0 34u 100% 34u "Supprimer également Docker Desktop et toutes les dépendances (conteneurs, volumes, images Ianseo, distros WSL Docker et données Docker)"
      Pop $IanseoRemoveDockerCheckbox

      ${NSD_CreateLabel} 12u 74u 95% 48u "Attention : cette option supprime Docker Desktop ainsi que tous les conteneurs et volumes Docker présents sur cet ordinateur (une confirmation administrateur Windows sera demandée). Vos sauvegardes dans backups/ sont toujours conservées."
      Pop $IanseoRemoveDockerWarn
    ${EndIf}

    ${If} $IanseoRemoveDockerState = ${BST_CHECKED}
      ${NSD_Check} $IanseoRemoveDockerCheckbox
    ${EndIf}

    nsDialogs::Show
  FunctionEnd

  Function un.IanseoUninstallOptionsLeave
    ${NSD_GetState} $IanseoRemoveDockerCheckbox $IanseoRemoveDockerState
  FunctionEnd
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  StrCpy $IanseoCleanupScriptCopied 0

  ${If} $UpdateMode <> 1
    ; Support unattended /REMOVEDOCKER CLI flag in silent/passive uninstallations
    ; (without overriding a user who explicitly unchecked the box in interactive mode)
    ${If} $IanseoRemoveDockerInitialized <> 1
      ${GetOptions} $InstallerArgs "/REMOVEDOCKER" $0
      ${IfNot} ${Errors}
        StrCpy $IanseoRemoveDockerState ${BST_CHECKED}
      ${EndIf}
    ${EndIf}

    ; Copy the bundled cleanup script into NSIS's private $PLUGINSDIR before Tauri deletes $INSTDIR
    ${If} $IanseoRemoveDockerState = ${BST_CHECKED}
      InitPluginsDir
      ${If} ${FileExists} "$INSTDIR\resources\scripts\uninstall-docker.ps1"
        CopyFiles /SILENT "$INSTDIR\resources\scripts\uninstall-docker.ps1" "$PLUGINSDIR\uninstall-docker.ps1"
        StrCpy $IanseoCleanupScriptCopied 1
      ${EndIf}
    ${EndIf}
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $UpdateMode <> 1
    ${If} $IanseoRemoveDockerState = ${BST_CHECKED}
      ${If} $LANGUAGE == 1033
        DetailPrint "Removing Ianseo containers/volumes, Docker Desktop, and dependencies..."
      ${Else}
        DetailPrint "Suppression des conteneurs/volumes Ianseo, de Docker Desktop et des dépendances..."
      ${EndIf}

      ${If} $IanseoCleanupScriptCopied = 1
      ${AndIf} ${FileExists} "$PLUGINSDIR\uninstall-docker.ps1"
        ; Always invoke native 64-bit PowerShell on x64 Windows so ProgramFiles, HKLM, and wsl.exe resolve properly
        ${If} ${RunningX64}
          ${If} ${FileExists} "$WINDIR\Sysnative\WindowsPowerShell\v1.0\powershell.exe"
            StrCpy $IanseoPowerShellExe "$WINDIR\Sysnative\WindowsPowerShell\v1.0\powershell.exe"
          ${Else}
            StrCpy $IanseoPowerShellExe "$SYSDIR\WindowsPowerShell\v1.0\powershell.exe"
          ${EndIf}
        ${Else}
          StrCpy $IanseoPowerShellExe "$SYSDIR\WindowsPowerShell\v1.0\powershell.exe"
        ${EndIf}

        nsExec::ExecToLog '"$IanseoPowerShellExe" -NoProfile -NonInteractive -ExecutionPolicy Bypass -WindowStyle Hidden -File "$PLUGINSDIR\uninstall-docker.ps1" -RemovePreferences'
        Pop $0
        ${If} $0 <> 0
          ${If} $LANGUAGE == 1033
            DetailPrint "Docker cleanup finished with code $0 (for example if administrator approval was cancelled)."
          ${Else}
            DetailPrint "Le nettoyage de Docker s'est terminé avec le code $0 (par exemple si la confirmation administrateur a été annulée)."
          ${EndIf}
        ${EndIf}
        Delete "$PLUGINSDIR\uninstall-docker.ps1"
      ${EndIf}

      SetShellVarContext current
      RMDir /r "$APPDATA\ianseo-docker-desktop"
    ${ElseIf} $DeleteAppDataCheckboxState = 1
      SetShellVarContext current
      RMDir /r "$APPDATA\ianseo-docker-desktop"
    ${EndIf}
  ${EndIf}
!macroend
