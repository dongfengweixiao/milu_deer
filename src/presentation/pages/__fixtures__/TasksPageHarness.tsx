import { host, mount, View } from "nsh";
import { Window } from "nsh/desktop";
import {
  defaultFilterRule,
  type AppSettingsDto,
  type BootstrapDto,
  type DashboardSummaryDto,
  type NasAccountDto,
  type SyncGateway,
  type SyncTaskDto,
} from "../../../adapters/syncGateway";
import { ConnectNasModal } from "../../components/ConnectNasModal";
import { createSyncStore } from "../../state/createSyncStore";
import { TasksPage } from "../TasksPage";

function makeAccount(id: number, nasId: string, nasName: string, hostIp: string): NasAccountDto {
  return {
    id,
    nasId,
    uid: 1000,
    nasName,
    address: `${hostIp}:5667`,
    host: hostIp,
    port: 5667,
    useHttps: false,
    username: "admin",
    connType: "ip",
    fnId: null,
    fnosVersion: "0.9.0",
    osEdition: "fnOS",
    syncAppInstalled: true,
    connected: true,
    createdAt: 1700000000000,
    updatedAt: 1700000000000,
  };
}

function makeTask(id: number, nasAccId: number, name: string, status = 4): SyncTaskDto {
  return {
    id,
    nasAccId,
    name,
    address: nasAccId === 1 ? "192.168.10.10:5667" : "192.168.10.20:5667",
    connType: "ip",
    mode: "twoWay",
    nasPath: `/vol1/1000/${name}`,
    pcPath: `C:\\Sync\\${name}`,
    status,
    openCloud: false,
    openMirror: false,
    filterRule: defaultFilterRule(),
    selectivePaths: [],
    totalItems: 10,
    syncedItems: 10,
    errorItems: 0,
    uploadSpeedBps: 0,
    downloadSpeedBps: 0,
    lastSyncAt: 1700000000000,
    lastError: null,
    createdAt: 1700000000000,
    updatedAt: 1700000000000,
  };
}

function computeSummary(accounts: NasAccountDto[], tasks: SyncTaskDto[]): DashboardSummaryDto {
  let syncingTasks = 0;
  let pausedTasks = 0;
  let completedTasks = 0;
  let errorTasks = 0;
  for (const t of tasks) {
    if (t.status === 1 || t.status === 2) syncingTasks += 1;
    else if (t.status === 3) pausedTasks += 1;
    else if (t.status === 4 || t.status === 8) completedTasks += 1;
    else errorTasks += 1;
  }
  return {
    totalTasks: tasks.length,
    syncingTasks,
    pausedTasks,
    completedTasks,
    errorTasks,
    connectedAccounts: accounts.length,
    totalUploadBps: 0,
    totalDownloadBps: 0,
    globalStatus: tasks.length === 0 ? "no_task" : syncingTasks > 0 ? "syncing" : "idle",
  };
}

