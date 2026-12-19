import { cleanup, mount, signal, View } from "nsh";
import { Window } from "nsh/desktop";
import { Toaster } from "nsh-longbridge";
import {
  defaultFilterRule,
  type BootstrapDto,
  type SyncGateway,
  type SyncLogEntryDto,
  type SyncTaskDto,
} from "../../../adapters/syncGateway";
import { createSyncStore } from "../../state/createSyncStore";
import { LogsPage } from "../LogsPage";

const INITIAL_LOGS: SyncLogEntryDto[] = [
  {
    id: 1,
    taskId: 10,
    taskName: "Documents",
    name: "report.pdf",
    path: "/vol1/1000/Documents/report.pdf",
    isDir: false,
    fileSize: 204800,
    actionCode: 1,
    actionLabel: "上传",
    status: 1,
    syncFolder: "/vol1/1000/Documents",
    failedCode: 0,
    failedText: null,
    createdAt: 1_750_000_000_000,
  },
  {
    id: 2,
    taskId: 20,
    taskName: "Photos",
    name: "broken.raw",
    path: "/vol1/1000/Photos/broken.raw",
    isDir: false,
    fileSize: 8192000,
    actionCode: 2,
    actionLabel: "下载",
    status: 0,
    syncFolder: "/vol1/1000/Photos",
    failedCode: 500,
    failedText: "checksum mismatch",
    createdAt: 1_750_000_010_000,
  },
];

const SAMPLE_TASKS: SyncTaskDto[] = [
  {
    id: 10,
    nasAccId: 1,
    name: "Documents",
    address: "192.168.10.10:5667",
    connType: "ip",
    mode: "twoWay",
    nasPath: "/vol1/1000/Documents",
    pcPath: "C:\\Sync\\Documents",
    status: 4,
    openCloud: true,
    openMirror: false,
    filterRule: defaultFilterRule(),
    selectivePaths: [],
    totalItems: 1,
    syncedItems: 1,
    errorItems: 0,
    uploadSpeedBps: 0,
    downloadSpeedBps: 0,
    lastSyncAt: null,
    lastError: null,
    createdAt: 1000,
    updatedAt: 1000,
  },
  {
    id: 20,
    nasAccId: 1,
    name: "Photos",
    address: "192.168.10.10:5667",
    connType: "ip",
    mode: "uploadOnly",
    nasPath: "/vol1/1000/Photos",
    pcPath: "C:\\Sync\\Photos",
    status: 4,
    openCloud: false,
    openMirror: false,
    filterRule: defaultFilterRule(),
    selectivePaths: [],
    totalItems: 1,
    syncedItems: 0,
    errorItems: 1,
    uploadSpeedBps: 0,
    downloadSpeedBps: 0,
    lastSyncAt: null,
    lastError: null,
    createdAt: 1000,
    updatedAt: 1000,
  },
];

function LogsPageHarnessApp() {
  let rows = [...INITIAL_LOGS];
  const exportCount = signal(0);
  const clearCount = signal(0);

  const bootstrap: BootstrapDto = {
    accounts: [],
    tasks: SAMPLE_TASKS,
    summary: {
      totalTasks: 2,
      syncingTasks: 0,
      pausedTasks: 0,
      completedTasks: 2,
      errorTasks: 0,
      connectedAccounts: 1,
      totalUploadBps: 0,
      totalDownloadBps: 0,
      globalStatus: "completed",
    },
    settings: {
      autoStart: false,
      autoUpdate: true,
      language: "zh-CN",
      darkMode: true,
      logSaveDay: 360,
      logSaveSize: 1_000_000,
      globalUploadSpeedLimit: -1,
      globalDownloadSpeedLimit: -1,
    },
    recentLogs: rows,
    envPrefill: null,
    appVersion: "0.1.0",
    updateCheckEnabled: true,
  };

  const gateway: SyncGateway = {
    getBootstrap: async () => ({
      ok: true,
      data: { ...bootstrap, recentLogs: [...rows] },
    }),
    subscribeState: () => () => {},
    probeServer: async () => ({ ok: false, error: "unused" }),
    connectNas: async () => ({ ok: false, error: "unused" }),
    deleteAccount: async () => ({ ok: true, data: { deleted: 1 } }),
    discoverLanDevices: async () => ({ ok: true, data: [] }),
    listRemoteDirs: async () => ({ ok: true, data: [] }),
    createRemoteDir: async (_a, path) => ({ ok: true, data: { path } }),
    listLocalDirs: async () => ({ ok: true, data: [] }),
    pickLocalFolder: async () => ({ ok: true, data: { path: null } }),
    createTask: async () => ({ ok: true, data: SAMPLE_TASKS[0] }),
    updateTask: async () => ({ ok: true, data: SAMPLE_TASKS[0] }),
    pauseTask: async () => ({ ok: true, data: SAMPLE_TASKS[0] }),
    resumeTask: async () => ({ ok: true, data: SAMPLE_TASKS[0] }),
    setOpenCloud: async () => ({ ok: true, data: SAMPLE_TASKS[0] }),
    deleteTask: async () => ({ ok: true, data: { deleted: 1 } }),
    runSyncNow: async () => ({
      ok: true,
      data: {
        taskId: 10,
        taskName: "Documents",
        queued: true,
        status: 2,
        message: "queued",
      },
    }),
    queryLogs: async (filter) => {
      const q = (filter.searchQuery ?? "").trim().toLowerCase();
      const filtered = rows.filter((r) => {
        if (
          filter.taskId !== null &&
          filter.taskId !== undefined &&
          r.taskId !== filter.taskId
        ) {
          return false;
        }
        if (
          filter.status !== null &&
          filter.status !== undefined &&
          r.status !== filter.status
        ) {
          return false;
        }
        if (
          q &&
          !r.name.toLowerCase().includes(q) &&
          !r.taskName.toLowerCase().includes(q)
        ) {
          return false;
        }
        return true;
      });
      return { ok: true, data: filtered };
    },
    clearLogs: async () => {
      rows = [];
      clearCount.update((n) => n + 1);
      return { ok: true, data: { cleared: true } };
    },
    exportLogs: async () => {
      exportCount.update((n) => n + 1);
      return { ok: true, data: { path: "C:\\Downloads\\milu-logs.txt" } };
    },
    updateSettings: async (s) => ({ ok: true, data: s }),
  };

  const store = createSyncStore(gateway);
  cleanup(() => store.dispose());

  return (
    <View class="flex-1 bg-background">
      <LogsPage store={store} />
      <Toaster />
      <View
        testID="logs-harness-telemetry"
        accessibilityLabel={`export=${exportCount()},clear=${clearCount()}`}
        style={{
          position: "absolute",
          top: 0,
          left: 0,
          width: 1,
          height: 1,
          opacity: 0,
        }}
      />
    </View>
  );
}

mount(() => (
  <Window
    id="main"
    title="LogsPage Harness"
    defaultSize={{ width: 960, height: 660 }}
  >
    {LogsPageHarnessApp}
  </Window>
));
