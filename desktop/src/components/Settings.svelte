<script lang="ts">
  import { onMount, untrack } from "svelte";
  import {
    checkPortAvailability,
    generatePasswords,
    getCustomModulesCatalog,
    openExternalUrl,
    pickFolder,
    rotateDatabasePasswords,
    saveEnvSettings,
    setDockerLifecyclePrefs,
  } from "../lib/api";
  import {
    normalizeAppError,
    type AppError,
    type CustomModuleInfo,
    type DashboardSnapshot,
    type EnvSettings,
    type PortCheckResult,
  } from "../lib/types";
  import ErrorCard from "./ErrorCard.svelte";
  import InfoTip from "./InfoTip.svelte";

  export type SettingsSection = "network" | "backups" | "modules" | "database" | "advanced";

  interface Props {
    snapshot: DashboardSnapshot;
    initialSection?: SettingsSection;
    onUpdated: (next: DashboardSnapshot) => void;
    onSwitchWorkspace: () => Promise<void>;
    onOpenLogs: () => void;
    onNotifyDone: (msg: string) => void;
  }

  let {
    snapshot,
    initialSection = "network",
    onUpdated,
    onSwitchWorkspace,
    onOpenLogs,
    onNotifyDone,
  }: Props = $props();

  let activeSection = $state<SettingsSection>("network");
  let draft = $state<EnvSettings>(untrack(() => ({ ...snapshot.settings })));
  let modulesCatalog = $state<CustomModuleInfo[]>([]);
  let portCheck = $state<PortCheckResult | null>(null);

  let busy = $state(false);
  let savingLifecyclePref = $state(false);
  let error = $state<AppError | null>(null);
  let confirmSwitchWs = $state(false);

  let showDbPasswords = $state(false);
  let showRotationPanel = $state(false);
  let newMysqlPassword = $state("");
  let newRootPassword = $state("");
  let showNewPasswords = $state(false);

  async function updateDockerLifecycle(autoStart: boolean, stopOnExit: boolean) {
    savingLifecyclePref = true;
    error = null;
    try {
      const next = await setDockerLifecyclePrefs(autoStart, stopOnExit);
      onUpdated(next);
    } catch (e) {
      error = normalizeAppError(e);
    } finally {
      savingLifecyclePref = false;
    }
  }

  const isDirty = $derived(JSON.stringify(draft) !== JSON.stringify(snapshot.settings));
  const dbLocked = $derived(snapshot.hasExistingDbVolume);
  const stackRunning = $derived(snapshot.services.some((s) => s.state === "running"));

  $effect(() => {
    activeSection = initialSection;
  });

  // Sync draft when external snapshot changes and user has no unsaved edits
  let lastSnapshotJson = $state(untrack(() => JSON.stringify(snapshot.settings)));
  $effect(() => {
    const incoming = JSON.stringify(snapshot.settings);
    if (incoming !== lastSnapshotJson) {
      if (!isDirty) {
        draft = { ...snapshot.settings };
      }
      lastSnapshotJson = incoming;
    }
  });

  onMount(() => {
    getCustomModulesCatalog()
      .then((list) => (modulesCatalog = list))
      .catch(() => {});
  });

  function revertDraft() {
    draft = { ...snapshot.settings };
    error = null;
    portCheck = null;
  }

  async function verifyPort() {
    if (draft.webPort === snapshot.settings.webPort && stackRunning) {
      portCheck = {
        port: draft.webPort,
        available: true,
        permissionDenied: false,
        suggestedPort: draft.webPort,
      };
      return;
    }
    if (!Number.isInteger(draft.webPort) || draft.webPort < 1 || draft.webPort > 65535) {
      portCheck = null;
      return;
    }
    portCheck = await checkPortAvailability(draft.webBindAddress, draft.webPort);
  }

  async function browseBackupDir() {
    const picked = await pickFolder("Choisir le dossier des sauvegardes de compétitions");
    if (picked) {
      draft.ianseoBackupDir = picked;
    }
  }

  async function handleSave(applyNow: boolean) {
    busy = true;
    error = null;
    try {
      const next = await saveEnvSettings(draft, applyNow);
      draft = { ...next.settings };
      lastSnapshotJson = JSON.stringify(next.settings);
      onUpdated(next);
      onNotifyDone(
        applyNow && stackRunning
          ? "Réglages enregistrés et appliqués."
          : "Réglages enregistrés.",
      );
    } catch (e) {
      error = normalizeAppError(e);
    } finally {
      busy = false;
    }
  }

  async function openPasswordRotation() {
    error = null;
    const generated = await generatePasswords();
    newMysqlPassword = generated.mysqlPassword;
    newRootPassword = generated.mysqlRootPassword;
    showRotationPanel = true;
  }

  async function regenerateRotationPasswords() {
    const generated = await generatePasswords();
    newMysqlPassword = generated.mysqlPassword;
    newRootPassword = generated.mysqlRootPassword;
  }

  async function handleRotatePasswords() {
    busy = true;
    error = null;
    try {
      const next = await rotateDatabasePasswords(newMysqlPassword, newRootPassword);
      draft = { ...next.settings };
      lastSnapshotJson = JSON.stringify(next.settings);
      showRotationPanel = false;
      newMysqlPassword = "";
      newRootPassword = "";
      onUpdated(next);
      onNotifyDone("Mots de passe mis à jour en sécurité.");
    } catch (e) {
      error = normalizeAppError(e);
    } finally {
      busy = false;
    }
  }

  async function copyText(val: string) {
    try {
      await navigator.clipboard.writeText(val);
    } catch {
      // Ignore clipboard failures
    }
  }

  const sectionTabs: { id: SettingsSection; label: string }[] = [
    { id: "network", label: "Accès et réseau" },
    { id: "backups", label: "Sauvegardes auto" },
    { id: "modules", label: "Modules tiers" },
    { id: "database", label: "Base de données" },
    { id: "advanced", label: "Avancé" },
  ];

  function handleSectionKeydown(event: KeyboardEvent, idx: number) {
    let nextIdx: number | null = null;
    if (event.key === "ArrowRight") {
      nextIdx = (idx + 1) % sectionTabs.length;
    } else if (event.key === "ArrowLeft") {
      nextIdx = (idx - 1 + sectionTabs.length) % sectionTabs.length;
    } else if (event.key === "Home") {
      nextIdx = 0;
    } else if (event.key === "End") {
      nextIdx = sectionTabs.length - 1;
    }
    if (nextIdx !== null) {
      event.preventDefault();
      const target = sectionTabs[nextIdx];
      activeSection = target.id;
      error = null;
      document.getElementById(`settings-tab-${target.id}`)?.focus();
    }
  }
