import { SyncController } from "milu-deer-native";

export type SyncMode = "twoWay" | "uploadOnly" | "downloadOnly";
export type NavTab = "task" | "log" | "setting";

export interface NasAccountDto {
  id: number;
  nasId: string;
  uid: number;
  nasName: string;
  address: string;
  host: string;
  port: number;
  useHttps: boolean;
  username: string;
  connType: string;
  fnId: string | null;
  fnosVersion: string;
  osEdition: string;
  syncAppInstalled: boolean;
  connected: boolean;
  createdAt: number;
  updatedAt: number;
}

export interface NasServerProbeDto {
  address: string;
  host: string;
  port: number;
  useHttps: boolean;
  connType: string;
  reachable: boolean;
  syncAppInstalled: boolean;
  fnId: string | null;
  osEdition: string | null;
  syncServerVersion: string | null;
  message: string;
}

export interface DiscoveredDeviceDto {
  host: string;
  port: number;
  fnId: string | null;
  hostName: string;
  syncAppInstalled: boolean;
  latencyMs: number;
}

export interface RemoteDirEntryDto {
  name: string;
  path: string;
  isDir: boolean;
  size: number;
  mtime: number;
  volume: number;
  isTeam: boolean;
}

export interface LocalDirItemDto {
  name: string;
  path: string;
  isDir: boolean;
  size: number;
}

export interface FilterRuleDto {
  ignoreDotfiles: boolean;
  enableIgnoreExt: boolean;
  ignoreExtensions: string[];
  enableSizeLower: boolean;
  sizeLowerBound: number;
  enableSizeUpper: boolean;
  sizeUpperBound: number;
}

export interface SyncTaskDto {
  id: number;
  nasAccId: number;
  name: string;
  address: string;
  connType: string;
  mode: SyncMode;
  nasPath: string;
  pcPath: string;
  status: number;
  openCloud: boolean;
  openMirror: boolean;
  filterRule: FilterRuleDto;
  selectivePaths: string[];
  totalItems: number;
  syncedItems: number;
  errorItems: number;
  uploadSpeedBps: number;
  downloadSpeedBps: number;
  lastSyncAt: number | null;
  lastError: string | null;
  createdAt: number;
  updatedAt: number;
}

export interface SyncLogEntryDto {
  id: number;
  taskId: number;
  taskName: string;
  isDir: boolean;
  name: string;
  path: string;
  syncFolder: string;
  actionCode: number;
  actionLabel: string;
  status: number;
  fileSize: number;
  failedCode: number;
  failedText: string | null;
  createdAt: number;
}

export interface AppSettingsDto {
  autoStart: boolean;
  autoUpdate: boolean;
  language: string;
  darkMode: boolean;
  logSaveDay: number;
  logSaveSize: number;
  globalUploadSpeedLimit: number;
  globalDownloadSpeedLimit: number;
}

export interface DashboardSummaryDto {
  totalTasks: number;
  syncingTasks: number;
  pausedTasks: number;
  completedTasks: number;
  errorTasks: number;
  connectedAccounts: number;
  totalUploadBps: number;
  totalDownloadBps: number;
  globalStatus: string;
}

export interface EnvPrefillDto {
  url: string;
  username: string;
  password: string;
}

export interface BootstrapDto {
  accounts: NasAccountDto[];
  tasks: SyncTaskDto[];
  recentLogs: SyncLogEntryDto[];
  settings: AppSettingsDto;
  summary: DashboardSummaryDto;
  envPrefill: EnvPrefillDto | null;
  appVersion: string;
  updateCheckEnabled?: boolean;
}

export interface SyncCycleReportDto {
  taskId: number;
  localFilesScanned: number;
  remoteFilesScanned: number;
  uploadedCount: number;
  downloadedCount: number;
  deletedLocalCount?: number;
  deletedRemoteCount?: number;
  conflictCount?: number;
  dirsCreated: number;
  skippedFiltered: number;
  errorCount: number;
  bytesUploaded?: number;
  bytesDownloaded?: number;
  summary: string;
}

export interface CreateTaskPayload {
  nasAccId: number;
  name: string;
  mode: SyncMode;
  nasPath: string;
  pcPath: string;
  openCloud: boolean;
  openMirror: boolean;
  filterRule: FilterRuleDto;
  selectivePaths: string[];
}

export interface UpdateTaskPayload {
  taskId: number;
  name: string;
  mode: SyncMode;
  nasPath: string;
  pcPath: string;
  openCloud: boolean;
  openMirror: boolean;
  filterRule: FilterRuleDto;
  selectivePaths: string[];
}

export interface LogQueryPayload {
  taskId?: number | null;
  status?: number | null;
  searchQuery?: string;
  days?: number | null;
  limit?: number;
}

export interface GatewayResult<T> {
  ok: boolean;
  data?: T;
  error?: string;
}

/**
 * UI-side port abstracting the native Rust `SyncController` bridge.
 */
