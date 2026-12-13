import { batch, signal, untracked, type Accessor } from "nsh";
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
  toggleDarkMode(): void;
}

const DEFAULT_SETTINGS: AppSettingsDto = {
  autoStart: false,
  autoUpdate: false,
  language: "zh-CN",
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
        showToast("info", "请先连接一台飞牛 NAS 设备");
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
        showToast("error", res.error || "服务器检测失败");
        return null;
      }
      probeResult.set(res.data);
      showToast(
        res.data.reachable && res.data.syncAppInstalled ? "success" : "info",
        res.data.message,
      );
      return res.data;
    },

    connectNas: (address, username, password, preferHttps) => {
      const isRelogin = reloginAccount() !== null;
      busy.set(true);
      const res = gateway.connectNas(address, username, password, preferHttps);
      busy.set(false);
      if (!res.ok || !res.data) {
        showToast("error", res.error || "连接 NAS 失败");
        return false;
      }
      refreshBootstrap();
      connectModalOpen.set(false);
      reloginAccount.set(null);
      if (isRelogin) {
        showToast(
          "success",
          `重新登录授权成功：${res.data.nasName} (${res.data.username})`,
        );
        return true;
      }
      showToast("success", `登录授权成功：${res.data.nasName} (${res.data.username})`);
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
        showToast("error", res.error || "删除设备失败");
        return;
      }
      refreshBootstrap();
      showToast("success", "已删除 NAS 设备及关联任务");
    },

    discoverLanDevices: () => {
      busy.set(true);
      const res = gateway.discoverLanDevices();
      busy.set(false);
      if (!res.ok || !res.data) {
        showToast("error", res.error || "局域网扫描失败");
        return;
      }
      discoveredDevices.set(res.data);
      showToast(
        "info",
        res.data.length > 0
          ? `发现 ${res.data.length} 台局域网飞牛设备`
          : "未发现局域网内飞牛设备，可直接输入 IP 连接",
      );
    },

    listRemoteDirs: (accountId, path, isTeam) => {
      const res = gateway.listRemoteDirs(accountId, path, isTeam);
      if (!res.ok || !res.data) {
        showToast("error", res.error || "读取 NAS 目录失败");
        return [];
      }
      return res.data;
    },

    createRemoteDir: (accountId, path) => {
      const res = gateway.createRemoteDir(accountId, path);
      if (!res.ok) {
        showToast("error", res.error || "新建 NAS 目录失败");
        return false;
      }
      showToast("success", `已在 NAS 上创建目录 ${path}`);
      return true;
    },

    listLocalDirs: (path) => {
      const res = gateway.listLocalDirs(path);
      if (!res.ok || !res.data) {
        showToast("error", res.error || "读取本地目录失败");
        return [];
      }
      return res.data;
    },

    pickLocalFolder: (initialPath = "") => {
      const res = gateway.pickLocalFolder(initialPath);
      if (!res.ok) {
        showToast("error", res.error || "打开本机文件夹选择器失败");
        return null;
      }
      return res.data?.path ?? null;
    },

    createTask: (payload) => {
      const res = gateway.createTask(payload);
      if (!res.ok) {
        showToast("error", res.error || "创建同步任务失败");
        return false;
      }
      refreshBootstrap();
      taskWizardOpen.set(false);
      showToast("success", `已创建同步任务「${payload.name}」`);
      return true;
    },

    updateTask: (payload) => {
      const res = gateway.updateTask(payload);
      if (!res.ok) {
        showToast("error", res.error || "更新任务失败");
        return false;
      }
      refreshBootstrap();
      taskWizardOpen.set(false);
      editingTask.set(null);
      showToast("success", `已保存任务「${payload.name}」设置`);
      return true;
    },

    pauseTask: (taskId) => {
      const res = gateway.pauseTask(taskId);
      if (!res.ok) {
        showToast("error", res.error || "暂停任务失败");
        return;
      }
      refreshBootstrap();
      showToast("info", "同步任务已暂停");
    },

    resumeTask: (taskId) => {
      const res = gateway.resumeTask(taskId);
      if (!res.ok) {
        showToast("error", res.error || "继续任务失败");
        return;
      }
      refreshBootstrap();
      showToast("success", "同步任务已恢复");
    },

    toggleOpenCloud: (taskId, openCloud) => {
      const res = gateway.setOpenCloud(taskId, openCloud);
      if (!res.ok) {
        showToast("error", res.error || "更新按需同步状态失败");
        return;
      }
      refreshBootstrap();
      showToast("success", openCloud ? "已开启按需同步" : "已关闭按需同步");
    },

    deleteTask: (taskId) => {
      const res = gateway.deleteTask(taskId);
      if (!res.ok) {
        showToast("error", res.error || "删除任务失败");
        return;
      }
      refreshBootstrap();
      showToast("success", "已删除同步任务（已同步文件已保留）");
    },

    runSyncNow: (taskId) => {
      busy.set(true);
      const res = gateway.runSyncNow(taskId);
      busy.set(false);
      if (!res.ok || !res.data) {
        refreshBootstrap();
        showToast("error", res.error || "执行同步失败");
        return null;
      }
      refreshBootstrap();
      showToast("success", res.data.summary);
      return res.data;
    },

    queryLogs: (filter) => {
      const res = gateway.queryLogs(filter);
      if (!res.ok || !res.data) {
        showToast("error", res.error || "查询日志失败");
        return;
      }
      logs.set(res.data);
    },

    clearLogs: () => {
      const res = gateway.clearLogs();
      if (!res.ok) {
        showToast("error", res.error || "清除日志失败");
        return;
      }
      logs.set([]);
      showToast("success", "已清空所有同步日志");
    },

    exportLogs: () => {
      const res = gateway.exportLogs();
      if (!res.ok || !res.data) {
        showToast("error", res.error || "导出日志失败");
        return;
      }
      showToast("success", `已导出日志至 ${res.data.path}`);
    },

    updateSettings: (next) => {
      const res = gateway.updateSettings(next);
      if (!res.ok || !res.data) {
        showToast("error", res.error || "保存设置失败");
        return false;
      }
      settings.set(res.data);
      darkMode.set(res.data.darkMode);
      showToast("success", "设置成功");
      return true;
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
