import type { ImageAsset } from "nsh";
import { t } from "./i18n";

import trayIcon from "../../assets/milu_deer_icon.png";
import brandIcon from "../../assets/milu_deer_badge_icon.png";
import navTaskBlue from "../../assets/nav/task_blue.svg";
import navTaskWhite from "../../assets/nav/task_white.svg";
import navLogBlue from "../../assets/nav/log_blue.svg";
import navLogWhite from "../../assets/nav/log_white.svg";
import navSettingBlue from "../../assets/nav/setting_blue.svg";
import navSettingWhite from "../../assets/nav/setting_white.svg";
import navAddCircleBlue from "../../assets/nav/add_circle_blue.svg";
import trayNoTasksLight from "../../assets/tray/no_tasks.svg";
import trayNoTasksDark from "../../assets/tray/no_tasks_dark.svg";
import trayCloudIdle from "../../assets/tray/cloud_idle.svg";
import trayStatusCompleted from "../../assets/tray/status_completed.svg";

import twoWayLight from "../../assets/modes/two_way_light.png";
import uploadOnlyLight from "../../assets/modes/upload_only_light.png";
import downloadOnlyLight from "../../assets/modes/download_only_light.png";
import twoWayDark from "../../assets/modes/two_way_dark.png";
import uploadOnlyDark from "../../assets/modes/upload_only_dark.png";
import downloadOnlyDark from "../../assets/modes/download_only_dark.png";
import twoWayDarkDefault from "../../assets/modes/two_way_dark_default.png";
import uploadOnlyDarkDefault from "../../assets/modes/upload_only_dark_default.png";
import downloadOnlyDarkDefault from "../../assets/modes/download_only_dark_default.png";

import noDataLight from "../../assets/empty/no_data_light.png";
import noDataDark from "../../assets/empty/no_data_dark.png";
import noLogLight from "../../assets/empty/no_log_light.png";
import noLogDark from "../../assets/empty/no_log_dark.png";
import noDeviceLight from "../../assets/empty/no_device_light.png";
import noDeviceDark from "../../assets/empty/no_device_dark.png";
import disconnectLight from "../../assets/empty/disconnect_light.png";
import disconnectDark from "../../assets/empty/disconnect_dark.png";
import noSearchLight from "../../assets/empty/no_search_light.png";
import noSearchDark from "../../assets/empty/no_search_dark.png";
import loadFailedLight from "../../assets/empty/load_failed_light.png";
import loadFailedDark from "../../assets/empty/load_failed_dark.png";

import localNasIcon from "../../assets/files/local_nas.png";
import folderIcon from "../../assets/files/folder.png";
import userFolderIcon from "../../assets/files/user_folder.png";
import teamFolderIcon from "../../assets/files/team_folder.png";
import shareFolderIcon from "../../assets/files/share_folder.png";
import hddIcon from "../../assets/files/hdd.png";
import ssdIcon from "../../assets/files/ssd.png";
import imageIcon from "../../assets/files/image.png";
import videoIcon from "../../assets/files/video.png";
import audioIcon from "../../assets/files/audio.png";
import pdfIcon from "../../assets/files/pdf.png";
import wordIcon from "../../assets/files/word.png";
import xlsxIcon from "../../assets/files/xlsx.png";
import pptIcon from "../../assets/files/ppt.png";
import txtIcon from "../../assets/files/txt.png";
import zipIcon from "../../assets/files/zip.png";
import otherIcon from "../../assets/files/other.png";
import multipleIcon from "../../assets/files/multiple.png";

import guideLight0 from "../../assets/guide/guide_light_0.png";
import guideLight1 from "../../assets/guide/guide_light_1.png";
import guideLight2 from "../../assets/guide/guide_light_2.png";
import guideDark0 from "../../assets/guide/guide_dark_0.png";
import guideDark1 from "../../assets/guide/guide_dark_1.png";
import guideDark2 from "../../assets/guide/guide_dark_2.png";

