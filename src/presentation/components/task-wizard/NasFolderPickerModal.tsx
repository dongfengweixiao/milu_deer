import { Image, signal, Text, View, type Accessor } from "nsh";
import { Icon } from "nsh-icon";
import { ChevronRight, CornerLeftUp, FolderPlus, X } from "nsh-icon-lucide";
import {
  Button,
  Dialog,
  DialogContent,
  Input,
  ScrollArea,
  Spinner,
} from "nsh-longbridge";
import type {
  NasAccountDto,
  RemoteDirEntryDto,
} from "../../../adapters/syncGateway";
import { ASSETS, formatNasDisplayPath } from "../../assets";
import { t } from "../../i18n";
import type { SyncStore } from "../../state/createSyncStore";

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

  queueMicrotask(() => {
    void loadRemoteDirs("", false);
  });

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
    <>
      <Dialog
        open={true}
        accessibilityLabel={t("wizard.nasPickerTitle")}
        onOpenChange={({ open }) => {
          if (!open) props.onClose();
        }}
      >
        <DialogContent
          showCloseButton={false}
          class="p-0 gap-0 overflow-hidden max-w-none w-auto"
        >
          <View
            testID="nas-folder-picker-modal"
            class="w-[620px] h-[480px] bg-card p-5 gap-3.5 flex-col"
          >
            <View class="flex-row items-center justify-between">
              <Text class="text-sm font-bold text-foreground">
                {t("wizard.nasPickerTitle")}
              </Text>
              <Button
                testID="close-nas-picker-modal"
                variant="ghost"
                size="xs"
                iconOnly
                accessibilityLabel={t("common.cancel")}
                onPress={props.onClose}
              >
                <Icon icon={X} size={15} class="text-muted-foreground" />
              </Button>
            </View>

            <View class="flex-1 flex-row rounded-lg border border-border overflow-hidden">
              <View class="w-36 border-r border-border p-2.5 gap-1.5">
                <Button
                  testID="nas-picker-tab-mine"
                  variant={remoteTab() === "mine" ? "secondary" : "ghost"}
                  size="sm"
                  selected={remoteTab() === "mine"}
                  class="w-full justify-start"
                  onPress={() => {
                    remoteTab.set("mine");
                    queueMicrotask(() => {
    void loadRemoteDirs("", false);
  });
                  }}
                >
                  {t("nasPath.myFiles")}
                </Button>

                <Button
                  testID="nas-picker-tab-team"
                  variant={remoteTab() === "team" ? "secondary" : "ghost"}
                  size="sm"
                  selected={remoteTab() === "team"}
                  class="w-full justify-start"
                  onPress={() => {
                    remoteTab.set("team");
                    void loadRemoteDirs("", true);
                  }}
                >
                  {t("nasPath.teamFiles")}
                </Button>
              </View>

              <View class="flex-1 p-2.5 gap-1.5">
                {remoteBrowsePath() ? (
                  <View class="flex-row items-center justify-between px-2 py-1.5 rounded-md bg-muted gap-2">
                    <Text class="flex-1 text-xs text-muted-foreground truncate">
                      {formatNasDisplayPath(remoteBrowsePath())}
                    </Text>
                    <Button
                      variant="ghost"
                      size="xs"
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
                      class="gap-1 px-1.5"
                    >
                      <Icon icon={CornerLeftUp} size={12} class="text-primary" />
                      <Text class="text-xs font-semibold text-primary">
                        {t("wizard.goUp")}
                      </Text>
                    </Button>
                  </View>
                ) : null}

                <ScrollArea class="flex-1">
                  <View class="gap-1">
                    {remoteLoading() ? (
                      <View class="flex-row items-center gap-2 p-3">
                        <Spinner size="xs" />
                        <Text class="text-xs text-muted-foreground">
                          {t("wizard.loadingNasFolders")}
                        </Text>
                      </View>
                    ) : remoteEntries().filter((e) => e.isDir).length === 0 ? (
                      <Text class="text-xs text-muted-foreground p-3">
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
                              testID={`nas-folder-row-${entry.name}`}
                              onPress={() =>
                                pendingNasSelection.set(entry.path)
                              }
                              class={
                                isSelected()
                                  ? "flex-row items-center gap-2 px-2.5 py-2 rounded-md bg-primary/10"
                                  : "flex-row items-center gap-2 px-2.5 py-2 rounded-md"
                              }
                            >
                              <Button
                                variant="ghost"
                                size="xs"
                                iconOnly
                                accessibilityLabel={`${t("common.select")} ${entry.name}`}
                                onPress={() =>
                                  void loadRemoteDirs(
                                    entry.path,
                                    remoteTab() === "team",
                                  )
                                }
                              >
                                <Icon
                                  icon={ChevronRight}
                                  size={13}
                                  class="text-muted-foreground"
                                />
                              </Button>
                              <Image
                                src={ASSETS.files.folderIcon}
                                class="w-5 h-5"
                              />
                              <Text
                                class={
                                  isSelected()
                                    ? "flex-1 text-sm font-semibold text-foreground truncate"
                                    : "flex-1 text-sm text-foreground truncate"
                                }
                              >
                                {entry.name}
                              </Text>
                            </View>
                          );
                        })
                    )}
                  </View>
                </ScrollArea>
              </View>
            </View>

            <View class="flex-row items-center justify-between">
              <Button
                testID="nas-picker-new-folder-btn"
                variant="outline"
                size="md"
                onPress={() => {
                  newFolderName.set("");
                  newFolderModalOpen.set(true);
                }}
                class="gap-1.5"
              >
                <Icon icon={FolderPlus} size={14} class="text-foreground" />
                <Text class="text-sm text-foreground">
                  {t("wizard.newFolderBtn")}
                </Text>
              </Button>

              <View class="flex-row gap-2.5">
                <Button variant="outline" size="md" onPress={props.onClose}>
                  {t("common.cancel")}
                </Button>
                <Button
                  testID="nas-picker-confirm-btn"
                  variant="default"
                  size="md"
                  disabled={!pendingNasSelection()}
                  onPress={() => {
                    if (!pendingNasSelection()) return;
                    props.onConfirm(pendingNasSelection());
                  }}
                >
                  {t("common.select")}
                </Button>
              </View>
            </View>
          </View>
        </DialogContent>
      </Dialog>

      <Dialog
        open={newFolderModalOpen()}
        accessibilityLabel={t("wizard.newFolderTitle")}
        onOpenChange={({ open }) => newFolderModalOpen.set(open)}
      >
        <DialogContent
          showCloseButton={false}
          class="p-0 gap-0 overflow-hidden max-w-none w-auto"
        >
          <View
            testID="new-folder-modal"
            class="w-[400px] bg-card p-5 gap-4"
          >
            <View class="flex-row items-center justify-between">
              <Text class="text-sm font-bold text-foreground">
                {t("wizard.newFolderTitle")}
              </Text>
              <Button
                testID="close-new-folder-modal"
                variant="ghost"
                size="xs"
                iconOnly
                accessibilityLabel={t("common.cancel")}
                onPress={() => newFolderModalOpen.set(false)}
              >
                <Icon icon={X} size={15} class="text-muted-foreground" />
              </Button>
            </View>

            <View class="gap-1.5">
              <View class="flex-row gap-1">
                <Text class="text-xs font-semibold text-foreground">
                  {t("wizard.folderNameLabel")}
                </Text>
                <Text class="text-xs text-destructive">*</Text>
              </View>
              <Input
                testID="new-folder-name-input"
                size="md"
                value={newFolderName()}
                placeholder={t("wizard.folderNamePlaceholder")}
                accessibilityLabel={t("wizard.folderNameLabel")}
                onChange={({ value }) => newFolderName.set(value)}
              />
            </View>

            <View class="gap-1.5">
              <Text class="text-xs font-semibold text-foreground">
                {t("wizard.folderLocationLabel")}
              </Text>
              <View class="h-10 px-3 rounded-md border border-border bg-muted flex-row items-center justify-between gap-2">
                <View class="flex-row items-center gap-2 flex-1">
                  <Image
                    src={ASSETS.files.localNasIcon}
                    class="w-[18px] h-[18px]"
                  />
                  <Text class="text-sm text-foreground truncate">
                    {remoteBrowsePath()
                      ? formatNasDisplayPath(remoteBrowsePath())
                      : t("wizard.defaultVolume")}
                  </Text>
                </View>
                <Text class="text-xs text-muted-foreground">
                  {remoteTab() === "team"
                    ? t("nasPath.teamFiles")
                    : t("nasPath.myFiles")}
                </Text>
              </View>
            </View>

            <View class="flex-row justify-end gap-2.5">
              <Button
                variant="outline"
                size="sm"
                onPress={() => newFolderModalOpen.set(false)}
              >
                {t("common.cancel")}
              </Button>
              <Button
                testID="new-folder-confirm-btn"
                variant="default"
                size="sm"
                onPress={handleConfirmNewFolder}
              >
                {t("common.confirm")}
              </Button>
            </View>
          </View>
        </DialogContent>
      </Dialog>
    </>
  );
}
