import {
  SyncController,
  type AppSettingsDto,
  type BootstrapDto,
  type CreateTaskPayloadDto,
  type DashboardSummaryDto,
  type DiscoveredDeviceDto,
  type EnvPrefillDto,
  type FilterRuleDto,
  type LocalDirItemDto,
  type LogQueryPayloadDto,
  type NasAccountDto,
  type NasServerProbeDto,
  type RemoteDirEntryDto,
  type StatePushDto,
  type SyncLogEntryDto,
  type SyncModeDto,
  type SyncTaskDto,
  type SyncTriggerResultDto,
  type UpdateTaskPayloadDto,
} from "milu-deer-native";

export type SyncMode = SyncModeDto;
export type NavTab = "task" | "log" | "setting";

export type {
  AppSettingsDto,
  BootstrapDto,
  CreateTaskPayloadDto as CreateTaskPayload,
  DashboardSummaryDto,
  DiscoveredDeviceDto,
  EnvPrefillDto,
  FilterRuleDto,
  LocalDirItemDto,
  LogQueryPayloadDto as LogQueryPayload,
  NasAccountDto,
  NasServerProbeDto,
  RemoteDirEntryDto,
  StatePushDto,
  SyncLogEntryDto,
  SyncTaskDto,
  SyncTriggerResultDto,
  UpdateTaskPayloadDto as UpdateTaskPayload,
};

export interface GatewayResult<T> {
  ok: boolean;
  data?: T;
  error?: string;
}

/**
 * UI-side port abstracting the async native Rust `SyncController` bridge.
 */
export interface SyncGateway {
  getBootstrap(): Promise<GatewayResult<BootstrapDto>>;
  probeServer(
    address: string,
    preferHttps: boolean,
  ): Promise<GatewayResult<NasServerProbeDto>>;
  connectNas(
    address: string,
    username: string,
    password: string,
    preferHttps: boolean,
  ): Promise<GatewayResult<NasAccountDto>>;
  deleteAccount(accountId: number): Promise<GatewayResult<{ deleted: number }>>;
  discoverLanDevices(): Promise<GatewayResult<DiscoveredDeviceDto[]>>;
  listRemoteDirs(
    accountId: number,
    path: string,
    isTeam: boolean,
  ): Promise<GatewayResult<RemoteDirEntryDto[]>>;
  createRemoteDir(
    accountId: number,
    path: string,
  ): Promise<GatewayResult<{ path: string }>>;
  listLocalDirs(path: string): Promise<GatewayResult<LocalDirItemDto[]>>;
  pickLocalFolder(
    initialPath: string,
  ): Promise<GatewayResult<{ path: string | null }>>;
  createTask(payload: CreateTaskPayloadDto): Promise<GatewayResult<SyncTaskDto>>;
  updateTask(payload: UpdateTaskPayloadDto): Promise<GatewayResult<SyncTaskDto>>;
  pauseTask(taskId: number): Promise<GatewayResult<SyncTaskDto>>;
  resumeTask(taskId: number): Promise<GatewayResult<SyncTaskDto>>;
  setOpenCloud(
    taskId: number,
    openCloud: boolean,
  ): Promise<GatewayResult<SyncTaskDto>>;
  deleteTask(taskId: number): Promise<GatewayResult<{ deleted: number }>>;
  runSyncNow(taskId: number): Promise<GatewayResult<SyncTriggerResultDto>>;
  queryLogs(filter: LogQueryPayloadDto): Promise<GatewayResult<SyncLogEntryDto[]>>;
  clearLogs(): Promise<GatewayResult<{ cleared: boolean }>>;
  exportLogs(): Promise<GatewayResult<{ path: string }>>;
  updateSettings(settings: AppSettingsDto): Promise<GatewayResult<AppSettingsDto>>;
  subscribeState(listener: (snapshot: StatePushDto) => void): () => void;
  dispose?(): void;
}

async function wrapNative<T>(promise: Promise<T>): Promise<GatewayResult<T>> {
  try {
    const data = await promise;
    return { ok: true, data };
  } catch (err) {
    const message =
      err instanceof Error ? err.message : String(err ?? "未知原生错误");
    return { ok: false, error: message };
  }
}

export function createNativeSyncGateway(): SyncGateway {
  const ctrl = new SyncController();

  return {
    getBootstrap: () => wrapNative(ctrl.getBootstrap()),
    probeServer: (address, preferHttps) =>
      wrapNative(ctrl.probeServer(address, preferHttps)),
    connectNas: (address, username, password, preferHttps) =>
      wrapNative(ctrl.connectNas(address, username, password, preferHttps)),
    deleteAccount: (accountId) =>
      wrapNative(ctrl.deleteAccount(accountId).then((deleted) => ({ deleted }))),
    discoverLanDevices: () => wrapNative(ctrl.discoverLanDevices()),
    listRemoteDirs: (accountId, path, isTeam) =>
      wrapNative(ctrl.listRemoteDirs(accountId, path, isTeam)),
    createRemoteDir: (accountId, path) =>
      wrapNative(ctrl.createRemoteDir(accountId, path).then((p) => ({ path: p }))),
    listLocalDirs: (path) => wrapNative(ctrl.listLocalDirs(path)),
    pickLocalFolder: (initialPath) =>
      wrapNative(
        ctrl.pickLocalFolder(initialPath).then((path) => ({ path })),
      ),
    createTask: (payload) => wrapNative(ctrl.createTask(payload)),
    updateTask: (payload) => wrapNative(ctrl.updateTask(payload)),
    pauseTask: (taskId) => wrapNative(ctrl.pauseTask(taskId)),
    resumeTask: (taskId) => wrapNative(ctrl.resumeTask(taskId)),
    setOpenCloud: (taskId, openCloud) =>
      wrapNative(ctrl.setOpenCloud(taskId, openCloud)),
    deleteTask: (taskId) =>
      wrapNative(ctrl.deleteTask(taskId).then((deleted) => ({ deleted }))),
    runSyncNow: (taskId) => wrapNative(ctrl.runSyncNow(taskId)),
    queryLogs: (filter) => wrapNative(ctrl.queryLogs(filter)),
    clearLogs: () =>
      wrapNative(ctrl.clearLogs().then((cleared) => ({ cleared }))),
    exportLogs: () =>
      wrapNative(ctrl.exportLogs().then((path) => ({ path }))),
    updateSettings: (settings) => wrapNative(ctrl.updateSettings(settings)),
    subscribeState: (listener) => {
      let stopped = false;
      let stopFn: (() => void) | null = null;
      void ctrl
        .onStateChange(listener)
        .then((stop) => {
          if (stopped) {
            stop();
          } else {
            stopFn = stop;
          }
        })
        .catch(() => {
          // Ignore subscription errors if controller was disposed during startup.
        });
      return () => {
        stopped = true;
        stopFn?.();
        stopFn = null;
      };
    },
    dispose: () => ctrl.dispose(),
  };
}

export function defaultFilterRule(): FilterRuleDto {
  return {
    ignoreDotfiles: true,
    enableIgnoreExt: true,
    ignoreExtensions: ["lnk", "pst", "swp"],
    enableSizeLower: false,
    sizeLowerBound: 10 * 1024,
    enableSizeUpper: false,
    sizeUpperBound: 10 * 1024 * 1024 * 1024,
  };
}
