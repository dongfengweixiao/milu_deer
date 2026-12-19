import {
  batch,
  computed,
  setColorScheme,
  signal,
  untracked,
  type Accessor,
} from "nsh";
import { dismissToast, toast as pushToast } from "nsh-longbridge";
import {
  applyLanguagePreference,
  normalizeLanguageSetting,
  t,
  type LanguageSetting,
} from "../i18n";
import type {
  AppSettingsDto,
  BootstrapDto,
  CreateTaskPayload,
  DashboardSummaryDto,
  DiscoveredDeviceDto,
  EnvPrefillDto,
  LocalDirItemDto,
  LogQueryPayload,
  NasAccountDto,
  NasServerProbeDto,
  NavTab,
  RemoteDirEntryDto,
  StatePushDto,
  SyncGateway,
  SyncLogEntryDto,
  SyncTaskDto,
  SyncTriggerResultDto,
  UpdateTaskPayload,
} from "../../adapters/syncGateway";
import {
  isSameAccount,
  isSameEnvPrefill,
  isSameLog,
  isSameSettings,
  isSameSummary,
  isSameTask,
  reconcileById,
} from "./reconcile";

export interface ToastMessage {
  kind: "info" | "success" | "error";
  text: string;
}

export interface SyncStore {
  readonly activeTab: Accessor<NavTab>;
  readonly accounts: Accessor<NasAccountDto[]>;
  readonly selectedAccountId: Accessor<number | null>;
  readonly tasks: Accessor<SyncTaskDto[]>;
  readonly logs: Accessor<SyncLogEntryDto[]>;
  readonly settings: Accessor<AppSettingsDto>;
  readonly summary: Accessor<DashboardSummaryDto>;
  readonly envPrefill: Accessor<EnvPrefillDto | null>;
  readonly appVersion: Accessor<string>;
  readonly updateCheckEnabled: Accessor<boolean>;
  readonly darkMode: Accessor<boolean>;
  readonly hydrated: Accessor<boolean>;
  readonly hydrating: Accessor<boolean>;
  readonly probing: Accessor<boolean>;
  readonly connecting: Accessor<boolean>;
  readonly discovering: Accessor<boolean>;
  readonly syncingTaskId: Accessor<number | null>;
  readonly busy: Accessor<boolean>;
  readonly toast: Accessor<ToastMessage | null>;

  // Modals & drawers
  readonly connectModalOpen: Accessor<boolean>;
  readonly reloginAccount: Accessor<NasAccountDto | null>;
  readonly taskWizardOpen: Accessor<boolean>;
  readonly wizardSkipDeviceStep: Accessor<boolean>;
  readonly wizardInitialAccountId: Accessor<number | null>;
  readonly editingTask: Accessor<SyncTaskDto | null>;
  readonly discoveredDevices: Accessor<DiscoveredDeviceDto[]>;
  readonly probeResult: Accessor<NasServerProbeDto | null>;

  // Navigation & UI
  setActiveTab(tab: NavTab): void;
  openLogsForTask(taskId: number): void;
  setSelectedAccountId(id: number | null): void;
  openConnectModal(): void;
  openReloginModal(account: NasAccountDto): void;
  closeConnectModal(): void;
  openCreateTaskWizard(opts?: {
    skipDeviceStep?: boolean;
    initialAccountId?: number;
  }): void;
  openEditTaskWizard(task: SyncTaskDto): void;
  closeTaskWizard(): void;
  showToast(kind: ToastMessage["kind"], text: string): void;
  clearToast(): void;
  dispose(): void;

