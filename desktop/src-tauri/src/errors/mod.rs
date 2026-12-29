use serde::{Deserialize, Serialize};
use std::fmt;

use crate::config::redact_secrets;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ErrorKind {
    DockerMissing,
    DockerStopped,
    ComposeV2Missing,
    LinuxDockerPermission,
    PortInUse,
    PortPermissionDenied,
    BuildFailed,
    NetworkOffline,
    DiskFull,
    MysqlAccessDenied,
    ContainerUnhealthy,
    BackupVersionConflict,
    OperationInProgress,
    Validation,
    Workspace,
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum RemediationKind {
    InstallDocker,
    StartDockerDesktop,
    InstallComposeV2,
    FixLinuxDockerGroup,
    SwitchPort,
    Retry,
    EnableOfflineMode,
    OpenLogs,
    RestoreEnvBackup,
    None,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AppError {
    pub kind: ErrorKind,
    pub title: String,
    pub message: String,
    pub suggestion: Option<String>,
    pub remediation: RemediationKind,
    pub suggested_port: Option<u16>,
    pub technical_details: Option<String>,
}

impl fmt::Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.title, self.message)
    }
}

impl std::error::Error for AppError {}

impl AppError {
    pub fn validation(message: impl Into<String>) -> Self {
        Self {
            kind: ErrorKind::Validation,
            title: "Réglage invalide".to_string(),
            message: message.into(),
            suggestion: None,
            remediation: RemediationKind::None,
            suggested_port: None,
            technical_details: None,
        }
    }

    pub fn workspace(message: impl Into<String>) -> Self {
        Self {
            kind: ErrorKind::Workspace,
            title: "Dossier d'installation inaccessible".to_string(),
            message: message.into(),
            suggestion: Some(
                "Vérifiez que vous disposez des droits d'écriture sur ce dossier ou choisissez un autre emplacement."
                    .to_string(),
            ),
            remediation: RemediationKind::None,
            suggested_port: None,
            technical_details: None,
        }
    }

    pub fn operation_in_progress(current_label: &str) -> Self {
        Self {
            kind: ErrorKind::OperationInProgress,
            title: "Une opération est déjà en cours".to_string(),
            message: format!(
                "Veuillez patienter pendant la fin de l'opération « {current_label} » avant d'en lancer une autre."
            ),
            suggestion: None,
            remediation: RemediationKind::None,
            suggested_port: None,
            technical_details: None,
        }
    }

    pub fn docker_missing() -> Self {
        let suggestion = if cfg!(target_os = "linux") {
            "Utilisez l'installation automatique ou ouvrez le Guide d'installation (tuto) ci-dessous pour installer Docker en quelques clics."
        } else {
            "Utilisez l'installation automatique ou ouvrez le Guide d'installation (tuto) ci-dessous — gratuit et sans compte Docker obligatoire."
        };
        Self {
            kind: ErrorKind::DockerMissing,
            title: "Docker n'est pas installé".to_string(),
            message: "Ianseo Docker a besoin de Docker pour exécuter le serveur Ianseo et sa base de données sur votre ordinateur."
                .to_string(),
            suggestion: Some(suggestion.to_string()),
            remediation: RemediationKind::InstallDocker,
            suggested_port: None,
            technical_details: None,
        }
    }

    pub fn docker_stopped(details: Option<String>) -> Self {
        let suggestion = if cfg!(target_os = "linux") {
            "Cliquez sur « Lancer Docker » ci-dessous ou exécutez : sudo systemctl enable --now docker"
        } else {
            "Cliquez sur « Lancer Docker » ci-dessous (ou ouvrez Docker Desktop) et patientez quelques instants, la détection est automatique."
        };
        Self {
            kind: ErrorKind::DockerStopped,
            title: "Docker est installé mais arrêté".to_string(),
            message: "Le moteur Docker ne répond pas encore. Il doit être actif pour démarrer Ianseo."
                .to_string(),
            suggestion: Some(suggestion.to_string()),
            remediation: RemediationKind::StartDockerDesktop,
            suggested_port: None,
            technical_details: details,
        }
    }