function createHarnessGateway(): {
  gateway: SyncGateway;
  setTaskStatus: (taskId: number, status: number) => void;
  addTask: (id: number, nasAccId: number, name: string) => void;
  removeTask: (taskId: number) => void;
  renameAccount: (accountId: number, nasName: string) => void;
} {
  let accounts: NasAccountDto[] = [
    makeAccount(1, "nas-alpha", "AlphaNAS", "192.168.10.10"),
    makeAccount(2, "nas-beta", "BetaNAS", "192.168.10.20"),
  ];
  let tasks: SyncTaskDto[] = [
    makeTask(1, 1, "Alpha-Task-1"),
    makeTask(2, 1, "Alpha-Task-2"),
    makeTask(3, 1, "Alpha-Task-3"),
    makeTask(4, 1, "Alpha-Task-4"),
    makeTask(5, 1, "Alpha-Task-5"),
    makeTask(6, 2, "Beta-Task-6"),
    makeTask(7, 2, "Beta-Task-7"),
    makeTask(8, 2, "Beta-Task-8"),
    makeTask(9, 2, "Beta-Task-9"),
    makeTask(10, 2, "Beta-Task-10"),
  ];
  let settings: AppSettingsDto = {
    autoStart: false,
    autoUpdate: false,
    language: "zh-CN",
    darkMode: true,
    logSaveDay: 360,
    logSaveSize: 1_000_000,
    globalUploadSpeedLimit: -1,
    globalDownloadSpeedLimit: -1,
  };

  // Clone via JSON round-trip on every call to faithfully mirror native JSON bridge behavior.
  const snapshot = (): BootstrapDto =>
    JSON.parse(
      JSON.stringify({
        accounts,
        tasks,
        recentLogs: [],
        settings,
        summary: computeSummary(accounts, tasks),
        envPrefill: null,
        appVersion: "0.1.0",
      }),
    ) as BootstrapDto;

  const gateway: SyncGateway = {
    getBootstrap: () => ({ ok: true, data: snapshot() }),
    probeServer: () => ({ ok: false, error: "not implemented" }),
    connectNas: (_address, username, password, _preferHttps) => {
      if (password !== "new-pass-2026") {
        return { ok: false, error: "密码错误" };
      }
      const matched = accounts.find((a) => a.username === username);
      if (!matched) {
        return { ok: false, error: "账号不匹配" };
      }
      matched.connected = true;
      matched.updatedAt += 1000;
      for (const t of tasks) {
        if (t.nasAccId === matched.id && t.status === 9) {
          t.status = 4;
          t.updatedAt += 1000;
        }
      }
      return { ok: true, data: JSON.parse(JSON.stringify(matched)) as NasAccountDto };
    },
    deleteAccount: (accountId) => {
      accounts = accounts.filter((a) => a.id !== accountId);
      tasks = tasks.filter((t) => t.nasAccId !== accountId);
      return { ok: true, data: { deleted: accountId } };
    },
    discoverLanDevices: () => ({ ok: true, data: [] }),
    listRemoteDirs: () => ({ ok: true, data: [] }),
    createRemoteDir: () => ({ ok: false, error: "not implemented" }),
    listLocalDirs: () => ({ ok: true, data: [] }),
    pickLocalFolder: () => ({ ok: true, data: { path: null } }),
    createTask: () => ({ ok: false, error: "not implemented" }),
    updateTask: () => ({ ok: false, error: "not implemented" }),
    pauseTask: (taskId) => {
      const target = tasks.find((t) => t.id === taskId);
      if (!target) return { ok: false, error: "not found" };
      target.status = 3;
      return { ok: true, data: JSON.parse(JSON.stringify(target)) as SyncTaskDto };
    },
    resumeTask: (taskId) => {
      const target = tasks.find((t) => t.id === taskId);
      if (!target) return { ok: false, error: "not found" };
      target.status = 4;
      return { ok: true, data: JSON.parse(JSON.stringify(target)) as SyncTaskDto };
    },
    setOpenCloud: (taskId, openCloud) => {
      const target = tasks.find((t) => t.id === taskId);
      if (!target) return { ok: false, error: "not found" };
      target.openCloud = openCloud;
      return { ok: true, data: JSON.parse(JSON.stringify(target)) as SyncTaskDto };
    },
    deleteTask: (taskId) => {
      tasks = tasks.filter((t) => t.id !== taskId);
      return { ok: true, data: { deleted: taskId } };
    },
    runSyncNow: (taskId) => ({
      ok: true,
      data: {
        taskId,
        localFilesScanned: 1,
        remoteFilesScanned: 1,
        uploadedCount: 0,
        downloadedCount: 0,
        dirsCreated: 0,
        skippedFiltered: 0,
        errorCount: 0,
        summary: "同步完成",
      },
    }),
    queryLogs: () => ({ ok: true, data: [] }),
    clearLogs: () => ({ ok: true, data: { cleared: true } }),
    exportLogs: () => ({ ok: false, error: "not implemented" }),
    updateSettings: (next) => {
      settings = { ...next };
      return { ok: true, data: { ...settings } };
    },
  };

  return {
    gateway,
    setTaskStatus: (taskId, status) => {
      const target = tasks.find((t) => t.id === taskId);
      if (target) {
        target.status = status;
        target.updatedAt += 1000;
      }
    },
    addTask: (id, nasAccId, name) => {
      tasks = [...tasks, makeTask(id, nasAccId, name)];
    },
    removeTask: (taskId) => {
      tasks = tasks.filter((t) => t.id !== taskId);
    },
    renameAccount: (accountId, nasName) => {
      const target = accounts.find((a) => a.id === accountId);
      if (target) {
        target.nasName = nasName;
        target.updatedAt += 1000;
      }
    },
  };
}

function TasksPageHarnessApp() {
  const harness = createHarnessGateway();
  const store = createSyncStore(harness.gateway);

  host.on<{ taskId: number; status: number }>("setTaskStatus", (data) => {
    harness.setTaskStatus(data.taskId, data.status);
  });
  host.on<{ id: number; nasAccId: number; name: string }>("addTask", (data) => {
    harness.addTask(data.id, data.nasAccId, data.name);
  });
  host.on<{ taskId: number }>("removeTask", (data) => {
    harness.removeTask(data.taskId);
  });
  host.on<{ accountId: number; nasName: string }>("renameAccount", (data) => {
    harness.renameAccount(data.accountId, data.nasName);
  });

  return (
    <View style={{ flex: 1, backgroundColor: "#171A1F" }}>
      <TasksPage store={store} />
      {store.connectModalOpen() ? <ConnectNasModal store={store} /> : null}
    </View>
  );
}

mount(() => (
  <Window
    id="main"
    title="TasksPage Harness"
    defaultSize={{ width: 960, height: 660 }}
  >
    {TasksPageHarnessApp}
  </Window>
));
