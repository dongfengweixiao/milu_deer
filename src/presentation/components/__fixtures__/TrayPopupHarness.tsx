import { cleanup, host, mount, signal, View } from "nsh";
import { Application, Window, type WindowRef } from "nsh/desktop";
import {
  defaultFilterRule,
  type AppSettingsDto,
  type BootstrapDto,
  type DashboardSummaryDto,
  type SyncGateway,
  type SyncLogEntryDto,
  type SyncTaskDto,
} from "../../../adapters/syncGateway";
import { createSyncStore } from "../../state/createSyncStore";
import { TrayPopupWindow } from "../TrayPopupWindow";

function computeSummary(tasks: SyncTaskDto[]): DashboardSummaryDto {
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
    connectedAccounts: tasks.length > 0 ? 1 : 0,
    totalUploadBps: 0,
    totalDownloadBps: 0,
    globalStatus:
      tasks.length === 0 ? "no_task" : syncingTasks > 0 ? "syncing" : "idle",
  };
}

function createTrayHarnessGateway() {
  let tasks: SyncTaskDto[] = [];
  let logs: SyncLogEntryDto[] = [];
  const settings: AppSettingsDto = {
    autoStart: false,
    autoUpdate: false,
    language: "zh-CN",
    darkMode: false,
    logSaveDay: 360,
    logSaveSize: 1_000_000,
    globalUploadSpeedLimit: -1,
    globalDownloadSpeedLimit: -1,
  };

  const getBootstrap = (): BootstrapDto => ({
    accounts: [],
    tasks: tasks.map((t) => ({ ...t })),
    recentLogs: logs.map((l) => ({ ...l })),
    settings: { ...settings },
    summary: computeSummary(tasks),
    envPrefill: null,
    appVersion: "0.1.0",
    updateCheckEnabled: true,
  });

  const gateway: SyncGateway = {
    getBootstrap: async () => ({ ok: true, data: getBootstrap() }),
    probeServer: async () => ({ ok: false, error: "unused" }),
    connectNas: async () => ({ ok: false, error: "unused" }),
    deleteAccount: async () => ({ ok: true, data: { deleted: 0 } }),
    discoverLanDevices: async () => ({ ok: true, data: [] }),
    listRemoteDirs: async () => ({ ok: true, data: [] }),
    createRemoteDir: async () => ({ ok: true, data: { path: "" } }),
    listLocalDirs: async () => ({ ok: true, data: [] }),
    pickLocalFolder: async () => ({ ok: true, data: { path: null } }),
    createTask: async () => ({ ok: false, error: "unused" }),
    updateTask: async () => ({ ok: false, error: "unused" }),
    pauseTask: async (id) => {
      tasks = tasks.map((t) => (t.id === id ? { ...t, status: 3 } : t));
      const t = tasks.find((x) => x.id === id)!;
      return { ok: true, data: { ...t } };
    },
    resumeTask: async (id) => {
      tasks = tasks.map((t) => (t.id === id ? { ...t, status: 4 } : t));
      const t = tasks.find((x) => x.id === id)!;
      return { ok: true, data: { ...t } };
    },
    setOpenCloud: async () => ({ ok: false, error: "unused" }),
    deleteTask: async () => ({ ok: true, data: { deleted: 0 } }),
    runSyncNow: async () => ({ ok: false, error: "unused" }),
    queryLogs: async () => ({ ok: true, data: logs.map((l) => ({ ...l })) }),
    clearLogs: async () => ({ ok: true, data: { cleared: true } }),
    exportLogs: async () => ({ ok: true, data: { path: "" } }),
    updateSettings: async (s) => ({ ok: true, data: s }),
    subscribeState: () => () => {},
  };

  return {
    gateway,
    setPopulated() {
      const now = Date.now();
      tasks = [
        {
          id: 1,
          nasAccId: 1,
          name: "双向同步",
          address: "https://192.168.10.156:5667",
          connType: "lan",
          mode: "twoWay",
          nasPath: "vol1/1000/麋鹿测试/双向同步",
          pcPath: "C:\\Users\\dongf\\Documents\\飞牛同步测试\\双向同步",
          status: 4,
          openCloud: false,
          openMirror: false,
          filterRule: defaultFilterRule(),
          selectivePaths: [],
          totalItems: 2,
          syncedItems: 2,
          errorItems: 0,
          uploadSpeedBps: 0,
          downloadSpeedBps: 0,
          lastSyncAt: now,
          lastError: null,
          createdAt: now - 60_000,
          updatedAt: now,
        },
      ];
      logs = [
        {
          id: 101,
          taskId: 1,
          taskName: "双向同步",
          isDir: false,
          name: "milu_deer_icon.png",
          path: "C:\\Users\\dongf\\Documents\\飞牛同步测试\\双向同步\\milu_deer_icon.png",
          syncFolder: "C:\\Users\\dongf\\Documents\\飞牛同步测试\\双向同步",
          actionCode: 1,
          actionLabel: "上传",
          status: 1,
          fileSize: 28412,
          failedCode: 0,
          failedText: null,
          createdAt: now - 5_000,
        },
        {
          id: 102,
          taskId: 1,
          taskName: "双向同步",
          isDir: false,
          name: "tray_icon.svg",
          path: "C:\\Users\\dongf\\Documents\\飞牛同步测试\\双向同步\\tray_icon.svg",
          syncFolder: "C:\\Users\\dongf\\Documents\\飞牛同步测试\\双向同步",
          actionCode: 1,
          actionLabel: "上传",
          status: 1,
          fileSize: 412,
          failedCode: 0,
          failedText: null,
          createdAt: now - 8_000,
        },
      ];
    },
    setEmpty() {
      tasks = [];
      logs = [];
    },
  };
}