    pub fn compose_v2_missing(details: Option<String>) -> Self {
        let suggestion = if cfg!(target_os = "linux") {
            "Sur Ubuntu ou Debian, installez le module Compose v2 avec : sudo apt install -y docker-compose-v2"
        } else {
            "Mettez à jour Docker Desktop vers une version récente incluant Docker Compose v2."
        };
        Self {
            kind: ErrorKind::ComposeV2Missing,
            title: "Module Docker Compose manquant".to_string(),
            message: "Docker est bien installé, mais son extension « Compose v2 » est absente ou trop ancienne."
                .to_string(),
            suggestion: Some(suggestion.to_string()),
            remediation: RemediationKind::InstallComposeV2,
            suggested_port: None,
            technical_details: details,
        }
    }

    pub fn linux_docker_permission(details: Option<String>) -> Self {
        Self {
            kind: ErrorKind::LinuxDockerPermission,
            title: "Autorisation Docker requise sous Linux".to_string(),
            message: "Votre compte utilisateur Linux n'est pas encore autorisé à piloter Docker sans administrateur."
                .to_string(),
            suggestion: Some(
                "Exécutez une seule fois : sudo usermod -aG docker $USER puis fermez et rouvrez votre session Linux."
                    .to_string(),
            ),
            remediation: RemediationKind::FixLinuxDockerGroup,
            suggested_port: None,
            technical_details: details,
        }
    }

    pub fn port_in_use(port: u16, suggested: u16, details: Option<String>) -> Self {
        Self {
            kind: ErrorKind::PortInUse,
            title: format!("Le port {port} est déjà utilisé"),
            message: format!(
                "Un autre programme de votre ordinateur utilise déjà le port {port}. Ianseo peut utiliser un autre port sans aucun impact sur vos données."
            ),
            suggestion: Some(format!(
                "Basculer automatiquement sur le port libre {suggested}."
            )),
            remediation: RemediationKind::SwitchPort,
            suggested_port: Some(suggested),
            technical_details: details,
        }
    }

    pub fn port_permission_denied(port: u16, suggested: u16, details: Option<String>) -> Self {
        Self {
            kind: ErrorKind::PortPermissionDenied,
            title: format!("Le port {port} nécessite des droits administrateur"),
            message: format!(
                "Sur ce système, l'utilisation du port {port} est réservée. Un port supérieur (comme {suggested}) fonctionne immédiatement sans droits particuliers."
            ),
            suggestion: Some(format!(
                "Basculer automatiquement sur le port libre {suggested}."
            )),
            remediation: RemediationKind::SwitchPort,
            suggested_port: Some(suggested),
            technical_details: details,
        }
    }
}