  // Async domain actions
  refreshBootstrap(): Promise<void>;
  probeServer(
    address: string,
    preferHttps: boolean,
  ): Promise<NasServerProbeDto | null>;
  connectNas(
    address: string,
    username: string,
    password: string,
    preferHttps: boolean,
  ): Promise<boolean>;
  deleteAccount(accountId: number): Promise<void>;
  discoverLanDevices(): Promise<void>;
  listRemoteDirs(
    accountId: number,
    path: string,
    isTeam: boolean,
  ): Promise<RemoteDirEntryDto[]>;
  createRemoteDir(accountId: number, path: string): Promise<boolean>;
  listLocalDirs(path: string): Promise<LocalDirItemDto[]>;
  pickLocalFolder(initialPath?: string): Promise<string | null>;
  createTask(payload: CreateTaskPayload): Promise<boolean>;
  updateTask(payload: UpdateTaskPayload): Promise<boolean>;
  pauseTask(taskId: number): Promise<void>;
  resumeTask(taskId: number): Promise<void>;
  toggleOpenCloud(taskId: number, openCloud: boolean): Promise<void>;
  deleteTask(taskId: number): Promise<void>;
  runSyncNow(taskId: number): Promise<SyncTriggerResultDto | null>;
  queryLogs(filter: LogQueryPayload): Promise<void>;
  clearLogs(): Promise<void>;
  exportLogs(): Promise<void>;
  updateSettings(next: AppSettingsDto): Promise<boolean>;
  setLanguage(language: LanguageSetting): Promise<void>;
  toggleDarkMode(): Promise<void>;
}

const DEFAULT_SETTINGS: AppSettingsDto = {
  autoStart: false,
  autoUpdate: false,
  language: "system",
  darkMode: true,
  logSaveDay: 360,
  logSaveSize: 1_000_000,
  globalUploadSpeedLimit: -1,
  globalDownloadSpeedLimit: -1,
};

const DEFAULT_SUMMARY: DashboardSummaryDto = {
  totalTasks: 0,
  syncingTasks: 0,
  pausedTasks: 0,
  completedTasks: 0,
  errorTasks: 0,
  connectedAccounts: 0,
  totalUploadBps: 0,
  totalDownloadBps: 0,
  globalStatus: "no_task",
};

