<script lang="ts">
  import { openExternalUrl } from "../lib/api";
  import { focusTrap } from "../lib/focusTrap";
  import type { DockerDiagnostics, ProgressEvent } from "../lib/types";
  import Icon from "./Icon.svelte";

  type GuideOs = "windows" | "linux" | "macos";

  interface Props {
    docker: DockerDiagnostics | null;
    busy?: boolean;
    launchingDocker?: boolean;
    installingDocker?: boolean;
    installProgress?: ProgressEvent | null;
    installNote?: string | null;
    rebootRecommended?: boolean;
    onClose: () => void;
    onRefresh: () => void | Promise<void>;
    onLaunchDocker?: () => void | Promise<void>;
    onInstallDocker?: (approved: boolean) => void | Promise<void>;
  }

  let {
    docker,
    busy = false,
    launchingDocker = false,
    installingDocker = false,
    installProgress = null,
    installNote = null,
    rebootRecommended = false,
    onClose,
    onRefresh,
    onLaunchDocker,
    onInstallDocker,
  }: Props = $props();

  let selectedOs = $state<GuideOs>("windows");
  let osInitialized = false;

  $effect(() => {
    if (!osInitialized && docker?.os) {
      selectedOs = docker.os;
      osInitialized = true;
    }
  });

  let completedSteps = $state<Record<string, boolean>>({});
  let copiedKey = $state<string | null>(null);
  let openUrlFallback = $state<string | null>(null);
  let showAutoConsent = $state(false);
  let installApproved = $state(false);

  const WIN_X64_INSTALLER_URL =
    "https://desktop.docker.com/win/main/amd64/Docker%20Desktop%20Installer.exe";
  const WIN_ARM64_INSTALLER_URL =
    "https://desktop.docker.com/win/main/arm64/Docker%20Desktop%20Installer.exe";
  const MAC_ARM64_DMG_URL = "https://desktop.docker.com/mac/main/arm64/Docker.dmg";
  const MAC_INTEL_DMG_URL = "https://desktop.docker.com/mac/main/amd64/Docker.dmg";
  const DOCKER_OFFICIAL_PAGE_URL = "https://www.docker.com/products/docker-desktop/";
  const DOCKER_LICENSE_URL =
    "https://www.docker.com/legal/docker-subscription-service-agreement/";

  const WSL_INSTALL_CMD = "wsl --install";
  const WSL_UPDATE_CMD = "wsl --update";
  const LINUX_INSTALL_CMD =
    "sudo apt update && sudo apt install -y docker.io docker-compose-v2 && sudo systemctl enable --now docker && sudo usermod -aG docker $USER";

  const dockerReady = $derived(
    Boolean(docker && docker.dockerFound && docker.daemonRunning && docker.composeV2Available),
  );
  const dockerStopped = $derived(
    Boolean(docker && docker.dockerFound && !docker.daemonRunning),
  );
  const canAutoInstallOnTab = $derived(
    Boolean(
      docker &&
        docker.canAutoInstall &&
        onInstallDocker &&
        docker.os === selectedOs &&
        (!docker.dockerFound || !docker.composeV2Available),
    ),
  );

  function toggleStep(id: string) {
    completedSteps = { ...completedSteps, [id]: !completedSteps[id] };
  }

  async function openLink(url: string) {
    openUrlFallback = null;
    try {
      await openExternalUrl(url);
    } catch {
      openUrlFallback = url;
    }
  }

  async function copyText(key: string, text: string) {
    try {
      await navigator.clipboard.writeText(text);
      copiedKey = key;
      setTimeout(() => {
        if (copiedKey === key) copiedKey = null;
      }, 2200);
    } catch {
      // Clipboard may be unavailable in restricted contexts
    }
  }

  function confirmAutoInstall() {
    if (!installApproved || !onInstallDocker) return;
    showAutoConsent = false;
    installApproved = false;
    onInstallDocker(true);
  }

  function handleKeydown(event: KeyboardEvent) {
    if (event.key === "Escape" && !installingDocker) {
      onClose();
    }
  }
</script>

<svelte:window onkeydown={handleKeydown} />