export const ASSETS = {
  app: {
    trayIcon,
    brandIcon,
  },
  nav: {
    taskBlue: navTaskBlue,
    taskWhite: navTaskWhite,
    logBlue: navLogBlue,
    logWhite: navLogWhite,
    settingBlue: navSettingBlue,
    settingWhite: navSettingWhite,
    addCircleBlue: navAddCircleBlue,
  },
  tray: {
    noTasksLight: trayNoTasksLight,
    noTasksDark: trayNoTasksDark,
    cloudIdle: trayCloudIdle,
    statusCompleted: trayStatusCompleted,
  },
  modes: {
    twoWayLight,
    uploadOnlyLight,
    downloadOnlyLight,
    twoWayDark,
    uploadOnlyDark,
    downloadOnlyDark,
    twoWayDarkDefault,
    uploadOnlyDarkDefault,
    downloadOnlyDarkDefault,
  },
  empty: {
    noDataLight,
    noDataDark,
    noLogLight,
    noLogDark,
    noDeviceLight,
    noDeviceDark,
    disconnectLight,
    disconnectDark,
    noSearchLight,
    noSearchDark,
    loadFailedLight,
    loadFailedDark,
  },
  files: {
    localNasIcon,
    folderIcon,
    userFolderIcon,
    teamFolderIcon,
    shareFolderIcon,
    hddIcon,
    ssdIcon,
    imageIcon,
    videoIcon,
    audioIcon,
    pdfIcon,
    wordIcon,
    xlsxIcon,
    pptIcon,
    txtIcon,
    zipIcon,
    otherIcon,
    multipleIcon,
  },
  guide: {
    guideLight0,
    guideLight1,
    guideLight2,
    guideDark0,
    guideDark1,
    guideDark2,
  },
};

export function getSyncModeImage(
  mode: "twoWay" | "uploadOnly" | "downloadOnly",
  dark: boolean,
  selected = true,
): ImageAsset {
  if (mode === "twoWay") {
    if (dark) {
      return selected ? ASSETS.modes.twoWayDark : ASSETS.modes.twoWayDarkDefault;
    }
    return ASSETS.modes.twoWayLight;
  }
  if (mode === "uploadOnly") {
    if (dark) {
      return selected
        ? ASSETS.modes.uploadOnlyDark
        : ASSETS.modes.uploadOnlyDarkDefault;
    }
    return ASSETS.modes.uploadOnlyLight;
  }
  if (dark) {
    return selected
      ? ASSETS.modes.downloadOnlyDark
      : ASSETS.modes.downloadOnlyDarkDefault;
  }
  return ASSETS.modes.downloadOnlyLight;
}

/**
 * Formats a raw fnOS NAS path (e.g. `vol1/1000/docker-compose` or `vol1/@team/docs`)
 * into the human-readable Chinese display path matching the original app:
 * `存储空间 1/我的文件/docker-compose` or `存储空间 1/团队文件/docs`.
 */
export function formatNasDisplayPath(rawPath: string): string {
  const clean = rawPath.trim().replace(/^\/+/, "");
  if (!clean) return "";
  const parts = clean.split("/");
  if (parts.length === 0) return clean;
  const volMatch = /^vol(\d+)$/i.exec(parts[0]);
  if (!volMatch) return rawPath;
  const volLabel = t("nasPath.volume", { index: volMatch[1] });
  if (parts.length === 1) return volLabel;
  if (parts[1] === "@team") {
    const rest = parts.slice(2).join("/");
    const teamLabel = t("nasPath.teamFiles");
    return rest ? `${volLabel}/${teamLabel}/${rest}` : `${volLabel}/${teamLabel}`;
  }
  if (/^\d+$/.test(parts[1])) {
    const rest = parts.slice(2).join("/");
    const myLabel = t("nasPath.myFiles");
    return rest ? `${volLabel}/${myLabel}/${rest}` : `${volLabel}/${myLabel}`;
  }
  return `${volLabel}/${parts.slice(1).join("/")}`;
}

export function getFileIcon(name: string, isDir: boolean): ImageAsset {
  if (isDir) return ASSETS.files.folderIcon;
  const ext = name.includes(".") ? name.split(".").pop()?.toLowerCase() ?? "" : "";
  if (["png", "jpg", "jpeg", "gif", "webp", "bmp", "svg", "heic"].includes(ext)) {
    return ASSETS.files.imageIcon;
  }
  if (["mp4", "mkv", "mov", "avi", "flv", "webm"].includes(ext)) {
    return ASSETS.files.videoIcon;
  }
  if (["mp3", "flac", "wav", "aac", "ogg", "m4a"].includes(ext)) {
    return ASSETS.files.audioIcon;
  }
  if (ext === "pdf") return ASSETS.files.pdfIcon;
  if (["doc", "docx"].includes(ext)) return ASSETS.files.wordIcon;
  if (["xls", "xlsx", "csv"].includes(ext)) return ASSETS.files.xlsxIcon;
  if (["ppt", "pptx"].includes(ext)) return ASSETS.files.pptIcon;
  if (["txt", "md", "json", "toml", "yaml", "yml", "rs", "ts", "tsx", "log"].includes(ext)) {
    return ASSETS.files.txtIcon;
  }
  if (["zip", "rar", "7z", "tar", "gz", "xz"].includes(ext)) {
    return ASSETS.files.zipIcon;
  }
  return ASSETS.files.otherIcon;
}
