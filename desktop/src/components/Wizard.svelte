<script lang="ts">
  import { onMount } from "svelte";
  import {
    adoptWorkspace,
    applyPortFix,
    checkDockerStatus,
    checkPortAvailability,
    fixDockerLinuxPermissions,
    generatePasswords,
    getDefaultWorkspaceDir,
    inspectWorkspaceDir,
    installDockerAutomatically,
    launchDockerDesktop,
    onStackProgress,
    openExternalUrl,
    pickFolder,
    recommendPort,
    setupNewWorkspace,
    startStack,
  } from "../lib/api";
  import {
    normalizeAppError,
    type AppError,
    type DashboardSnapshot,
    type DockerDiagnostics,
    type EnvSettings,
    type PortCheckResult,
    type ProgressEvent,
    type WorkspaceInspection,
  } from "../lib/types";
  import ConsoleOutput from "./ConsoleOutput.svelte";
  import DockerGuideModal from "./DockerGuideModal.svelte";
  import ErrorCard from "./ErrorCard.svelte";
  import Icon from "./Icon.svelte";
  import { prefixTimestamp } from "../lib/format";

  interface Props {
    onComplete: (snapshot: DashboardSnapshot) => void;
  }

  let { onComplete }: Props = $props();

  let step = $state<1 | 2 | 3 | 4 | 5>(1);
  let mode = $state<"new" | "existing">("new");
  let targetDir = $state("");
  let existingDir = $state("");
  let existingInspection = $state<WorkspaceInspection | null>(null);

  let docker = $state<DockerDiagnostics | null>(null);
  let checkingDocker = $state(false);
  let waitingForDocker = $state(false);
  let installingDocker = $state(false);
  let showDockerGuide = $state(false);
  let dockerInstallNote = $state<string | null>(null);
  let dockerRebootRecommended = $state(false);

  let settings = $state<EnvSettings>({
    ianseoVersion: "20250210",
    ianseoZipSha256: "",
    webPort: 8080,
    webBindAddress: "0.0.0.0",
    mysqlDatabase: "ianseo",
    mysqlUser: "ianseo",
    mysqlPassword: "",
    mysqlRootPassword: "",
    dbHost: "db",
    mysqlSslSkip: true,
    ianseoAutoUpdate: false,
    ianseoUrl: "http://localhost/ianseo/Update/index-action.php",
    ianseoUpdateUser: "",
    ianseoUpdatePass: "",
    ianseoUpdateForce: false,
    ianseoModules: "none",
    ianseoModulesLang: "fr",
    ianseoUiOverlay: true,
    ianseoBackupEnabled: true,
    ianseoBackupDir: "./backups",
    ianseoBackupInterval: 300,
    ianseoBackupPictures: true,
    ianseoBackupKeep: 10,
    ianseoAutoImport: true,
    ianseoImportOverwrite: false,
  });

  let portCheck = $state<PortCheckResult | null>(null);
  let showPasswords = $state(false);
  let busy = $state(false);
  let error = $state<AppError | null>(null);

  let progress = $state<ProgressEvent | null>(null);
  let detailLines = $state<string[]>([]);
  let finishedSnapshot = $state<DashboardSnapshot | null>(null);

  const stepsMeta = [
    { num: 1, label: "Installation" },
    { num: 2, label: "Docker" },
    { num: 3, label: "Accès & version" },
    { num: 4, label: "Sécurité" },
    { num: 5, label: "Démarrage" },
  ];

  const dockerReady = $derived(
    Boolean(docker && docker.dockerFound && docker.daemonRunning && docker.composeV2Available),
  );

  onMount(() => {
    let unlisten: (() => void) | undefined;

    (async () => {
      try {
        const [defDir, recPort, pwds] = await Promise.all([
          getDefaultWorkspaceDir(),
          recommendPort("0.0.0.0"),
          generatePasswords(),
        ]);
        targetDir = defDir;
        settings.webPort = recPort;
        settings.mysqlPassword = pwds.mysqlPassword;
        settings.mysqlRootPassword = pwds.mysqlRootPassword;
        portCheck = await checkPortAvailability(settings.webBindAddress, settings.webPort);
      } catch (e) {
        error = normalizeAppError(e);
      }

      unlisten = await onStackProgress((ev) => {
        progress = ev;
        if (ev.detailLine) {
          detailLines = [...detailLines.slice(-149), prefixTimestamp(ev.detailLine)];
        }
      });
    })();

    return () => {
      unlisten?.();
    };
  });

  async function refreshDocker() {
    checkingDocker = true;
    error = null;
    try {
      docker = await checkDockerStatus();
    } catch (e) {
      error = normalizeAppError(e);
    } finally {
      checkingDocker = false;
    }
  }

  async function handleLaunchDockerDesktop() {
    waitingForDocker = true;
    error = null;
    try {
      await launchDockerDesktop();
      for (let i = 0; i < 45; i++) {
        await new Promise((r) => setTimeout(r, 2000));
        docker = await checkDockerStatus();
        if (docker.daemonRunning && docker.composeV2Available) {
          break;
        }
      }
    } catch (e) {
      error = normalizeAppError(e);
    } finally {
      waitingForDocker = false;
    }
  }

  async function handleAutoInstallDocker(approved: boolean) {
    installingDocker = true;
    error = null;
    dockerInstallNote = null;
    dockerRebootRecommended = false;
    progress = {
      operation: "docker-install",
      stepIndex: 1,
      totalSteps: 4,
      percent: 5,
      label: "Préparation de l’installation de Docker…",
      detailLine: null,
    };
    try {
      const outcome = await installDockerAutomatically(approved);
      docker = outcome.diagnostics;
      dockerInstallNote = outcome.message;
      dockerRebootRecommended = outcome.rebootRecommended;
    } catch (e) {
      error = normalizeAppError(e);
      await refreshDocker();
    } finally {
      installingDocker = false;
    }
  }

  async function handleFixLinuxPermissions(approved: boolean) {
    installingDocker = true;
    error = null;
    dockerInstallNote = null;
    dockerRebootRecommended = false;
    try {
      const outcome = await fixDockerLinuxPermissions(approved);
      docker = outcome.diagnostics;
      dockerInstallNote = outcome.message;
      dockerRebootRecommended = outcome.rebootRecommended;
    } catch (e) {
      error = normalizeAppError(e);
      await refreshDocker();
    } finally {
      installingDocker = false;
    }
  }

  async function browseTargetFolder() {
    try {
      const picked = await pickFolder("Choisir le dossier d'installation d'Ianseo");
      if (picked) {
        targetDir = picked;
      }
    } catch (e) {
      error = normalizeAppError(e);
    }
  }

  async function browseExistingFolder() {
    error = null;
    try {
      const picked = await pickFolder("Sélectionner votre dossier ianseo-docker existant");
      if (picked) {
        existingDir = picked;
        existingInspection = await inspectWorkspaceDir(picked);
      }
    } catch (e) {
      error = normalizeAppError(e);
    }
  }

  async function handleAdoptExisting() {
    if (!existingDir.trim()) return;
    busy = true;
    error = null;
    try {
      const snap = await adoptWorkspace(existingDir);
      onComplete(snap);
    } catch (e) {
      error = normalizeAppError(e);
    } finally {
      busy = false;
    }
  }

  async function verifyPort() {
    if (!Number.isInteger(settings.webPort) || settings.webPort < 1 || settings.webPort > 65535) {
      portCheck = null;
      return;
    }
    try {
      portCheck = await checkPortAvailability(settings.webBindAddress, settings.webPort);
    } catch (e) {
      error = normalizeAppError(e);
    }
  }

  async function useSuggestedPort(port: number) {
    settings.webPort = port;
    await verifyPort();
  }

  async function regeneratePasswords() {
    try {
      const pwds = await generatePasswords();
      settings.mysqlPassword = pwds.mysqlPassword;
      settings.mysqlRootPassword = pwds.mysqlRootPassword;
    } catch (e) {
      error = normalizeAppError(e);
    }
  }

  async function handleOpenIanseoUrl(url: string) {
    try {
      await openExternalUrl(url);
    } catch (e) {
      error = normalizeAppError(e);
    }
  }

  async function goToStep(next: 1 | 2 | 3 | 4 | 5) {
    error = null;
    step = next;
    if (next === 2) {
      await refreshDocker();
    } else if (next === 3) {
      await verifyPort();
    }
  }

  async function runInitialInstall() {
    busy = true;
    error = null;
    detailLines = [];
    progress = {
      operation: "start",
      stepIndex: 1,
      totalSteps: 5,
      percent: 8,
      label: "Création de la configuration sécurisée…",
      detailLine: null,
    };

    try {
      await setupNewWorkspace(targetDir, settings);
      const snap = await startStack();
      finishedSnapshot = snap;
    } catch (e) {
      error = normalizeAppError(e);
    } finally {
      busy = false;
    }
  }

  async function handlePortRemediation(port: number) {
    busy = true;
    error = null;
    settings.webPort = port;
    try {
      const snap = await applyPortFix(port);
      finishedSnapshot = snap;
    } catch (e) {
      error = normalizeAppError(e);
    } finally {
      busy = false;
    }
  }
