import { batch, signal, untracked, type Accessor } from "nsh";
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
  SyncCycleReportDto,
  SyncGateway,
  SyncLogEntryDto,
  SyncTaskDto,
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
  readonly busy: Accessor<boolean>;
  readonly toast: Accessor<ToastMessage | null>;

  // Modals & drawers
  readonly connectModalOpen: Accessor<boolean>;
  readonly reloginAccount: Accessor<NasAccountDto | null>;
  readonly taskWizardOpen: Accessor<boolean>;
  readonly wizardSkipDeviceStep: Accessor<boolean>;
  readonly wizardInitialAccountId: Accessor<number | null>;
  readonly editingTask: Accessor<SyncTaskDto | null>;
  readonly miniBarOpen: Accessor<boolean>;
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
  toggleMiniBar(): void;
  closeMiniBar(): void;
  showToast(kind: ToastMessage["kind"], text: string): void;
  clearToast(): void;

  // Domain actions
  refreshBootstrap(): void;
  probeServer(address: string, preferHttps: boolean): NasServerProbeDto | null;
  connectNas(
    address: string,
    username: string,
    password: string,
    preferHttps: boolean,
  ): boolean;
  deleteAccount(accountId: number): void;
  discoverLanDevices(): void;
  listRemoteDirs(accountId: number, path: string, isTeam: boolean): RemoteDirEntryDto[];
  createRemoteDir(accountId: number, path: string): boolean;
  listLocalDirs(path: string): LocalDirItemDto[];
  pickLocalFolder(initialPath?: string): string | null;
  createTask(payload: CreateTaskPayload): boolean;
  updateTask(payload: UpdateTaskPayload): boolean;
  pauseTask(taskId: number): void;
  resumeTask(taskId: number): void;
  toggleOpenCloud(taskId: number, openCloud: boolean): void;
  deleteTask(taskId: number): void;
  runSyncNow(taskId: number): SyncCycleReportDto | null;
  queryLogs(filter: LogQueryPayload): void;
  clearLogs(): void;
  exportLogs(): void;
  updateSettings(next: AppSettingsDto): boolean;
  setLanguage(language: LanguageSetting): void;
  toggleDarkMode(): void;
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
  const busy = signal<boolean>(false);
  const toast = signal<ToastMessage | null>(null);

  const connectModalOpen = signal<boolean>(false);
  const reloginAccount = signal<NasAccountDto | null>(null);
  const taskWizardOpen = signal<boolean>(false);
  const wizardSkipDeviceStep = signal<boolean>(false);
  const wizardInitialAccountId = signal<number | null>(null);
  const editingTask = signal<SyncTaskDto | null>(null);
  const miniBarOpen = signal<boolean>(false);
  const discoveredDevices = signal<DiscoveredDeviceDto[]>([]);
  const probeResult = signal<NasServerProbeDto | null>(null);

  let toastSeq = 0;
  const showToast = (kind: ToastMessage["kind"], text: string) => {
    toastSeq += 1;
    const seq = toastSeq;
    toast.set({ kind, text });
    setTimeout(() => {
      if (toastSeq === seq) {
        toast.set(null);
      }
    }, 3800);
  };

  const applyBootstrapData = (d: BootstrapDto, includeMeta: boolean) => {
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
          if (!isSameEnvPrefill(envPrefill(), d.envPrefill)) {
            envPrefill.set(d.envPrefill);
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
        }
      });
    });
  };

  const refreshBootstrap = () => {
    const res = gateway.getBootstrap();
    if (!res.ok || !res.data) {
      if (res.error) showToast("error", res.error);
      return;
    }
    applyBootstrapData(res.data, true);
  };

  // Hydrate immediately on store creation
  refreshBootstrap();

  // Keep task statuses, transfer counts, and logs live-updated as the Rust background
  // sync worker automatically reconciles local and NAS changes.
  const pollBootstrapSilently = () => {
    if (busy()) return;
    const res = gateway.getBootstrap();
    if (!res.ok || !res.data) return;
    applyBootstrapData(res.data, false);
  };
  setInterval(pollBootstrapSilently, 2000);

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
    busy,
    toast,

    connectModalOpen,
    reloginAccount,
    taskWizardOpen,
    wizardSkipDeviceStep,
    wizardInitialAccountId,
    editingTask,
    miniBarOpen,
    discoveredDevices,
    probeResult,

    setActiveTab: (tab) => {
      activeTab.set(tab);
      if (tab === "log") {
        const res = gateway.queryLogs({ limit: 200 });
        if (res.ok && res.data) logs.set(res.data);
      }
    },
    openLogsForTask: (taskId) => {
      activeTab.set("log");
      const res = gateway.queryLogs({ taskId, limit: 200 });
      if (res.ok && res.data) logs.set(res.data);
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
    toggleMiniBar: () => miniBarOpen.set(!miniBarOpen()),
    closeMiniBar: () => miniBarOpen.set(false),
    showToast,
    clearToast: () => toast.set(null),

    refreshBootstrap,

    probeServer: (address, preferHttps) => {
      busy.set(true);
      const res = gateway.probeServer(address, preferHttps);
      busy.set(false);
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
    },

    connectNas: (address, username, password, preferHttps) => {
      const isRelogin = reloginAccount() !== null;
      busy.set(true);
      const res = gateway.connectNas(address, username, password, preferHttps);
      busy.set(false);
      if (!res.ok || !res.data) {
        showToast("error", res.error || t("toast.connectFailed"));
        return false;
      }
      refreshBootstrap();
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
    },

    deleteAccount: (accountId) => {
      const res = gateway.deleteAccount(accountId);
      if (!res.ok) {
        showToast("error", res.error || t("toast.deleteAccountFailed"));
        return;
      }
      refreshBootstrap();
      showToast("success", t("toast.deleteAccountSuccess"));
    },

    discoverLanDevices: () => {
      busy.set(true);
      const res = gateway.discoverLanDevices();
      busy.set(false);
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
    },

    listRemoteDirs: (accountId, path, isTeam) => {
      const res = gateway.listRemoteDirs(accountId, path, isTeam);
      if (!res.ok || !res.data) {
        showToast("error", res.error || t("toast.listRemoteFailed"));
        return [];
      }
      return res.data;
    },

    createRemoteDir: (accountId, path) => {
      const res = gateway.createRemoteDir(accountId, path);
      if (!res.ok) {
        showToast("error", res.error || t("toast.createRemoteDirFailed"));
        return false;
      }
      showToast("success", t("toast.createRemoteDirSuccess", { path }));
      return true;
    },

    listLocalDirs: (path) => {
      const res = gateway.listLocalDirs(path);
      if (!res.ok || !res.data) {
        showToast("error", res.error || t("toast.listLocalFailed"));
        return [];
      }
      return res.data;
    },

    pickLocalFolder: (initialPath = "") => {
      const res = gateway.pickLocalFolder(initialPath);
      if (!res.ok) {
        showToast("error", res.error || t("toast.pickLocalFailed"));
        return null;
      }
      return res.data?.path ?? null;
    },

    createTask: (payload) => {
      const res = gateway.createTask(payload);
      if (!res.ok) {
        showToast("error", res.error || t("toast.createTaskFailed"));
        return false;
      }
      refreshBootstrap();
      taskWizardOpen.set(false);
      showToast("success", t("toast.createTaskSuccess", { name: payload.name }));
      return true;
    },

    updateTask: (payload) => {
      const res = gateway.updateTask(payload);
      if (!res.ok) {
        showToast("error", res.error || t("toast.updateTaskFailed"));
        return false;
      }
      refreshBootstrap();
      taskWizardOpen.set(false);
      editingTask.set(null);
      showToast("success", t("toast.updateTaskSuccess", { name: payload.name }));
      return true;
    },

    pauseTask: (taskId) => {
      const res = gateway.pauseTask(taskId);
      if (!res.ok) {
        showToast("error", res.error || t("toast.pauseTaskFailed"));
        return;
      }
      refreshBootstrap();
      showToast("info", t("toast.pauseTaskSuccess"));
    },

    resumeTask: (taskId) => {
      const res = gateway.resumeTask(taskId);
      if (!res.ok) {
        showToast("error", res.error || t("toast.resumeTaskFailed"));
        return;
      }
      refreshBootstrap();
      showToast("success", t("toast.resumeTaskSuccess"));
    },

    toggleOpenCloud: (taskId, openCloud) => {
      const res = gateway.setOpenCloud(taskId, openCloud);
      if (!res.ok) {
        showToast("error", res.error || t("toast.toggleCloudFailed"));
        return;
      }
      refreshBootstrap();
      showToast(
        "success",
        openCloud ? t("toast.cloudEnabled") : t("toast.cloudDisabled"),
      );
    },

    deleteTask: (taskId) => {
      const res = gateway.deleteTask(taskId);
      if (!res.ok) {
        showToast("error", res.error || t("toast.deleteTaskFailed"));
        return;
      }
      refreshBootstrap();
      showToast("success", t("toast.deleteTaskSuccess"));
    },

    runSyncNow: (taskId) => {
      busy.set(true);
      const res = gateway.runSyncNow(taskId);
      busy.set(false);
      if (!res.ok || !res.data) {
        refreshBootstrap();
        showToast("error", res.error || t("toast.syncFailed"));
        return null;
      }
      refreshBootstrap();
      const report = res.data;
      const hasActivity =
        report.uploadedCount > 0 ||
        report.downloadedCount > 0 ||
        report.errorCount > 0;
      showToast(
        "success",
        hasActivity
          ? t("toast.syncSummary", {
              uploaded: String(report.uploadedCount),
              downloaded: String(report.downloadedCount),
              errors: String(report.errorCount),
            })
          : t("toast.syncSummaryNoChanges"),
      );
      return res.data;
    },

    queryLogs: (filter) => {
      const res = gateway.queryLogs(filter);
      if (!res.ok || !res.data) {
        showToast("error", res.error || t("toast.queryLogsFailed"));
        return;
      }
      logs.set(res.data);
    },

    clearLogs: () => {
      const res = gateway.clearLogs();
      if (!res.ok) {
        showToast("error", res.error || t("toast.clearLogsFailed"));
        return;
      }
      logs.set([]);
      showToast("success", t("toast.clearLogsSuccess"));
    },

    exportLogs: () => {
      const res = gateway.exportLogs();
      if (!res.ok || !res.data) {
        showToast("error", res.error || t("toast.exportLogsFailed"));
        return;
      }
      showToast(
        "success",
        t("toast.exportLogsSuccess", { path: res.data.path }),
      );
    },

    updateSettings: (next) => {
      const normalized = {
        ...next,
        language: normalizeLanguageSetting(next.language),
      };
      const res = gateway.updateSettings(normalized);
      if (!res.ok || !res.data) {
        showToast("error", res.error || t("toast.saveSettingsFailed"));
        return false;
      }
      settings.set(res.data);
      darkMode.set(res.data.darkMode);
      applyLanguagePreference(res.data.language);
      showToast("success", t("toast.saveSettingsSuccess"));
      return true;
    },

    setLanguage: (language) => {
      const normalized = normalizeLanguageSetting(language);
      const cur = settings();
      const next = { ...cur, language: normalized };
      applyLanguagePreference(normalized);
      const res = gateway.updateSettings(next);
      if (res.ok && res.data) {
        settings.set(res.data);
        applyLanguagePreference(res.data.language);
      } else {
        settings.set(next);
      }
    },

    toggleDarkMode: () => {
      const cur = settings();
      const next = { ...cur, darkMode: !cur.darkMode };
      const res = gateway.updateSettings(next);
      if (res.ok && res.data) {
        settings.set(res.data);
        darkMode.set(res.data.darkMode);
      } else {
        darkMode.set(!darkMode());
      }
    },
  };
}
