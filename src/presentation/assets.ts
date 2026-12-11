import type { ImageAsset } from "nsh";

import twoWayLight from "../../assets/modes/two_way_light.png";
import uploadOnlyLight from "../../assets/modes/upload_only_light.png";
import downloadOnlyLight from "../../assets/modes/download_only_light.png";
import twoWayDark from "../../assets/modes/two_way_dark.png";
import uploadOnlyDark from "../../assets/modes/upload_only_dark.png";
import downloadOnlyDark from "../../assets/modes/download_only_dark.png";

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
  modes: {
    twoWayLight,
    uploadOnlyLight,
    downloadOnlyLight,
    twoWayDark,
    uploadOnlyDark,
    downloadOnlyDark,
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
): ImageAsset {
  if (mode === "twoWay") {
    return dark ? ASSETS.modes.twoWayDark : ASSETS.modes.twoWayLight;
  }
  if (mode === "uploadOnly") {
    return dark ? ASSETS.modes.uploadOnlyDark : ASSETS.modes.uploadOnlyLight;
  }
  return dark ? ASSETS.modes.downloadOnlyDark : ASSETS.modes.downloadOnlyLight;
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
