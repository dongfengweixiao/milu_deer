import { cleanup, mount, signal, View } from "nsh";
import { Window } from "nsh/desktop";
import { Toaster } from "nsh-longbridge";
import {
  defaultFilterRule,
  type BootstrapDto,
  type SyncGateway,
  type SyncTaskDto,
} from "../../../adapters/syncGateway";
import { createSyncStore } from "../../state/createSyncStore";
import { ConnectNasModal } from "../ConnectNasModal";

const DUMMY_TASK: SyncTaskDto = {
  id: 1,
  nasAccId: 1,
  name: "Dummy",
  address: "192.168.10.10:5667",
  connType: "ip",
  mode: "twoWay",
  nasPath: "/vol1/1000/Dummy",
  pcPath: "C:\\Sync\\Dummy",
  status: 4,
  openCloud: true,
  openMirror: false,
  filterRule: defaultFilterRule(),
  selectivePaths: [],
  totalItems: 0,
  syncedItems: 0,
  errorItems: 0,
  uploadSpeedBps: 0,
  downloadSpeedBps: 0,
  lastSyncAt: null,
  lastError: null,
  createdAt: 1000,
  updatedAt: 1000,
};

function ConnectNasHarnessApp() {
  const connected = signal(false);

  const bootstrap: BootstrapDto = {
    accounts: [],
    tasks: [],
    summary: {
      totalTasks: 0,
      syncingTasks: 0,
      pausedTasks: 0,
      completedTasks: 0,
      errorTasks: 0,
      connectedAccounts: 0,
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

  const gateway: SyncGateway = {
    getBootstrap: async () => ({ ok: true, data: bootstrap }),
    subscribeState: () => () => {},
    probeServer: async (address, preferHttps) => {
      if (address.includes("unreachable")) {
        return {
          ok: true,
          data: {
            address,
            reachable: false,
            host: address,
            port: preferHttps ? 5667 : 5666,
            useHttps: preferHttps,
            connType: "ip",
            fnId: null,
            osEdition: null,
            syncAppInstalled: false,
            message: "unreachable",
          },
        };
      }
      if (address.includes("nosync")) {
        return {
          ok: true,
          data: {
            address,
            reachable: true,
            host: "192.168.10.22",
            port: 5667,
            useHttps: true,
            connType: "ip",
            fnId: null,
            osEdition: "fnOS",
            syncAppInstalled: false,
            message: "sync app missing",
          },
        };
      }
      return {
        ok: true,
        data: {
          address,
          reachable: true,
          host: "192.168.10.10",
          port: 5667,
          useHttps: true,
          connType: "ip",
          fnId: "demo-nas",
          osEdition: "fnOS",
          syncAppInstalled: true,
          message: "ok",
        },
      };
    },
    connectNas: async (_addr, username, password) => {
      if (password !== "secret123") {
        return { ok: false, error: "用户名或密码错误" };
      }
      connected.set(true);
      return {
        ok: true,
        data: {
          id: 1,
          nasId: "nas-1",
          nasName: "DemoNAS",
          address: "192.168.10.10:5667",
          connType: "ip",
          host: "192.168.10.10",
          port: 5667,
          useHttps: true,
          username,
          uid: 1000,
          fnId: "demo-nas",
          fnosVersion: "0.9.10",
          osEdition: "fnOS",
          syncAppInstalled: true,
          connected: true,
          createdAt: 1000,
          updatedAt: 1000,
        },
      };
    },
    deleteAccount: async () => ({ ok: true, data: { deleted: 1 } }),
    discoverLanDevices: async () => ({
      ok: true,
      data: [
        {
          hostName: "LivingRoomNAS",
          host: "192.168.10.88",
          port: 5667,
          fnId: "living-nas",
          syncAppInstalled: true,
          latencyMs: 5,
        },
      ],
    }),
    listRemoteDirs: async () => ({ ok: true, data: [] }),
    createRemoteDir: async (_a, path) => ({ ok: true, data: { path } }),
    listLocalDirs: async () => ({ ok: true, data: [] }),
    pickLocalFolder: async () => ({ ok: true, data: { path: null } }),
    createTask: async () => ({ ok: true, data: DUMMY_TASK }),
    updateTask: async () => ({ ok: true, data: DUMMY_TASK }),
    pauseTask: async () => ({ ok: true, data: DUMMY_TASK }),
    resumeTask: async () => ({ ok: true, data: DUMMY_TASK }),
    setOpenCloud: async () => ({ ok: true, data: DUMMY_TASK }),
    deleteTask: async () => ({ ok: true, data: { deleted: 1 } }),
    runSyncNow: async () => ({
      ok: true,
      data: {
        taskId: 1,
        taskName: "Dummy",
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
  queueMicrotask(() => {
    store.openConnectModal();
  });

  return (
    <View class="flex-1 bg-background">
      {store.connectModalOpen() ? <ConnectNasModal store={store} /> : null}
      <Toaster />
      <View
        testID="connect-harness-telemetry"
        accessibilityLabel={`connected=${connected()},open=${store.connectModalOpen()}`}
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
    title="ConnectNas Harness"
    defaultSize={{ width: 960, height: 660 }}
  >
    {ConnectNasHarnessApp}
  </Window>
));