function TrayPopupHarness() {
  const harness = createTrayHarnessGateway();
  const store = createSyncStore(harness.gateway);
  cleanup(() => store.dispose());
  const appOpenedCount = signal<number>(0);
  const settingsOpenedCount = signal<number>(0);
  const targetOpen = signal<boolean>(false);
  let targetWinRef: WindowRef | null = null;

  const openTargetWindow = () => {
    appOpenedCount.set(appOpenedCount() + 1);
    targetOpen.set(true);
    const win = targetWinRef ?? Window.get("target-main");
    if (win) {
      win.show();
      win.restore();
      win.focus();
    }
  };

  host.on("setPopulated", () => {
    harness.setPopulated();
    void store.refreshBootstrap();
  });

  host.on("setEmpty", () => {
    harness.setEmpty();
    void store.refreshBootstrap();
  });

  host.on("hideTarget", () => {
    targetOpen.set(false);
    const win = targetWinRef ?? Window.get("target-main");
    win?.hide();
  });

  return (
    <>
      <Window
        id="main"
        title="TrayPopupHarness"
        defaultSize={{ width: 320, height: 420 }}
      >
        {() => (
          <View style={{ flex: 1 }}>
            <TrayPopupWindow
              store={store}
              onOpenSettings={() => {
                store.setActiveTab("setting");
                settingsOpenedCount.set(settingsOpenedCount() + 1);
                openTargetWindow();
              }}
              onOpenApp={openTargetWindow}
              onQuit={() => Application.quit()}
            />
            <View
              testID="harness-telemetry"
              accessibilityLabel={`tab=${store.activeTab()};app=${appOpenedCount()};settings=${settingsOpenedCount()}`}
              style={{ position: "absolute", top: 0, left: 0, width: 1, height: 1, opacity: 0 }}
            />
          </View>
        )}
      </Window>

      <Window
        id="target-main"
        title="TargetMain"
        open={targetOpen()}
        defaultSize={{ width: 320, height: 420 }}
        ref={(node) => {
          targetWinRef = node;
        }}
      >
        {() => <View style={{ flex: 1 }} />}
      </Window>
    </>
  );
}

mount(TrayPopupHarness);
