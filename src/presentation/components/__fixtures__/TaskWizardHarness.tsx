import { cleanup, mount, signal, View } from "nsh";
import { Window } from "nsh/desktop";
import { Toaster } from "nsh-longbridge";
import {
  defaultFilterRule,
  type BootstrapDto,
  type CreateTaskPayload,
  type SyncGateway,
  type SyncTaskDto,
} from "../../../adapters/syncGateway";
import { createSyncStore } from "../../state/createSyncStore";
import { TaskWizardModal } from "../TaskWizardModal";

function TaskWizardHarnessApp() {
  const lastCreated = signal<CreateTaskPayload | null>(null);

  const bootstrap: BootstrapDto = {
    accounts: [
      {
        id: 1,
        nasId: "nas-1",
        nasName: "DemoNAS",
        address: "192.168.10.10:5667",
        connType: "ip",
        host: "192.168.10.10",
        port: 5667,
        useHttps: true,
        username: "admin",
        uid: 1000,
        fnId: "demo-nas",
        fnosVersion: "0.9.10",
        osEdition: "fnOS",
        syncAppInstalled: true,
        connected: true,
        createdAt: 1000,
        updatedAt: 1000,
      },
    ],
    tasks: [],
    summary: {
      totalTasks: 0,
      syncingTasks: 0,
      pausedTasks: 0,
      completedTasks: 0,
      errorTasks: 0,
      connectedAccounts: 1,
      totalUploadBps: 0,
      totalDownloadBps: 0,
      globalStatus: "idle",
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
    recentLogs: [],
    envPrefill: null,
    appVersion: "0.1.0",
    updateCheckEnabled: true,
  };

  const makeCreatedTask = (payload: CreateTaskPayload): SyncTaskDto => ({
    id: 99,
    nasAccId: payload.nasAccId,
    name: payload.name,
    address: "192.168.10.10:5667",
    connType: "ip",
    mode: payload.mode,
    nasPath: payload.nasPath,
    pcPath: payload.pcPath,
    status: 4,
    openCloud: payload.openCloud,
    openMirror: payload.openMirror ?? false,
    filterRule: payload.filterRule ?? defaultFilterRule(),
    selectivePaths: payload.selectivePaths ?? [],
    totalItems: 0,
    syncedItems: 0,
    errorItems: 0,
    uploadSpeedBps: 0,
    downloadSpeedBps: 0,
    lastSyncAt: null,
    lastError: null,
    createdAt: 1000,
    updatedAt: 1000,
  });

  const fallbackTask = makeCreatedTask({
    nasAccId: 1,
    name: "Fallback",
    mode: "twoWay",
    nasPath: "/vol1/1000",
    pcPath: "C:\\Sync",
    openCloud: true,
  });

  const gateway: SyncGateway = {
    getBootstrap: async () => ({ ok: true, data: bootstrap }),
    subscribeState: () => () => {},
    probeServer: async () => ({ ok: false, error: "unused" }),
    connectNas: async () => ({ ok: false, error: "unused" }),
    deleteAccount: async () => ({ ok: true, data: { deleted: 1 } }),
    discoverLanDevices: async () => ({ ok: true, data: [] }),
    listRemoteDirs: async () => ({
      ok: true,
      data: [
        {
          name: "WorkDocs",
          path: "/vol1/1000/WorkDocs",
          isDir: true,
          size: 0,
          mtime: 1000,
          volume: 1,
          isTeam: false,
        },
      ],
    }),
    createRemoteDir: async (_a, path) => ({ ok: true, data: { path } }),
    listLocalDirs: async () => ({ ok: true, data: [] }),
    pickLocalFolder: async () => ({
      ok: true,
      data: { path: "C:\\Sync\\WorkDocs" },
    }),
    createTask: async (payload) => {
      lastCreated.set(payload);
      return { ok: true, data: makeCreatedTask(payload) };
    },
    updateTask: async () => ({ ok: true, data: fallbackTask }),
    pauseTask: async () => ({ ok: true, data: fallbackTask }),
    resumeTask: async () => ({ ok: true, data: fallbackTask }),
    setOpenCloud: async () => ({ ok: true, data: fallbackTask }),
    deleteTask: async () => ({ ok: true, data: { deleted: 1 } }),
    runSyncNow: async () => ({
      ok: true,
      data: {
        taskId: 99,
        taskName: "WorkBackup",
        queued: true,
        status: 2,
        message: "queued",
      },
    }),
    queryLogs: async () => ({ ok: true, data: [] }),
    clearLogs: async () => ({ ok: true, data: { cleared: true } }),
    exportLogs: async () => ({ ok: true, data: { path: "C:\\logs.txt" } }),
    updateSettings: async (s) => ({ ok: true, data: s }),
  };

  const store = createSyncStore(gateway);
  cleanup(() => store.dispose());
  void store.refreshBootstrap().then(() => {
    store.openCreateTaskWizard();
  });

  const summaryLabel = () => {
    const c = lastCreated();
    if (!c) return "created=none";
    const rule = c.filterRule ?? defaultFilterRule();
    return `created=${c.name}|mode=${c.mode}|pc=${c.pcPath}|nas=${c.nasPath}|dot=${rule.ignoreDotfiles}|ext=${rule.ignoreExtensions.join(",")}`;
  };

  return (
    <View class="flex-1 bg-background">
      {store.taskWizardOpen() ? <TaskWizardModal store={store} /> : null}
      <Toaster />
      <View
        testID="wizard-harness-telemetry"
        accessibilityLabel={summaryLabel()}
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
    title="TaskWizard Harness"
    defaultSize={{ width: 960, height: 660 }}
  >
    {TaskWizardHarnessApp}
  </Window>
));