/// Classify raw Docker / Docker Compose output into a user-friendly French `AppError`
/// with redacted technical details.
pub fn classify_docker_error(
    raw_output: &str,
    configured_port: Option<u16>,
    fallback_port: Option<u16>,
    secrets: &[String],
) -> AppError {
    let redacted = redact_secrets(raw_output, secrets);
    let lower = redacted.to_ascii_lowercase();
    let details = if redacted.trim().is_empty() {
        None
    } else {
        Some(redacted.trim().to_string())
    };
    let port = configured_port.unwrap_or(80);
    let suggested = fallback_port.unwrap_or(8080);

    if lower.contains("permission denied")
        && (lower.contains("docker.sock") || lower.contains("got permission denied"))
    {
        return AppError::linux_docker_permission(details);
    }

    if lower.contains("cannot connect to the docker daemon")
        || lower.contains("is the docker daemon running")
        || lower.contains("open //./pipe/docker_engine")
        || lower.contains("dockerdesktoplinuxengine")
        || lower.contains("error during connect")
        || lower.contains("could not be found in this wsl 2 distro")
        || lower.contains("activate the wsl integration in docker desktop")
        || lower.contains("wsl") && lower.contains("not running")
    {
        return AppError::docker_stopped(details);
    }

    if lower.contains("unknown shorthand flag")
        || lower.contains("'compose' is not a docker command")
        || lower.contains("is not a docker command") && lower.contains("compose")
    {
        return AppError::compose_v2_missing(details);
    }

    if lower.contains("port is already allocated")
        || lower.contains("address already in use")
        || lower.contains("only one usage of each socket address")
        || (lower.contains("ports are not available") && lower.contains("bind"))
    {
        return AppError::port_in_use(port, suggested, details);
    }

    if lower.contains("bind: permission denied")
        || (lower.contains("cannot listen") && lower.contains("permission denied"))
    {
        return AppError::port_permission_denied(port, suggested, details);
    }

    if lower.contains("no space left on device") {
        return AppError {
            kind: ErrorKind::DiskFull,
            title: "Espace disque insuffisant".to_string(),
            message: "Votre disque dur n'a plus assez d'espace libre pour préparer ou démarrer Ianseo."
                .to_string(),
            suggestion: Some(
                "Libérez au moins 2 Go d'espace disque (ou nettoyez les anciennes images Docker inutilisées) puis réessayez."
                    .to_string(),
            ),
            remediation: RemediationKind::Retry,
            suggested_port: None,
            technical_details: details,
        };
    }

    if lower.contains("access denied for user") {
        return AppError {
            kind: ErrorKind::MysqlAccessDenied,
            title: "Mot de passe de base de données non reconnu".to_string(),
            message: "Les mots de passe actuels ne correspondent plus à la base de données déjà initialisée."
                .to_string(),
            suggestion: Some(
                "Restaurez la configuration précédente (.env.bak) pour retrouver l'accès à vos données sans rien effacer."
                    .to_string(),
            ),
            remediation: RemediationKind::RestoreEnvBackup,
            suggested_port: None,
            technical_details: details,
        };
    }

    if lower.contains("archive db version") && lower.contains("current db version") {
        return AppError {
            kind: ErrorKind::BackupVersionConflict,
            title: "Sauvegarde créée par une version plus récente d'Ianseo".to_string(),
            message: "Ce fichier de compétition nécessite une version plus récente d'Ianseo avant de pouvoir être importé."
                .to_string(),
            suggestion: Some(
                "Mettez d'abord Ianseo à jour depuis l'écran Mise à jour, puis relancez l'import."
                    .to_string(),
            ),
            remediation: RemediationKind::None,
            suggested_port: None,
            technical_details: details,
        };
    }

    if lower.contains("temporary failure resolving")
        || lower.contains("could not resolve host")
        || lower.contains("failed to download ianseo_")
        || lower.contains("dial tcp: lookup")
        || lower.contains("connection timed out")
    {
        return AppError {
            kind: ErrorKind::NetworkOffline,
            title: "Connexion Internet interrompue ou serveur injoignable".to_string(),
            message: "Le téléchargement des composants nécessaires a échoué faute d'accès Internet."
                .to_string(),
            suggestion: Some(
                "Vérifiez votre connexion Internet puis réessayez. Si Ianseo est déjà installé, vous pouvez activer le Mode hors-ligne."
                    .to_string(),
            ),
            remediation: RemediationKind::EnableOfflineMode,
            suggested_port: None,
            technical_details: details,
        };
    }

    if lower.contains("is unhealthy") || lower.contains("dependency failed to start") {
        return AppError {
            kind: ErrorKind::ContainerUnhealthy,
            title: "Ianseo n'a pas réussi à terminer son démarrage".to_string(),
            message: "Le serveur a mis trop de temps à répondre ou a rencontré une erreur interne lors de l'initialisation."
                .to_string(),
            suggestion: Some(
                "Consultez les journaux pour identifier la cause ou tentez un redémarrage."
                    .to_string(),
            ),
            remediation: RemediationKind::OpenLogs,
            suggested_port: None,
            technical_details: details,
        };
    }

    if lower.contains("failed to solve")
        || lower.contains("executor failed running")
        || lower.contains("dockerfile")
        || lower.contains("build failed")
    {
        return AppError {
            kind: ErrorKind::BuildFailed,
            title: "Échec de la préparation du serveur Ianseo".to_string(),
            message: "La construction de l'environnement serveur ne s'est pas terminée correctement."
                .to_string(),
            suggestion: Some(
                "Vérifiez votre connexion Internet et votre espace disque, puis cliquez sur « Réessayer »."
                    .to_string(),
            ),
            remediation: RemediationKind::Retry,
            suggested_port: None,
            technical_details: details,
        };
    }

    AppError {
        kind: ErrorKind::Unknown,
        title: "Une erreur inattendue s'est produite".to_string(),
        message: "L'opération n'a pas pu aboutir. Consultez les détails techniques ou réessayez."
            .to_string(),
        suggestion: Some("Réessayez l'action ou ouvrez les détails techniques pour le support.".to_string()),
        remediation: RemediationKind::Retry,
        suggested_port: None,
        technical_details: details,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_linux_socket_permission_error() {
        let err = classify_docker_error(
            "permission denied while trying to connect to the Docker daemon socket at unix:///var/run/docker.sock",
            Some(80),
            Some(8080),
            &[],
        );
        assert_eq!(err.kind, ErrorKind::LinuxDockerPermission);
        assert_eq!(err.remediation, RemediationKind::FixLinuxDockerGroup);
    }

    #[test]
    fn classifies_port_already_in_use_with_suggestion() {
        let err = classify_docker_error(
            "Error response from daemon: Bind for 0.0.0.0:80 failed: port is already allocated",
            Some(80),
            Some(8080),
            &[],
        );
        assert_eq!(err.kind, ErrorKind::PortInUse);
        assert_eq!(err.remediation, RemediationKind::SwitchPort);
        assert_eq!(err.suggested_port, Some(8080));
    }

    #[test]
    fn classifies_docker_stopped_windows_pipe() {
        let err = classify_docker_error(
            "error during connect: open //./pipe/docker_engine: The system cannot find the file specified.",
            Some(80),
            Some(8080),
            &[],
        );
        assert_eq!(err.kind, ErrorKind::DockerStopped);
        assert_eq!(err.remediation, RemediationKind::StartDockerDesktop);
    }

    #[test]
    fn classifies_compose_missing_and_redacts_secrets() {
        let secrets = vec!["TopSecret_Pass99".to_string()];
        let err = classify_docker_error(
            "Access denied for user 'ianseo' with TopSecret_Pass99",
            Some(80),
            Some(8080),
            &secrets,
        );
        assert_eq!(err.kind, ErrorKind::MysqlAccessDenied);
        let details = err.technical_details.unwrap();
        assert!(!details.contains("TopSecret_Pass99"));
        assert!(details.contains("[MASQUÉ]"));
    }

    #[test]
    fn classifies_disk_full_and_offline() {
        let disk = classify_docker_error("write /var/lib/docker: no space left on device", None, None, &[]);
        assert_eq!(disk.kind, ErrorKind::DiskFull);

        let net = classify_docker_error("curl: (6) Could not resolve host: ianseo.net", None, None, &[]);
        assert_eq!(net.kind, ErrorKind::NetworkOffline);
        assert_eq!(net.remediation, RemediationKind::EnableOfflineMode);
    }

    #[test]
    fn classifies_wsl2_docker_desktop_closed_stub() {
        let err = classify_docker_error(
            "The command 'docker' could not be found in this WSL 2 distro.\nWe recommend to activate the WSL integration in Docker Desktop settings.",
            None,
            None,
            &[],
        );
        assert_eq!(err.kind, ErrorKind::DockerStopped);
        assert_eq!(err.remediation, RemediationKind::StartDockerDesktop);
    }
}
