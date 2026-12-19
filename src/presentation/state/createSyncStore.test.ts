import { expect, test } from "nsh/test";
import {
  defaultFilterRule,
  type BootstrapDto,
  type NasAccountDto,
  type StatePushDto,
  type SyncGateway,
  type SyncTaskDto,
} from "../../adapters/syncGateway";
import { createSyncStore } from "./createSyncStore";
import { isSameTask, reconcileById } from "./reconcile";

function makeAccount(): NasAccountDto {
  return {
    id: 1,
    nasId: "nas-1",
    nasName: "TestNAS",
    address: "192.168.10.10:5667",
    connType: "ip",
    host: "192.168.10.10",
    port: 5667,
    useHttps: true,
    username: "admin",
    uid: 1000,
    fnId: null,
    fnosVersion: "0.9.10",
    osEdition: "fnOS",
    syncAppInstalled: true,
    connected: true,
    createdAt: 1000,
    updatedAt: 1000,
  };
}

function makeTask(id: number, status = 4): SyncTaskDto {
  return {
    id,
    nasAccId: 1,
    name: `Task-${id}`,
    address: "192.168.10.10:5667",
    connType: "ip",
    mode: "twoWay",
    nasPath: `/vol1/1000/Task-${id}`,
    pcPath: `C:\\Sync\\Task-${id}`,
    status,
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
}

function makeBootstrap(tasks: SyncTaskDto[]): BootstrapDto {
  return {
    accounts: [makeAccount()],
    tasks,
    summary: {
      totalTasks: tasks.length,
      syncingTasks: tasks.filter((t) => t.status === 2).length,
      pausedTasks: tasks.filter((t) => t.status === 3).length,
      completedTasks: tasks.filter((t) => t.status === 4).length,
      errorTasks: tasks.filter((t) => t.status === 5 || t.status === 9).length,
      connectedAccounts: 1,
      totalUploadBps: 0,
      totalDownloadBps: 0,
      globalStatus: tasks.length === 0 ? "idle" : "completed",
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
}

function makeStubGateway(overrides: Partial<SyncGateway>): SyncGateway {
  const fallbackTask = makeTask(1, 4);
  return {
    getBootstrap: async () => ({ ok: true, data: makeBootstrap([fallbackTask]) }),
    subscribeState: () => () => {},
    probeServer: async () => ({ ok: false, error: "unused" }),
    connectNas: async () => ({ ok: false, error: "unused" }),
    deleteAccount: async () => ({ ok: true, data: { deleted: 1 } }),
    discoverLanDevices: async () => ({ ok: true, data: [] }),
    listRemoteDirs: async () => ({ ok: true, data: [] }),
    createRemoteDir: async (_accId, path) => ({ ok: true, data: { path } }),
    listLocalDirs: async () => ({ ok: true, data: [] }),
    pickLocalFolder: async () => ({ ok: true, data: { path: null } }),
    createTask: async () => ({ ok: true, data: fallbackTask }),
    updateTask: async () => ({ ok: true, data: fallbackTask }),
    pauseTask: async () => ({ ok: true, data: { ...fallbackTask, status: 3 } }),
    resumeTask: async () => ({ ok: true, data: { ...fallbackTask, status: 4 } }),
    setOpenCloud: async () => ({ ok: true, data: fallbackTask }),
    deleteTask: async () => ({ ok: true, data: { deleted: 1 } }),
    runSyncNow: async () => ({
      ok: true,
      data: {
        taskId: 1,
        taskName: "Task-1",
        queued: true,
        status: 2,
        message: "queued",
      },
    }),
    queryLogs: async () => ({ ok: true, data: [] }),
    clearLogs: async () => ({ ok: true, data: { cleared: true } }),
    exportLogs: async () => ({ ok: true, data: { path: "C:\\logs.txt" } }),
    updateSettings: async (s) => ({ ok: true, data: s }),
    ...overrides,
  };
}

test("createSyncStore ignores stale in-flight bootstrap after deleteAccount bumps sessionEpoch", async () => {
  let resolveSlowBootstrap:
    | ((val: { ok: true; data: BootstrapDto }) => void)
    | null = null;
  let bootstrapCalls = 0;

  const gateway = makeStubGateway({
    getBootstrap: async () => {
      bootstrapCalls += 1;
      if (bootstrapCalls === 1) {
        return { ok: true, data: makeBootstrap([makeTask(1)]) };
      }
      if (bootstrapCalls === 2) {
        return await new Promise((resolve) => {
          resolveSlowBootstrap = resolve;
        });
      }
      return { ok: true, data: { ...makeBootstrap([]), accounts: [] } };
    },
  });

  const store = createSyncStore(gateway);
  await Promise.resolve();
  await Promise.resolve();
  expect(store.accounts()).toHaveLength(1);
  expect(store.tasks()).toHaveLength(1);

  const slowRefresh = store.refreshBootstrap();
  await store.deleteAccount(1);
  expect(store.accounts()).toHaveLength(0);
  expect(store.tasks()).toHaveLength(0);

  resolveSlowBootstrap!({ ok: true, data: makeBootstrap([makeTask(1)]) });
  await slowRefresh;

  expect(store.accounts()).toHaveLength(0);
  expect(store.tasks()).toHaveLength(0);

  store.dispose();
});

test("createSyncStore enforces monotonic push revisions and unsubscribes on dispose", async () => {
  let pushListener: ((payload: StatePushDto) => void) | null = null;
  let unsubscribed = false;

  const gateway = makeStubGateway({
    subscribeState: (listener) => {
      pushListener = listener;
      return () => {
        unsubscribed = true;
      };
    },
  });

  const store = createSyncStore(gateway);
  await Promise.resolve();
  await Promise.resolve();
  expect(pushListener).not.toBeNull();

  pushListener!({
    revision: 5,
    accounts: [makeAccount()],
    tasks: [makeTask(1, 2)],
    summary: makeBootstrap([makeTask(1, 2)]).summary,
    logsChanged: false,
  });
  expect(store.tasks()[0].status).toBe(2);

  pushListener!({
    revision: 3,
    accounts: [makeAccount()],
    tasks: [makeTask(1, 9)],
    summary: makeBootstrap([makeTask(1, 9)]).summary,
    logsChanged: false,
  });
  expect(store.tasks()[0].status).toBe(2);

  store.dispose();
  expect(unsubscribed).toBe(true);
});

test("reconcileById handles empty arrays, reordering, and removals cleanly", () => {
  const empty: SyncTaskDto[] = [];
  expect(reconcileById(empty, [], isSameTask)).toBe(empty);

  const a = makeTask(1, 4);
  const b = makeTask(2, 4);
  const initial = [a, b];

  const reordered = reconcileById(
    initial,
    [makeTask(2, 4), makeTask(1, 4)],
    isSameTask,
  );
  expect(reordered).not.toBe(initial);
  expect(reordered[0]).toBe(b);
  expect(reordered[1]).toBe(a);

  const removed = reconcileById(initial, [makeTask(1, 4)], isSameTask);
  expect(removed).toHaveLength(1);
  expect(removed[0]).toBe(a);
});
