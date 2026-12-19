import { t } from "../i18n";

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB", "TB"];
  let val = bytes;
  let idx = 0;
  while (val >= 1024 && idx < units.length - 1) {
    val /= 1024;
    idx += 1;
  }
  return `${val >= 100 || idx === 0 ? Math.round(val) : val.toFixed(1)} ${units[idx]}`;
}

export function formatTimestamp(ms: number | null | undefined): string {
  if (!ms) return t("time.notSynced");
  const d = new Date(ms);
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}:${pad(d.getSeconds())}`;
}

export function formatTaskStatus(code: number): {
  label: string;
  tone: "primary" | "success" | "warning" | "danger" | "muted";
} {
  switch (code) {
    case 1:
      return { label: t("taskStatus.connecting"), tone: "primary" };
    case 2:
      return { label: t("taskStatus.syncing"), tone: "primary" };
    case 3:
      return { label: t("taskStatus.paused"), tone: "muted" };
    case 4:
    case 8:
      return { label: t("taskStatus.completed"), tone: "success" };
    case 6:
      return { label: t("taskStatus.partialSuccess"), tone: "warning" };
    case 9:
      return { label: t("taskStatus.accountError"), tone: "danger" };
    case 10:
      return { label: t("taskStatus.localDirError"), tone: "danger" };
    case 11:
      return { label: t("taskStatus.nasDirError"), tone: "danger" };
    case 12:
      return { label: t("taskStatus.versionMismatch"), tone: "warning" };
    case 15:
      return { label: t("taskStatus.permissionDenied"), tone: "danger" };
    case 17:
      return { label: t("taskStatus.accessCodeError"), tone: "danger" };
    default:
      return { label: t("taskStatus.failed"), tone: "danger" };
  }
}

export function formatSyncModeLabel(
  mode: "twoWay" | "uploadOnly" | "downloadOnly",
): string {
  if (mode === "twoWay") return t("mode.twoWay");
  if (mode === "uploadOnly") return t("mode.uploadOnly");
  return t("mode.downloadOnly");
}

export function formatLogActionLabel(
  actionCode: number,
  fallback?: string,
): string {
  switch (actionCode) {
    case 1:
      return t("logAction.upload");
    case 2:
      return t("logAction.download");
    case 3:
      return t("logAction.delete");
    case 4:
      return t("logAction.rename");
    case 5:
      return t("logAction.conflict");
    case 6:
      return t("logAction.createDir");
    case 7:
      return t("logAction.move");
    default:
      return fallback || t("logAction.sync");
  }
}