<!-- svelte-ignore a11y_click_events_have_key_events -->
<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="modal-backdrop"
  onclick={(e) => {
    if (e.target === e.currentTarget && !installingDocker) onClose();
  }}
>
  <div
    class="modal-dialog modal-dialog--wide docker-guide-modal"
    role="dialog"
    aria-modal="true"
    aria-labelledby="docker-guide-title"
    {@attach focusTrap}
  >
    <div class="modal-header">
      <div class="title-row">
        <Icon name="book" size={19} />
        <div>
          <h2 id="docker-guide-title" style="font-size: 1.16rem;">
            Guide d’installation et de démarrage de Docker
          </h2>
          <p class="field__hint" style="font-size: 0.82rem;">
            Pas besoin de compte Docker ni de payer — suivez simplement les étapes ci-dessous.
          </p>
        </div>
      </div>
      <button
        type="button"
        class="icon-btn icon-btn--sm icon-btn--ghost"
        aria-label="Fermer le guide"
        disabled={installingDocker}
        onclick={onClose}
      >
        <Icon name="x" size={17} />
      </button>
    </div>

    <div class="docker-guide__body">
      <!-- État en direct de Docker -->
      {#if docker}
        <div class="docker-guide__status" aria-label="État actuel de Docker">
          <div class="docker-guide__pill">
            <span class={["status-dot", docker.dockerFound ? "status-dot--healthy" : "status-dot--error"]}></span>
            <span>Docker : <strong>{docker.dockerFound ? "Installé" : "Absent"}</strong></span>
          </div>
          <div class="docker-guide__pill">
            <span class={["status-dot", docker.daemonRunning ? "status-dot--healthy" : "status-dot--error"]}></span>
            <span>Moteur : <strong>{docker.daemonRunning ? "Démarré" : "Arrêté"}</strong></span>
          </div>
          <div class="docker-guide__pill">
            <span class={["status-dot", docker.composeV2Available ? "status-dot--healthy" : "status-dot--error"]}></span>
            <span>Compose v2 : <strong>{docker.composeV2Available ? "OK" : "Manquant"}</strong></span>
          </div>
        </div>
      {/if}

      {#if dockerReady}
        <div class="alert-success" role="status">
          <strong>Docker est prêt !</strong> Tous les voyants sont au vert. Vous pouvez fermer ce
          guide et démarrer Ianseo.
        </div>
      {:else if dockerStopped && onLaunchDocker}
        <div class="docker-guide__callout docker-guide__callout--primary">
          <div>
            <strong>Docker est déjà installé sur cet ordinateur</strong>
            <p class="field__hint" style="margin-top: 2px;">
              {#if launchingDocker}
                Lancement de Docker en cours… Patientez 30 à 60 secondes au premier démarrage, la
                détection est automatique.
              {:else}
                Il suffit de le démarrer avant de lancer Ianseo.
              {/if}
            </p>
          </div>
          <button
            type="button"
            class="btn btn-primary"
            disabled={busy || launchingDocker}
            onclick={onLaunchDocker}
          >
            <Icon name="play" size={15} />
            <span>{launchingDocker ? "Lancement de Docker…" : "Lancer Docker"}</span>
          </button>
        </div>
      {/if}

      {#if installingDocker && installProgress && installProgress.operation === "docker-install"}
        <div class="progress-box" role="status" aria-live="polite">
          <div class="progress-box__top">
            <span>{installProgress.label}</span>
            <span class="mono tabular">{installProgress.percent} %</span>
          </div>
          <div class="progress-track">
            <div class="progress-fill" style="width: {installProgress.percent}%;"></div>
          </div>
          <p class="field__hint" style="margin-top: 6px;">
            Ne fermez pas cette fenêtre. Si Windows ou votre système demande une autorisation
            administrateur, cliquez sur <strong>Oui / Autoriser</strong>.
          </p>
        </div>
      {/if}

      {#if installNote}
        <div class={rebootRecommended ? "alert-warning" : "alert-info"} role="status">
          {installNote}
        </div>
      {/if}

      <!-- Sélecteur de système -->
      <div class="guide-os-tabs" role="tablist" aria-label="Système d’exploitation">
        <button
          type="button"
          role="tab"
          aria-selected={selectedOs === "windows"}
          class={["guide-os-tab", selectedOs === "windows" && "guide-os-tab--active"]}
          onclick={() => (selectedOs = "windows")}
        >
          Windows 10 / 11
          {#if docker?.os === "windows"}<span class="guide-os-tab__tag">Cet ordinateur</span>{/if}
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={selectedOs === "linux"}
          class={["guide-os-tab", selectedOs === "linux" && "guide-os-tab--active"]}
          onclick={() => (selectedOs = "linux")}
        >
          Ubuntu / Debian
          {#if docker?.os === "linux"}<span class="guide-os-tab__tag">Cet ordinateur</span>{/if}
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={selectedOs === "macos"}
          class={["guide-os-tab", selectedOs === "macos" && "guide-os-tab--active"]}
          onclick={() => (selectedOs = "macos")}
        >
          macOS
          {#if docker?.os === "macos"}<span class="guide-os-tab__tag">Cet ordinateur</span>{/if}
        </button>
      </div>

      <!-- Installation automatique 1 clic quand disponible -->
      {#if canAutoInstallOnTab}
        <div class="docker-guide__callout docker-guide__callout--primary">
          <div>
            <strong>Option la plus simple : installation automatique en 1 clic</strong>
            <p class="field__hint" style="margin-top: 2px;">
              {#if selectedOs === "windows"}
                Télécharge l’installeur officiel signé de Docker Desktop, lance l’installation et
                démarre Docker pour vous.
              {:else}
                Installe les paquets officiels Ubuntu/Debian (<span class="mono">docker.io</span> et
                <span class="mono">docker-compose-v2</span>) et configure votre compte automatiquement.
              {/if}
            </p>
          </div>
          <button
            type="button"
            class="btn btn-primary"
            disabled={busy || installingDocker}
            onclick={() => {
              installApproved = false;
              showAutoConsent = !showAutoConsent;
            }}
          >
            <Icon name="download" size={15} />
            <span>Installer automatiquement</span>
          </button>
        </div>

        {#if showAutoConsent}
          <div class="card" style="padding: 13px 15px; border-color: var(--primary);">
            <h4 style="margin-bottom: 6px; font-size: 0.94rem;">Confirmation & confidentialité</h4>
            <ul style="margin: 0 0 10px 18px; padding: 0; font-size: 0.85rem; line-height: 1.5;">
              {#if selectedOs === "linux"}
                <li>
                  Télécharge et installe <span class="mono">docker.io</span> et
                  <span class="mono">docker-compose-v2</span> depuis les dépôts officiels Ubuntu/Debian
                  (votre mot de passe administrateur sera demandé).
                </li>
              {:else}
                <li>
                  Télécharge l’installeur officiel signé par <strong>Docker Inc.</strong> depuis
                  <span class="mono">desktop.docker.com</span> et lance l’installation (une fenêtre
                  Windows UAC demandera confirmation). Gratuit pour un usage personnel ou associatif —
                  <button
                    type="button"
                    class="btn-link"
                    style="padding: 0 2px; font-size: inherit;"
                    onclick={() => openLink(DOCKER_LICENSE_URL)}
                  >
                    voir la licence Docker
                  </button>.
                </li>
              {/if}
              <li>
                <strong>Vos données restent locales :</strong> Ianseo Docker ne collecte aucune
                donnée personnelle ni télémétrie.
              </li>
            </ul>

            <label class="checkbox-row" style="margin-bottom: 10px; font-size: 0.86rem;">
              <input type="checkbox" bind:checked={installApproved} disabled={busy || installingDocker} />
              <span>J’autorise le téléchargement, l’installation et le démarrage de Docker sur cet ordinateur.</span>
            </label>

            <div class="actions-row" style="margin: 0;">
              <button
                type="button"
                class="btn btn-primary btn--sm"
                disabled={busy || installingDocker || !installApproved}
                onclick={confirmAutoInstall}
              >
                Confirmer et lancer l’installation
              </button>
              <button
                type="button"
                class="btn btn-secondary btn--sm"
                disabled={busy || installingDocker}
                onclick={() => {
                  showAutoConsent = false;
                  installApproved = false;
                }}
              >
                Annuler
              </button>
            </div>
          </div>
        {/if}
      {/if}

      <!-- Tutoriel pas-à-pas selon l'OS -->
      {#if selectedOs === "windows"}
        <ol class="guide-steps">
          <li class={["guide-step", completedSteps["win-1"] && "guide-step--done"]}>
            <div class="guide-step__num">1</div>
            <div class="guide-step__content">
              <div class="guide-step__head">
                <strong>Télécharger Docker Desktop pour Windows</strong>
                <label class="guide-step__check">
                  <input
                    type="checkbox"
                    checked={Boolean(completedSteps["win-1"])}
                    onchange={() => toggleStep("win-1")}
                  />
                  <span>Fait</span>
                </label>
              </div>
              <p class="field__hint">
                Téléchargez directement l’installeur officiel (inutile de chercher sur le site en
                anglais). La grande majorité des PC Windows utilisent la version <strong>x64</strong>.
              </p>
              <div class="actions-row" style="margin-top: 8px;">
                <button
                  type="button"
                  class="btn btn-primary btn--sm"
                  onclick={() => openLink(WIN_X64_INSTALLER_URL)}
                >
                  <Icon name="download" size={14} />
                  <span>Télécharger Docker Desktop (Windows x64)</span>
                </button>
                <button
                  type="button"
                  class="btn btn-secondary btn--sm"
                  onclick={() => openLink(WIN_ARM64_INSTALLER_URL)}
                >
                  PC ARM64 (Snapdragon)
                </button>
                <button
                  type="button"
                  class="btn-link"
                  style="font-size: 0.82rem;"
                  onclick={() => openLink(DOCKER_OFFICIAL_PAGE_URL)}
                >
                  Page officielle docker.com
                </button>
              </div>
            </div>
          </li>

          <li class={["guide-step", completedSteps["win-2"] && "guide-step--done"]}>
            <div class="guide-step__num">2</div>
            <div class="guide-step__content">
              <div class="guide-step__head">
                <strong>Lancer l’installeur téléchargé</strong>
                <label class="guide-step__check">
                  <input
                    type="checkbox"
                    checked={Boolean(completedSteps["win-2"])}
                    onchange={() => toggleStep("win-2")}
                  />
                  <span>Fait</span>
                </label>
              </div>
              <ul class="guide-bullets">
                <li>
                  Ouvrez votre dossier <strong>Téléchargements</strong> et double-cliquez sur
                  <span class="mono">Docker Desktop Installer.exe</span>.
                </li>
                <li>
                  À la demande de sécurité Windows (<em>« Voulez-vous autoriser cette application… »</em>),
                  cliquez sur <strong>Oui</strong>.
                </li>
                <li>
                  Laissez la case <strong>« Use WSL 2 instead of Hyper-V »</strong> cochée, puis
                  cliquez sur <strong>OK</strong> et patientez 2 à 3 minutes.
                </li>
              </ul>
            </div>
          </li>

          <li class={["guide-step", completedSteps["win-3"] && "guide-step--done"]}>
            <div class="guide-step__num">3</div>
            <div class="guide-step__content">
              <div class="guide-step__head">
                <strong>Redémarrer Windows si proposé</strong>
                <label class="guide-step__check">
                  <input
                    type="checkbox"
                    checked={Boolean(completedSteps["win-3"])}
                    onchange={() => toggleStep("win-3")}
                  />
                  <span>Fait</span>
                </label>
              </div>
              <p class="field__hint">
                Si l’installeur affiche <strong>Close and restart</strong> (ou <em>Close and log out</em>),
                cliquez dessus pour activer les droits Docker. Une fois Windows redémarré, rouvrez
                <strong>Ianseo Docker</strong>.
              </p>
            </div>
          </li>

          <li class={["guide-step", completedSteps["win-4"] && "guide-step--done"]}>
            <div class="guide-step__num">4</div>
            <div class="guide-step__content">
              <div class="guide-step__head">
                <strong>Premier lancement — sans créer de compte !</strong>
                <label class="guide-step__check">
                  <input
                    type="checkbox"
                    checked={Boolean(completedSteps["win-4"])}
                    onchange={() => toggleStep("win-4")}
                  />
                  <span>Fait</span>
                </label>
              </div>
              <ul class="guide-bullets">
                <li>
                  Ouvrez <strong>Docker Desktop</strong> (icône baleine bleue dans le menu Démarrer).
                </li>
                <li>
                  Cliquez sur <strong>Accept</strong> pour accepter les conditions d’utilisation.
                </li>
                <li>
                  <strong>Astuce importante :</strong> sur l’écran de connexion (<em>Sign in</em>),
                  cliquez simplement sur <strong>« Continue without signing in »</strong> (ou
                  <strong>Skip</strong>) — <strong>aucun compte n’est requis</strong>.
                </li>
                <li>
                  Si un questionnaire apparaît, cliquez sur <strong>Skip survey</strong>. Attendez
                  que le voyant en bas à gauche de Docker affiche <strong>Engine running</strong> en vert.
                </li>
              </ul>
            </div>
          </li>

          <li class={["guide-step", completedSteps["win-5"] && "guide-step--done"]}>
            <div class="guide-step__num">5</div>
            <div class="guide-step__content">
              <div class="guide-step__head">
                <strong>Vérifier ici et démarrer Ianseo</strong>
                <label class="guide-step__check">
                  <input
                    type="checkbox"
                    checked={Boolean(completedSteps["win-5"])}
                    onchange={() => toggleStep("win-5")}
                  />
                  <span>Fait</span>
                </label>
              </div>
              <p class="field__hint">
                Cliquez sur <strong>Revérifier</strong> en bas de cette fenêtre. La prochaine fois
                que vous ouvrirez Ianseo Docker, vous pourrez simplement cliquer sur
                <strong>Lancer Docker</strong> directement depuis l’accueil !
              </p>
            </div>
          </li>
        </ol>

        <details class="guide-troubleshoot">
          <summary>Un problème pendant l’installation ? (Dépannage rapide Windows)</summary>
          <div class="guide-troubleshoot__body">
            <div class="guide-troubleshoot__item">
              <strong>Message « WSL 2 installation is incomplete » ou erreur WSL :</strong>
              <p class="field__hint">
                Ouvrez le menu Démarrer, tapez <strong>PowerShell</strong>, faites clic droit →
                <strong>Exécuter en tant qu’administrateur</strong>, exécutez la commande ci-dessous
                puis redémarrez l’ordinateur :
              </p>
              <div class="guide-cmd-row">
                <code class="mono">{WSL_INSTALL_CMD}</code>
                <button
                  type="button"
                  class="btn btn-secondary btn--sm"
                  onclick={() => copyText("wsl-install", WSL_INSTALL_CMD)}
                >
                  <Icon name={copiedKey === "wsl-install" ? "check" : "copy"} size={14} />
                  <span>{copiedKey === "wsl-install" ? "Copié" : "Copier"}</span>
                </button>
              </div>
              <p class="field__hint" style="margin-top: 4px;">
                Si WSL est déjà présent mais trop ancien, utilisez plutôt :
              </p>
              <div class="guide-cmd-row">
                <code class="mono">{WSL_UPDATE_CMD}</code>
                <button
                  type="button"
                  class="btn btn-secondary btn--sm"
                  onclick={() => copyText("wsl-update", WSL_UPDATE_CMD)}
                >
                  <Icon name={copiedKey === "wsl-update" ? "check" : "copy"} size={14} />
                  <span>{copiedKey === "wsl-update" ? "Copié" : "Copier"}</span>
                </button>
              </div>
            </div>

            <div class="guide-troubleshoot__item">
              <strong>Message « Virtualization not enabled » :</strong>
              <p class="field__hint">
                La virtualisation processeur (<strong>Intel VT-x</strong> ou <strong>AMD-V</strong>)
                est désactivée sur cet ordinateur. Il faut l’activer une seule fois dans le BIOS/UEFI
                au démarrage du PC (touche F2, Suppr ou F10 selon la marque).
              </p>
            </div>

            <div class="guide-troubleshoot__item">
              <strong>Docker reste bloqué sur « Starting the Docker Engine… » :</strong>
              <p class="field__hint">
                Faites clic droit sur la petite icône baleine près de l’horloge Windows (en bas à
                droite) → <strong>Quit Docker Desktop</strong>, patientez 5 secondes, puis cliquez
                sur <strong>Lancer Docker</strong> ici.
              </p>
            </div>
          </div>
        </details>
      {:else if selectedOs === "linux"}
        <ol class="guide-steps">
          <li class={["guide-step", completedSteps["lin-1"] && "guide-step--done"]}>
            <div class="guide-step__num">1</div>
            <div class="guide-step__content">
              <div class="guide-step__head">
                <strong>Installer Docker Engine et Compose v2</strong>
                <label class="guide-step__check">
                  <input
                    type="checkbox"
                    checked={Boolean(completedSteps["lin-1"])}
                    onchange={() => toggleStep("lin-1")}
                  />
                  <span>Fait</span>
                </label>
              </div>
              <p class="field__hint">
                Si l’installation automatique n’est pas utilisée, ouvrez un terminal et collez cette
                commande unique (Ubuntu / Debian / Mint) :
              </p>
              <div class="guide-cmd-row" style="margin-top: 8px;">
                <code class="mono">{LINUX_INSTALL_CMD}</code>
                <button
                  type="button"
                  class="btn btn-secondary btn--sm"
                  onclick={() => copyText("linux-install", LINUX_INSTALL_CMD)}
                >
                  <Icon name={copiedKey === "linux-install" ? "check" : "copy"} size={14} />
                  <span>{copiedKey === "linux-install" ? "Copié" : "Copier"}</span>
                </button>
              </div>
            </div>
          </li>

          <li class={["guide-step", completedSteps["lin-2"] && "guide-step--done"]}>
            <div class="guide-step__num">2</div>
            <div class="guide-step__content">
              <div class="guide-step__head">
                <strong>Activer vos droits utilisateur Docker</strong>
                <label class="guide-step__check">
                  <input
                    type="checkbox"
                    checked={Boolean(completedSteps["lin-2"])}
                    onchange={() => toggleStep("lin-2")}
                  />
                  <span>Fait</span>
                </label>
              </div>
              <p class="field__hint">
                Fermez votre session Linux puis reconnectez-vous (ou redémarrez l’ordinateur) afin
                que l’appartenance au groupe <span class="mono">docker</span> prenne effet.
              </p>
            </div>
          </li>

          <li class={["guide-step", completedSteps["lin-3"] && "guide-step--done"]}>
            <div class="guide-step__num">3</div>
            <div class="guide-step__content">
              <div class="guide-step__head">
                <strong>Vérifier ici</strong>
                <label class="guide-step__check">
                  <input
                    type="checkbox"
                    checked={Boolean(completedSteps["lin-3"])}
                    onchange={() => toggleStep("lin-3")}
                  />
                  <span>Fait</span>
                </label>
              </div>
              <p class="field__hint">
                Cliquez sur <strong>Revérifier</strong> ci-dessous. Dès que les 3 voyants sont verts,
                Ianseo est prêt à démarrer.
              </p>
            </div>
          </li>
        </ol>
      {:else}
        <ol class="guide-steps">
          <li class={["guide-step", completedSteps["mac-1"] && "guide-step--done"]}>
            <div class="guide-step__num">1</div>
            <div class="guide-step__content">
              <div class="guide-step__head">
                <strong>Télécharger Docker Desktop pour macOS</strong>
                <label class="guide-step__check">
                  <input
                    type="checkbox"
                    checked={Boolean(completedSteps["mac-1"])}
                    onchange={() => toggleStep("mac-1")}
                  />
                  <span>Fait</span>
                </label>
              </div>
              <p class="field__hint">
                Pour savoir quelle puce équipe votre Mac : cliquez sur le <strong>menu Pomme ()</strong>
                en haut à gauche → <strong>À propos de ce Mac</strong>.
              </p>
              <div class="actions-row" style="margin-top: 8px;">
                <button
                  type="button"
                  class="btn btn-primary btn--sm"
                  onclick={() => openLink(MAC_ARM64_DMG_URL)}
                >
                  <Icon name="download" size={14} />
                  <span>Mac Apple Silicon (M1 / M2 / M3 / M4)</span>
                </button>
                <button
                  type="button"
                  class="btn btn-secondary btn--sm"
                  onclick={() => openLink(MAC_INTEL_DMG_URL)}
                >
                  Mac Intel
                </button>
              </div>
            </div>
          </li>

          <li class={["guide-step", completedSteps["mac-2"] && "guide-step--done"]}>
            <div class="guide-step__num">2</div>
            <div class="guide-step__content">
              <div class="guide-step__head">
                <strong>Glisser Docker dans Applications</strong>
                <label class="guide-step__check">
                  <input
                    type="checkbox"
                    checked={Boolean(completedSteps["mac-2"])}
                    onchange={() => toggleStep("mac-2")}
                  />
                  <span>Fait</span>
                </label>
              </div>
              <p class="field__hint">
                Double-cliquez sur le fichier <span class="mono">Docker.dmg</span> téléchargé, puis
                glissez l’icône <strong>Docker</strong> vers le dossier <strong>Applications</strong>.
              </p>
            </div>
          </li>

          <li class={["guide-step", completedSteps["mac-3"] && "guide-step--done"]}>
            <div class="guide-step__num">3</div>
            <div class="guide-step__content">
              <div class="guide-step__head">
                <strong>Premier lancement — sans compte</strong>
                <label class="guide-step__check">
                  <input
                    type="checkbox"
                    checked={Boolean(completedSteps["mac-3"])}
                    onchange={() => toggleStep("mac-3")}
                  />
                  <span>Fait</span>
                </label>
              </div>
              <p class="field__hint">
                Ouvrez <strong>Docker</strong> depuis Applications, cliquez sur <strong>Accept</strong>,
                puis sur <strong>« Continue without signing in »</strong> (ou <strong>Skip</strong>).
                Attendez que l’icône baleine dans la barre de menu en haut reste fixe.
              </p>
            </div>
          </li>

          <li class={["guide-step", completedSteps["mac-4"] && "guide-step--done"]}>
            <div class="guide-step__num">4</div>
            <div class="guide-step__content">
              <div class="guide-step__head">
                <strong>Vérifier ici</strong>
                <label class="guide-step__check">
                  <input
                    type="checkbox"
                    checked={Boolean(completedSteps["mac-4"])}
                    onchange={() => toggleStep("mac-4")}
                  />
                  <span>Fait</span>
                </label>
              </div>
              <p class="field__hint">
                Cliquez sur <strong>Revérifier</strong> en bas de cette fenêtre pour détecter Docker.
              </p>
            </div>
          </li>
        </ol>
      {/if}

      {#if openUrlFallback}
        <div class="alert-warning">
          Impossible d’ouvrir le navigateur automatiquement. Ouvrez cette adresse :
          <code class="mono" style="word-break: break-all;">{openUrlFallback}</code>
          <button
            type="button"
            class="btn-link"
            onclick={() => copyText("fallback-url", openUrlFallback!)}
          >
            {copiedKey === "fallback-url" ? "Copié ✓" : "Copier le lien"}
          </button>
        </div>
      {/if}
    </div>

    <div class="modal-footer docker-guide__footer">
      <div class="actions-row" style="margin: 0;">
        {#if dockerStopped && onLaunchDocker}
          <button
            type="button"
            class="btn btn-primary"
            disabled={busy || launchingDocker}
            onclick={onLaunchDocker}
          >
            <Icon name="play" size={15} />
            <span>{launchingDocker ? "Lancement de Docker…" : "Lancer Docker"}</span>
          </button>
        {/if}
        <button
          type="button"
          class="btn btn-secondary"
          disabled={busy || installingDocker}
          onclick={onRefresh}
        >
          <Icon name="refresh" size={15} />
          <span>Revérifier</span>
        </button>
      </div>

      <button
        type="button"
        class={dockerReady ? "btn btn-success" : "btn btn-secondary"}
        disabled={installingDocker}
        onclick={onClose}
      >
        {dockerReady ? "Fermer et continuer" : "Fermer"}
      </button>
    </div>
  </div>
</div>