export function createSyncStore(gateway: SyncGateway): SyncStore {
  const activeTab = signal<NavTab>("task");
  const accounts = signal<NasAccountDto[]>([]);
  const selectedAccountId = signal<number | null>(null);
  const tasks = signal<SyncTaskDto[]>([]);
  const logs = signal<SyncLogEntryDto[]>([]);
  const settings = signal<AppSettingsDto>(DEFAULT_SETTINGS);
  const summary = signal<DashboardSummaryDto>(DEFAULT_SUMMARY);
  const envPrefill = signal<EnvPrefillDto | null>(null);
  const appVersion = signal<string>("0.1.0");
  const updateCheckEnabled = signal<boolean>(true);
  const darkMode = signal<boolean>(true);

  const hydrated = signal<boolean>(false);
  const hydrating = signal<boolean>(false);
  const probing = signal<boolean>(false);
  const connecting = signal<boolean>(false);
  const discovering = signal<boolean>(false);
  const syncingTaskId = signal<number | null>(null);
  const busy = computed(
    () =>
      probing() ||
      connecting() ||
      discovering() ||
      syncingTaskId() !== null,
  );
  const toast = signal<ToastMessage | null>(null);

  const connectModalOpen = signal<boolean>(false);
  const reloginAccount = signal<NasAccountDto | null>(null);
  const taskWizardOpen = signal<boolean>(false);
  const wizardSkipDeviceStep = signal<boolean>(false);
  const wizardInitialAccountId = signal<number | null>(null);
  const editingTask = signal<SyncTaskDto | null>(null);
  const discoveredDevices = signal<DiscoveredDeviceDto[]>([]);
  const probeResult = signal<NasServerProbeDto | null>(null);

  let disposed = false;
  let sessionEpoch = 0;
  let lastPushRevision = 0;
  let logQuerySeq = 0;
  let toastSeq = 0;
  let toastTimer: ReturnType<typeof setTimeout> | null = null;

  const showToast = (kind: ToastMessage["kind"], text: string) => {
    if (disposed) return;
    toastSeq += 1;
    const seq = toastSeq;
    if (toastTimer !== null) {
      clearTimeout(toastTimer);
      toastTimer = null;
    }
    toast.set({ kind, text });
    void pushToast(text, {
      id: "milu-toast",
      kind,
      duration: 3800,
      testID: "toast-banner",
    });
    toastTimer = setTimeout(() => {
      if (!disposed && toastSeq === seq) {
        toast.set(null);
        toastTimer = null;
      }
    }, 3800);
  };

  const applyBootstrapData = (d: BootstrapDto, includeMeta: boolean) => {
    if (disposed) return;
    untracked(() => {
      batch(() => {
        const nextAccounts = reconcileById(accounts(), d.accounts, isSameAccount);
        if (nextAccounts !== accounts()) {
          accounts.set(nextAccounts);
        }

        const nextTasks = reconcileById(tasks(), d.tasks, isSameTask);
        if (nextTasks !== tasks()) {
          tasks.set(nextTasks);
        }

        if (!isSameSummary(summary(), d.summary)) {
          summary.set(d.summary);
        }

        if (includeMeta || activeTab() !== "log") {
          const nextLogs = reconcileById(logs(), d.recentLogs, isSameLog);
          if (nextLogs !== logs()) {
            logs.set(nextLogs);
          }
        }

        if (includeMeta) {
          if (!isSameSettings(settings(), d.settings)) {
            settings.set(d.settings);
          }
          applyLanguagePreference(d.settings.language);
          if (darkMode() !== d.settings.darkMode) {
            darkMode.set(d.settings.darkMode);
          }
          setColorScheme(d.settings.darkMode ? "dark" : "light");
          const incomingPrefill = d.envPrefill ?? null;
          if (!isSameEnvPrefill(envPrefill(), incomingPrefill)) {
            envPrefill.set(incomingPrefill);
          }
          const nextVersion = d.appVersion || "0.1.0";
          if (appVersion() !== nextVersion) {
            appVersion.set(nextVersion);
          }
          const nextUpdateCheckEnabled = d.updateCheckEnabled ?? true;
          if (updateCheckEnabled() !== nextUpdateCheckEnabled) {
            updateCheckEnabled.set(nextUpdateCheckEnabled);
          }

          const curSel = selectedAccountId();
          if (curSel !== null && !d.accounts.some((a) => a.id === curSel)) {
            selectedAccountId.set(null);
          }
          if (!hydrated()) {
            hydrated.set(true);
          }
        }
      });
    });
  };

  const refreshBootstrap = async () => {
    const epoch = sessionEpoch;
    hydrating.set(true);
    try {
      const res = await gateway.getBootstrap();
      if (disposed || epoch !== sessionEpoch) return;
      if (!res.ok || !res.data) {
        if (res.error) showToast("error", res.error);
        return;
      }
      applyBootstrapData(res.data, true);
    } finally {
      if (!disposed) {
        hydrating.set(false);
      }
    }
  };

  const queryLogs = async (filter: LogQueryPayload) => {
    const seq = ++logQuerySeq;
    const epoch = sessionEpoch;
    const res = await gateway.queryLogs(filter);
    if (disposed || seq !== logQuerySeq || epoch !== sessionEpoch) return;
    if (!res.ok || !res.data) {
      showToast("error", res.error || t("toast.queryLogsFailed"));
      return;
    }
    logs.set(res.data);
  };

  const applyStatePush = (push: StatePushDto) => {
    if (disposed || push.revision <= lastPushRevision) return;
    lastPushRevision = push.revision;
    untracked(() => {
      batch(() => {
        const nextAccounts = reconcileById(accounts(), push.accounts, isSameAccount);
        if (nextAccounts !== accounts()) {
          accounts.set(nextAccounts);
        }

        const nextTasks = reconcileById(tasks(), push.tasks, isSameTask);
        if (nextTasks !== tasks()) {
          tasks.set(nextTasks);
        }

        if (!isSameSummary(summary(), push.summary)) {
          summary.set(push.summary);
        }

        const curSel = selectedAccountId();
        if (curSel !== null && !push.accounts.some((a) => a.id === curSel)) {
          selectedAccountId.set(null);
        }
      });
    });

    if (push.logsChanged && activeTab() === "log") {
      void queryLogs({ limit: 200 });
    }
  };

  // Subscribe to Rust-pushed state updates (zero idle polling) and hydrate once on startup.
  const unsubscribeState = gateway.subscribeState(applyStatePush);
  void refreshBootstrap();

  const dispose = () => {
    disposed = true;
    unsubscribeState();
    if (toastTimer !== null) {
      clearTimeout(toastTimer);
      toastTimer = null;
    }
    gateway.dispose?.();
  };

  return {
    activeTab,
    accounts,
    selectedAccountId,
    tasks,
    logs,
    settings,
    summary,
    envPrefill,
    appVersion,
    updateCheckEnabled,
    darkMode,
    hydrated,
    hydrating,
    probing,
    connecting,
    discovering,
    syncingTaskId,
    busy,
    toast,

    connectModalOpen,
    reloginAccount,
    taskWizardOpen,
    wizardSkipDeviceStep,
    wizardInitialAccountId,
    editingTask,
    discoveredDevices,
    probeResult,

    setActiveTab: (tab) => {
      activeTab.set(tab);
      if (tab === "log") {
        void queryLogs({ limit: 200 });
      }
    },
    openLogsForTask: (taskId) => {
      activeTab.set("log");
      void queryLogs({ taskId, limit: 200 });
    },
    setSelectedAccountId: (id) => selectedAccountId.set(id),
    openConnectModal: () => {
      probeResult.set(null);
      reloginAccount.set(null);
      connectModalOpen.set(true);
    },
    openReloginModal: (account) => {
      probeResult.set(null);
      reloginAccount.set(account);
      connectModalOpen.set(true);
    },
    closeConnectModal: () => {
      connectModalOpen.set(false);
      reloginAccount.set(null);
    },
    openCreateTaskWizard: (opts) => {
      if (accounts().length === 0) {
        showToast("info", t("toast.connectNasFirst"));
        connectModalOpen.set(true);
        return;
      }
      editingTask.set(null);
      wizardSkipDeviceStep.set(Boolean(opts?.skipDeviceStep));
      wizardInitialAccountId.set(
        opts?.initialAccountId ?? accounts()[0]?.id ?? null,
      );
      taskWizardOpen.set(true);
    },
    openEditTaskWizard: (task) => {
      editingTask.set(task);
      wizardSkipDeviceStep.set(true);
      wizardInitialAccountId.set(task.nasAccId);
      taskWizardOpen.set(true);
    },
    closeTaskWizard: () => {
      taskWizardOpen.set(false);
      editingTask.set(null);
      wizardSkipDeviceStep.set(false);
    },
    showToast,
    clearToast: () => {
      if (toastTimer !== null) {
        clearTimeout(toastTimer);
        toastTimer = null;
      }
      toast.set(null);
      dismissToast("milu-toast");
    },
    dispose,

    refreshBootstrap,

    probeServer: async (address, preferHttps) => {
      probing.set(true);
      try {
        const res = await gateway.probeServer(address, preferHttps);
        if (disposed) return null;
        if (!res.ok || !res.data) {
          showToast("error", res.error || t("toast.probeFailed"));
          return null;
        }
        probeResult.set(res.data);
        const endpoint = `${res.data.host}:${res.data.port}`;
        const probeToast = !res.data.reachable
          ? t("toast.probeUnreachable", { endpoint })
          : res.data.syncAppInstalled
            ? t("toast.probeReady", { endpoint })
            : t("toast.probeMissingApp", { endpoint });
        showToast(
          res.data.reachable && res.data.syncAppInstalled ? "success" : "info",
          probeToast,
        );
        return res.data;
      } finally {
        if (!disposed) probing.set(false);
      }
    },

    connectNas: async (address, username, password, preferHttps) => {
      const isRelogin = reloginAccount() !== null;
      connecting.set(true);
      try {
        const res = await gateway.connectNas(
          address,
          username,
          password,
          preferHttps,
        );
        if (disposed) return false;
        if (!res.ok || !res.data) {
          showToast("error", res.error || t("toast.connectFailed"));
          return false;
        }
        sessionEpoch += 1;
        await refreshBootstrap();
        if (disposed) return false;
        connectModalOpen.set(false);
        reloginAccount.set(null);
        if (isRelogin) {
          showToast(
            "success",
            t("toast.reloginSuccess", {
              nasName: res.data.nasName,
              username: res.data.username,
            }),
          );
          return true;
        }
        showToast(
          "success",
          t("toast.loginSuccess", {
            nasName: res.data.nasName,
            username: res.data.username,
          }),
        );
        // Entering task creation right after login skips Step 1 ("同步设备")
        editingTask.set(null);
        wizardSkipDeviceStep.set(true);
        wizardInitialAccountId.set(res.data.id);
        taskWizardOpen.set(true);
        return true;
      } finally {
        if (!disposed) connecting.set(false);
      }
    },

    deleteAccount: async (accountId) => {
      const res = await gateway.deleteAccount(accountId);
      if (disposed) return;
      if (!res.ok) {
        showToast("error", res.error || t("toast.deleteAccountFailed"));
        return;
      }
      sessionEpoch += 1;
      await refreshBootstrap();
      if (!disposed) {
        showToast("success", t("toast.deleteAccountSuccess"));
      }
    },

    discoverLanDevices: async () => {
      discovering.set(true);
      try {
        const res = await gateway.discoverLanDevices();
        if (disposed) return;
        if (!res.ok || !res.data) {
          showToast("error", res.error || t("toast.discoverFailed"));
          return;
        }
        discoveredDevices.set(res.data);
        showToast(
          "info",
          res.data.length > 0
            ? t("toast.discoverFoundCount", { count: String(res.data.length) })
            : t("toast.discoverNone"),
        );
      } finally {
        if (!disposed) discovering.set(false);
      }
    },

    listRemoteDirs: async (accountId, path, isTeam) => {
      const res = await gateway.listRemoteDirs(accountId, path, isTeam);
      if (disposed) return [];
      if (!res.ok || !res.data) {
        showToast("error", res.error || t("toast.listRemoteFailed"));
        return [];
      }
      return res.data;
    },

    createRemoteDir: async (accountId, path) => {
      const res = await gateway.createRemoteDir(accountId, path);
      if (disposed) return false;
      if (!res.ok) {
        showToast("error", res.error || t("toast.createRemoteDirFailed"));
        return false;
      }
      showToast("success", t("toast.createRemoteDirSuccess", { path }));
      return true;
    },

    listLocalDirs: async (path) => {
      const res = await gateway.listLocalDirs(path);
      if (disposed) return [];
      if (!res.ok || !res.data) {
        showToast("error", res.error || t("toast.listLocalFailed"));
        return [];
      }
      return res.data;
    },

    pickLocalFolder: async (initialPath = "") => {
      const res = await gateway.pickLocalFolder(initialPath);
      if (disposed) return null;
      if (!res.ok) {
        showToast("error", res.error || t("toast.pickLocalFailed"));
        return null;
      }
      return res.data?.path ?? null;
    },

    createTask: async (payload) => {
      const res = await gateway.createTask(payload);
      if (disposed) return false;
      if (!res.ok) {
        showToast("error", res.error || t("toast.createTaskFailed"));
        return false;
      }
      await refreshBootstrap();
      if (disposed) return false;
      taskWizardOpen.set(false);
      showToast("success", t("toast.createTaskSuccess", { name: payload.name }));
      return true;
    },

    updateTask: async (payload) => {
      const res = await gateway.updateTask(payload);
      if (disposed) return false;
      if (!res.ok) {
        showToast("error", res.error || t("toast.updateTaskFailed"));
        return false;
      }
      await refreshBootstrap();
      if (disposed) return false;
      taskWizardOpen.set(false);
      editingTask.set(null);
      showToast("success", t("toast.updateTaskSuccess", { name: payload.name }));
      return true;
    },

    pauseTask: async (taskId) => {
      const res = await gateway.pauseTask(taskId);
      if (disposed) return;
      if (!res.ok) {
        showToast("error", res.error || t("toast.pauseTaskFailed"));
        return;
      }
      await refreshBootstrap();
      if (!disposed) {
        showToast("info", t("toast.pauseTaskSuccess"));
      }
    },

    resumeTask: async (taskId) => {
      const res = await gateway.resumeTask(taskId);
      if (disposed) return;
      if (!res.ok) {
        showToast("error", res.error || t("toast.resumeTaskFailed"));
        return;
      }
      await refreshBootstrap();
      if (!disposed) {
        showToast("success", t("toast.resumeTaskSuccess"));
      }
    },

    toggleOpenCloud: async (taskId, openCloud) => {
      const res = await gateway.setOpenCloud(taskId, openCloud);
      if (disposed) return;
      if (!res.ok) {
        showToast("error", res.error || t("toast.toggleCloudFailed"));
        return;
      }
      await refreshBootstrap();
      if (!disposed) {
        showToast(
          "success",
          openCloud ? t("toast.cloudEnabled") : t("toast.cloudDisabled"),
        );
      }
    },

    deleteTask: async (taskId) => {
      const res = await gateway.deleteTask(taskId);
      if (disposed) return;
      if (!res.ok) {
        showToast("error", res.error || t("toast.deleteTaskFailed"));
        return;
      }
      await refreshBootstrap();
      if (!disposed) {
        showToast("success", t("toast.deleteTaskSuccess"));
      }
    },

    runSyncNow: async (taskId) => {
      syncingTaskId.set(taskId);
      try {
        const res = await gateway.runSyncNow(taskId);
        if (disposed) return null;
        if (!res.ok || !res.data) {
          await refreshBootstrap();
          if (!disposed) {
            showToast("error", res.error || t("toast.syncFailed"));
          }
          return null;
        }
        await refreshBootstrap();
        if (!disposed) {
          showToast("info", t("toast.syncTriggered"));
        }
        return res.data;
      } finally {
        if (!disposed) syncingTaskId.set(null);
      }
    },

    queryLogs,

    clearLogs: async () => {
      const res = await gateway.clearLogs();
      if (disposed) return;
      if (!res.ok) {
        showToast("error", res.error || t("toast.clearLogsFailed"));
        return;
      }
      logs.set([]);
      showToast("success", t("toast.clearLogsSuccess"));
    },

    exportLogs: async () => {
      const res = await gateway.exportLogs();
      if (disposed) return;
      if (!res.ok || !res.data) {
        showToast("error", res.error || t("toast.exportLogsFailed"));
        return;
      }
      showToast(
        "success",
        t("toast.exportLogsSuccess", { path: res.data.path }),
      );
    },

    updateSettings: async (next) => {
      const normalized = {
        ...next,
        language: normalizeLanguageSetting(next.language),
      };
      const res = await gateway.updateSettings(normalized);
      if (disposed) return false;
      if (!res.ok || !res.data) {
        showToast("error", res.error || t("toast.saveSettingsFailed"));
        return false;
      }
      settings.set(res.data);
      darkMode.set(res.data.darkMode);
      setColorScheme(res.data.darkMode ? "dark" : "light");
      applyLanguagePreference(res.data.language);
      showToast("success", t("toast.saveSettingsSuccess"));
      return true;
    },

    setLanguage: async (language) => {
      const normalized = normalizeLanguageSetting(language);
      const cur = settings();
      const next = { ...cur, language: normalized };
      applyLanguagePreference(normalized);
      const res = await gateway.updateSettings(next);
      if (disposed) return;
      if (res.ok && res.data) {
        settings.set(res.data);
        applyLanguagePreference(res.data.language);
      } else {
        settings.set(next);
      }
    },

    toggleDarkMode: async () => {
      const cur = settings();
      const next = { ...cur, darkMode: !cur.darkMode };
      const res = await gateway.updateSettings(next);
      if (disposed) return;
      if (res.ok && res.data) {
        settings.set(res.data);
        darkMode.set(res.data.darkMode);
        setColorScheme(res.data.darkMode ? "dark" : "light");
      } else {
        const flipped = !darkMode();
        darkMode.set(flipped);
        setColorScheme(flipped ? "dark" : "light");
      }
    },
  };
}
