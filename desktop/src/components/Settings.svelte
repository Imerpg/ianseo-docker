<script lang="ts">
  import { onMount, untrack } from "svelte";
  import {
    checkPortAvailability,
    generatePasswords,
    getCustomModulesCatalog,
    openExternalUrl,
    openLocalFolder,
    pickFolder,
    revealDatabasePasswords,
    rotateDatabasePasswords,
    saveEnvSettings,
    setDockerLifecyclePrefs,
  } from "../lib/api";
  import {
    MASKED_SECRET,
    normalizeAppError,
    type AppError,
    type CustomModuleInfo,
    type DashboardSnapshot,
    type EnvSettings,
    type GeneratedPasswords,
    type PortCheckResult,
  } from "../lib/types";
  import ErrorCard from "./ErrorCard.svelte";
  import Icon from "./Icon.svelte";
  import InfoTip from "./InfoTip.svelte";
  import { pushToast } from "../lib/toasts.svelte";

  export type SettingsSection = "network" | "backups" | "modules" | "database";

  interface Props {
    snapshot: DashboardSnapshot;
    section?: SettingsSection;
    onUpdated: (next: DashboardSnapshot) => void;
    onSwitchWorkspace: () => Promise<void>;
    onOpenLogs: () => void;
    onNotifyDone: (msg: string) => void;
  }

  let {
    snapshot,
    section = "network",
    onUpdated,
    onSwitchWorkspace,
    onOpenLogs,
    onNotifyDone,
  }: Props = $props();

  type IntervalUnit = "min" | "sec";

  const INTERVAL_STEPS: { label: string; seconds: number | null }[] = [
    { label: "1 min", seconds: 60 },
    { label: "3 min", seconds: 180 },
    { label: "5 min", seconds: 300 },
    { label: "15 min", seconds: 900 },
    { label: "30 min", seconds: 1800 },
    { label: "Personnalisé", seconds: null },
  ];

  const KEEP_STEPS: { label: string; value: number | null }[] = [
    { label: "1", value: 1 },
    { label: "2", value: 2 },
    { label: "3", value: 3 },
    { label: "Personnalisé", value: null },
  ];

  function isIntervalPreset(sec: number): boolean {
    return INTERVAL_STEPS.some((s) => s.seconds !== null && s.seconds === sec);
  }

  function isKeepPreset(val: number): boolean {
    return KEEP_STEPS.some((s) => s.value !== null && s.value === val);
  }

  let draft = $state<EnvSettings>(untrack(() => ({ ...snapshot.settings })));
  let modulesCatalog = $state<CustomModuleInfo[]>([]);
  let portCheck = $state<PortCheckResult | null>(null);

  // Backup schedule UI helpers (harmonized with Backups.svelte)
  let intervalCustomMode = $state(
    untrack(() => !isIntervalPreset(snapshot.settings.ianseoBackupInterval)),
  );
  let keepCustomMode = $state(
    untrack(() => !isKeepPreset(snapshot.settings.ianseoBackupKeep)),
  );
  let intervalUnit = $state<IntervalUnit>(
    untrack(() =>
      snapshot.settings.ianseoBackupInterval > 0 &&
      snapshot.settings.ianseoBackupInterval % 60 !== 0
        ? "sec"
        : "min",
    ),
  );

  // Modules filter & search
  let moduleFilter = $state<"all" | "active">("all");
  let moduleSearch = $state("");

  let busy = $state(false);
  let savingLifecyclePref = $state(false);
  let error = $state<AppError | null>(null);
  let confirmSwitchWs = $state(false);

  // Database credentials & rotation
  let showDbPasswords = $state(false);
  let revealingPasswords = $state(false);
  let revealedPasswords = $state<GeneratedPasswords | null>(null);
  let copiedField = $state<"db" | "user" | "mysql" | "root" | null>(null);
  let showRotationPanel = $state(false);
  let newMysqlPassword = $state("");
  let newRootPassword = $state("");
  let showNewPasswords = $state(false);

  const isDirty = $derived(JSON.stringify(draft) !== JSON.stringify(snapshot.settings));
  const dbLocked = $derived(snapshot.hasExistingDbVolume);
  const stackRunning = $derived(snapshot.services.some((s) => s.state === "running"));
  const isBusy = $derived(busy || snapshot.activeOperation !== null);
  const hasDefaultPasswords = $derived(
    snapshot.securityWarnings.usesDefaultMysqlPassword ||
      snapshot.securityWarnings.usesDefaultRootPassword,
  );

  const selectedModuleIds = $derived.by(() => {
    const raw = (draft.ianseoModules || "none").trim();
    if (raw === "" || raw === "none") return new Set<string>();
    if (raw === "all" || raw === "tous") {
      return new Set(modulesCatalog.map((m) => m.id));
    }
    return new Set(
      raw
        .split(",")
        .map((s) => s.trim())
        .filter(Boolean),
    );
  });

  const visibleModules = $derived.by(() => {
    const q = moduleSearch.trim().toLowerCase();
    return modulesCatalog.filter((mod) => {
      if (moduleFilter === "active" && !selectedModuleIds.has(mod.id)) return false;
      if (!q) return true;
      return (
        mod.label.toLowerCase().includes(q) ||
        mod.description.toLowerCase().includes(q) ||
        mod.id.toLowerCase().includes(q)
      );
    });
  });

  const customIntervalDisplay = $derived(
    intervalUnit === "min"
      ? Math.round((draft.ianseoBackupInterval / 60) * 10) / 10
      : Math.max(0, Math.round(draft.ianseoBackupInterval)),
  );

  const intervalStepIndex = $derived.by(() => {
    if (intervalCustomMode) return INTERVAL_STEPS.length - 1;
    const idx = INTERVAL_STEPS.findIndex(
      (s) => s.seconds !== null && s.seconds === draft.ianseoBackupInterval,
    );
    return idx >= 0 ? idx : INTERVAL_STEPS.length - 1;
  });

  const keepStepIndex = $derived.by(() => {
    if (keepCustomMode) return KEEP_STEPS.length - 1;
    const idx = KEEP_STEPS.findIndex((s) => s.value !== null && s.value === draft.ianseoBackupKeep);
    return idx >= 0 ? idx : KEEP_STEPS.length - 1;
  });

  const backupScheduleSummary = $derived.by(() => {
    if (!draft.ianseoBackupEnabled) return "Désactivée";
    const s = draft.ianseoBackupInterval;
    if (s <= 0) return "À l’arrêt uniquement";
    if (s < 60) return `Toutes les ${s} s`;
    if (s % 3600 === 0) {
      const h = s / 3600;
      return h === 1 ? "Toutes les heures" : `Toutes les ${h} h`;
    }
    if (s % 60 === 0) {
      const m = s / 60;
      return m === 1 ? "Toutes les minutes" : `Toutes les ${m} min`;
    }
    return `Toutes les ${Math.floor(s / 60)} min ${s % 60} s`;
  });

  function syncScheduleHelpersFrom(settings: EnvSettings) {
    intervalCustomMode = !isIntervalPreset(settings.ianseoBackupInterval);
    keepCustomMode = !isKeepPreset(settings.ianseoBackupKeep);
    intervalUnit =
      settings.ianseoBackupInterval > 0 && settings.ianseoBackupInterval % 60 !== 0 ? "sec" : "min";
  }

  function handleRadioKeydown(
    event: KeyboardEvent,
    currentIndex: number,
    count: number,
    onSelect: (nextIndex: number) => void,
  ) {
    let next: number | null = null;
    if (event.key === "ArrowRight" || event.key === "ArrowDown") {
      next = (currentIndex + 1) % count;
    } else if (event.key === "ArrowLeft" || event.key === "ArrowUp") {
      next = (currentIndex - 1 + count) % count;
    } else if (event.key === "Home") {
      next = 0;
    } else if (event.key === "End") {
      next = count - 1;
    }
    if (next === null) return;
    event.preventDefault();
    onSelect(next);
    const group = (event.currentTarget as HTMLElement | null)?.closest('[role="radiogroup"]');
    const radios = group?.querySelectorAll<HTMLButtonElement>('[role="radio"]:not(:disabled)');
    radios?.[next]?.focus();
  }

  function selectIntervalStep(index: number) {
    const clamped = Math.max(0, Math.min(INTERVAL_STEPS.length - 1, Math.round(index)));
    const step = INTERVAL_STEPS[clamped];
    if (step.seconds === null) {
      intervalCustomMode = true;
      return;
    }
    intervalCustomMode = false;
    draft.ianseoBackupInterval = step.seconds;
    intervalUnit = step.seconds === 0 || step.seconds % 60 === 0 ? "min" : "sec";
  }

  function selectKeepStep(index: number) {
    const clamped = Math.max(0, Math.min(KEEP_STEPS.length - 1, Math.round(index)));
    const step = KEEP_STEPS[clamped];
    if (step.value === null) {
      keepCustomMode = true;
      return;
    }
    keepCustomMode = false;
    draft.ianseoBackupKeep = step.value;
  }

  function handleCustomIntervalInput(event: Event) {
    const raw = Number((event.currentTarget as HTMLInputElement).value);
    if (!Number.isFinite(raw) || raw < 0) {
      draft.ianseoBackupInterval = 0;
      return;
    }
    draft.ianseoBackupInterval = intervalUnit === "min" ? Math.round(raw * 60) : Math.round(raw);
  }

  function handleUnitChange(event: Event) {
    intervalUnit = (event.currentTarget as HTMLSelectElement).value as IntervalUnit;
  }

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

  function toggleModule(id: string) {
    const next = new Set(selectedModuleIds);
    if (next.has(id)) {
      next.delete(id);
    } else {
      next.add(id);
    }
    if (next.size === 0) {
      draft.ianseoModules = "none";
    } else if (modulesCatalog.length > 0 && modulesCatalog.every((m) => next.has(m.id))) {
      draft.ianseoModules = "all";
    } else {
      const ordered = modulesCatalog.map((m) => m.id).filter((mid) => next.has(mid));
      for (const extra of next) {
        if (!ordered.includes(extra)) ordered.push(extra);
      }
      draft.ianseoModules = ordered.join(",");
    }
  }

  // Sync draft when external snapshot changes and user has no unsaved edits
  let lastSnapshotJson = $state(untrack(() => JSON.stringify(snapshot.settings)));
  $effect(() => {
    const incoming = JSON.stringify(snapshot.settings);
    if (incoming !== lastSnapshotJson) {
      if (!isDirty) {
        draft = { ...snapshot.settings };
        syncScheduleHelpersFrom(snapshot.settings);
      }
      lastSnapshotJson = incoming;
    }
  });

  // Clear revealed secrets when leaving the Database section
  $effect(() => {
    if (section !== "database" && (showDbPasswords || revealedPasswords)) {
      showDbPasswords = false;
      revealedPasswords = null;
    }
  });

  onMount(() => {
    getCustomModulesCatalog()
      .then((list) => (modulesCatalog = list))
      .catch(() => {});
  });

  function revertDraft() {
    draft = { ...snapshot.settings };
    syncScheduleHelpersFrom(snapshot.settings);
    showDbPasswords = false;
    revealedPasswords = null;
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
    try {
      portCheck = await checkPortAvailability(draft.webBindAddress, draft.webPort);
    } catch (e) {
      error = normalizeAppError(e);
    }
  }

  async function browseBackupDir() {
    try {
      const picked = await pickFolder("Choisir le dossier des sauvegardes de compétitions");
      if (picked) {
        draft.ianseoBackupDir = picked;
      }
    } catch (e) {
      error = normalizeAppError(e);
    }
  }

  async function handleOpenFolder(path: string) {
    try {
      await openLocalFolder(path);
    } catch (e) {
      pushToast({
        tone: "warning",
        title: "Ouverture du dossier impossible",
        message: normalizeAppError(e).message,
      });
    }
  }

  async function handleSave(applyNow: boolean) {
    busy = true;
    error = null;
    try {
      const sanitized: EnvSettings = {
        ...draft,
        ianseoBackupInterval: Math.max(0, Math.round(draft.ianseoBackupInterval || 0)),
        ianseoBackupKeep: Math.max(0, Math.min(200, Math.round(draft.ianseoBackupKeep || 0))),
      };
      const next = await saveEnvSettings(sanitized, applyNow);
      draft = { ...next.settings };
      syncScheduleHelpersFrom(next.settings);
      lastSnapshotJson = JSON.stringify(next.settings);
      showDbPasswords = false;
      revealedPasswords = null;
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

  async function ensureRevealedPasswords(): Promise<GeneratedPasswords | null> {
    if (revealedPasswords) return revealedPasswords;
    revealingPasswords = true;
    try {
      const pwds = await revealDatabasePasswords();
      revealedPasswords = pwds;
      return pwds;
    } catch (e) {
      error = normalizeAppError(e);
      return null;
    } finally {
      revealingPasswords = false;
    }
  }

  async function toggleShowDbPasswords() {
    if (showDbPasswords) {
      showDbPasswords = false;
      revealedPasswords = null;
      return;
    }
    const needsReveal =
      draft.mysqlPassword === MASKED_SECRET || draft.mysqlRootPassword === MASKED_SECRET;
    if (needsReveal) {
      const pwds = await ensureRevealedPasswords();
      if (!pwds) return;
    }
    showDbPasswords = true;
  }

  function displayUnlockedPassword(field: "mysql" | "root"): string {
    const val = field === "mysql" ? draft.mysqlPassword : draft.mysqlRootPassword;
    if (val !== MASKED_SECRET) return val;
    if (showDbPasswords && revealedPasswords) {
      return field === "mysql"
        ? revealedPasswords.mysqlPassword
        : revealedPasswords.mysqlRootPassword;
    }
    return "";
  }

  function handleUnlockedPasswordInput(field: "mysql" | "root", raw: string) {
    const orig =
      field === "mysql" ? snapshot.settings.mysqlPassword : snapshot.settings.mysqlRootPassword;
    const revealed =
      revealedPasswords === null
        ? null
        : field === "mysql"
          ? revealedPasswords.mysqlPassword
          : revealedPasswords.mysqlRootPassword;
    let nextVal = raw;
    if (orig === MASKED_SECRET) {
      if ((raw === "" && !showDbPasswords) || (revealed !== null && raw === revealed)) {
        nextVal = MASKED_SECRET;
      }
    }
    if (field === "mysql") {
      draft.mysqlPassword = nextVal;
    } else {
      draft.mysqlRootPassword = nextVal;
    }
  }

  async function copyFieldValue(field: "db" | "user" | "mysql" | "root") {
    let val = "";
    if (field === "db") {
      val = draft.mysqlDatabase;
    } else if (field === "user") {
      val = draft.mysqlUser;
    } else {
      val = field === "mysql" ? draft.mysqlPassword : draft.mysqlRootPassword;
      if (val === MASKED_SECRET) {
        const pwds = await ensureRevealedPasswords();
        if (!pwds) return;
        val = field === "mysql" ? pwds.mysqlPassword : pwds.mysqlRootPassword;
      }
    }
    try {
      await navigator.clipboard.writeText(val);
      copiedField = field;
      setTimeout(() => {
        if (copiedField === field) copiedField = null;
      }, 2000);
    } catch {
      pushToast({
        tone: "warning",
        message: "Impossible de copier la valeur dans le presse-papiers.",
      });
    }
  }

  async function handleOpenReadme(url: string) {
    try {
      await openExternalUrl(url);
    } catch (e) {
      pushToast({
        tone: "warning",
        title: "Ouverture impossible",
        message: normalizeAppError(e).message,
      });
    }
  }

  async function openPasswordRotation() {
    error = null;
    try {
      const generated = await generatePasswords();
      newMysqlPassword = generated.mysqlPassword;
      newRootPassword = generated.mysqlRootPassword;
      showRotationPanel = true;
    } catch (e) {
      error = normalizeAppError(e);
    }
  }

  async function regenerateRotationPasswords() {
    try {
      const generated = await generatePasswords();
      newMysqlPassword = generated.mysqlPassword;
      newRootPassword = generated.mysqlRootPassword;
    } catch (e) {
      error = normalizeAppError(e);
    }
  }

  async function handleRotatePasswords() {
    busy = true;
    error = null;
    try {
      const next = await rotateDatabasePasswords(newMysqlPassword, newRootPassword);
      draft = { ...next.settings };
      lastSnapshotJson = JSON.stringify(next.settings);
      showRotationPanel = false;
      showDbPasswords = false;
      revealedPasswords = null;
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

  const sectionMeta = $derived.by(() => {
    switch (section) {
      case "network":
        return {
          title: "Accès réseau",
          tip: "Configurez l’accès Wi-Fi pour les tablettes et arbitres, le port web, le comportement à l’ouverture/fermeture et le dossier d’installation.",
        };
      case "backups":
        return {
          title: "Sauvegarde auto",
          tip: "Fréquence, emplacement et options de synchronisation automatique des compétitions (.ianseo).",
        };
      case "modules":
        return {
          title: "Modules tiers",
          tip: "Modules communautaires IanseoModules (passerelle FFTA, feuilles de marque, guide interactif…). Les anciens fichiers sont nettoyés automatiquement lors d’un changement.",
        };
      case "database":
        return {
          title: "Base de données",
          tip: "Identifiants et rotation sécurisée des mots de passe MySQL (synchronise automatiquement MySQL, .env et Ianseo).",
        };
    }
  });
</script>

<!-- En-tête de section (identique à Sauvegardes / Mise à jour) -->
<section class="card">
  <div class="page-head">
    <div class="title-row">
      <h1 style="font-size: 1.35rem;">{sectionMeta.title}</h1>
      <InfoTip label={`Aide : ${sectionMeta.title}`} text={sectionMeta.tip} />
    </div>

    <div class="page-head__meta">
      {#if section === "network"}
        <span class="status-dot-item status-dot-item--muted">
          <span
            class={[
              "status-dot",
              draft.webBindAddress === "0.0.0.0" ? "status-dot--healthy" : "status-dot--stopped",
            ]}
          ></span>
          <span>{draft.webBindAddress === "0.0.0.0" ? "Wi-Fi actif" : "Local uniquement"}</span>
        </span>
      {:else if section === "backups"}
        <span class="status-dot-item status-dot-item--muted">
          <span
            class={[
              "status-dot",
              draft.ianseoBackupEnabled ? "status-dot--healthy" : "status-dot--stopped",
            ]}
          ></span>
          <span>{backupScheduleSummary}</span>
        </span>
      {:else if section === "modules"}
        <span class="status-dot-item status-dot-item--muted">
          <span
            class={[
              "status-dot",
              selectedModuleIds.size > 0 ? "status-dot--healthy" : "status-dot--stopped",
            ]}
          ></span>
          <span class="tabular">
            {#if selectedModuleIds.size === 0}
              Aucun module actif
            {:else if draft.ianseoModules === "all" || (modulesCatalog.length > 0 && selectedModuleIds.size >= modulesCatalog.length)}
              Tous activés ({selectedModuleIds.size})
            {:else}
              {selectedModuleIds.size} / {modulesCatalog.length} activé{selectedModuleIds.size > 1
                ? "s"
                : ""}
            {/if}
          </span>
        </span>

        <div class="seg-track" role="radiogroup" aria-label="Langue des modules">
          <button
            type="button"
            role="radio"
            aria-checked={draft.ianseoModulesLang === "fr"}
            tabindex={draft.ianseoModulesLang === "fr" ? 0 : -1}
            class={["seg-btn", draft.ianseoModulesLang === "fr" && "seg-btn--active"]}
            onclick={() => (draft.ianseoModulesLang = "fr")}
            onkeydown={(e) =>
              handleRadioKeydown(e, 0, 2, (next) => {
                draft.ianseoModulesLang = next === 0 ? "fr" : "en";
              })}
          >
            FR
          </button>
          <button
            type="button"
            role="radio"
            aria-checked={draft.ianseoModulesLang === "en"}
            tabindex={draft.ianseoModulesLang === "en" ? 0 : -1}
            class={["seg-btn", draft.ianseoModulesLang === "en" && "seg-btn--active"]}
            onclick={() => (draft.ianseoModulesLang = "en")}
            onkeydown={(e) =>
              handleRadioKeydown(e, 1, 2, (next) => {
                draft.ianseoModulesLang = next === 0 ? "fr" : "en";
              })}
          >
            EN
          </button>
        </div>
      {:else if section === "database"}
        <span class="status-dot-item status-dot-item--muted">
          <span
            class={["status-dot", dbLocked ? "status-dot--healthy" : "status-dot--stopped"]}
          ></span>
          <span>{dbLocked ? "Base initialisée" : "Non initialisée"}</span>
        </span>

        <button
          type="button"
          class="btn btn-secondary btn--sm"
          disabled={revealingPasswords}
          onclick={toggleShowDbPasswords}
        >
          <Icon name={showDbPasswords ? "eye-off" : "eye"} size={15} />
          <span>
            {#if revealingPasswords}
              Chargement…
            {:else if showDbPasswords}
              Masquer
            {:else}
              Afficher
            {/if}
          </span>
        </button>
      {/if}

      {#if isDirty}
        <span class="badge badge--busy">
          <span class="badge__dot"></span>
          Non enregistré
        </span>
      {/if}
    </div>
  </div>
</section>

{#if error}
  <div class="stack-gap">
    <ErrorCard
      {error}
      busy={isBusy}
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

<!-- ======================================================================
     SECTION 1 : ACCÈS RÉSEAU
     ====================================================================== -->
{#if section === "network"}
  <!-- Carte 1 : Visibilité réseau & port web -->
  <section class="card stack-gap">
    <div class="card-head">
      <div class="title-row">
        <Icon name="wifi" size={17} />
        <h2 style="font-size: 1.05rem;">Visibilité et port web</h2>
        <InfoTip
          label="Aide : Visibilité et port web"
          text="Choisissez si Ianseo est accessible depuis les tablettes d’arbitrage sur le même réseau Wi-Fi ou uniquement sur cet ordinateur."
        />
      </div>
    </div>

    <div class="grid-2" role="radiogroup" aria-label="Visibilité réseau d’Ianseo">
      <button
        type="button"
        role="radio"
        aria-checked={draft.webBindAddress === "0.0.0.0"}
        tabindex={draft.webBindAddress === "0.0.0.0" ? 0 : -1}
        class={[
          "choice-card",
          "choice-card--rich",
          draft.webBindAddress === "0.0.0.0" && "choice-card--selected",
        ]}
        onclick={() => (draft.webBindAddress = "0.0.0.0")}
        onkeydown={(e) =>
          handleRadioKeydown(e, 0, 2, (next) => {
            draft.webBindAddress = next === 0 ? "0.0.0.0" : "127.0.0.1";
          })}
      >
        <div class="choice-card__top">
          <div class="choice-card__lead">
            <span class="choice-card__icon">
              <Icon name="wifi" size={17} />
            </span>
            <span class="choice-card__title">Réseau local (Wi-Fi / tablettes)</span>
          </div>
          <span class="choice-card__check" aria-hidden="true">
            <Icon name="check" size={12} />
          </span>
        </div>
        <span class="choice-card__desc">
          Accessible depuis les tablettes et arbitres connectés au même réseau local.
        </span>
      </button>

      <button
        type="button"
        role="radio"
        aria-checked={draft.webBindAddress === "127.0.0.1"}
        tabindex={draft.webBindAddress === "127.0.0.1" ? 0 : -1}
        class={[
          "choice-card",
          "choice-card--rich",
          draft.webBindAddress === "127.0.0.1" && "choice-card--selected",
        ]}
        onclick={() => (draft.webBindAddress = "127.0.0.1")}
        onkeydown={(e) =>
          handleRadioKeydown(e, 1, 2, (next) => {
            draft.webBindAddress = next === 0 ? "0.0.0.0" : "127.0.0.1";
          })}
      >
        <div class="choice-card__top">
          <div class="choice-card__lead">
            <span class="choice-card__icon">
              <Icon name="lock" size={17} />
            </span>
            <span class="choice-card__title">Cet ordinateur uniquement</span>
          </div>
          <span class="choice-card__check" aria-hidden="true">
            <Icon name="check" size={12} />
          </span>
        </div>
        <span class="choice-card__desc">
          Mode privé, aucun accès réseau depuis d’autres appareils.
        </span>
      </button>
    </div>

    {#if draft.webBindAddress === "0.0.0.0"}
      <div class="inline-note inline-note--info">
        <Icon name="shield" size={15} />
        <span>
          Utilisez un Wi-Fi privé dédié à la compétition (évitez les Wi-Fi publics ouverts, car le
          trafic local est en HTTP).
        </span>
      </div>
    {/if}

    <div class="pref-list" style="margin-top: 14px;">
      <div class="pref-row">
        <div class="pref-row__info">
          <div class="pref-row__title">
            <label for="settings-port">Port d’accès web</label>
            <InfoTip
              label="Aide : Port d’accès web"
              text="Port utilisé dans l’adresse web (ex. 80 ou 8080). Changez-le uniquement si un autre programme l’occupe déjà."
            />
          </div>
          <span class="pref-row__desc">
            {#if portCheck}
              {#if portCheck.available}
                <span style="color: var(--success-ink); font-weight: 600;">
                  Port {portCheck.port} disponible.
                </span>
              {:else}
                <span style="color: var(--warning-ink); font-weight: 600;">
                  Port {portCheck.port} occupé.
                </span>
                <button
                  type="button"
                  class="btn-link"
                  style="padding: 0 4px; font-size: inherit;"
                  onclick={() => {
                    draft.webPort = portCheck!.suggestedPort;
                    verifyPort();
                  }}
                >
                  Utiliser {portCheck.suggestedPort}
                </button>
              {/if}
            {:else}
              Adresse locale : <span class="mono">{snapshot.localUrl}</span>
            {/if}
          </span>
        </div>

        <div class="pref-row__control">
          <input
            id="settings-port"
            type="number"
            min="1"
            max="65535"
            class="input mono tabular"
            style="width: 108px; padding: 6px 10px;"
            bind:value={draft.webPort}
            onchange={verifyPort}
          />
          <button type="button" class="btn btn-secondary btn--sm" onclick={verifyPort}>
            <Icon name="check-circle" size={14} />
            <span>Vérifier</span>
          </button>
        </div>
      </div>
    </div>
  </section>

  <!-- Carte 2 : Comportement à l'ouverture et à la fermeture -->
  <section class="card stack-gap">
    <div class="card-head">
      <div class="title-row">
        <Icon name="monitor" size={17} />
        <h2 style="font-size: 1.05rem;">Ouverture et fermeture</h2>
        <InfoTip
          label="Aide : Ouverture et fermeture"
          text="Préférences enregistrées immédiatement sans redémarrer Ianseo."
        />
      </div>
    </div>

    <div class="pref-list">
      <div class="pref-row">
        <div class="pref-row__info">
          <span class="pref-row__title">Ouvrir le moteur Docker au démarrage</span>
          <span class="pref-row__desc">
            Lance automatiquement Docker à l’ouverture d’Ianseo Docker sans redemander.
          </span>
        </div>
        <button
          type="button"
          role="switch"
          aria-checked={snapshot.autoStartDockerConsent}
          aria-label="Ouvrir automatiquement le moteur Docker au démarrage"
          class={["switch", snapshot.autoStartDockerConsent && "switch--on"]}
          disabled={savingLifecyclePref || isBusy}
          onclick={() =>
            updateDockerLifecycle(!snapshot.autoStartDockerConsent, snapshot.stopDockerOnExit)}
        >
          <span class="switch__thumb"></span>
        </button>
      </div>

      <div class="pref-row">
        <div class="pref-row__info">
          <span class="pref-row__title">Arrêter Ianseo automatiquement à la fermeture</span>
          <span class="pref-row__desc">
            Sauvegarde et coupe les conteneurs sans afficher la confirmation en fermant la fenêtre.
          </span>
        </div>
        <button
          type="button"
          role="switch"
          aria-checked={snapshot.stopDockerOnExit}
          aria-label="Arrêter automatiquement Ianseo en fermant la fenêtre"
          class={["switch", snapshot.stopDockerOnExit && "switch--on"]}
          disabled={savingLifecyclePref || isBusy}
          onclick={() =>
            updateDockerLifecycle(snapshot.autoStartDockerConsent, !snapshot.stopDockerOnExit)}
        >
          <span class="switch__thumb"></span>
        </button>
      </div>
    </div>
  </section>

  <!-- Carte 3 : Dossier d'installation -->
  {#if snapshot.workspace}
    <section class="card stack-gap">
      <div class="card-head">
        <div class="title-row">
          <Icon name="folder" size={17} />
          <h2 style="font-size: 1.05rem;">Dossier d’installation</h2>
          <InfoTip
            label="Aide : Dossier d’installation"
            text="Contient votre configuration .env, Docker Compose et vos sauvegardes locales."
          />
        </div>
      </div>

      <div class="pref-list">
        <div class="pref-row">
          <div class="pref-row__info">
            <span class="path-chip">{snapshot.workspace.path}</span>
          </div>
          <div class="pref-row__control">
            <button
              type="button"
              class="icon-btn icon-btn--sm"
              aria-label="Ouvrir le dossier d’installation"
              title="Ouvrir le dossier"
              onclick={() => handleOpenFolder(snapshot.workspace!.path)}
            >
              <Icon name="folder" size={15} />
            </button>
            <button
              type="button"
              class="btn btn-secondary btn--sm"
              disabled={isBusy}
              onclick={() => (confirmSwitchWs = !confirmSwitchWs)}
            >
              Changer de dossier
            </button>
          </div>
        </div>
      </div>

      {#if confirmSwitchWs}
        <div class="confirm-drawer" style="margin-bottom: 0;">
          <p style="font-size: 0.85rem; margin-bottom: 8px;">
            Revenir à l’assistant pour choisir un autre dossier Ianseo ? Vos données actuelles
            restent intactes.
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
    </section>
  {/if}

<!-- ======================================================================
     SECTION 2 : SAUVEGARDE AUTO (harmonisée avec Backups.svelte)
     ====================================================================== -->
{:else if section === "backups"}
  <!-- Carte 1 : Fréquence et historique (pilules segmentées style Arcane) -->
  <section class="card stack-gap">
    <div class="card-head">
      <div class="title-row">
        <Icon name="clock" size={17} />
        <h2 style="font-size: 1.05rem;">Fréquence et historique</h2>
        <InfoTip
          label="Aide : Fréquence et historique"
          text="Définit l’intervalle auquel Ianseo enregistre automatiquement les compétitions modifiées et le nombre de copies conservées dans backups/history/."
        />
      </div>
    </div>

    <div class="seg-list">
      <!-- Activation -->
      <div class="seg-row">
        <div class="seg-row__main">
          <div class="title-row">
            <span class="seg-row__label">Sauvegarde automatique</span>
            <InfoTip
              label="Aide : Sauvegarde automatique"
              text="Enregistre automatiquement les compétitions (.ianseo) modifiées pendant la compétition, avant chaque mise à jour et à l’arrêt."
            />
          </div>

          <div class="seg-track" role="radiogroup" aria-label="Activer la sauvegarde automatique">
            <button
              type="button"
              role="radio"
              aria-checked={!draft.ianseoBackupEnabled}
              tabindex={!draft.ianseoBackupEnabled ? 0 : -1}
              class={["seg-btn", !draft.ianseoBackupEnabled && "seg-btn--active"]}
              disabled={isBusy}
              onclick={() => (draft.ianseoBackupEnabled = false)}
              onkeydown={(e) =>
                handleRadioKeydown(e, 0, 2, (next) => {
                  draft.ianseoBackupEnabled = next === 1;
                })}
            >
              Désactivée
            </button>
            <button
              type="button"
              role="radio"
              aria-checked={draft.ianseoBackupEnabled}
              tabindex={draft.ianseoBackupEnabled ? 0 : -1}
              class={["seg-btn", draft.ianseoBackupEnabled && "seg-btn--active"]}
              disabled={isBusy}
              onclick={() => (draft.ianseoBackupEnabled = true)}
              onkeydown={(e) =>
                handleRadioKeydown(e, 1, 2, (next) => {
                  draft.ianseoBackupEnabled = next === 1;
                })}
            >
              Activée
            </button>
          </div>
        </div>
      </div>

      <!-- Intervalle -->
      <div class={["seg-row", !draft.ianseoBackupEnabled && "seg-row--disabled"]}>
        <div class="seg-row__main">
          <div class="title-row">
            <span class="seg-row__label">Intervalle</span>
            <InfoTip
              label="Aide : Intervalle de sauvegarde"
              text="Fréquence entre deux sauvegardes automatiques. Choisissez Personnalisé pour définir une durée précise ou 0 (sauvegarde à l’arrêt uniquement)."
            />
          </div>

          <div class="seg-track" role="radiogroup" aria-label="Intervalle entre deux sauvegardes">
            {#each INTERVAL_STEPS as step, idx}
              <button
                type="button"
                role="radio"
                aria-checked={idx === intervalStepIndex}
                tabindex={idx === intervalStepIndex ? 0 : -1}
                class={["seg-btn", idx === intervalStepIndex && "seg-btn--active"]}
                disabled={!draft.ianseoBackupEnabled || isBusy}
                onclick={() => selectIntervalStep(idx)}
                onkeydown={(e) =>
                  handleRadioKeydown(e, idx, INTERVAL_STEPS.length, (next) =>
                    selectIntervalStep(next),
                  )}
              >
                {step.label}
              </button>
            {/each}
          </div>
        </div>

        {#if intervalStepIndex === INTERVAL_STEPS.length - 1}
          <div class="seg-row__custom">
            <div class="schedule-custom-row" style="margin-top: 0;">
              <label for="settings-custom-interval" class="field__hint" style="font-weight: 600;">
                Durée :
              </label>
              <input
                id="settings-custom-interval"
                type="number"
                min="0"
                step={intervalUnit === "min" ? 1 : 30}
                class="input tabular"
                disabled={!draft.ianseoBackupEnabled || isBusy}
                value={customIntervalDisplay}
                oninput={handleCustomIntervalInput}
              />
              <select
                aria-label="Unité de temps"
                class="input"
                disabled={!draft.ianseoBackupEnabled || isBusy}
                value={intervalUnit}
                onchange={handleUnitChange}
              >
                <option value="min">minutes</option>
                <option value="sec">secondes</option>
              </select>
            </div>
            <span class="field__hint">
              0 = sauvegarde uniquement à l’arrêt du serveur et avant chaque mise à jour.
            </span>
          </div>
        {/if}
      </div>

      <!-- Versions conservées -->
      <div class={["seg-row", !draft.ianseoBackupEnabled && "seg-row--disabled"]}>
        <div class="seg-row__main">
          <div class="title-row">
            <span class="seg-row__label">Versions conservées</span>
            <InfoTip
              label="Aide : Versions conservées"
              text="Nombre d’anciennes copies conservées par compétition dans backups/history/ (0 = désactivé, max 200)."
            />
          </div>

          <div class="seg-track" role="radiogroup" aria-label="Versions conservées par compétition">
            {#each KEEP_STEPS as step, idx}
              <button
                type="button"
                role="radio"
                aria-checked={idx === keepStepIndex}
                tabindex={idx === keepStepIndex ? 0 : -1}
                class={["seg-btn", idx === keepStepIndex && "seg-btn--active"]}
                disabled={!draft.ianseoBackupEnabled || isBusy}
                onclick={() => selectKeepStep(idx)}
                onkeydown={(e) =>
                  handleRadioKeydown(e, idx, KEEP_STEPS.length, (next) => selectKeepStep(next))}
              >
                {step.label}
              </button>
            {/each}
          </div>
        </div>

        {#if keepStepIndex === KEEP_STEPS.length - 1}
          <div class="seg-row__custom">
            <div class="schedule-custom-row" style="margin-top: 0;">
              <label for="backup-keep" class="field__hint" style="font-weight: 600;">
                Nombre :
              </label>
              <input
                id="backup-keep"
                type="number"
                min="0"
                max="200"
                class="input tabular"
                style="width: 100px;"
                disabled={!draft.ianseoBackupEnabled || isBusy}
                bind:value={draft.ianseoBackupKeep}
              />
              <span class="field__hint">versions (0 = désactivé, max 200)</span>
            </div>
          </div>
        {/if}
      </div>
    </div>
  </section>

  <!-- Carte 2 : Emplacement et options de synchronisation -->
  <section class="card stack-gap">
    <div class="card-head">
      <div class="title-row">
        <Icon name="archive" size={17} />
        <h2 style="font-size: 1.05rem;">Emplacement et synchronisation</h2>
        <InfoTip
          label="Aide : Emplacement et synchronisation"
          text="Choisissez le dossier local des fichiers .ianseo et le comportement lors du démarrage ou d’une modification manuelle sur disque."
        />
      </div>
    </div>

    <div class="pref-list">
      <div class="pref-row pref-row--column">
        <div class="pref-row__info">
          <label for="backup-dir" class="pref-row__title">Dossier des sauvegardes</label>
          <span class="pref-row__desc">
            Par défaut <span class="mono">./backups</span> dans votre dossier d’installation.
          </span>
        </div>
        <div class="input-row">
          <input id="backup-dir" class="input mono" bind:value={draft.ianseoBackupDir} />
          <button type="button" class="btn btn-secondary btn--sm" onclick={browseBackupDir}>
            <Icon name="folder" size={14} />
            <span>Parcourir…</span>
          </button>
        </div>
      </div>

      <div class="pref-row">
        <div class="pref-row__info">
          <span class="pref-row__title">Photos, logos et drapeaux</span>
          <span class="pref-row__desc">
            Inclut les médias des archers et clubs à l’intérieur des fichiers <span class="mono">.ianseo</span>.
          </span>
        </div>
        <button
          type="button"
          role="switch"
          aria-checked={draft.ianseoBackupPictures}
          aria-label="Inclure les photos, logos et drapeaux dans les fichiers .ianseo"
          class={["switch", draft.ianseoBackupPictures && "switch--on"]}
          disabled={isBusy}
          onclick={() => (draft.ianseoBackupPictures = !draft.ianseoBackupPictures)}
        >
          <span class="switch__thumb"></span>
        </button>
      </div>

      <div class="pref-row">
        <div class="pref-row__info">
          <span class="pref-row__title">Réimport automatique au démarrage</span>
          <span class="pref-row__desc">
            Restaure les fichiers <span class="mono">.ianseo</span> présents dans
            <span class="mono">backups/competitions/</span> après une réinitialisation ou un dépôt manuel.
          </span>
        </div>
        <button
          type="button"
          role="switch"
          aria-checked={draft.ianseoAutoImport}
          aria-label="Réimporter automatiquement les fichiers .ianseo au démarrage"
          class={["switch", draft.ianseoAutoImport && "switch--on"]}
          disabled={isBusy}
          onclick={() => (draft.ianseoAutoImport = !draft.ianseoAutoImport)}
        >
          <span class="switch__thumb"></span>
        </button>
      </div>

      <div class="pref-row">
        <div class="pref-row__info">
          <span class="pref-row__title">Synchroniser les fichiers modifiés sur disque</span>
          <span class="pref-row__desc">
            Met à jour une compétition existante si son fichier <span class="mono">.ianseo</span> a
            changé (avec copie de sécurité préalable dans l’historique).
          </span>
        </div>
        <button
          type="button"
          role="switch"
          aria-checked={draft.ianseoImportOverwrite}
          aria-label="Mettre à jour une compétition si son fichier .ianseo a changé"
          class={["switch", draft.ianseoImportOverwrite && "switch--on"]}
          disabled={isBusy}
          onclick={() => (draft.ianseoImportOverwrite = !draft.ianseoImportOverwrite)}
        >
          <span class="switch__thumb"></span>
        </button>
      </div>
    </div>
  </section>

<!-- ======================================================================
     SECTION 3 : MODULES TIERS
     ====================================================================== -->
{:else if section === "modules"}
  <section class="card stack-gap">
    <div class="comp-toolbar">
      <div class="title-row">
        <Icon name="puzzle" size={17} />
        <h2 style="font-size: 1.05rem;">Catalogue IanseoModules</h2>
      </div>

      <div class="comp-toolbar__controls">
        {#if selectedModuleIds.size > 0}
          <div class="filter-group" role="group" aria-label="Filtrer les modules">
            <button
              type="button"
              aria-pressed={moduleFilter === "all"}
              class={["filter-pill", moduleFilter === "all" && "filter-pill--active"]}
              onclick={() => (moduleFilter = "all")}
            >
              Tous ({modulesCatalog.length})
            </button>
            <button
              type="button"
              aria-pressed={moduleFilter === "active"}
              class={["filter-pill", moduleFilter === "active" && "filter-pill--active"]}
              onclick={() => (moduleFilter = "active")}
            >
              Activés ({selectedModuleIds.size})
            </button>
          </div>
        {/if}

        <div class="activity-search" style="width: 210px; max-width: 100%;">
          <Icon name="search" size={14} />
          <input
            type="search"
            class="activity-search__input"
            aria-label="Rechercher un module"
            placeholder="Rechercher un module…"
            bind:value={moduleSearch}
          />
          {#if moduleSearch}
            <button
              type="button"
              class="sonner-toast__close"
              style="width: 22px; height: 22px;"
              aria-label="Effacer la recherche"
              onclick={() => (moduleSearch = "")}
            >
              <Icon name="x" size={12} />
            </button>
          {/if}
        </div>

        <button
          type="button"
          class="btn btn-secondary btn--sm"
          disabled={draft.ianseoModules === "all" || modulesCatalog.length === 0}
          onclick={() => (draft.ianseoModules = "all")}
        >
          Tout activer
        </button>
        <button
          type="button"
          class="btn btn-secondary btn--sm"
          disabled={selectedModuleIds.size === 0}
          onclick={() => (draft.ianseoModules = "none")}
        >
          Tout désactiver
        </button>
      </div>
    </div>

    {#if visibleModules.length === 0}
      <div class="empty-state">
        <span class="empty-state__icon">
          <Icon name="puzzle" size={18} />
        </span>
        <span class="empty-state__title">Aucun module ne correspond à ce filtre</span>
        <span class="field__hint">Essayez un autre mot-clé ou affichez tous les modules.</span>
        {#if moduleSearch || moduleFilter !== "all"}
          <button
            type="button"
            class="btn btn-secondary btn--sm"
            style="margin-top: 4px;"
            onclick={() => {
              moduleSearch = "";
              moduleFilter = "all";
            }}
          >
            Réinitialiser les filtres
          </button>
        {/if}
      </div>
    {:else}
      <div class="modules-grid">
        {#each visibleModules as mod (mod.id)}
          <div class={["module-card", selectedModuleIds.has(mod.id) && "module-card--selected"]}>
            <div>
              <div class="module-card__head">
                <span class="module-card__title">{mod.label}</span>
                <button
                  type="button"
                  role="switch"
                  aria-checked={selectedModuleIds.has(mod.id)}
                  aria-label={`${selectedModuleIds.has(mod.id) ? "Désactiver" : "Activer"} le module ${mod.label}`}
                  class={["switch", "switch--sm", selectedModuleIds.has(mod.id) && "switch--on"]}
                  disabled={isBusy}
                  onclick={() => toggleModule(mod.id)}
                >
                  <span class="switch__thumb"></span>
                </button>
              </div>
              <p class="module-card__desc" style="margin-top: 6px;">{mod.description}</p>
            </div>

            <div class="module-card__footer">
              <span class="module-card__id">{mod.id}</span>
              <button
                type="button"
                class="btn-link"
                style="padding: 2px 4px; font-size: 0.8rem;"
                onclick={() => handleOpenReadme(mod.readmeUrl)}
              >
                <span>Documentation</span>
                <Icon name="external" size={12} />
              </button>
            </div>
          </div>
        {/each}
      </div>
    {/if}
  </section>

<!-- ======================================================================
     SECTION 4 : BASE DE DONNÉES
     ====================================================================== -->
{:else if section === "database"}
  {#if hasDefaultPasswords}
    <section class="card card--warning stack-gap">
      <div class="page-head">
        <div class="pref-row__info">
          <div class="title-row">
            <Icon name="shield" size={16} />
            <h2 style="font-size: 0.98rem;">Mots de passe par défaut détectés</h2>
          </div>
          <p class="field__hint" style="margin-top: 3px;">
            Personnalisez les mots de passe MySQL avant toute compétition sur un réseau Wi-Fi partagé.
          </p>
        </div>

        {#if dbLocked && !showRotationPanel}
          <button
            type="button"
            class="btn btn-primary btn--sm"
            disabled={isBusy || !stackRunning}
            onclick={openPasswordRotation}
          >
            <Icon name="key" size={14} />
            <span>Sécuriser maintenant</span>
          </button>
        {/if}
      </div>
    </section>
  {/if}

  <!-- Carte 1 : Identifiants MySQL -->
  <section class="card stack-gap">
    <div class="card-head">
      <div class="title-row">
        <Icon name="database" size={17} />
        <h2 style="font-size: 1.05rem;">Identifiants MySQL</h2>
        <InfoTip
          label="Aide : Identifiants MySQL"
          text={dbLocked
            ? "Une fois la base initialisée, les identifiants sont verrouillés en lecture seule pour éviter toute erreur Access denied. Utilisez la rotation sécurisée ci-dessous pour les modifier."
            : "Définissez les identifiants initiaux avant la première création du volume MySQL."}
        />
      </div>
    </div>

    {#if dbLocked}
      <div class="pref-list">
        <div class="pref-row">
          <div class="pref-row__info">
            <span class="pref-row__title">Nom de la base</span>
            <span class="pref-row__desc">Base MySQL utilisée par Ianseo.</span>
          </div>
          <div class="pref-row__control">
            <span class="cred-value">{draft.mysqlDatabase}</span>
            <button
              type="button"
              class="icon-btn icon-btn--sm"
              aria-label="Copier le nom de la base"
              title={copiedField === "db" ? "Copié" : "Copier"}
              onclick={() => copyFieldValue("db")}
            >
              <Icon name={copiedField === "db" ? "check" : "copy"} size={14} />
            </button>
          </div>
        </div>

        <div class="pref-row">
          <div class="pref-row__info">
            <span class="pref-row__title">Utilisateur applicatif</span>
            <span class="pref-row__desc">Compte utilisé par le serveur web PHP.</span>
          </div>
          <div class="pref-row__control">
            <span class="cred-value">{draft.mysqlUser}</span>
            <button
              type="button"
              class="icon-btn icon-btn--sm"
              aria-label="Copier l’utilisateur MySQL"
              title={copiedField === "user" ? "Copié" : "Copier"}
              onclick={() => copyFieldValue("user")}
            >
              <Icon name={copiedField === "user" ? "check" : "copy"} size={14} />
            </button>
          </div>
        </div>

        <div class="pref-row">
          <div class="pref-row__info">
            <span class="pref-row__title">Mot de passe applicatif</span>
            <span class="pref-row__desc">Mot de passe du compte <span class="mono">{draft.mysqlUser}</span>.</span>
          </div>
          <div class="pref-row__control">
            <span class="cred-value">
              {showDbPasswords && revealedPasswords
                ? revealedPasswords.mysqlPassword
                : "••••••••••••••••••••"}
            </span>
            <button
              type="button"
              class="btn btn-secondary btn--sm"
              disabled={revealingPasswords}
              onclick={() => copyFieldValue("mysql")}
            >
              <Icon name={copiedField === "mysql" ? "check" : "copy"} size={14} />
              <span>{copiedField === "mysql" ? "Copié" : "Copier"}</span>
            </button>
          </div>
        </div>

        <div class="pref-row">
          <div class="pref-row__info">
            <span class="pref-row__title">Mot de passe administrateur (root)</span>
            <span class="pref-row__desc">Accès complet pour les dumps SQL et la maintenance.</span>
          </div>
          <div class="pref-row__control">
            <span class="cred-value">
              {showDbPasswords && revealedPasswords
                ? revealedPasswords.mysqlRootPassword
                : "••••••••••••••••••••"}
            </span>
            <button
              type="button"
              class="btn btn-secondary btn--sm"
              disabled={revealingPasswords}
              onclick={() => copyFieldValue("root")}
            >
              <Icon name={copiedField === "root" ? "check" : "copy"} size={14} />
              <span>{copiedField === "root" ? "Copié" : "Copier"}</span>
            </button>
          </div>
        </div>
      </div>

      <div class="inline-note">
        <Icon name="lock" size={14} />
        <span>
          Champs verrouillés en lecture seule tant que la base existe afin d’éviter toute erreur de
          connexion.
        </span>
      </div>
    {:else}
      <div class="grid-2">
        <div class="field">
          <label for="db-name">Nom de la base de données</label>
          <input id="db-name" class="input mono" bind:value={draft.mysqlDatabase} />
        </div>

        <div class="field">
          <label for="db-user">Utilisateur de la base</label>
          <input id="db-user" class="input mono" bind:value={draft.mysqlUser} />
        </div>
      </div>

      <div class="grid-2">
        <div class="field" style="margin-bottom: 0;">
          <label for="db-pass">Mot de passe applicatif</label>
          <div class="input-row">
            <input
              id="db-pass"
              type={showDbPasswords ? "text" : "password"}
              class="input mono"
              autocomplete="off"
              placeholder={draft.mysqlPassword === MASKED_SECRET
                ? "•••••••• (inchangé — saisir pour remplacer)"
                : ""}
              value={displayUnlockedPassword("mysql")}
              oninput={(e) => handleUnlockedPasswordInput("mysql", e.currentTarget.value)}
            />
            <button
              type="button"
              class="icon-btn icon-btn--sm"
              disabled={revealingPasswords}
              aria-label="Copier le mot de passe applicatif"
              title={copiedField === "mysql" ? "Copié" : "Copier"}
              onclick={() => copyFieldValue("mysql")}
            >
              <Icon name={copiedField === "mysql" ? "check" : "copy"} size={14} />
            </button>
          </div>
        </div>

        <div class="field" style="margin-bottom: 0;">
          <label for="db-root-pass">Mot de passe administrateur</label>
          <div class="input-row">
            <input
              id="db-root-pass"
              type={showDbPasswords ? "text" : "password"}
              class="input mono"
              autocomplete="off"
              placeholder={draft.mysqlRootPassword === MASKED_SECRET
                ? "•••••••• (inchangé — saisir pour remplacer)"
                : ""}
              value={displayUnlockedPassword("root")}
              oninput={(e) => handleUnlockedPasswordInput("root", e.currentTarget.value)}
            />
            <button
              type="button"
              class="icon-btn icon-btn--sm"
              disabled={revealingPasswords}
              aria-label="Copier le mot de passe administrateur"
              title={copiedField === "root" ? "Copié" : "Copier"}
              onclick={() => copyFieldValue("root")}
            >
              <Icon name={copiedField === "root" ? "check" : "copy"} size={14} />
            </button>
          </div>
        </div>
      </div>
    {/if}
  </section>

  <!-- Carte 2 : Rotation sécurisée des mots de passe -->
  {#if dbLocked}
    <section class="card stack-gap">
      <div class="card-head" style={!showRotationPanel ? "margin-bottom: 0;" : undefined}>
        <div class="pref-row__info">
          <div class="title-row">
            <Icon name="key" size={17} />
            <h2 style="font-size: 1.05rem;">Rotation sécurisée des mots de passe</h2>
            <InfoTip
              label="Aide : Rotation sécurisée"
              text="Met automatiquement à jour MySQL, votre fichier .env (avec sauvegarde .env.bak) ainsi que la configuration PHP d’Ianseo, sans perdre aucune compétition."
            />
          </div>
          <p class="pref-row__desc" style="margin-top: 3px;">
            {#if !stackRunning}
              Démarrez Ianseo depuis l’Accueil pour modifier les mots de passe MySQL en sécurité.
            {:else}
              Synchronise MySQL, <span class="mono">.env</span> et Ianseo sans interruption de vos
              compétitions.
            {/if}
          </p>
        </div>

        {#if !showRotationPanel}
          <button
            type="button"
            class="btn btn-primary btn--sm"
            disabled={isBusy || !stackRunning}
            onclick={openPasswordRotation}
          >
            <Icon name="key" size={14} />
            <span>Changer les mots de passe</span>
          </button>
        {/if}
      </div>

      {#if showRotationPanel}
        <div class="grid-2" style="margin-top: 10px;">
          <div class="field">
            <label for="rot-user-pwd">Nouveau mot de passe applicatif</label>
            <input
              id="rot-user-pwd"
              type={showNewPasswords ? "text" : "password"}
              class="input mono"
              autocomplete="off"
              bind:value={newMysqlPassword}
            />
          </div>

          <div class="field">
            <label for="rot-root-pwd">Nouveau mot de passe administrateur</label>
            <input
              id="rot-root-pwd"
              type={showNewPasswords ? "text" : "password"}
              class="input mono"
              autocomplete="off"
              bind:value={newRootPassword}
            />
          </div>
        </div>

        <div class="schedule-footer" style="margin-top: 6px;">
          <div class="actions-row">
            <button
              type="button"
              class="btn btn-secondary btn--sm"
              onclick={() => (showNewPasswords = !showNewPasswords)}
            >
              <Icon name={showNewPasswords ? "eye-off" : "eye"} size={14} />
              <span>{showNewPasswords ? "Masquer" : "Afficher"}</span>
            </button>
            <button
              type="button"
              class="btn btn-secondary btn--sm"
              onclick={regenerateRotationPasswords}
            >
              <Icon name="sparkles" size={14} />
              <span>Régénérer</span>
            </button>
          </div>

          <div class="actions-row">
            <button
              type="button"
              class="btn btn-secondary btn--sm"
              disabled={isBusy}
              onclick={() => (showRotationPanel = false)}
            >
              Annuler
            </button>
            <button
              type="button"
              class="btn btn-success btn--sm"
              disabled={isBusy || !newMysqlPassword || !newRootPassword}
              onclick={handleRotatePasswords}
            >
              <Icon name="check" size={14} />
              <span>{busy ? "Mise à jour…" : "Appliquer les nouveaux mots de passe"}</span>
            </button>
          </div>
        </div>
      {/if}
    </section>
  {/if}
{/if}

<!-- Barre flottante contextuelle : n'apparaît que si des réglages ont été modifiés -->
{#if isDirty && !showRotationPanel}
  <div class="save-bar" role="region" aria-label="Enregistrement des réglages">
    <span class="save-bar__status">
      <span class="status-dot status-dot--busy"></span>
      <span>Modifications en attente</span>
    </span>

    <div class="actions-row">
      <button
        type="button"
        class="btn btn-secondary btn--sm"
        disabled={isBusy}
        onclick={revertDraft}
      >
        Annuler
      </button>
      {#if stackRunning}
        <button
          type="button"
          class="btn btn-secondary btn--sm"
          disabled={isBusy}
          onclick={() => handleSave(false)}
        >
          Enregistrer uniquement
        </button>
      {/if}
      <button
        type="button"
        class="btn btn-primary btn--sm"
        disabled={isBusy}
        onclick={() => handleSave(true)}
      >
        <Icon name="check" size={14} />
        <span>
          {busy
            ? "Application…"
            : stackRunning
              ? "Enregistrer et appliquer"
              : "Enregistrer"}
        </span>
      </button>
    </div>
  </div>
{/if}
