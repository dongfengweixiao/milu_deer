import { t } from "./i18n";

export interface ThemePalette {
  canvas: string;
  sidebarBg: string;
  surface: string;
  surfaceAlt: string;
  surfaceHover: string;
  border: string;
  borderStrong: string;
  textPrimary: string;
  textSecondary: string;
  textMuted: string;
  primary: string;
  primarySoft: string;
  primaryText: string;
  success: string;
  successSoft: string;
  warning: string;
  warningSoft: string;
  danger: string;
  dangerSoft: string;
  backdrop: string;
}

export const LIGHT_THEME: ThemePalette = {
  canvas: "#FFFFFF",
  sidebarBg: "#F3F5FA",
  surface: "#FFFFFF",
  surfaceAlt: "#F7F9FC",
  surfaceHover: "#EEF3FB",
  border: "#E5E9F0",
  borderStrong: "#D0D7E2",
  textPrimary: "#1C1F23",
  textSecondary: "#4E5969",
  textMuted: "#86909C",
  primary: "#1D6EF5",
  primarySoft: "#E8F1FF",
  primaryText: "#FFFFFF",
  success: "#00B42A",
  successSoft: "#E8FFEA",
  warning: "#FF7D00",
  warningSoft: "#FFF3E8",
  danger: "#F53F3F",
  dangerSoft: "#FFECE8",
  backdrop: "rgba(15, 23, 42, 0.42)",
};

export const DARK_THEME: ThemePalette = {
  canvas: "#171A1F",
  sidebarBg: "#12151A",
  surface: "#1E222A",
  surfaceAlt: "#262B35",
  surfaceHover: "#2D3442",
  border: "#2E3440",
  borderStrong: "#3F4756",
  textPrimary: "#F2F5FA",
  textSecondary: "#B8C2D1",
  textMuted: "#7E8796",
  primary: "#2474E5",
  primarySoft: "#1B2E4B",
  primaryText: "#FFFFFF",
  success: "#23C343",
  successSoft: "#163022",
  warning: "#FF9A2E",
  warningSoft: "#382817",
  danger: "#F76560",
  dangerSoft: "#3B1D20",
  backdrop: "rgba(0, 0, 0, 0.65)",
};

export function getPalette(dark: boolean): ThemePalette {
  return dark ? DARK_THEME : LIGHT_THEME;
}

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

export function formatTimestamp(ms: number | null): string {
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