</script>

<div class="card">
  <div
    style="display: flex; justify-content: space-between; align-items: center; gap: 12px; flex-wrap: wrap; margin-bottom: 12px;"
  >
    <div class="title-row">
      <h1 style="font-size: 1.35rem;">Réglages</h1>
      <InfoTip text="Personnalisez l’accès Wi-Fi, les sauvegardes automatiques, les modules complémentaires et les mots de passe sans éditer de fichier manuellement." />
    </div>

    {#if isDirty}
      <span class="badge badge--busy">
        <span class="badge__dot"></span>
        Non enregistré
      </span>
    {/if}
  </div>

  <div class="subtabs" role="tablist" aria-label="Catégories de réglages">
    {#each sectionTabs as tab, idx}
      <button
        id={`settings-tab-${tab.id}`}
        type="button"
        role="tab"
        aria-selected={activeSection === tab.id}
        tabindex={activeSection === tab.id ? 0 : -1}
        class={["subtab", activeSection === tab.id && "subtab--active"]}
        onclick={() => {
          activeSection = tab.id;
          error = null;
        }}
        onkeydown={(e) => handleSectionKeydown(e, idx)}
      >
        {tab.label}
      </button>
    {/each}
  </div>

  {#if error}
    <div style="margin-bottom: 14px;">
      <ErrorCard
        {error}
        busy={busy}
        onRetry={() => handleSave(stackRunning)}
        onOpenLogs={onOpenLogs}
        onSwitchPort={(p) => {
          draft.webPort = p;
          verifyPort();
          error = null;
        }}
      />
    </div>
  {/if}

  {#if activeSection === "network"}
    <div class="field">
      <div class="title-row">
        <span class="field__label">Accès Wi-Fi et tablettes</span>
        <InfoTip text="Choisissez si Ianseo est accessible depuis les tablettes d’arbitrage sur le même réseau Wi-Fi ou uniquement sur cet ordinateur." />
      </div>
      <div class="grid-2">
        <button
          type="button"
          aria-pressed={draft.webBindAddress === "0.0.0.0"}
          class={["choice-card", draft.webBindAddress === "0.0.0.0" && "choice-card--selected"]}
          onclick={() => (draft.webBindAddress = "0.0.0.0")}
        >
          <span class="choice-card__title">Réseau local (tablettes et arbitres)</span>
          <span class="choice-card__desc">Accessible sur le même Wi-Fi ou Ethernet.</span>
        </button>

        <button
          type="button"
          aria-pressed={draft.webBindAddress === "127.0.0.1"}
          class={["choice-card", draft.webBindAddress === "127.0.0.1" && "choice-card--selected"]}
          onclick={() => (draft.webBindAddress = "127.0.0.1")}
        >
          <span class="choice-card__title">Cet ordinateur uniquement</span>
          <span class="choice-card__desc">Privé, aucun accès depuis d’autres appareils.</span>
        </button>
      </div>
    </div>

    <div class="field" style="max-width: 320px;">
      <div class="title-row">
        <label for="settings-port">Port d’accès web</label>
        <InfoTip text="Port utilisé dans l’adresse web (ex. 80 ou 8080). Changez-le uniquement si un autre programme l’occupe déjà." />
      </div>
      <div class="input-row">
        <input
          id="settings-port"
          type="number"
          min="1"
          max="65535"
          class="input"
          bind:value={draft.webPort}
          onchange={verifyPort}
        />
        <button type="button" class="btn btn-secondary btn--sm" onclick={verifyPort}>Vérifier</button>
      </div>
      {#if portCheck}
        {#if portCheck.available}
          <span class="field__hint" style="color: var(--success-ink); font-weight: 600;">
            Port {portCheck.port} disponible.
          </span>
        {:else}
          <div class="alert-warning" style="margin-top: 6px;">
            Le port {portCheck.port} est occupé.
            <button
              type="button"
              class="btn-link"
              onclick={() => {
                draft.webPort = portCheck!.suggestedPort;
                verifyPort();
              }}
            >
              Utiliser {portCheck.suggestedPort}
            </button>
          </div>
        {/if}
      {/if}
    </div>

    <div class="subcard" style="margin-top: 14px;">
      <div class="title-row" style="margin-bottom: 10px;">
        <h2 style="font-size: 0.98rem;">Ouverture et fermeture</h2>
        <InfoTip text="Préférences enregistrées immédiatement sans redémarrer Ianseo." />
      </div>

      <div class="field" style="margin-bottom: 8px;">
        <label class="checkbox-row">
          <input
            type="checkbox"
            checked={snapshot.autoStartDockerConsent}
            disabled={savingLifecyclePref || busy}
            onchange={() =>
              updateDockerLifecycle(!snapshot.autoStartDockerConsent, snapshot.stopDockerOnExit)}
          />
          <span>Ouvrir automatiquement le moteur au démarrage de l’application</span>
        </label>
      </div>

      <div class="field" style="margin-bottom: 10px;">
        <label class="checkbox-row">
          <input
            type="checkbox"
            checked={snapshot.stopDockerOnExit}
            disabled={savingLifecyclePref || busy}
            onchange={() =>
              updateDockerLifecycle(snapshot.autoStartDockerConsent, !snapshot.stopDockerOnExit)}
          />
          <span>Arrêter automatiquement Ianseo sans demander en fermant la fenêtre</span>
        </label>
      </div>

      {#if snapshot.workspace}
        <div style="padding-top: 10px; border-top: 1px solid var(--border); display: flex; justify-content: space-between; align-items: center; gap: 10px; flex-wrap: wrap;">
          <span class="field__hint">
            Dossier : <span class="mono">{snapshot.workspace.path}</span>
          </span>
          <button
            type="button"
            class="btn btn-secondary btn--sm"
            disabled={busy}
            onclick={() => (confirmSwitchWs = !confirmSwitchWs)}
          >
            Changer de dossier
          </button>
        </div>

        {#if confirmSwitchWs}
          <div class="confirm-drawer" style="margin-bottom: 0;">
            <p style="font-size: 0.85rem; margin-bottom: 8px;">
              Revenir à l’assistant pour choisir un autre dossier Ianseo ? Vos données actuelles restent intactes.
            </p>
            <div class="actions-row">
              <button
                type="button"
                class="btn btn-primary btn--sm"
                onclick={() => {
                  confirmSwitchWs = false;
                  onSwitchWorkspace();
                }}
              >
                Confirmer
              </button>
              <button
                type="button"
                class="btn btn-secondary btn--sm"
                onclick={() => (confirmSwitchWs = false)}
              >
                Annuler
              </button>
            </div>
          </div>
        {/if}
      {/if}
    </div>
  {:else if activeSection === "backups"}
    <div class="field">
      <label class="checkbox-row">
        <input type="checkbox" bind:checked={draft.ianseoBackupEnabled} />
        <span>Activer la sauvegarde automatique des compétitions au format natif (.ianseo)</span>
      </label>
      <span class="field__hint">
        Les compétitions modifiées sont enregistrées automatiquement pendant la compétition, avant
        chaque mise à jour et à l’arrêt du serveur.
      </span>
    </div>

    <div class="field">
      <label for="backup-dir">Dossier des sauvegardes sur cet ordinateur</label>
      <div class="input-row">
        <input id="backup-dir" class="input mono" bind:value={draft.ianseoBackupDir} />
        <button type="button" class="btn btn-secondary" onclick={browseBackupDir}>
          Parcourir…
        </button>
      </div>
      <span class="field__hint">
        Par défaut <span class="mono">./backups</span> dans votre dossier d’installation.
      </span>
    </div>

    <div class="grid-2">
      <div class="field">
        <label for="backup-interval">Fréquence de vérification (en secondes)</label>
        <input
          id="backup-interval"
          type="number"
          min="0"
          step="30"
          class="input"
          bind:value={draft.ianseoBackupInterval}
        />
        <span class="field__hint">
          Défaut : 300 s (5 minutes). Indiquez 0 pour sauvegarder uniquement à l’arrêt et avant mise
          à jour.
        </span>
      </div>

      <div class="field">
        <label for="backup-keep">Nombre de versions d’historique conservées par compétition</label>
        <input
          id="backup-keep"
          type="number"
          min="0"
          max="200"
          class="input"
          bind:value={draft.ianseoBackupKeep}
        />
        <span class="field__hint">
          Conservées dans <span class="mono">backups/history/</span> (défaut : 10).
        </span>
      </div>
    </div>

    <div class="field">
      <label class="checkbox-row">
        <input type="checkbox" bind:checked={draft.ianseoBackupPictures} />
        <span>Inclure les photos, logos et drapeaux dans les fichiers .ianseo</span>
      </label>
    </div>

    <div class="field">
      <label class="checkbox-row">
        <input type="checkbox" bind:checked={draft.ianseoAutoImport} />
        <span>Réimporter automatiquement les fichiers .ianseo au démarrage du serveur</span>
      </label>
      <span class="field__hint">
        Permet de restaurer automatiquement vos compétitions après une réinitialisation technique ou
        un dépôt manuel dans <span class="mono">backups/competitions/</span>.
      </span>
    </div>

    <div class="field">
      <label class="checkbox-row">
        <input type="checkbox" bind:checked={draft.ianseoImportOverwrite} />
        <span>
          Mettre à jour une compétition existante si son fichier .ianseo a changé sur le disque
          (avec copie de sécurité préalable dans l’historique)
        </span>
      </label>
    </div>
  {:else if activeSection === "modules"}
    <div class="alert-info" style="margin-bottom: 16px;">
      Les modules communautaires <strong>IanseoModules</strong> ajoutent des fonctions pratiques
      (passerelle FFTA, thème sombre, feuilles de marque, guide interactif…). Lors d’un changement
      ou d’une désactivation, l’application nettoie automatiquement les anciens fichiers avant de
      redémarrer Ianseo.
    </div>

    <div class="grid-2" style="margin-bottom: 16px;">
      <div class="field">
        <label for="modules-mode">Sélection des modules</label>
        <select id="modules-mode" class="input" bind:value={draft.ianseoModules}>
          <option value="none">Aucun module complémentaire (défaut)</option>
          <option value="all">Installer tous les modules disponibles</option>
          <optgroup label="Un seul module précis">
            {#each modulesCatalog as mod}
              <option value={mod.id}>{mod.label} ({mod.id})</option>
            {/each}
          </optgroup>
        </select>
      </div>

      <div class="field">
        <label for="modules-lang">Langue de l’installeur de modules</label>
        <select id="modules-lang" class="input" bind:value={draft.ianseoModulesLang}>
          <option value="fr">Français (fr)</option>
          <option value="en">Anglais (en)</option>
        </select>
      </div>
    </div>

    <div class="modules-grid">
      {#each modulesCatalog as mod}
        <div
          class={[
            "module-card",
            (draft.ianseoModules === "all" || draft.ianseoModules === mod.id) &&
              "module-card--selected",
          ]}
        >
          <div style="display: flex; justify-content: space-between; align-items: center; gap: 8px;">
            <strong>{mod.label}</strong>
            <span class="mono" style="font-size: 0.76rem; color: var(--text-muted);">{mod.id}</span>
          </div>
          <p class="field__hint" style="margin: 4px 0 8px;">{mod.description}</p>
          <div style="display: flex; justify-content: space-between; align-items: center;">
            <button
              type="button"
              class="btn-link"
              style="padding-left: 0;"
              onclick={() => (draft.ianseoModules = mod.id)}
            >
              {draft.ianseoModules === mod.id ? "Sélectionné ✓" : "Choisir ce module"}
            </button>
            <button
              type="button"
              class="btn-link"
              onclick={() => openExternalUrl(mod.readmeUrl)}
            >
              Documentation
            </button>
          </div>
        </div>
      {/each}
    </div>
  {:else if activeSection === "database"}
    {#if dbLocked}
      <div class="alert-info" style="margin-bottom: 16px;">
        <strong>Protection active :</strong> votre base de données est déjà initialisée. Ces champs
        sont verrouillés en lecture seule pour éviter toute perte d’accès à Ianseo (<span
          class="mono">Access denied</span
        >). Pour modifier vos mots de passe sans risque, utilisez le bouton sécurisé ci-dessous.
      </div>
    {/if}

    <div class="grid-2">
      <div class="field">
        <label for="db-name">Nom de la base de données</label>
        <input id="db-name" class="input mono" disabled={dbLocked} bind:value={draft.mysqlDatabase} />
      </div>

      <div class="field">
        <label for="db-user">Utilisateur de la base</label>
        <input id="db-user" class="input mono" disabled={dbLocked} bind:value={draft.mysqlUser} />
      </div>
    </div>

    <div class="grid-2">
      <div class="field">
        <label for="db-pass">Mot de passe applicatif</label>
        <div class="input-row">
          <input
            id="db-pass"
            type={showDbPasswords ? "text" : "password"}
            class="input mono"
            disabled={dbLocked}
            bind:value={draft.mysqlPassword}
          />
          <button
            type="button"
            class="btn btn-secondary"
            onclick={() => copyText(draft.mysqlPassword)}
          >
            Copier
          </button>
        </div>
      </div>

      <div class="field">
        <label for="db-root-pass">Mot de passe administrateur</label>
        <div class="input-row">
          <input
            id="db-root-pass"
            type={showDbPasswords ? "text" : "password"}
            class="input mono"
            disabled={dbLocked}
            bind:value={draft.mysqlRootPassword}
          />
          <button
            type="button"
            class="btn btn-secondary"
            onclick={() => copyText(draft.mysqlRootPassword)}
          >
            Copier
          </button>
        </div>
      </div>
    </div>

    <div class="actions-row" style="margin-bottom: 16px;">
      <button
        type="button"
        class="btn btn-secondary"
        onclick={() => (showDbPasswords = !showDbPasswords)}
      >
        {showDbPasswords ? "Masquer les mots de passe" : "Afficher les mots de passe"}
      </button>

      {#if dbLocked && !showRotationPanel}
        <button
          type="button"
          class="btn btn-primary"
          disabled={busy || !stackRunning}
          onclick={openPasswordRotation}
        >
          Changer les mots de passe en sécurité
        </button>
      {/if}
    </div>

    {#if dbLocked && !stackRunning}
      <p class="field__hint">
        Démarrez Ianseo depuis le tableau de bord si vous souhaitez lancer un changement sécurisé
        des mots de passe.
      </p>
    {/if}

    {#if showRotationPanel}
      <section class="rotation-box">
        <h3 style="margin-bottom: 6px;">Changement sécurisé des mots de passe MySQL</h3>
        <p class="field__hint" style="margin-bottom: 14px;">
          L’application mettra automatiquement à jour MySQL, votre fichier <span class="mono"
            >.env</span
          > (avec copie de secours <span class="mono">.env.bak</span>) ainsi que la configuration PHP
          d’Ianseo, sans perdre aucune compétition.
        </p>

        <div class="grid-2">
          <div class="field">
            <label for="rot-user-pwd">Nouveau mot de passe applicatif</label>
            <input
              id="rot-user-pwd"
              type={showNewPasswords ? "text" : "password"}
              class="input mono"
              bind:value={newMysqlPassword}
            />
          </div>

          <div class="field">
            <label for="rot-root-pwd">Nouveau mot de passe administrateur</label>
            <input
              id="rot-root-pwd"
              type={showNewPasswords ? "text" : "password"}
              class="input mono"
              bind:value={newRootPassword}
            />
          </div>
        </div>

        <div class="actions-row">
          <button
            type="button"
            class="btn btn-secondary"
            onclick={() => (showNewPasswords = !showNewPasswords)}
          >
            {showNewPasswords ? "Masquer" : "Afficher"}
          </button>
          <button type="button" class="btn btn-secondary" onclick={regenerateRotationPasswords}>
            Régénérer
          </button>
          <button
            type="button"
            class="btn btn-success"
            disabled={busy || !newMysqlPassword || !newRootPassword}
            onclick={handleRotatePasswords}
          >
            {busy ? "Mise à jour en cours…" : "Appliquer les nouveaux mots de passe"}
          </button>
          <button
            type="button"
            class="btn btn-link"
            disabled={busy}
            onclick={() => (showRotationPanel = false)}
          >
            Annuler
          </button>
        </div>
      </section>
    {/if}
  {:else if activeSection === "advanced"}
    <div class="alert-info" style="margin-bottom: 16px;">
      Ces réglages avancés conviennent par défaut à la grande majorité des compétitions. Ne les
      modifiez que pour un besoin particulier (mode hors-ligne, contrôle d’empreinte ou compte
      développeur Ianseo).
    </div>

    <div class="grid-2">
      <div class="field">
        <label for="adv-ver">Version initiale d’Ianseo (AAAAMMJJ)</label>
        <input id="adv-ver" class="input mono" maxlength="8" bind:value={draft.ianseoVersion} />
        <span class="field__hint">
          Utilisée uniquement lors d’une première installation (ou réinstallation sur volume vierge).
        </span>
      </div>

      <div class="field">
        <label for="adv-sha">Empreinte SHA-256 de l’archive ZIP (optionnel)</label>
        <input
          id="adv-sha"
          class="input mono"
          placeholder="64 caractères hexadécimaux"
          bind:value={draft.ianseoZipSha256}
        />
      </div>
    </div>

    <div class="field">
      <label class="checkbox-row">
        <input type="checkbox" bind:checked={draft.ianseoAutoUpdate} />
        <span>Vérifier et appliquer les mises à jour d’Ianseo au démarrage (décocher en mode hors-ligne)</span>
      </label>
    </div>

    <div class="field">
      <label class="checkbox-row">
        <input type="checkbox" bind:checked={draft.ianseoUpdateForce} />
        <span>Forcer la mise à jour même si la version semble identique</span>
      </label>
    </div>

    <div class="grid-2">
      <div class="field">
        <label for="adv-dbhost">Hôte MySQL interne</label>
        <input id="adv-dbhost" class="input mono" disabled={dbLocked} bind:value={draft.dbHost} />
      </div>

      <div class="field">
        <label for="adv-url">URL interne de mise à jour Ianseo</label>
        <input id="adv-url" class="input mono" bind:value={draft.ianseoUrl} />
      </div>
    </div>

    <div class="field">
      <label class="checkbox-row">
        <input type="checkbox" bind:checked={draft.mysqlSslSkip} />
        <span>Désactiver SSL pour la connexion MySQL interne entre conteneurs (recommandé)</span>
      </label>
    </div>

    <div class="grid-2">
      <div class="field">
        <label for="adv-upd-user">Identifiant mise à jour développeur (optionnel)</label>
        <input id="adv-upd-user" class="input" bind:value={draft.ianseoUpdateUser} />
      </div>

      <div class="field">
        <label for="adv-upd-pass">Mot de passe mise à jour développeur (optionnel)</label>
        <input
          id="adv-upd-pass"
          type="password"
          class="input"
          bind:value={draft.ianseoUpdatePass}
        />
      </div>
    </div>
  {/if}

  <div class="wizard-footer">
    <button type="button" class="btn btn-secondary" disabled={!isDirty || busy} onclick={revertDraft}>
      Annuler les modifications
    </button>

    <div class="actions-row">
      <button
        type="button"
        class="btn btn-secondary"
        disabled={!isDirty || busy}
        onclick={() => handleSave(false)}
      >
        Enregistrer uniquement
      </button>
      <button
        type="button"
        class="btn btn-primary"
        disabled={!isDirty || busy}
        onclick={() => handleSave(true)}
      >
        {busy
          ? "Application en cours…"
          : stackRunning
            ? "Enregistrer et appliquer"
            : "Enregistrer"}
      </button>
    </div>
  </div>
</div>
