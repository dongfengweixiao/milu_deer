import { Image, openUrl, Scroll, signal, Text, View } from "nsh";
import { Input } from "nsh/base";
import {
  defaultFilterRule,
  type RemoteDirEntryDto,
  type SyncMode,
} from "../../adapters/syncGateway";
import {
  ASSETS,
  formatNasDisplayPath,
  getSyncModeImage,
} from "../assets";
import { t } from "../i18n";
import type { SyncStore } from "../state/createSyncStore";
import { formatSyncModeLabel, getPalette } from "../theme";

export interface TaskWizardModalProps {
  store: SyncStore;
}

const ON_DEMAND_HELP_URL = "https://help.fnnas.com/articles/v1/sync/on-demand-sync";

type SizeUnit = "KB" | "MB" | "GB";

const SIZE_UNITS: readonly SizeUnit[] = ["KB", "MB", "GB"];

function unitMultiplier(unit: SizeUnit): number {
  if (unit === "KB") return 1024;
  if (unit === "MB") return 1024 * 1024;
  return 1024 * 1024 * 1024;
}

function splitBytesToUnit(bytes: number, fallbackUnit: SizeUnit): { val: string; unit: SizeUnit } {
  const gb = 1024 * 1024 * 1024;
  const mb = 1024 * 1024;
  const kb = 1024;
  if (bytes >= gb && bytes % gb === 0) {
    return { val: String(bytes / gb), unit: "GB" };
  }
  if (bytes >= mb && bytes % mb === 0) {
    return { val: String(bytes / mb), unit: "MB" };
  }
  if (bytes >= kb) {
    return { val: String(Math.max(1, Math.round(bytes / kb))), unit: "KB" };
  }
  return { val: "10", unit: fallbackUnit };
}

function nextSizeUnit(cur: SizeUnit): SizeUnit {
  const idx = SIZE_UNITS.indexOf(cur);
  return SIZE_UNITS[(idx + 1) % SIZE_UNITS.length];
}

const MODE_OPTIONS: readonly {
  mode: SyncMode;
  getTitle: () => string;
  getDesc: () => string;
  getMirrorDesc?: () => string;
}[] = [
  {
    mode: "twoWay",
    getTitle: () => t("mode.twoWay"),
    getDesc: () => t("mode.twoWayDesc"),
  },
  {
    mode: "downloadOnly",
    getTitle: () => t("mode.downloadOnly"),
    getDesc: () => t("mode.downloadOnlyDesc"),
    getMirrorDesc: () => t("mode.downloadMirrorDesc"),
  },
  {
    mode: "uploadOnly",
    getTitle: () => t("mode.uploadOnly"),
    getDesc: () => t("mode.uploadOnlyDesc"),
    getMirrorDesc: () => t("mode.uploadMirrorDesc"),
  },
];

