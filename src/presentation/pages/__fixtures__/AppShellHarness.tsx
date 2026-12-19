import { host, mount } from "nsh";
import {
  defaultFilterRule,
  type AppSettingsDto,
  type BootstrapDto,
  type NasAccountDto,
  type SyncGateway,
  type SyncTaskDto,
} from "../../../adapters/syncGateway";
import { MiluDeerApp } from "../../MiluDeerApp";

type AppHarnessMode = "empty" | "connected";

function createAppShellHarnessGateway(mode: AppHarnessMode): SyncGateway {
  let accounts: NasAccountDto[] =
    mode === "connected"
      ? [
          {
            id: 1,
            nasId: "nas-demo-1",
            uid: 1000,
            nasName: "DemoNAS",
            address: "192.168.10.10:5667",
            host: "192.168.10.10",
            port: 5667,
            useHttps: true,
            username: "admin",
            connType: "ip",
            fnId: "demo-fnid",
            fnosVersion: "1.2.1202",
            osEdition: "Mainland",
            syncAppInstalled: true,
            connected: true,
            createdAt: 1700000000000,
            updatedAt: 1700000000000,
          },
        ]
      : [];

  let tasks: SyncTaskDto[] =
    mode === "connected"
      ? [
          {
            id: 1,
            nasAccId: 1,
            name: "Documents",
            address: "192.168.10.10:5667",
            connType: "ip",
            mode: "twoWay",
            nasPath: "/vol1/1000/Documents",
            pcPath: "C:\\Sync\\Documents",
            status: 4,
            openCloud: false,
            openMirror: false,
            filterRule: defaultFilterRule(),
            selectivePaths: [],
            totalItems: 12,
            syncedItems: 12,
            errorItems: 0,
            uploadSpeedBps: 0,
            downloadSpeedBps: 0,
            lastSyncAt: 1700000000000,
            lastError: null,
            createdAt: 1700000000000,
            updatedAt: 1700000000000,
          },
        ]
      : [];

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

  const snapshot = (): BootstrapDto =>
    JSON.parse(
      JSON.stringify({
        accounts,
        tasks,
        recentLogs: [],
        settings,
        summary: {
          totalTasks: tasks.length,
          syncingTasks: 0,
          pausedTasks: 0,
          completedTasks: tasks.length,
          errorTasks: 0,
          connectedAccounts: accounts.length,
          totalUploadBps: 0,
          totalDownloadBps: 0,
          globalStatus: tasks.length === 0 ? "no_task" : "idle",
        },
        envPrefill: null,
        appVersion: "0.1.0",
        updateCheckEnabled: true,
      }),
    ) as BootstrapDto;

  return {
    getBootstrap: async () => ({ ok: true, data: snapshot() }),
    probeServer: async () => ({ ok: false, error: "offline test harness" }),
    connectNas: async () => ({ ok: false, error: "offline test harness" }),
    deleteAccount: async (accountId) => {
      accounts = accounts.filter((a) => a.id !== accountId);
      tasks = tasks.filter((t) => t.nasAccId !== accountId);
      return { ok: true, data: { deleted: accountId } };
    },
    discoverLanDevices: async () => ({ ok: true, data: [] }),
    listRemoteDirs: async (_accountId, path, isTeam) => ({
      ok: true,
      data: path
        ? []
        : [
            {
              name: isTeam ? "TeamDocs" : "Documents",
              path: isTeam ? "/vol1/@team/TeamDocs" : "/vol1/1000/Documents",
              isDir: true,
              size: 0,
              mtime: 1700000000,
              volume: 1,
              isTeam,
            },
          ],
    }),
    createRemoteDir: async (_accountId, path) => ({ ok: true, data: { path } }),
    listLocalDirs: async () => ({ ok: true, data: [] }),
    pickLocalFolder: async () => ({ ok: true, data: { path: null } }),
    createTask: async () => ({ ok: false, error: "not implemented" }),
    updateTask: async () => ({ ok: false, error: "not implemented" }),
    pauseTask: async () => ({ ok: false, error: "not implemented" }),
    resumeTask: async () => ({ ok: false, error: "not implemented" }),
    setOpenCloud: async () => ({ ok: false, error: "not implemented" }),
    deleteTask: async (taskId) => {
      tasks = tasks.filter((t) => t.id !== taskId);
      return { ok: true, data: { deleted: taskId } };
    },
    runSyncNow: async (taskId) => ({
      ok: true,
      data: {
        taskId,
        queued: true,
      },
    }),
    queryLogs: async () => ({ ok: true, data: [] }),
    clearLogs: async () => ({ ok: true, data: { cleared: true } }),
    exportLogs: async () => ({ ok: true, data: { path: "/tmp/logs.csv" } }),
    updateSettings: async (next) => {
      settings = { ...next };
      return { ok: true, data: { ...settings } };
    },
    subscribeState: () => () => {},
  };
}

mount(() => {
  const mode: AppHarnessMode =
    host.params?.mode === "connected" ? "connected" : "empty";
  return <MiluDeerApp gateway={createAppShellHarnessGateway(mode)} />;
});
