export {
  formatBytes,
  formatLogActionLabel,
  formatSyncModeLabel,
  formatTaskStatus,
  formatTimestamp,
} from "./utils/format";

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