</script>

<div class="card">
  <div style="margin-bottom: 18px;">
    <h1 style="font-size: 1.45rem; margin-bottom: 4px;">Assistant de premier lancement</h1>
    <p class="field__hint">
      Configurez votre serveur de compétition Ianseo en quelques clics, sans ligne de commande.
    </p>
  </div>

  <nav class="stepper" aria-label="Étapes de configuration">
    {#each stepsMeta as item}
      <div
        aria-current={step === item.num ? "step" : undefined}
        class={[
          "step-pill",
          step === item.num && "step-pill--active",
          (step > item.num || (item.num === 5 && finishedSnapshot !== null)) && "step-pill--done",
        ]}
      >
        <span class="step-pill__num">{step > item.num ? "✓" : item.num}</span>
        <span>{item.label}</span>
      </div>
    {/each}
  </nav>

  {#if error}
    <div style="margin-bottom: 16px;">
      <ErrorCard
        {error}
        canLaunchDocker={docker?.canLaunchDesktop ?? false}
        canAutoInstallDocker={docker?.canAutoInstall ?? false}
        launchingDocker={waitingForDocker}
        os={docker?.os}
        busy={busy || waitingForDocker || installingDocker}
        onRetry={step === 2 ? refreshDocker : step === 5 ? runInitialInstall : undefined}
        onLaunchDocker={handleLaunchDockerDesktop}
        onInstallDocker={handleAutoInstallDocker}
        onOpenDockerGuide={() => (showDockerGuide = true)}
        onFixLinuxPermissions={handleFixLinuxPermissions}
        onSwitchPort={step === 5 ? handlePortRemediation : useSuggestedPort}
      />
    </div>
  {/if}

  {#if step === 1}
    <div class="grid-2" style="margin-bottom: 18px;">
      <button
        type="button"
        aria-pressed={mode === "new"}
        class={["choice-card", mode === "new" && "choice-card--selected"]}
        onclick={() => {
          mode = "new";
          error = null;
        }}
      >
        <span class="choice-card__title">Nouvelle installation</span>
        <span class="choice-card__desc">
          Prépare automatiquement Ianseo dans un dossier dédié sur votre ordinateur avec des mots de
          passe sécurisés.
        </span>
      </button>

      <button
        type="button"
        aria-pressed={mode === "existing"}
        class={["choice-card", mode === "existing" && "choice-card--selected"]}
        onclick={() => {
          mode = "existing";
          error = null;
        }}
      >
        <span class="choice-card__title">Ouvrir une installation existante</span>
        <span class="choice-card__desc">
          Vous utilisez déjà ianseo-docker ? Sélectionnez son dossier pour conserver toutes vos
          compétitions et réglages.
        </span>
      </button>
    </div>

    {#if mode === "new"}
      <div class="field">
        <label for="target-dir">Dossier d’installation</label>
        <div class="input-row">
          <input id="target-dir" class="input mono" bind:value={targetDir} />
          <button type="button" class="btn btn-secondary" onclick={browseTargetFolder}>
            Parcourir…
          </button>
        </div>
        <span class="field__hint">
          Vos sauvegardes automatiques de compétitions (.ianseo) seront enregistrées dans ce dossier.
        </span>
      </div>
    {:else}
      <div class="field">
        <label for="existing-dir">Dossier ianseo-docker existant</label>
        <div class="input-row">
          <input
            id="existing-dir"
            class="input mono"
            placeholder="Choisissez le dossier contenant docker-compose.yml"
            bind:value={existingDir}
            onblur={() => {
              if (existingDir.trim()) {
                inspectWorkspaceDir(existingDir).then((res) => (existingInspection = res));
              }
            }}
          />
          <button type="button" class="btn btn-secondary" onclick={browseExistingFolder}>
            Parcourir…
          </button>
        </div>
      </div>

      {#if existingInspection}
        {#if existingInspection.isValidStack}
          <div class="alert-info">
            <strong>Installation détectée</strong> — Projet
            <span class="mono">{existingInspection.composeProjectName}</span>
            ({existingInspection.hasEnv ? "fichier .env présent" : "réglages par défaut"},
            {existingInspection.backupCompetitionCount} sauvegarde(s) de compétition détectée(s)).
            Aucune donnée existante ne sera modifiée.
          </div>
        {:else}
          <div class="alert-warning">
            Ce dossier ne semble pas contenir une installation <strong>ianseo-docker</strong>
            complète (fichiers <span class="mono">docker-compose.yml</span> et
            <span class="mono">Dockerfile</span> introuvables).
          </div>
        {/if}
      {/if}
    {/if}

    <div class="wizard-footer">
      <span></span>
      {#if mode === "new"}
        <button
          type="button"
          class="btn btn-primary"
          disabled={!targetDir.trim()}
          onclick={() => goToStep(2)}
        >
          Continuer
        </button>
      {:else}
        <button
          type="button"
          class="btn btn-primary"
          disabled={busy || !existingInspection?.isValidStack}
          onclick={handleAdoptExisting}
        >
          {busy ? "Ouverture…" : "Ouvrir cette installation"}
        </button>
      {/if}
    </div>
  {:else if step === 2}
    <div style="display: flex; align-items: flex-start; justify-content: space-between; gap: 12px; flex-wrap: wrap; margin-bottom: 14px;">
      <div>
        <h2 style="font-size: 1.2rem; margin-bottom: 4px;">Vérification de Docker</h2>
        <p class="field__hint">
          Docker permet de faire fonctionner Ianseo et sa base de données de façon fiable et isolée.
        </p>
      </div>
      {#if !dockerReady}
        <button
          type="button"
          class="btn btn-secondary btn--sm"
          disabled={installingDocker}
          onclick={() => (showDockerGuide = true)}
        >
          <Icon name="book" size={15} />
          <span>Tutoriel d’installation Docker</span>
        </button>
      {/if}
    </div>

    {#if checkingDocker && !docker}
      <p>Vérification de votre ordinateur en cours…</p>
    {:else if docker}
      <div class="check-list" style="margin-bottom: 16px;">
        <div class="check-row">
          <div>
            <strong>Docker installé</strong>
            {#if docker.dockerVersion}
              <div class="field__hint">{docker.dockerVersion}</div>
            {/if}
          </div>
          <span class={["badge", docker.dockerFound ? "badge--healthy" : "badge--error"]}>
            <span class="badge__dot"></span>
            {docker.dockerFound ? "OK" : "Absent"}
          </span>
        </div>

        <div class="check-row">
          <div>
            <strong>Moteur Docker démarré</strong>
            <div class="field__hint">
              {docker.daemonRunning
                ? "Le service répond correctement."
                : "Le moteur doit être actif avant de continuer."}
            </div>
          </div>
          <span class={["badge", docker.daemonRunning ? "badge--healthy" : "badge--error"]}>
            <span class="badge__dot"></span>
            {docker.daemonRunning ? "Actif" : "Arrêté"}
          </span>
        </div>

        <div class="check-row">
          <div>
            <strong>Module Docker Compose v2</strong>
            {#if docker.composeVersion}
              <div class="field__hint">Version {docker.composeVersion}</div>
            {/if}
          </div>
          <span class={["badge", docker.composeV2Available ? "badge--healthy" : "badge--error"]}>
            <span class="badge__dot"></span>
            {docker.composeV2Available ? "Disponible" : "Manquant"}
          </span>
        </div>
      </div>

      {#if installingDocker && progress && progress.operation === "docker-install"}
        <div class="progress-box" style="margin-bottom: 14px;" role="status" aria-live="polite">
          <div class="progress-box__top">
            <span>{progress.label}</span>
            <span class="mono tabular">{progress.percent} %</span>
          </div>
          <div class="progress-track">
            <div class="progress-fill" style="width: {progress.percent}%;"></div>
          </div>
          <p class="field__hint" style="margin-top: 8px;">
            Ne fermez pas cette fenêtre pendant l’installation. Si une fenêtre système
            d’autorisation s’affiche, validez-la pour continuer.
          </p>
        </div>
      {/if}

      {#if dockerInstallNote}
        <div
          class={dockerRebootRecommended ? "alert-warning" : "alert-info"}
          style="margin-bottom: 14px;"
          role="status"
        >
          {dockerInstallNote}
        </div>
      {/if}

      {#if docker.error && !error}
        <ErrorCard
          error={docker.error}
          canLaunchDocker={docker.canLaunchDesktop}
          canAutoInstallDocker={docker.canAutoInstall}
          launchingDocker={waitingForDocker}
          os={docker.os}
          busy={checkingDocker || waitingForDocker || installingDocker}
          onRetry={refreshDocker}
          onLaunchDocker={handleLaunchDockerDesktop}
          onInstallDocker={handleAutoInstallDocker}
          onOpenDockerGuide={() => (showDockerGuide = true)}
          onFixLinuxPermissions={handleFixLinuxPermissions}
        />
      {/if}
    {/if}

    <div class="wizard-footer">
      <button
        type="button"
        class="btn btn-secondary"
        disabled={installingDocker}
        onclick={() => goToStep(1)}
      >
        Retour
      </button>
      <div class="actions-row">
        <button
          type="button"
          class="btn btn-secondary"
          disabled={checkingDocker || waitingForDocker || installingDocker}
          onclick={refreshDocker}
        >
          {checkingDocker ? "Vérification…" : "Revérifier"}
        </button>
        <button
          type="button"
          class="btn btn-primary"
          disabled={!dockerReady || installingDocker}
          onclick={() => goToStep(3)}
        >
          Continuer
        </button>
      </div>
    </div>
  {:else if step === 3}
    <h2 style="font-size: 1.2rem; margin-bottom: 12px;">Accès réseau et version d’Ianseo</h2>

    <div class="field">
      <span class="field__label">Qui doit pouvoir accéder à Ianseo ?</span>
      <div class="grid-2">
        <button
          type="button"
          aria-pressed={settings.webBindAddress === "0.0.0.0"}
          class={["choice-card", settings.webBindAddress === "0.0.0.0" && "choice-card--selected"]}
          onclick={() => {
            settings.webBindAddress = "0.0.0.0";
            verifyPort();
          }}
        >
          <span class="choice-card__title">Partager sur le réseau local (recommandé)</span>
          <span class="choice-card__desc">
            Accessible depuis cet ordinateur ainsi que les tablettes et smartphones connectés au
            même Wi-Fi (arbitres, marqueurs).
          </span>
        </button>

        <button
          type="button"
          aria-pressed={settings.webBindAddress === "127.0.0.1"}
          class={["choice-card", settings.webBindAddress === "127.0.0.1" && "choice-card--selected"]}
          onclick={() => {
            settings.webBindAddress = "127.0.0.1";
            verifyPort();
          }}
        >
          <span class="choice-card__title">Cet ordinateur uniquement</span>
          <span class="choice-card__desc">
            Aucun autre appareil du réseau ne pourra ouvrir Ianseo (idéal pour la préparation hors
            compétition).
          </span>
        </button>
      </div>
      {#if settings.webBindAddress === "0.0.0.0"}
        <span class="field__hint" style="margin-top: 4px;">
          Astuce sécurité : utilisez ce mode uniquement sur le Wi-Fi privé du club ou un routeur dédié à la compétition (le trafic local est en HTTP).
        </span>
      {/if}
    </div>

    <div class="grid-2">
      <div class="field">
        <label for="web-port">Port d’accès web</label>
        <div class="input-row">
          <input
            id="web-port"
            type="number"
            min="1"
            max="65535"
            class="input"
            bind:value={settings.webPort}
            onchange={verifyPort}
          />
          <button type="button" class="btn btn-secondary" onclick={verifyPort}>Tester</button>
        </div>
        {#if portCheck}
          {#if portCheck.available}
            <span class="field__hint" style="color: var(--success-ink); font-weight: 600;">
              Le port {portCheck.port} est disponible.
            </span>
          {:else}
            <div class="alert-warning" style="margin-top: 6px;">
              {portCheck.permissionDenied
                ? `Le port ${portCheck.port} nécessite des droits administrateur sur cet ordinateur.`
                : `Le port ${portCheck.port} est déjà utilisé par un autre programme.`}
              <button
                type="button"
                class="btn-link"
                onclick={() => useSuggestedPort(portCheck!.suggestedPort)}
              >
                Utiliser le port {portCheck.suggestedPort} (libre)
              </button>
            </div>
          {/if}
        {/if}
      </div>

      <div class="field">
        <label for="ianseo-ver">Version initiale d’Ianseo (AAAAMMJJ)</label>
        <input
          id="ianseo-ver"
          class="input mono"
          maxlength="8"
          bind:value={settings.ianseoVersion}
        />
        <span class="field__hint">
          Utilisée pour le premier téléchargement d’Ianseo (ex. <span class="mono">20250210</span>).
        </span>
      </div>
    </div>

    <div class="field">
      <label class="checkbox-row">
        <input type="checkbox" bind:checked={settings.ianseoAutoUpdate} />
        <span>Mettre à jour Ianseo automatiquement vers la dernière version au démarrage</span>
      </label>
      <span class="field__hint">
        Laissé décoché par défaut pour figer la version et démarrer rapidement hors-ligne le jour
        d’une compétition. Vous pourrez toujours mettre à jour manuellement depuis l’onglet Mise à jour.
      </span>
    </div>

    <div class="wizard-footer">
      <button type="button" class="btn btn-secondary" onclick={() => goToStep(2)}>Retour</button>
      <button
        type="button"
        class="btn btn-primary"
        disabled={!portCheck?.available || settings.ianseoVersion.length !== 8}
        onclick={() => goToStep(4)}
      >
        Continuer
      </button>
    </div>
  {:else if step === 4}
    <h2 style="font-size: 1.2rem; margin-bottom: 4px;">Sécurité de la base de données</h2>
    <p class="field__hint" style="margin-bottom: 16px;">
      Nous avons généré automatiquement des mots de passe forts et uniques pour protéger vos
      compétitions sur le réseau local. Ils sont enregistrés uniquement sur cet ordinateur (accès
      restreint à votre compte).
    </p>

    <div class="field">
      <label for="mysql-pwd">Mot de passe de la base Ianseo</label>
      <input
        id="mysql-pwd"
        type={showPasswords ? "text" : "password"}
        class="input mono"
        autocomplete="off"
        bind:value={settings.mysqlPassword}
      />
    </div>

    <div class="field">
      <label for="mysql-root-pwd">Mot de passe administrateur de la base</label>
      <input
        id="mysql-root-pwd"
        type={showPasswords ? "text" : "password"}
        class="input mono"
        autocomplete="off"
        bind:value={settings.mysqlRootPassword}
      />
    </div>

    <div class="actions-row">
      <button
        type="button"
        class="btn btn-secondary"
        onclick={() => (showPasswords = !showPasswords)}
      >
        {showPasswords ? "Masquer les mots de passe" : "Afficher les mots de passe"}
      </button>
      <button type="button" class="btn btn-secondary" onclick={regeneratePasswords}>
        Générer de nouveaux mots de passe
      </button>
    </div>

    <div class="wizard-footer">
      <button type="button" class="btn btn-secondary" onclick={() => goToStep(3)}>Retour</button>
      <button
        type="button"
        class="btn btn-primary"
        disabled={!settings.mysqlPassword || !settings.mysqlRootPassword}
        onclick={() => goToStep(5)}
      >
        Continuer
      </button>
    </div>
  {:else if step === 5}
    {#if finishedSnapshot}
      <div style="text-align: center; padding: 18px 8px;">
        <div class="badge badge--healthy" style="margin-bottom: 12px;">
          <span class="badge__dot"></span>
          Installation terminée
        </div>
        <h2 style="font-size: 1.35rem; margin-bottom: 8px;">Ianseo est prêt pour le tir</h2>
        <p class="field__hint" style="margin-bottom: 20px;">
          Adresse locale : <strong class="mono">{finishedSnapshot.localUrl}</strong>
        </p>
        <div class="actions-row" style="justify-content: center;">
          <button
            type="button"
            class="btn btn-primary"
            onclick={() => handleOpenIanseoUrl(finishedSnapshot!.localUrl)}
          >
            Ouvrir Ianseo dans le navigateur
          </button>
          <button
            type="button"
            class="btn btn-secondary"
            onclick={() => onComplete(finishedSnapshot!)}
          >
            Accéder au tableau de bord
          </button>
        </div>
      </div>
    {:else}
      <h2 style="font-size: 1.2rem; margin-bottom: 8px;">Prêt à démarrer votre serveur Ianseo</h2>
      <p class="field__hint" style="margin-bottom: 16px;">
        Le premier démarrage prépare le serveur et télécharge Ianseo (comptez 2 à 5 minutes selon
        votre connexion Internet). Les démarrages suivants ne prendront que quelques secondes.
      </p>

      <div class="check-list" style="margin-bottom: 16px;">
        <div class="check-row">
          <span>Dossier d’installation</span>
          <strong class="mono">{targetDir}</strong>
        </div>
        <div class="check-row">
          <span>Accès</span>
          <strong>
            Port {settings.webPort} —
            {settings.webBindAddress === "0.0.0.0"
              ? "Partagé sur le réseau local"
              : "Cet ordinateur uniquement"}
          </strong>
        </div>
        <div class="check-row">
          <span>Version / Mise à jour auto</span>
          <strong>
            {settings.ianseoVersion} —
            {settings.ianseoAutoUpdate ? "Mise à jour auto activée" : "Version figée (hors-ligne)"}
          </strong>
        </div>
      </div>

      {#if busy && progress}
        <div class="progress-box" style="margin-bottom: 14px;" role="status" aria-live="polite">
          <div class="progress-box__top">
            <span>Étape {progress.stepIndex}/{progress.totalSteps} — {progress.label}</span>
            <span class="mono tabular">{progress.percent} %</span>
          </div>
          <div class="progress-track">
            <div class="progress-fill" style="width: {progress.percent}%;"></div>
          </div>
        </div>
      {/if}

      {#if detailLines.length > 0}
        <details class="tech-details" style="margin-bottom: 14px;">
          <summary>Détails techniques du démarrage ({detailLines.length} lignes)</summary>
          <div style="margin-top: 6px;">
            <ConsoleOutput lines={detailLines} maxHeight="220px" follow={true} />
          </div>
        </details>
      {/if}

      <div class="wizard-footer">
        <button type="button" class="btn btn-secondary" disabled={busy} onclick={() => goToStep(4)}>
          Retour
        </button>
        <button type="button" class="btn btn-success" disabled={busy} onclick={runInitialInstall}>
          {busy ? "Installation et démarrage en cours…" : "Installer et démarrer Ianseo"}
        </button>
      </div>
    {/if}
  {/if}
</div>

{#if showDockerGuide}
  <DockerGuideModal
    {docker}
    busy={checkingDocker || waitingForDocker || installingDocker}
    launchingDocker={waitingForDocker}
    {installingDocker}
    installProgress={progress}
    installNote={dockerInstallNote}
    rebootRecommended={dockerRebootRecommended}
    onClose={() => (showDockerGuide = false)}
    onRefresh={refreshDocker}
    onLaunchDocker={handleLaunchDockerDesktop}
    onInstallDocker={handleAutoInstallDocker}
  />
{/if}