export interface SyncGateway {
  getBootstrap(): GatewayResult<BootstrapDto>;
  probeServer(address: string, preferHttps: boolean): GatewayResult<NasServerProbeDto>;
  connectNas(
    address: string,
    username: string,
    password: string,
    preferHttps: boolean,
  ): GatewayResult<NasAccountDto>;
  deleteAccount(accountId: number): GatewayResult<{ deleted: number }>;
  discoverLanDevices(): GatewayResult<DiscoveredDeviceDto[]>;
  listRemoteDirs(
    accountId: number,
    path: string,
    isTeam: boolean,
  ): GatewayResult<RemoteDirEntryDto[]>;
  createRemoteDir(accountId: number, path: string): GatewayResult<{ path: string }>;
  listLocalDirs(path: string): GatewayResult<LocalDirItemDto[]>;
  pickLocalFolder(initialPath: string): GatewayResult<{ path: string | null }>;
  createTask(payload: CreateTaskPayload): GatewayResult<SyncTaskDto>;
  updateTask(payload: UpdateTaskPayload): GatewayResult<SyncTaskDto>;
  pauseTask(taskId: number): GatewayResult<SyncTaskDto>;
  resumeTask(taskId: number): GatewayResult<SyncTaskDto>;
  setOpenCloud(taskId: number, openCloud: boolean): GatewayResult<SyncTaskDto>;
  deleteTask(taskId: number): GatewayResult<{ deleted: number }>;
  runSyncNow(taskId: number): GatewayResult<SyncCycleReportDto>;
  queryLogs(filter: LogQueryPayload): GatewayResult<SyncLogEntryDto[]>;
  clearLogs(): GatewayResult<{ cleared: boolean }>;
  exportLogs(): GatewayResult<{ path: string }>;
  updateSettings(settings: AppSettingsDto): GatewayResult<AppSettingsDto>;
}

function parseEnvelope<T>(raw: string): GatewayResult<T> {
  try {
    const parsed = JSON.parse(raw) as GatewayResult<T>;
    return parsed;
  } catch (err) {
    return { ok: false, error: `解析原生响应失败: ${String(err)}` };
  }
}

export function createNativeSyncGateway(): SyncGateway {
  const ctrl = new SyncController();

  return {
    getBootstrap: () => parseEnvelope<BootstrapDto>(ctrl.getBootstrapJson()),
    probeServer: (address, preferHttps) =>
      parseEnvelope<NasServerProbeDto>(ctrl.probeServerJson(address, preferHttps)),
    connectNas: (address, username, password, preferHttps) =>
      parseEnvelope<NasAccountDto>(
        ctrl.connectNasJson(address, username, password, preferHttps),
      ),
    deleteAccount: (accountId) =>
      parseEnvelope<{ deleted: number }>(ctrl.deleteAccountJson(accountId)),
    discoverLanDevices: () =>
      parseEnvelope<DiscoveredDeviceDto[]>(ctrl.discoverLanDevicesJson()),
    listRemoteDirs: (accountId, path, isTeam) =>
      parseEnvelope<RemoteDirEntryDto[]>(
        ctrl.listRemoteDirsJson(accountId, path, isTeam),
      ),
    createRemoteDir: (accountId, path) =>
      parseEnvelope<{ path: string }>(ctrl.createRemoteDirJson(accountId, path)),
    listLocalDirs: (path) =>
      parseEnvelope<LocalDirItemDto[]>(ctrl.listLocalDirsJson(path)),
    pickLocalFolder: (initialPath) =>
      parseEnvelope<{ path: string | null }>(ctrl.pickLocalFolderJson(initialPath)),
    createTask: (payload) =>
      parseEnvelope<SyncTaskDto>(ctrl.createTaskJson(JSON.stringify(payload))),
    updateTask: (payload) =>
      parseEnvelope<SyncTaskDto>(ctrl.updateTaskJson(JSON.stringify(payload))),
    pauseTask: (taskId) => parseEnvelope<SyncTaskDto>(ctrl.pauseTaskJson(taskId)),
    resumeTask: (taskId) => parseEnvelope<SyncTaskDto>(ctrl.resumeTaskJson(taskId)),
    setOpenCloud: (taskId, openCloud) =>
      parseEnvelope<SyncTaskDto>(ctrl.setOpenCloudJson(taskId, openCloud)),
    deleteTask: (taskId) =>
      parseEnvelope<{ deleted: number }>(ctrl.deleteTaskJson(taskId)),
    runSyncNow: (taskId) =>
      parseEnvelope<SyncCycleReportDto>(ctrl.runSyncNowJson(taskId)),
    queryLogs: (filter) =>
      parseEnvelope<SyncLogEntryDto[]>(ctrl.queryLogsJson(JSON.stringify(filter))),
    clearLogs: () => parseEnvelope<{ cleared: boolean }>(ctrl.clearLogsJson()),
    exportLogs: () => parseEnvelope<{ path: string }>(ctrl.exportLogsJson()),
    updateSettings: (settings) =>
      parseEnvelope<AppSettingsDto>(ctrl.updateSettingsJson(JSON.stringify(settings))),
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