export function TaskWizardModal(props: TaskWizardModalProps) {
  const { store } = props;
  const p = () => getPalette(store.darkMode());
  const editing = store.editingTask();
  const skipDeviceStep = store.wizardSkipDeviceStep() || editing !== null;
  const initialAccounts = store.accounts();
  const defaultRule = editing ? editing.filterRule : defaultFilterRule();

  // Wizard step: 1 = 同步设备, 2 = 规则设置, 3 = 同步路径
  const step = signal<1 | 2 | 3>(skipDeviceStep ? 2 : 1);

  const initialAccId = editing
    ? editing.nasAccId
    : store.wizardInitialAccountId() ?? initialAccounts[0]?.id ?? 0;
  const nasAccId = signal<number>(initialAccId);

  // Step 2: Rule Settings
  const taskName = signal<string>(editing ? editing.name : "");
  const mode = signal<SyncMode>(editing ? editing.mode : "twoWay");
  const openCloud = signal<boolean>(editing ? editing.openCloud : true);
  const openMirror = signal<boolean>(editing ? editing.openMirror : false);

  // Step 3: Sync Paths
  const pcPath = signal<string>(editing ? editing.pcPath : "");
  const nasPath = signal<string>(editing ? editing.nasPath : "");

  // Committed Filter Rule state (edited via Sub-Modal C)
  const lowerInit = splitBytesToUnit(defaultRule.sizeLowerBound, "KB");
  const upperInit = splitBytesToUnit(defaultRule.sizeUpperBound, "GB");

  const ignoreDotfiles = signal<boolean>(defaultRule.ignoreDotfiles);
  const enableIgnoreExt = signal<boolean>(defaultRule.enableIgnoreExt);
  const ignoreExtTags = signal<string[]>([...defaultRule.ignoreExtensions]);
  const enableSizeLower = signal<boolean>(defaultRule.enableSizeLower);
  const sizeLowerVal = signal<string>(lowerInit.val);
  const sizeLowerUnit = signal<SizeUnit>(lowerInit.unit);
  const enableSizeUpper = signal<boolean>(defaultRule.enableSizeUpper);
  const sizeUpperVal = signal<string>(upperInit.val);
  const sizeUpperUnit = signal<SizeUnit>(upperInit.unit);
  const selectiveEnabled = signal<boolean>(true);
  const selectivePaths = signal<string[]>(editing ? [...editing.selectivePaths] : []);

  // Sub-Modal A: NAS Folder Picker (`选择文件夹`)
  const nasPickerOpen = signal<boolean>(false);
  const remoteTab = signal<"mine" | "team">("mine");
  const remoteBrowsePath = signal<string>("");
  const remoteEntries = signal<RemoteDirEntryDto[]>([]);
  const remoteLoading = signal<boolean>(false);
  const pendingNasSelection = signal<string>("");

  // Sub-Modal B: New NAS Folder (`新建目录`)
  const newFolderModalOpen = signal<boolean>(false);
  const newFolderName = signal<string>("");

  // Sub-Modal C: Filter Rules (`过滤规则`)
  const filterModalOpen = signal<boolean>(false);
  const filterTab = signal<"rules" | "selective">("rules");
  const draftIgnoreDotfiles = signal<boolean>(ignoreDotfiles());
  const draftEnableIgnoreExt = signal<boolean>(enableIgnoreExt());
  const draftIgnoreExtTags = signal<string[]>([...ignoreExtTags()]);
  const draftExtInput = signal<string>("");
  const draftEnableSizeLower = signal<boolean>(enableSizeLower());
  const draftSizeLowerVal = signal<string>(sizeLowerVal());
  const draftSizeLowerUnit = signal<SizeUnit>(sizeLowerUnit());
  const draftEnableSizeUpper = signal<boolean>(enableSizeUpper());
  const draftSizeUpperVal = signal<string>(sizeUpperVal());
  const draftSizeUpperUnit = signal<SizeUnit>(sizeUpperUnit());
  const draftSelectiveEnabled = signal<boolean>(selectiveEnabled());

  const currentAccount = () =>
    store.accounts().find((a) => a.id === nasAccId()) ?? store.accounts()[0] ?? null;

  const currentModeDesc = () => {
    const spec = MODE_OPTIONS.find((m) => m.mode === mode()) ?? MODE_OPTIONS[0];
    if (spec.mode !== "twoWay" && openMirror() && spec.getMirrorDesc) {
      return spec.getMirrorDesc();
    }
    return spec.getDesc();
  };

  let remoteLoadSeq = 0;
  const loadRemoteDirs = async (path: string, isTeam: boolean) => {
    const accId = nasAccId();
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

  const openNasPickerModal = () => {
    remoteTab.set("mine");
    pendingNasSelection.set(nasPath());
    nasPickerOpen.set(true);
    void loadRemoteDirs("", false);
  };

  const handlePickPcFolder = async () => {
    const picked = await store.pickLocalFolder(pcPath());
    if (picked) {
      pcPath.set(picked);
    }
  };

  const openNewFolderModal = () => {
    newFolderName.set("");
    newFolderModalOpen.set(true);
  };

  const computeNewFolderTargetDir = () => {
    const curBrowse = remoteBrowsePath().trim();
    if (curBrowse) return curBrowse;
    const entries = remoteEntries();
    if (entries.length > 0) {
      const sample = entries[0].path;
      const idx = sample.lastIndexOf("/");
      if (idx > 0) return sample.slice(0, idx);
    }
    const acc = currentAccount();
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
    const ok = await store.createRemoteDir(nasAccId(), fullPath);
    if (ok) {
      newFolderModalOpen.set(false);
      newFolderName.set("");
      void loadRemoteDirs(remoteBrowsePath(), remoteTab() === "team");
      pendingNasSelection.set(fullPath);
    }
  };

  const openFilterModal = () => {
    draftIgnoreDotfiles.set(ignoreDotfiles());
    draftEnableIgnoreExt.set(enableIgnoreExt());
    draftIgnoreExtTags.set([...ignoreExtTags()]);
    draftExtInput.set("");
    draftEnableSizeLower.set(enableSizeLower());
    draftSizeLowerVal.set(sizeLowerVal());
    draftSizeLowerUnit.set(sizeLowerUnit());
    draftEnableSizeUpper.set(enableSizeUpper());
    draftSizeUpperVal.set(sizeUpperVal());
    draftSizeUpperUnit.set(sizeUpperUnit());
    draftSelectiveEnabled.set(selectiveEnabled());
    filterTab.set("rules");
    filterModalOpen.set(true);
  };

  const commitDraftExtInput = (raw: string) => {
    const parts = raw
      .split(",")
      .map((s) => s.trim().toLowerCase().replace(/^\.+/, ""))
      .filter((s) => s.length > 0 && s !== "tmp" && s !== "temp");
    if (parts.length === 0) return;
    const next = [...draftIgnoreExtTags()];
    for (const part of parts) {
      if (!next.includes(part)) next.push(part);
    }
    draftIgnoreExtTags.set(next);
    draftExtInput.set("");
  };

  const handleConfirmFilterModal = () => {
    if (draftExtInput().trim().length > 0) {
      commitDraftExtInput(draftExtInput());
    }
    ignoreDotfiles.set(draftIgnoreDotfiles());
    enableIgnoreExt.set(draftEnableIgnoreExt());
    ignoreExtTags.set([...draftIgnoreExtTags()]);
    enableSizeLower.set(draftEnableSizeLower());
    sizeLowerVal.set(draftSizeLowerVal());
    sizeLowerUnit.set(draftSizeLowerUnit());
    enableSizeUpper.set(draftEnableSizeUpper());
    sizeUpperVal.set(draftSizeUpperVal());
    sizeUpperUnit.set(draftSizeUpperUnit());
    selectiveEnabled.set(draftSelectiveEnabled());
    filterModalOpen.set(false);
  };

  const handleStep2Next = () => {
    const trimmed = taskName().trim();
    if (!trimmed) {
      store.showToast("error", t("wizard.errEmptyTaskName"));
      return;
    }
    if (trimmed.length > 32) {
      store.showToast("error", t("wizard.errTaskNameTooLong"));
      return;
    }
    step.set(3);
  };

  const canCreateTask = () =>
    taskName().trim().length > 0 &&
    pcPath().trim().length > 0 &&
    nasPath().trim().length > 0 &&
    nasAccId() > 0;

  const handleSubmit = async () => {
    if (!canCreateTask()) {
      store.showToast("error", t("wizard.errMissingPaths"));
      return;
    }
    const lowerNum = Math.max(1, Number.parseInt(sizeLowerVal(), 10) || 10);
    const upperNum = Math.max(1, Number.parseInt(sizeUpperVal(), 10) || 10);
    const filterRule = {
      ignoreDotfiles: ignoreDotfiles(),
      enableIgnoreExt: enableIgnoreExt(),
      ignoreExtensions: ignoreExtTags(),
      enableSizeLower: enableSizeLower(),
      sizeLowerBound: lowerNum * unitMultiplier(sizeLowerUnit()),
      enableSizeUpper: enableSizeUpper(),
      sizeUpperBound: upperNum * unitMultiplier(sizeUpperUnit()),
    };

    const effectiveOpenCloud = mode() === "twoWay" ? openCloud() : false;
    const effectiveOpenMirror = mode() === "twoWay" ? false : openMirror();

    if (editing) {
      await store.updateTask({
        taskId: editing.id,
        name: taskName().trim(),
        mode: mode(),
        nasPath: nasPath().trim(),
        pcPath: pcPath().trim(),
        openCloud: effectiveOpenCloud,
        openMirror: effectiveOpenMirror,
        filterRule,
        selectivePaths: selectivePaths(),
      });
    } else {
      await store.createTask({
        nasAccId: nasAccId(),
        name: taskName().trim(),
        mode: mode(),
        nasPath: nasPath().trim(),
        pcPath: pcPath().trim(),
        openCloud: effectiveOpenCloud,
        openMirror: effectiveOpenMirror,
        filterRule,
        selectivePaths: selectivePaths(),
      });
    }
  };

  const renderStepPill = (num: 1 | 2 | 3, getLabel: () => string) => (
    <View style={{ flexDirection: "row", alignItems: "center", gap: 8 }}>
      <View
        style={{
          width: 22,
          height: 22,
          borderRadius: 11,
          backgroundColor: step() === num ? p().primary : p().surfaceAlt,
          alignItems: "center",
          justifyContent: "center",
        }}
      >
        <Text
          style={{
            fontSize: 12,
            fontWeight: "700",
            color: step() === num ? "#FFFFFF" : p().textMuted,
          }}
        >
          {String(num)}
        </Text>
      </View>
      <Text
        style={{
          fontSize: 13,
          fontWeight: step() === num ? "700" : "500",
          color: step() === num ? p().textPrimary : p().textMuted,
        }}
      >
        {getLabel()}
      </Text>
    </View>
  );

  return (
    <View
      testID="task-wizard-modal"
      style={{
        position: "absolute",
        top: 0,
        right: 0,
        bottom: 0,
        left: 0,
        backgroundColor: p().backdrop,
        alignItems: "center",
        justifyContent: "center",
        padding: 18,
      }}
    >
      {/* Main Task Wizard Card (matches Screenshots 100819 / 094651 / 095526) */}
      <View
        style={{
          width: 680,
          height: 510,
          backgroundColor: p().surface,
          borderRadius: 10,
          borderWidth: 1,
          borderColor: p().borderStrong,
          overflow: "hidden",
          flexDirection: "column",
        }}
      >
        {/* Top Centered Title Header */}
        <View
          style={{
            height: 48,
            paddingHorizontal: 16,
            flexDirection: "row",
            alignItems: "center",
            justifyContent: "space-between",
          }}
        >
          <View style={{ width: 28 }} />
          <Text
            style={{
              fontSize: 15,
              fontWeight: "700",
              color: p().textPrimary,
            }}
          >
            {editing ? t("wizard.editTitle") : t("wizard.createTitle")}
          </Text>
          <View
            testID="close-task-wizard"
            onPress={() => store.closeTaskWizard()}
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

        {/* 3-Step Indicator Bar */}
        <View
          testID="wizard-stepper"
          style={{
            height: 44,
            marginHorizontal: 20,
            borderBottomWidth: 1,
            borderBottomColor: p().border,
            flexDirection: "row",
            alignItems: "center",
            justifyContent: "space-evenly",
          }}
        >
          {renderStepPill(1, () => t("wizard.stepDevice"))}
          <Text style={{ fontSize: 12, color: p().textMuted }}>{">"}</Text>
          {renderStepPill(2, () => t("wizard.stepRules"))}
          <Text style={{ fontSize: 12, color: p().textMuted }}>{">"}</Text>
          {renderStepPill(3, () => t("wizard.stepPaths"))}
        </View>

        {/* STEP 1: 同步设备 */}
        {step() === 1 ? (
          <View style={{ flex: 1, paddingHorizontal: 22, paddingTop: 20, paddingBottom: 18, justifyContent: "space-between" }}>
            <View style={{ flex: 1, gap: 14 }}>
              <Text
                style={{
                  fontSize: 14,
                  fontWeight: "700",
                  color: p().textPrimary,
                }}
              >
                {t("wizard.connectedNas")}
              </Text>
              <Scroll style={{ flex: 1 }}>
                <View style={{ gap: 10 }}>
                  {store.accounts().map((acc) => {
                    const selected = () => nasAccId() === acc.id;
                    const initial = (acc.username || acc.nasName || "N").slice(0, 1).toLowerCase();
                    return (
                      <View
                        onPress={() => nasAccId.set(acc.id)}
                        style={{
                          flexDirection: "row",
                          alignItems: "center",
                          gap: 12,
                          paddingHorizontal: 10,
                          paddingVertical: 10,
                          borderRadius: 8,
                          backgroundColor: selected() ? p().surfaceAlt : "transparent",
                        }}
                      >
                        {/* Radio Circle */}
                        <View
                          style={{
                            width: 16,
                            height: 16,
                            borderRadius: 8,
                            borderWidth: selected() ? 5 : 1.5,
                            borderColor: selected() ? p().primary : p().borderStrong,
                            backgroundColor: selected() ? "#FFFFFF" : "transparent",
                          }}
                        />
                        {/* Teal Initial Avatar */}
                        <View
                          style={{
                            width: 34,
                            height: 34,
                            borderRadius: 17,
                            backgroundColor: "#6B908C",
                            alignItems: "center",
                            justifyContent: "center",
                          }}
                        >
                          <Text style={{ fontSize: 14, fontWeight: "700", color: "#FFFFFF" }}>
                            {initial}
                          </Text>
                        </View>
                        {/* Account Username & Endpoint */}
                        <View style={{ flex: 1, gap: 2 }}>
                          <Text
                            style={{
                              fontSize: 13,
                              fontWeight: "600",
                              color: p().textPrimary,
                            }}
                          >
                            {acc.username}
                          </Text>
                          <Text style={{ fontSize: 12, color: p().textMuted }}>
                            {`${acc.host}:${acc.port}`}
                          </Text>
                        </View>
                      </View>
                    );
                  })}
                </View>
              </Scroll>
            </View>

            {/* Step 1 Footer */}
            <View
              style={{
                flexDirection: "row",
                alignItems: "center",
                justifyContent: "space-between",
                paddingTop: 12,
              }}
            >
              <View
                testID="wizard-add-nas-btn"
                onPress={() => {
                  store.closeTaskWizard();
                  store.openConnectModal();
                }}
                style={{
                  paddingHorizontal: 16,
                  height: 36,
                  borderRadius: 6,
                  borderWidth: 1,
                  borderColor: p().borderStrong,
                  alignItems: "center",
                  justifyContent: "center",
                }}
              >
                <Text style={{ fontSize: 13, fontWeight: "600", color: p().primary }}>
                  {t("wizard.connectNasBtn")}
                </Text>
              </View>

              <View style={{ flexDirection: "row", gap: 10 }}>
                <View
                  onPress={() => store.closeTaskWizard()}
                  style={{
                    minWidth: 84,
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
                  testID="wizard-step1-next"
                  onPress={() => {
                    if (nasAccId() > 0) step.set(2);
                  }}
                  style={{
                    minWidth: 84,
                    height: 36,
                    borderRadius: 6,
                    backgroundColor: nasAccId() > 0 ? p().primary : p().surfaceAlt,
                    alignItems: "center",
                    justifyContent: "center",
                  }}
                >
                  <Text
                    style={{
                      fontSize: 13,
                      fontWeight: "600",
                      color: nasAccId() > 0 ? "#FFFFFF" : p().textMuted,
                    }}
                  >
                    {t("common.nextStep")}
                  </Text>
                </View>
              </View>
            </View>
          </View>
        ) : null}

        {/* STEP 2: 规则设置 (Screenshots 094651 / 095059 / 095107) */}
        {step() === 2 ? (
          <View
            testID="wizard-step-rules"
            style={{
              flex: 1,
              paddingHorizontal: 22,
              paddingTop: 20,
              paddingBottom: 18,
              justifyContent: "space-between",
            }}
          >
            <View style={{ gap: 18 }}>
              {/* Row 1: 同步任务名称 + 0 / 32 counter */}
              <View style={{ flexDirection: "row", alignItems: "center", gap: 14 }}>
                <Text
                  style={{
                    width: 84,
                    fontSize: 13,
                    fontWeight: "600",
                    color: p().textPrimary,
                  }}
                >
                  {t("wizard.taskNameLabel")}
                </Text>
                <View
                  style={{
                    flex: 1,
                    height: 38,
                    paddingHorizontal: 12,
                    borderRadius: 6,
                    borderWidth: 1,
                    borderColor: p().borderStrong,
                    backgroundColor: p().surfaceAlt,
                    flexDirection: "row",
                    alignItems: "center",
                    gap: 8,
                  }}
                >
                  <View style={{ flex: 1 }}>
                    <Input
                      testID="wizard-task-name-input"
                      value={taskName()}
                      placeholder={t("wizard.taskNamePlaceholder")}
                      onChange={(e) => taskName.set(e.value.slice(0, 32))}
                      style={{ fontSize: 13, color: p().textPrimary }}
                    />
                  </View>
                  <Text
                    testID="wizard-task-name-counter"
                    style={{ fontSize: 12, color: p().textMuted }}
                  >
                    {`${taskName().length} / 32`}
                  </Text>
                </View>
              </View>

              {/* Row 2: 同步模式 */}
              <View style={{ flexDirection: "row", alignItems: "flex-start", gap: 14 }}>
                <Text
                  style={{
                    width: 84,
                    fontSize: 13,
                    fontWeight: "600",
                    color: p().textPrimary,
                    paddingTop: 6,
                  }}
                >
                  {t("wizard.syncModeLabel")}
                </Text>
                <View style={{ flex: 1, gap: 12 }}>
                  <View style={{ flexDirection: "row", gap: 12 }}>
                    {MODE_OPTIONS.map((opt) => {
                      const active = () => mode() === opt.mode;
                      return (
                        <View
                          testID={`wizard-mode-${opt.mode}`}
                          onPress={() => mode.set(opt.mode)}
                          style={{
                            flex: 1,
                            height: 158,
                            borderRadius: 8,
                            borderWidth: 1,
                            borderColor: active() ? p().primary : p().border,
                            backgroundColor: p().surface,
                            padding: 12,
                            justifyContent: "space-between",
                          }}
                        >
                          {/* Card Header: Title + Radio Circle */}
                          <View
                            style={{
                              flexDirection: "row",
                              alignItems: "center",
                              justifyContent: "space-between",
                            }}
                          >
                            <Text
                              style={{
                                fontSize: 14,
                                fontWeight: "700",
                                color: p().textPrimary,
                              }}
                            >
                              {opt.getTitle()}
                            </Text>
                            <View
                              style={{
                                width: 16,
                                height: 16,
                                borderRadius: 8,
                                borderWidth: active() ? 5 : 1.5,
                                borderColor: active() ? p().primary : p().borderStrong,
                                backgroundColor: active() ? "#FFFFFF" : "transparent",
                              }}
                            />
                          </View>

                          {/* Centered Mode Artwork */}
                          <View style={{ alignItems: "center", justifyContent: "center", paddingBottom: 4 }}>
                            <Image
                              src={getSyncModeImage(opt.mode, store.darkMode(), active())}
                              style={{ width: 108, height: 78 }}
                            />
                          </View>
                        </View>
                      );
                    })}
                  </View>

                  {/* Mode Explanation Note */}
                  <Text
                    testID="wizard-mode-desc"
                    style={{ fontSize: 12, color: p().textMuted }}
                  >
                    {currentModeDesc()}
                  </Text>

                  {/* Divider */}
                  <View style={{ height: 1, backgroundColor: p().border }} />

                  {/* Conditional Option: 双向同步 -> 按需同步 + 更多说明; 仅下载/仅上传 -> 镜像同步 */}
                  {mode() === "twoWay" ? (
                    <View style={{ flexDirection: "row", alignItems: "center", gap: 10 }}>
                      <View
                        testID="wizard-open-cloud-checkbox"
                        onPress={() => openCloud.set(!openCloud())}
                        style={{ flexDirection: "row", alignItems: "center", gap: 8 }}
                      >
                        <View
                          style={{
                            width: 16,
                            height: 16,
                            borderRadius: 4,
                            borderWidth: 1,
                            borderColor: openCloud() ? p().primary : p().borderStrong,
                            backgroundColor: openCloud() ? p().primary : "transparent",
                            alignItems: "center",
                            justifyContent: "center",
                          }}
                        >
                          <Text style={{ fontSize: 10, color: "#FFFFFF" }}>
                            {openCloud() ? "✓" : ""}
                          </Text>
                        </View>
                        <Text style={{ fontSize: 13, color: p().textPrimary }}>
                          {t("wizard.onDemandSync")}
                        </Text>
                      </View>

                      <View
                        testID="wizard-on-demand-help-btn"
                        onPress={() => {
                          void openUrl(ON_DEMAND_HELP_URL).catch(() => {
                            store.showToast(
                              "info",
                              t("common.openInBrowser", {
                                url: ON_DEMAND_HELP_URL,
                              }),
                            );
                          });
                        }}
                      >
                        <Text style={{ fontSize: 13, color: p().primary }}>
                          {t("wizard.moreInfo")}
                        </Text>
                      </View>
                    </View>
                  ) : (
                    <View
                      testID="wizard-open-mirror-checkbox"
                      onPress={() => openMirror.set(!openMirror())}
                      style={{ flexDirection: "row", alignItems: "center", gap: 8 }}
                    >
                      <View
                        style={{
                          width: 16,
                          height: 16,
                          borderRadius: 4,
                          borderWidth: 1,
                          borderColor: openMirror() ? p().primary : p().borderStrong,
                          backgroundColor: openMirror() ? p().primary : "transparent",
                          alignItems: "center",
                          justifyContent: "center",
                        }}
                      >
                        <Text style={{ fontSize: 10, color: "#FFFFFF" }}>
                          {openMirror() ? "✓" : ""}
                        </Text>
                      </View>
                      <Text style={{ fontSize: 13, color: p().textPrimary }}>
                        {t("wizard.mirrorSync")}
                      </Text>
                    </View>
                  )}
                </View>
              </View>
            </View>

            {/* Step 2 Footer */}
            <View
              style={{
                flexDirection: "row",
                alignItems: "center",
                justifyContent: "space-between",
                paddingTop: 12,
              }}
            >
              {!skipDeviceStep ? (
                <View
                  testID="wizard-step2-prev"
                  onPress={() => step.set(1)}
                  style={{
                    minWidth: 84,
                    height: 36,
                    borderRadius: 6,
                    borderWidth: 1,
                    borderColor: p().borderStrong,
                    alignItems: "center",
                    justifyContent: "center",
                  }}
                >
                  <Text style={{ fontSize: 13, color: p().textPrimary }}>
                    {t("common.prevStep")}
                  </Text>
                </View>
              ) : (
                <View />
              )}

              <View style={{ flexDirection: "row", gap: 10 }}>
                <View
                  onPress={() => store.closeTaskWizard()}
                  style={{
                    minWidth: 84,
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
                  testID="wizard-step2-next"
                  onPress={handleStep2Next}
                  style={{
                    minWidth: 84,
                    height: 36,
                    borderRadius: 6,
                    backgroundColor: p().primary,
                    alignItems: "center",
                    justifyContent: "center",
                  }}
                >
                  <Text style={{ fontSize: 13, fontWeight: "600", color: "#FFFFFF" }}>
                    {t("common.nextStep")}
                  </Text>
                </View>
              </View>
            </View>
          </View>
        ) : null}

        {/* STEP 3: 同步路径 */}
        {step() === 3 ? (
          <View
            testID="wizard-step-paths"
            style={{
              flex: 1,
              paddingHorizontal: 22,
              paddingTop: 26,
              paddingBottom: 18,
              justifyContent: "space-between",
            }}
          >
            <View style={{ gap: 18 }}>
              {/* 电脑文件路径 */}
              <View style={{ flexDirection: "row", alignItems: "center", gap: 16 }}>
                <Text
                  style={{
                    width: 100,
                    fontSize: 13,
                    fontWeight: "600",
                    color: p().textPrimary,
                  }}
                >
                  {t("wizard.pcPathLabel")}
                </Text>
                <View
                  testID="wizard-pick-pc-path"
                  onPress={handlePickPcFolder}
                  style={{
                    flex: 1,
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
                  <Text
                    style={{
                      flex: 1,
                      fontSize: 13,
                      color: pcPath() ? p().textPrimary : p().textMuted,
                      numberOfLines: 1,
                    }}
                  >
                    {pcPath() || t("wizard.pcPathPlaceholder")}
                  </Text>
                  <Text style={{ fontSize: 15, color: p().textMuted }}>📁</Text>
                </View>
              </View>

              {/* NAS 文件路径 */}
              <View style={{ flexDirection: "row", alignItems: "center", gap: 16 }}>
                <Text
                  style={{
                    width: 100,
                    fontSize: 13,
                    fontWeight: "600",
                    color: p().textPrimary,
                  }}
                >
                  {t("wizard.nasPathLabel")}
                </Text>
                <View
                  testID="wizard-pick-nas-path"
                  onPress={openNasPickerModal}
                  style={{
                    flex: 1,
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
                  <Text
                    style={{
                      flex: 1,
                      fontSize: 13,
                      color: nasPath() ? p().textPrimary : p().textMuted,
                      numberOfLines: 1,
                    }}
                  >
                    {nasPath()
                      ? formatNasDisplayPath(nasPath())
                      : t("wizard.nasPathPlaceholder")}
                  </Text>
                  <Text style={{ fontSize: 15, color: p().textMuted }}>📁</Text>
                </View>
              </View>
            </View>

            {/* Step 3 Footer */}
            <View
              style={{
                flexDirection: "row",
                alignItems: "center",
                justifyContent: "space-between",
                paddingTop: 12,
              }}
            >
              <View style={{ flexDirection: "row", gap: 10 }}>
                <View
                  testID="wizard-step3-prev"
                  onPress={() => step.set(2)}
                  style={{
                    minWidth: 84,
                    height: 36,
                    borderRadius: 6,
                    borderWidth: 1,
                    borderColor: p().borderStrong,
                    alignItems: "center",
                    justifyContent: "center",
                  }}
                >
                  <Text style={{ fontSize: 13, color: p().textPrimary }}>
                    {t("common.prevStep")}
                  </Text>
                </View>
                <View
                  testID="wizard-open-filter-btn"
                  onPress={openFilterModal}
                  style={{
                    minWidth: 84,
                    height: 36,
                    paddingHorizontal: 14,
                    borderRadius: 6,
                    borderWidth: 1,
                    borderColor: p().borderStrong,
                    alignItems: "center",
                    justifyContent: "center",
                  }}
                >
                  <Text style={{ fontSize: 13, color: p().textPrimary }}>
                    {t("wizard.filterRulesBtn")}
                  </Text>
                </View>
              </View>

              <View style={{ flexDirection: "row", gap: 10 }}>
                <View
                  onPress={() => store.closeTaskWizard()}
                  style={{
                    minWidth: 84,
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
                  testID="wizard-submit-btn"
                  onPress={handleSubmit}
                  style={{
                    minWidth: 84,
                    height: 36,
                    borderRadius: 6,
                    backgroundColor: canCreateTask() ? p().primary : p().surfaceAlt,
                    alignItems: "center",
                    justifyContent: "center",
                  }}
                >
                  <Text
                    style={{
                      fontSize: 13,
                      fontWeight: "600",
                      color: canCreateTask() ? "#FFFFFF" : p().textMuted,
                    }}
                  >
                    {editing ? t("common.save") : t("common.create")}
                  </Text>
                </View>
              </View>
            </View>
          </View>
        ) : null}
      </View>

      {/* SUB-MODAL A: 选择 NAS 文件夹 (Screenshot 095451.png) */}
      {nasPickerOpen() ? (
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
            {/* Header */}
            <View
              style={{
                flexDirection: "row",
                alignItems: "center",
                justifyContent: "space-between",
              }}
            >
              <Text style={{ fontSize: 15, fontWeight: "700", color: p().textPrimary }}>
                {t("wizard.nasPickerTitle")}
              </Text>
              <View
                testID="close-nas-picker-modal"
                onPress={() => nasPickerOpen.set(false)}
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

            {/* Split Pane: Left (我的文件 / 团队文件) | Right (Folder List) */}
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
              {/* Left Sidebar */}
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
                    loadRemoteDirs("", false);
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
                        remoteTab() === "mine" ? p().textPrimary : p().textSecondary,
                    }}
                  >
                    {t("nasPath.myFiles")}
                  </Text>
                </View>

                <View
                  testID="nas-picker-tab-team"
                  onPress={() => {
                    remoteTab.set("team");
                    loadRemoteDirs("", true);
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
                        remoteTab() === "team" ? p().textPrimary : p().textSecondary,
                    }}
                  >
                    {t("nasPath.teamFiles")}
                  </Text>
                </View>
              </View>

              {/* Right Folder Tree / List */}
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
                          loadRemoteDirs("", remoteTab() === "team");
                        } else {
                          loadRemoteDirs(parts.slice(0, -1).join("/"), remoteTab() === "team");
                        }
                      }}
                    >
                      <Text style={{ fontSize: 11, fontWeight: "600", color: p().primary }}>
                        {t("wizard.goUp")}
                      </Text>
                    </View>
                  </View>
                ) : null}

                <Scroll style={{ flex: 1 }}>
                  <View style={{ gap: 4 }}>
                    {remoteLoading() ? (
                      <Text style={{ fontSize: 12, color: p().textMuted, padding: 12 }}>
                        {t("wizard.loadingNasFolders")}
                      </Text>
                    ) : remoteEntries().filter((e) => e.isDir).length === 0 ? (
                      <Text style={{ fontSize: 12, color: p().textMuted, padding: 12 }}>
                        {t("wizard.emptyNasFolders")}
                      </Text>
                    ) : (
                      remoteEntries()
                        .filter((e) => e.isDir)
                        .map((entry) => {
                          const isSelected = () => pendingNasSelection() === entry.path;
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
                                  loadRemoteDirs(entry.path, remoteTab() === "team")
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

            {/* Sub-Modal A Footer: 新建文件夹 | 取消 + 选择 */}
            <View
              style={{
                flexDirection: "row",
                alignItems: "center",
                justifyContent: "space-between",
              }}
            >
              <View
                testID="nas-picker-new-folder-btn"
                onPress={openNewFolderModal}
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
                  onPress={() => nasPickerOpen.set(false)}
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
                    nasPath.set(pendingNasSelection());
                    nasPickerOpen.set(false);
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
        </View>
      ) : null}

      {/* SUB-MODAL B: 新建目录 (Screenshot 095542.png) */}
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
            {/* Header */}
            <View
              style={{
                flexDirection: "row",
                alignItems: "center",
                justifyContent: "space-between",
              }}
            >
              <Text style={{ fontSize: 15, fontWeight: "700", color: p().textPrimary }}>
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
                <Text style={{ fontSize: 16, color: p().textSecondary }}>×</Text>
              </View>
            </View>

            {/* 文件夹名称 * */}
            <View style={{ gap: 6 }}>
              <View style={{ flexDirection: "row", gap: 4 }}>
                <Text style={{ fontSize: 12, fontWeight: "600", color: p().textPrimary }}>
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

            {/* 文件夹位置 */}
            <View style={{ gap: 6 }}>
              <Text style={{ fontSize: 12, fontWeight: "600", color: p().textPrimary }}>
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
                <View style={{ flexDirection: "row", alignItems: "center", gap: 8, flex: 1 }}>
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

            {/* Footer */}
            <View style={{ flexDirection: "row", justifyContent: "flex-end", gap: 10 }}>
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
                <Text style={{ fontSize: 13, fontWeight: "600", color: "#FFFFFF" }}>
                  {t("common.confirm")}
                </Text>
              </View>
            </View>
          </View>
        </View>
      ) : null}

      {/* SUB-MODAL C: 过滤规则 (Screenshots 095722.png & 095846.png) */}
      {filterModalOpen() ? (
        <View
          testID="filter-rules-modal"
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
              height: 450,
              backgroundColor: p().surface,
              borderRadius: 10,
              borderWidth: 1,
              borderColor: p().borderStrong,
              overflow: "hidden",
              flexDirection: "column",
            }}
          >
            {/* Header */}
            <View
              style={{
                height: 46,
                paddingHorizontal: 16,
                flexDirection: "row",
                alignItems: "center",
                justifyContent: "space-between",
              }}
            >
              <View style={{ width: 26 }} />
              <Text style={{ fontSize: 15, fontWeight: "700", color: p().textPrimary }}>
                {t("wizard.filterModalTitle")}
              </Text>
              <View
                testID="close-filter-modal"
                onPress={() => filterModalOpen.set(false)}
                style={{
                  width: 26,
                  height: 26,
                  alignItems: "center",
                  justifyContent: "center",
                }}
              >
                <Text style={{ fontSize: 16, color: p().textSecondary }}>×</Text>
              </View>
            </View>

            {/* Tab Bar */}
            <View
              style={{
                flexDirection: "row",
                gap: 24,
                paddingHorizontal: 20,
                borderBottomWidth: 1,
                borderBottomColor: p().border,
              }}
            >
              <View
                testID="filter-tab-rules"
                onPress={() => filterTab.set("rules")}
                style={{
                  paddingVertical: 10,
                  borderBottomWidth: 2,
                  borderBottomColor:
                    filterTab() === "rules" ? p().primary : "transparent",
                }}
              >
                <Text
                  style={{
                    fontSize: 13,
                    fontWeight: filterTab() === "rules" ? "700" : "500",
                    color:
                      filterTab() === "rules" ? p().textPrimary : p().textMuted,
                  }}
                >
                  {t("wizard.filterTabRules")}
                </Text>
              </View>

              <View
                testID="filter-tab-selective"
                onPress={() => filterTab.set("selective")}
                style={{
                  paddingVertical: 10,
                  borderBottomWidth: 2,
                  borderBottomColor:
                    filterTab() === "selective" ? p().primary : "transparent",
                }}
              >
                <Text
                  style={{
                    fontSize: 13,
                    fontWeight: filterTab() === "selective" ? "700" : "500",
                    color:
                      filterTab() === "selective" ? p().textPrimary : p().textMuted,
                  }}
                >
                  {t("wizard.filterTabSelective")}
                </Text>
              </View>
            </View>

            {/* Body */}
            <View style={{ flex: 1, padding: 20, justifyContent: "space-between" }}>
              {filterTab() === "rules" ? (
                <View style={{ gap: 16 }}>
                  {/* 排除小于 */}
                  <View style={{ flexDirection: "row", alignItems: "center", gap: 10 }}>
                    <View
                      testID="filter-toggle-lower"
                      onPress={() => draftEnableSizeLower.set(!draftEnableSizeLower())}
                      style={{ flexDirection: "row", alignItems: "center", gap: 8 }}
                    >
                      <View
                        style={{
                          width: 16,
                          height: 16,
                          borderRadius: 4,
                          borderWidth: 1,
                          borderColor: draftEnableSizeLower()
                            ? p().primary
                            : p().borderStrong,
                          backgroundColor: draftEnableSizeLower()
                            ? p().primary
                            : "transparent",
                          alignItems: "center",
                          justifyContent: "center",
                        }}
                      >
                        <Text style={{ fontSize: 10, color: "#FFFFFF" }}>
                          {draftEnableSizeLower() ? "✓" : ""}
                        </Text>
                      </View>
                      <Text style={{ fontSize: 13, color: p().textPrimary }}>
                        {t("wizard.excludeSmaller")}
                      </Text>
                    </View>

                    <View
                      style={{
                        width: 108,
                        height: 34,
                        paddingHorizontal: 10,
                        borderRadius: 6,
                        borderWidth: 1,
                        borderColor: p().borderStrong,
                        backgroundColor: p().surfaceAlt,
                        justifyContent: "center",
                      }}
                    >
                      <Input
                        value={draftSizeLowerVal()}
                        placeholder="10"
                        onChange={(e) => draftSizeLowerVal.set(e.value)}
                        style={{ fontSize: 13, color: p().textPrimary }}
                      />
                    </View>

                    <View
                      testID="filter-lower-unit-btn"
                      onPress={() =>
                        draftSizeLowerUnit.set(nextSizeUnit(draftSizeLowerUnit()))
                      }
                      style={{
                        width: 66,
                        height: 34,
                        paddingHorizontal: 10,
                        borderRadius: 6,
                        borderWidth: 1,
                        borderColor: p().borderStrong,
                        backgroundColor: p().surfaceAlt,
                        flexDirection: "row",
                        alignItems: "center",
                        justifyContent: "space-between",
                      }}
                    >
                      <Text style={{ fontSize: 12, color: p().textSecondary }}>
                        {draftSizeLowerUnit()}
                      </Text>
                      <Text style={{ fontSize: 10, color: p().textMuted }}>⌄</Text>
                    </View>

                    <Text style={{ fontSize: 13, color: p().textPrimary }}>
                      {t("wizard.filesSuffix")}
                    </Text>
                  </View>

                  {/* 排除大于 */}
                  <View style={{ flexDirection: "row", alignItems: "center", gap: 10 }}>
                    <View
                      testID="filter-toggle-upper"
                      onPress={() => draftEnableSizeUpper.set(!draftEnableSizeUpper())}
                      style={{ flexDirection: "row", alignItems: "center", gap: 8 }}
                    >
                      <View
                        style={{
                          width: 16,
                          height: 16,
                          borderRadius: 4,
                          borderWidth: 1,
                          borderColor: draftEnableSizeUpper()
                            ? p().primary
                            : p().borderStrong,
                          backgroundColor: draftEnableSizeUpper()
                            ? p().primary
                            : "transparent",
                          alignItems: "center",
                          justifyContent: "center",
                        }}
                      >
                        <Text style={{ fontSize: 10, color: "#FFFFFF" }}>
                          {draftEnableSizeUpper() ? "✓" : ""}
                        </Text>
                      </View>
                      <Text style={{ fontSize: 13, color: p().textPrimary }}>
                        {t("wizard.excludeLarger")}
                      </Text>
                    </View>

                    <View
                      style={{
                        width: 108,
                        height: 34,
                        paddingHorizontal: 10,
                        borderRadius: 6,
                        borderWidth: 1,
                        borderColor: p().borderStrong,
                        backgroundColor: p().surfaceAlt,
                        justifyContent: "center",
                      }}
                    >
                      <Input
                        value={draftSizeUpperVal()}
                        placeholder="10"
                        onChange={(e) => draftSizeUpperVal.set(e.value)}
                        style={{ fontSize: 13, color: p().textPrimary }}
                      />
                    </View>

                    <View
                      testID="filter-upper-unit-btn"
                      onPress={() =>
                        draftSizeUpperUnit.set(nextSizeUnit(draftSizeUpperUnit()))
                      }
                      style={{
                        width: 66,
                        height: 34,
                        paddingHorizontal: 10,
                        borderRadius: 6,
                        borderWidth: 1,
                        borderColor: p().borderStrong,
                        backgroundColor: p().surfaceAlt,
                        flexDirection: "row",
                        alignItems: "center",
                        justifyContent: "space-between",
                      }}
                    >
                      <Text style={{ fontSize: 12, color: p().textSecondary }}>
                        {draftSizeUpperUnit()}
                      </Text>
                      <Text style={{ fontSize: 10, color: p().textMuted }}>⌄</Text>
                    </View>

                    <Text style={{ fontSize: 13, color: p().textPrimary }}>
                      {t("wizard.filesSuffix")}
                    </Text>
                  </View>

                  {/* 排除前缀带 “.” 的隐藏文件和文件夹 */}
                  <View
                    testID="filter-toggle-dotfiles"
                    onPress={() => draftIgnoreDotfiles.set(!draftIgnoreDotfiles())}
                    style={{ flexDirection: "row", alignItems: "center", gap: 8 }}
                  >
                    <View
                      style={{
                        width: 16,
                        height: 16,
                        borderRadius: 4,
                        borderWidth: 1,
                        borderColor: draftIgnoreDotfiles()
                          ? p().primary
                          : p().borderStrong,
                        backgroundColor: draftIgnoreDotfiles()
                          ? p().primary
                          : "transparent",
                        alignItems: "center",
                        justifyContent: "center",
                      }}
                    >
                      <Text style={{ fontSize: 10, color: "#FFFFFF" }}>
                        {draftIgnoreDotfiles() ? "✓" : ""}
                      </Text>
                    </View>
                    <Text style={{ fontSize: 13, color: p().textPrimary }}>
                      {t("wizard.excludeDotfiles")}
                    </Text>
                  </View>

                  {/* 排除文件类型 + Tag Chips */}
                  <View style={{ gap: 8 }}>
                    <View
                      testID="filter-toggle-ext"
                      onPress={() => draftEnableIgnoreExt.set(!draftEnableIgnoreExt())}
                      style={{ flexDirection: "row", alignItems: "center", gap: 8 }}
                    >
                      <View
                        style={{
                          width: 16,
                          height: 16,
                          borderRadius: 4,
                          borderWidth: 1,
                          borderColor: draftEnableIgnoreExt()
                            ? p().primary
                            : p().borderStrong,
                          backgroundColor: draftEnableIgnoreExt()
                            ? p().primary
                            : "transparent",
                          alignItems: "center",
                          justifyContent: "center",
                        }}
                      >
                        <Text style={{ fontSize: 10, color: "#FFFFFF" }}>
                          {draftEnableIgnoreExt() ? "✓" : ""}
                        </Text>
                      </View>
                      <Text style={{ fontSize: 13, color: p().textPrimary }}>
                        {t("wizard.excludeExtLabel")}
                      </Text>
                    </View>

                    <View
                      style={{
                        marginLeft: 24,
                        gap: 8,
                      }}
                    >
                      <View
                        style={{
                          minHeight: 38,
                          paddingHorizontal: 8,
                          paddingVertical: 6,
                          borderRadius: 6,
                          borderWidth: 1,
                          borderColor: p().borderStrong,
                          backgroundColor: p().surfaceAlt,
                          flexDirection: "row",
                          flexWrap: "wrap",
                          alignItems: "center",
                          gap: 6,
                        }}
                      >
                        {draftIgnoreExtTags().map((tag) => (
                          <View
                            style={{
                              flexDirection: "row",
                              alignItems: "center",
                              gap: 6,
                              paddingHorizontal: 8,
                              paddingVertical: 3,
                              borderRadius: 4,
                              backgroundColor: p().surface,
                              borderWidth: 1,
                              borderColor: p().border,
                            }}
                          >
                            <Text style={{ fontSize: 12, color: p().textPrimary }}>
                              {tag}
                            </Text>
                            <View
                              onPress={() =>
                                draftIgnoreExtTags.set(
                                  draftIgnoreExtTags().filter((tagItem) => tagItem !== tag),
                                )
                              }
                            >
                              <Text style={{ fontSize: 11, color: p().textMuted }}>×</Text>
                            </View>
                          </View>
                        ))}
                        <View style={{ minWidth: 100, flex: 1 }}>
                          <Input
                            testID="filter-ext-input"
                            value={draftExtInput()}
                            placeholder={t("wizard.excludeExtPlaceholder")}
                            onChange={(e) => {
                              if (e.value.includes(",")) {
                                commitDraftExtInput(e.value);
                              } else {
                                draftExtInput.set(e.value);
                              }
                            }}
                            style={{ fontSize: 12, color: p().textPrimary }}
                          />
                        </View>
                      </View>
                      <Text style={{ fontSize: 11, color: p().textMuted }}>
                        {t("wizard.excludeExtHint")}
                      </Text>
                    </View>
                  </View>
                </View>
              ) : (
                /* Tab 2: 选择性同步 */
                <View
                  testID="filter-selective-panel"
                  style={{
                    flex: 1,
                    borderRadius: 8,
                    borderWidth: 1,
                    borderColor: p().border,
                    backgroundColor: p().surfaceAlt,
                    padding: 18,
                    marginBottom: 14,
                    gap: 12,
                  }}
                >
                  <View
                    onPress={() => draftSelectiveEnabled.set(!draftSelectiveEnabled())}
                    style={{ flexDirection: "row", alignItems: "center", gap: 10 }}
                  >
                    <View
                      style={{
                        width: 16,
                        height: 16,
                        borderRadius: 4,
                        borderWidth: 1,
                        borderColor: draftSelectiveEnabled()
                          ? p().primary
                          : p().borderStrong,
                        backgroundColor: draftSelectiveEnabled()
                          ? p().primary
                          : "transparent",
                        alignItems: "center",
                        justifyContent: "center",
                      }}
                    >
                      <Text style={{ fontSize: 10, color: "#FFFFFF" }}>
                        {draftSelectiveEnabled() ? "✓" : ""}
                      </Text>
                    </View>
                    <View
                      style={{
                        width: 24,
                        height: 24,
                        borderRadius: 12,
                        backgroundColor: p().primary,
                        alignItems: "center",
                        justifyContent: "center",
                      }}
                    >
                      <Text style={{ fontSize: 12, fontWeight: "700", color: "#FFFFFF" }}>
                        {mode() === "twoWay" ? "⇄" : mode() === "downloadOnly" ? "↓" : "↑"}
                      </Text>
                    </View>
                    <Text
                      testID="selective-sync-mode-label"
                      style={{ fontSize: 14, fontWeight: "600", color: p().textPrimary }}
                    >
                      {formatSyncModeLabel(mode())}
                    </Text>
                  </View>

                  {nasPath() ? (
                    <Text style={{ fontSize: 12, color: p().textMuted, marginLeft: 26 }}>
                      {t("wizard.syncRootPrefix", {
                        path: formatNasDisplayPath(nasPath()),
                      })}
                    </Text>
                  ) : null}
                </View>
              )}

              {/* Sub-Modal C Footer */}
              <View style={{ flexDirection: "row", justifyContent: "flex-end", gap: 10 }}>
                <View
                  onPress={() => filterModalOpen.set(false)}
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
                  testID="filter-modal-confirm-btn"
                  onPress={handleConfirmFilterModal}
                  style={{
                    minWidth: 76,
                    height: 36,
                    borderRadius: 6,
                    backgroundColor: p().primary,
                    alignItems: "center",
                    justifyContent: "center",
                  }}
                >
                  <Text style={{ fontSize: 13, fontWeight: "600", color: "#FFFFFF" }}>
                    {t("common.confirm")}
                  </Text>
                </View>
              </View>
            </View>
          </View>
        </View>
      ) : null}
    </View>
  );
}
