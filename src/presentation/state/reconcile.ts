import type {
  AppSettingsDto,
  DashboardSummaryDto,
  EnvPrefillDto,
  FilterRuleDto,
  NasAccountDto,
  SyncLogEntryDto,
  SyncTaskDto,
} from "../../adapters/syncGateway";

function sameStringArray(a: readonly string[], b: readonly string[]): boolean {
  if (a === b) return true;
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i += 1) {
    if (a[i] !== b[i]) return false;
  }
  return true;
}

export function isSameFilterRule(a: FilterRuleDto, b: FilterRuleDto): boolean {
  if (a === b) return true;
  return (
    a.ignoreDotfiles === b.ignoreDotfiles &&
    a.enableIgnoreExt === b.enableIgnoreExt &&
    a.enableSizeLower === b.enableSizeLower &&
    a.sizeLowerBound === b.sizeLowerBound &&
    a.enableSizeUpper === b.enableSizeUpper &&
    a.sizeUpperBound === b.sizeUpperBound &&
    sameStringArray(a.ignoreExtensions, b.ignoreExtensions)
  );
}

export function isSameAccount(a: NasAccountDto, b: NasAccountDto): boolean {
  if (a === b) return true;
  return (
    a.id === b.id &&
    a.nasId === b.nasId &&
    a.uid === b.uid &&
    a.nasName === b.nasName &&
    a.address === b.address &&
    a.host === b.host &&
    a.port === b.port &&
    a.useHttps === b.useHttps &&
    a.username === b.username &&
    a.connType === b.connType &&
    a.fnId === b.fnId &&
    a.fnosVersion === b.fnosVersion &&
    a.osEdition === b.osEdition &&
    a.syncAppInstalled === b.syncAppInstalled &&
    a.connected === b.connected &&
    a.createdAt === b.createdAt &&
    a.updatedAt === b.updatedAt
  );
}

export function isSameTask(a: SyncTaskDto, b: SyncTaskDto): boolean {
  if (a === b) return true;
  return (
    a.id === b.id &&
    a.nasAccId === b.nasAccId &&
    a.name === b.name &&
    a.address === b.address &&
    a.connType === b.connType &&
    a.mode === b.mode &&
    a.nasPath === b.nasPath &&
    a.pcPath === b.pcPath &&
    a.status === b.status &&
    a.openCloud === b.openCloud &&
    a.openMirror === b.openMirror &&
    a.totalItems === b.totalItems &&
    a.syncedItems === b.syncedItems &&
    a.errorItems === b.errorItems &&
    a.uploadSpeedBps === b.uploadSpeedBps &&
    a.downloadSpeedBps === b.downloadSpeedBps &&
    a.lastSyncAt === b.lastSyncAt &&
    a.lastError === b.lastError &&
    a.createdAt === b.createdAt &&
    a.updatedAt === b.updatedAt &&
    sameStringArray(a.selectivePaths, b.selectivePaths) &&
    isSameFilterRule(a.filterRule, b.filterRule)
  );
}

export function isSameLog(a: SyncLogEntryDto, b: SyncLogEntryDto): boolean {
  if (a === b) return true;
  return (
    a.id === b.id &&
    a.taskId === b.taskId &&
    a.taskName === b.taskName &&
    a.isDir === b.isDir &&
    a.name === b.name &&
    a.path === b.path &&
    a.syncFolder === b.syncFolder &&
    a.actionCode === b.actionCode &&
    a.actionLabel === b.actionLabel &&
    a.status === b.status &&
    a.fileSize === b.fileSize &&
    a.failedCode === b.failedCode &&
    a.failedText === b.failedText &&
    a.createdAt === b.createdAt
  );
}

export function isSameSummary(
  a: DashboardSummaryDto,
  b: DashboardSummaryDto,
): boolean {
  if (a === b) return true;
  return (
    a.totalTasks === b.totalTasks &&
    a.syncingTasks === b.syncingTasks &&
    a.pausedTasks === b.pausedTasks &&
    a.completedTasks === b.completedTasks &&
    a.errorTasks === b.errorTasks &&
    a.connectedAccounts === b.connectedAccounts &&
    a.totalUploadBps === b.totalUploadBps &&
    a.totalDownloadBps === b.totalDownloadBps &&
    a.globalStatus === b.globalStatus
  );
}

export function isSameSettings(a: AppSettingsDto, b: AppSettingsDto): boolean {
  if (a === b) return true;
  return (
    a.autoStart === b.autoStart &&
    a.autoUpdate === b.autoUpdate &&
    a.language === b.language &&
    a.darkMode === b.darkMode &&
    a.logSaveDay === b.logSaveDay &&
    a.logSaveSize === b.logSaveSize &&
    a.globalUploadSpeedLimit === b.globalUploadSpeedLimit &&
    a.globalDownloadSpeedLimit === b.globalDownloadSpeedLimit
  );
}

export function isSameEnvPrefill(
  a: EnvPrefillDto | null | undefined,
  b: EnvPrefillDto | null | undefined,
): boolean {
  const normA = a ?? null;
  const normB = b ?? null;
  if (normA === normB) return true;
  if (!normA || !normB) return false;
  return (
    normA.url === normB.url &&
    normA.username === normB.username &&
    normA.password === normB.password
  );
}

/**
 * Reconciles an incoming list against the previous snapshot by `id`,
 * preserving exact object references for unchanged items and returning
 * the previous array reference when nothing changed.
 */
export function reconcileById<T extends { id: number }>(
  prev: T[],
  next: T[],
  isEqual: (a: T, b: T) => boolean,
): T[] {
  if (prev.length === 0 && next.length === 0) return prev;
  const prevById = new Map<number, T>();
  for (let i = 0; i < prev.length; i += 1) {
    prevById.set(prev[i].id, prev[i]);
  }
  let changed = prev.length !== next.length;
  const merged: T[] = new Array(next.length);
  for (let i = 0; i < next.length; i += 1) {
    const incoming = next[i];
    const existing = prevById.get(incoming.id);
    const chosen = existing && isEqual(existing, incoming) ? existing : incoming;
    merged[i] = chosen;
    if (!changed && prev[i] !== chosen) {
      changed = true;
    }
  }
  return changed ? merged : prev;
}
