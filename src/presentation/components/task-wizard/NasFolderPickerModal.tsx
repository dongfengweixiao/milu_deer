import { Image, Scroll, signal, Text, View, type Accessor } from "nsh";
import { Input } from "nsh/base";
import type {
  NasAccountDto,
  RemoteDirEntryDto,
} from "../../../adapters/syncGateway";
import { ASSETS, formatNasDisplayPath } from "../../assets";
import { t } from "../../i18n";
import type { SyncStore } from "../../state/createSyncStore";
import { getPalette } from "../../theme";

export interface NasFolderPickerModalProps {
  store: SyncStore;
  account: Accessor<NasAccountDto | null>;
  nasAccId: Accessor<number>;
  initialSelection: string;
  onConfirm: (selectedPath: string) => void;
  onClose: () => void;
}

export function NasFolderPickerModal(props: NasFolderPickerModalProps) {
  const { store } = props;
  const p = () => getPalette(store.darkMode());

  const remoteTab = signal<"mine" | "team">("mine");
  const remoteBrowsePath = signal<string>("");
  const remoteEntries = signal<RemoteDirEntryDto[]>([]);
  const remoteLoading = signal<boolean>(false);
  const pendingNasSelection = signal<string>(props.initialSelection);

  const newFolderModalOpen = signal<boolean>(false);
  const newFolderName = signal<string>("");

  let remoteLoadSeq = 0;
  const loadRemoteDirs = async (path: string, isTeam: boolean) => {
    const accId = props.nasAccId();
    if (!accId) return;
    const seq = ++remoteLoadSeq;
    remoteLoading.set(true);
    remoteBrowsePath.set(path);
    try {
      const list = await store.listRemoteDirs(accId, path, isTeam);
      if (seq !== remoteLoadSeq) return;
      remoteEntries.set(list);
    } finally {
      if (seq === remoteLoadSeq) {
        remoteLoading.set(false);
      }
    }
  };

  void loadRemoteDirs("", false);

  const computeNewFolderTargetDir = () => {
    const curBrowse = remoteBrowsePath().trim();
    if (curBrowse) return curBrowse;
    const entries = remoteEntries();
    if (entries.length > 0) {
      const sample = entries[0].path;
      const idx = sample.lastIndexOf("/");
      if (idx > 0) return sample.slice(0, idx);
    }
    const acc = props.account();
    const uid = acc ? acc.uid : 1000;
    return remoteTab() === "team" ? "vol1/@team" : `vol1/${uid}`;
  };

  const handleConfirmNewFolder = async () => {
    const folder = newFolderName().trim();
    if (!folder) {
      store.showToast("error", t("wizard.errEmptyFolderName"));
      return;
    }
    const baseDir = computeNewFolderTargetDir();
    const fullPath = `${baseDir.replace(/\/+$/, "")}/${folder}`;
    const ok = await store.createRemoteDir(props.nasAccId(), fullPath);
    if (ok) {
      newFolderModalOpen.set(false);
      newFolderName.set("");
      void loadRemoteDirs(remoteBrowsePath(), remoteTab() === "team");
      pendingNasSelection.set(fullPath);
    }
  };

  return (
    <View
      testID="nas-folder-picker-modal"
      style={{
        position: "absolute",
        top: 0,
        right: 0,
        bottom: 0,
        left: 0,
        backgroundColor: "rgba(0, 0, 0, 0.45)",
        alignItems: "center",
        justifyContent: "center",
        padding: 20,
      }}
    >
      <View
        style={{
          width: 620,
          height: 480,
          backgroundColor: p().surface,
          borderRadius: 10,
          borderWidth: 1,
          borderColor: p().borderStrong,
          padding: 20,
          gap: 14,
          flexDirection: "column",
        }}
      >
        <View
          style={{
            flexDirection: "row",
            alignItems: "center",
            justifyContent: "space-between",
          }}
        >
          <Text
            style={{ fontSize: 15, fontWeight: "700", color: p().textPrimary }}
          >
            {t("wizard.nasPickerTitle")}
          </Text>
          <View
            testID="close-nas-picker-modal"
            onPress={props.onClose}
            style={{
              width: 28,
              height: 28,
              borderRadius: 6,
              alignItems: "center",
              justifyContent: "center",
            }}
          >
            <Text style={{ fontSize: 16, color: p().textSecondary }}>×</Text>
          </View>
        </View>

        <View
          style={{
            flex: 1,
            flexDirection: "row",
            borderRadius: 8,
            borderWidth: 1,
            borderColor: p().border,
            overflow: "hidden",
          }}
        >
          <View
            style={{
              width: 146,
              borderRightWidth: 1,
              borderRightColor: p().border,
              padding: 10,
              gap: 6,
            }}
          >
            <View
              testID="nas-picker-tab-mine"
              onPress={() => {
                remoteTab.set("mine");
                void loadRemoteDirs("", false);
              }}
              style={{
                paddingHorizontal: 12,
                paddingVertical: 9,
                borderRadius: 6,
                backgroundColor:
                  remoteTab() === "mine" ? p().primarySoft : "transparent",
              }}
            >
              <Text
                style={{
                  fontSize: 13,
                  fontWeight: remoteTab() === "mine" ? "600" : "500",
                  color:
                    remoteTab() === "mine"
                      ? p().textPrimary
                      : p().textSecondary,
                }}
              >
                {t("nasPath.myFiles")}
              </Text>
            </View>

            <View
              testID="nas-picker-tab-team"
              onPress={() => {
                remoteTab.set("team");
                void loadRemoteDirs("", true);
              }}
              style={{
                paddingHorizontal: 12,
                paddingVertical: 9,
                borderRadius: 6,
                backgroundColor:
                  remoteTab() === "team" ? p().primarySoft : "transparent",
              }}
            >
              <Text
                style={{
                  fontSize: 13,
                  fontWeight: remoteTab() === "team" ? "600" : "500",
                  color:
                    remoteTab() === "team"
                      ? p().textPrimary
                      : p().textSecondary,
                }}
              >
                {t("nasPath.teamFiles")}
              </Text>
            </View>
          </View>

          <View style={{ flex: 1, padding: 10, gap: 6 }}>
            {remoteBrowsePath() ? (
              <View
                style={{
                  flexDirection: "row",
                  alignItems: "center",
                  justifyContent: "space-between",
                  paddingHorizontal: 8,
                  paddingVertical: 6,
                  borderRadius: 6,
                  backgroundColor: p().surfaceAlt,
                }}
              >
                <Text
                  style={{
                    flex: 1,
                    fontSize: 11,
                    color: p().textSecondary,
                    numberOfLines: 1,
                  }}
                >
                  {formatNasDisplayPath(remoteBrowsePath())}
                </Text>
                <View
                  onPress={() => {
                    const cur = remoteBrowsePath();
                    const parts = cur.split("/");
                    if (parts.length <= 3) {
                      void loadRemoteDirs("", remoteTab() === "team");
                    } else {
                      void loadRemoteDirs(
                        parts.slice(0, -1).join("/"),
                        remoteTab() === "team",
                      );
                    }
                  }}
                >
                  <Text
                    style={{
                      fontSize: 11,
                      fontWeight: "600",
                      color: p().primary,
                    }}
                  >
                    {t("wizard.goUp")}
                  </Text>
                </View>
              </View>
            ) : null}

            <Scroll style={{ flex: 1 }}>
              <View style={{ gap: 4 }}>
                {remoteLoading() ? (
                  <Text
                    style={{ fontSize: 12, color: p().textMuted, padding: 12 }}
                  >
                    {t("wizard.loadingNasFolders")}
                  </Text>
                ) : remoteEntries().filter((e) => e.isDir).length === 0 ? (
                  <Text
                    style={{ fontSize: 12, color: p().textMuted, padding: 12 }}
                  >
                    {t("wizard.emptyNasFolders")}
                  </Text>
                ) : (
                  remoteEntries()
                    .filter((e) => e.isDir)
                    .map((entry) => {
                      const isSelected = () =>
                        pendingNasSelection() === entry.path;
                      return (
                        <View
                          onPress={() => pendingNasSelection.set(entry.path)}
                          style={{
                            flexDirection: "row",
                            alignItems: "center",
                            gap: 8,
                            paddingHorizontal: 10,
                            paddingVertical: 8,
                            borderRadius: 6,
                            backgroundColor: isSelected()
                              ? p().primarySoft
                              : "transparent",
                          }}
                        >
                          <View
                            onPress={() =>
                              void loadRemoteDirs(
                                entry.path,
                                remoteTab() === "team",
                              )
                            }
                            style={{
                              width: 20,
                              height: 20,
                              alignItems: "center",
                              justifyContent: "center",
                            }}
                          >
                            <Text style={{ fontSize: 12, color: p().textMuted }}>
                              {">"}
                            </Text>
                          </View>
                          <Image
                            src={ASSETS.files.folderIcon}
                            style={{ width: 20, height: 20 }}
                          />
                          <Text
                            style={{
                              flex: 1,
                              fontSize: 13,
                              fontWeight: isSelected() ? "600" : "400",
                              color: p().textPrimary,
                              numberOfLines: 1,
                            }}
                          >
                            {entry.name}
                          </Text>
                        </View>
                      );
                    })
                )}
              </View>
            </Scroll>
          </View>
        </View>

        <View
          style={{
            flexDirection: "row",
            alignItems: "center",
            justifyContent: "space-between",
          }}
        >
          <View
            testID="nas-picker-new-folder-btn"
            onPress={() => {
              newFolderName.set("");
              newFolderModalOpen.set(true);
            }}
            style={{
              paddingHorizontal: 14,
              height: 36,
              borderRadius: 6,
              borderWidth: 1,
              borderColor: p().borderStrong,
              alignItems: "center",
              justifyContent: "center",
            }}
          >
            <Text style={{ fontSize: 13, color: p().textPrimary }}>
              {t("wizard.newFolderBtn")}
            </Text>
          </View>

          <View style={{ flexDirection: "row", gap: 10 }}>
            <View
              onPress={props.onClose}
              style={{
                minWidth: 76,
                height: 36,
                borderRadius: 6,
                borderWidth: 1,
                borderColor: p().borderStrong,
                alignItems: "center",
                justifyContent: "center",
              }}
            >
              <Text style={{ fontSize: 13, color: p().textPrimary }}>
                {t("common.cancel")}
              </Text>
            </View>
            <View
              testID="nas-picker-confirm-btn"
              onPress={() => {
                if (!pendingNasSelection()) return;
                props.onConfirm(pendingNasSelection());
              }}
              style={{
                minWidth: 76,
                height: 36,
                borderRadius: 6,
                backgroundColor: pendingNasSelection()
                  ? p().primary
                  : p().surfaceAlt,
                alignItems: "center",
                justifyContent: "center",
              }}
            >
              <Text
                style={{
                  fontSize: 13,
                  fontWeight: "600",
                  color: pendingNasSelection() ? "#FFFFFF" : p().textMuted,
                }}
              >
                {t("common.select")}
              </Text>
            </View>
          </View>
        </View>
      </View>

      {newFolderModalOpen() ? (
        <View
          testID="new-folder-modal"
          style={{
            position: "absolute",
            top: 0,
            right: 0,
            bottom: 0,
            left: 0,
            backgroundColor: "rgba(0, 0, 0, 0.45)",
            alignItems: "center",
            justifyContent: "center",
            padding: 20,
          }}
        >
          <View
            style={{
              width: 400,
              backgroundColor: p().surface,
              borderRadius: 10,
              borderWidth: 1,
              borderColor: p().borderStrong,
              padding: 20,
              gap: 16,
            }}
          >
            <View
              style={{
                flexDirection: "row",
                alignItems: "center",
                justifyContent: "space-between",
              }}
            >
              <Text
                style={{
                  fontSize: 15,
                  fontWeight: "700",
                  color: p().textPrimary,
                }}
              >
                {t("wizard.newFolderTitle")}
              </Text>
              <View
                testID="close-new-folder-modal"
                onPress={() => newFolderModalOpen.set(false)}
                style={{
                  width: 26,
                  height: 26,
                  alignItems: "center",
                  justifyContent: "center",
                }}
              >
                <Text style={{ fontSize: 16, color: p().textSecondary }}>
                  ×
                </Text>
              </View>
            </View>

            <View style={{ gap: 6 }}>
              <View style={{ flexDirection: "row", gap: 4 }}>
                <Text
                  style={{
                    fontSize: 12,
                    fontWeight: "600",
                    color: p().textPrimary,
                  }}
                >
                  {t("wizard.folderNameLabel")}
                </Text>
                <Text style={{ fontSize: 12, color: p().danger }}>*</Text>
              </View>
              <View
                style={{
                  height: 38,
                  paddingHorizontal: 12,
                  borderRadius: 6,
                  borderWidth: 1,
                  borderColor: p().borderStrong,
                  backgroundColor: p().surfaceAlt,
                  justifyContent: "center",
                }}
              >
                <Input
                  testID="new-folder-name-input"
                  value={newFolderName()}
                  placeholder={t("wizard.folderNamePlaceholder")}
                  onChange={(e) => newFolderName.set(e.value)}
                  style={{ fontSize: 13, color: p().textPrimary }}
                />
              </View>
            </View>

            <View style={{ gap: 6 }}>
              <Text
                style={{
                  fontSize: 12,
                  fontWeight: "600",
                  color: p().textPrimary,
                }}
              >
                {t("wizard.folderLocationLabel")}
              </Text>
              <View
                style={{
                  height: 40,
                  paddingHorizontal: 12,
                  borderRadius: 6,
                  borderWidth: 1,
                  borderColor: p().borderStrong,
                  backgroundColor: p().surfaceAlt,
                  flexDirection: "row",
                  alignItems: "center",
                  justifyContent: "space-between",
                  gap: 8,
                }}
              >
                <View
                  style={{
                    flexDirection: "row",
                    alignItems: "center",
                    gap: 8,
                    flex: 1,
                  }}
                >
                  <Image
                    src={ASSETS.files.localNasIcon}
                    style={{ width: 18, height: 18 }}
                  />
                  <Text
                    style={{
                      fontSize: 13,
                      color: p().textPrimary,
                      numberOfLines: 1,
                    }}
                  >
                    {remoteBrowsePath()
                      ? formatNasDisplayPath(remoteBrowsePath())
                      : t("wizard.defaultVolume")}
                  </Text>
                </View>
                <Text style={{ fontSize: 11, color: p().textMuted }}>
                  {remoteTab() === "team"
                    ? t("nasPath.teamFiles")
                    : t("nasPath.myFiles")}
                </Text>
              </View>
            </View>

            <View
              style={{ flexDirection: "row", justifyContent: "flex-end", gap: 10 }}
            >
              <View
                onPress={() => newFolderModalOpen.set(false)}
                style={{
                  minWidth: 74,
                  height: 34,
                  borderRadius: 6,
                  borderWidth: 1,
                  borderColor: p().borderStrong,
                  alignItems: "center",
                  justifyContent: "center",
                }}
              >
                <Text style={{ fontSize: 13, color: p().textPrimary }}>
                  {t("common.cancel")}
                </Text>
              </View>
              <View
                testID="new-folder-confirm-btn"
                onPress={handleConfirmNewFolder}
                style={{
                  minWidth: 74,
                  height: 34,
                  borderRadius: 6,
                  backgroundColor: p().primary,
                  alignItems: "center",
                  justifyContent: "center",
                }}
              >
                <Text
                  style={{ fontSize: 13, fontWeight: "600", color: "#FFFFFF" }}
                >
                  {t("common.confirm")}
                </Text>
              </View>
            </View>
          </View>
        </View>
      ) : null}
    </View>
  );
}
