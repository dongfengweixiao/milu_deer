import { signal, Text, View, type Accessor } from "nsh";
import { Input } from "nsh/base";
import type { SyncMode } from "../../../adapters/syncGateway";
import { formatNasDisplayPath } from "../../assets";
import { t } from "../../i18n";
import { formatSyncModeLabel, getPalette } from "../../theme";

export type SizeUnit = "KB" | "MB" | "GB";

const SIZE_UNITS: readonly SizeUnit[] = ["KB", "MB", "GB"];

export function unitMultiplier(unit: SizeUnit): number {
  if (unit === "KB") return 1024;
  if (unit === "MB") return 1024 * 1024;
  return 1024 * 1024 * 1024;
}

export function splitBytesToUnit(
  bytes: number,
  fallbackUnit: SizeUnit,
): { val: string; unit: SizeUnit } {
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

export interface FilterRuleDraft {
  ignoreDotfiles: boolean;
  enableIgnoreExt: boolean;
  ignoreExtTags: string[];
  enableSizeLower: boolean;
  sizeLowerVal: string;
  sizeLowerUnit: SizeUnit;
  enableSizeUpper: boolean;
  sizeUpperVal: string;
  sizeUpperUnit: SizeUnit;
  selectiveEnabled: boolean;
}

export interface FilterRulesModalProps {
  darkMode: Accessor<boolean>;
  mode: Accessor<SyncMode>;
  nasPath: Accessor<string>;
  initial: FilterRuleDraft;
  onConfirm: (next: FilterRuleDraft) => void;
  onClose: () => void;
}

export function FilterRulesModal(props: FilterRulesModalProps) {
  const p = () => getPalette(props.darkMode());

  const filterTab = signal<"rules" | "selective">("rules");
  const draftIgnoreDotfiles = signal<boolean>(props.initial.ignoreDotfiles);
  const draftEnableIgnoreExt = signal<boolean>(props.initial.enableIgnoreExt);
  const draftIgnoreExtTags = signal<string[]>([...props.initial.ignoreExtTags]);
  const draftExtInput = signal<string>("");
  const draftEnableSizeLower = signal<boolean>(props.initial.enableSizeLower);
  const draftSizeLowerVal = signal<string>(props.initial.sizeLowerVal);
  const draftSizeLowerUnit = signal<SizeUnit>(props.initial.sizeLowerUnit);
  const draftEnableSizeUpper = signal<boolean>(props.initial.enableSizeUpper);
  const draftSizeUpperVal = signal<string>(props.initial.sizeUpperVal);
  const draftSizeUpperUnit = signal<SizeUnit>(props.initial.sizeUpperUnit);
  const draftSelectiveEnabled = signal<boolean>(props.initial.selectiveEnabled);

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

  const handleConfirm = () => {
    if (draftExtInput().trim().length > 0) {
      commitDraftExtInput(draftExtInput());
    }
    props.onConfirm({
      ignoreDotfiles: draftIgnoreDotfiles(),
      enableIgnoreExt: draftEnableIgnoreExt(),
      ignoreExtTags: [...draftIgnoreExtTags()],
      enableSizeLower: draftEnableSizeLower(),
      sizeLowerVal: draftSizeLowerVal(),
      sizeLowerUnit: draftSizeLowerUnit(),
      enableSizeUpper: draftEnableSizeUpper(),
      sizeUpperVal: draftSizeUpperVal(),
      sizeUpperUnit: draftSizeUpperUnit(),
      selectiveEnabled: draftSelectiveEnabled(),
    });
  };

  return (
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
          <Text
            style={{ fontSize: 15, fontWeight: "700", color: p().textPrimary }}
          >
            {t("wizard.filterModalTitle")}
          </Text>
          <View
            testID="close-filter-modal"
            onPress={props.onClose}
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

        <View style={{ flex: 1, padding: 20, justifyContent: "space-between" }}>
          {filterTab() === "rules" ? (
            <View style={{ gap: 16 }}>
              <View
                style={{ flexDirection: "row", alignItems: "center", gap: 10 }}
              >
                <View
                  testID="filter-toggle-lower"
                  onPress={() =>
                    draftEnableSizeLower.set(!draftEnableSizeLower())
                  }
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

              <View
                style={{ flexDirection: "row", alignItems: "center", gap: 10 }}
              >
                <View
                  testID="filter-toggle-upper"
                  onPress={() =>
                    draftEnableSizeUpper.set(!draftEnableSizeUpper())
                  }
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

              <View style={{ gap: 8 }}>
                <View
                  testID="filter-toggle-ext"
                  onPress={() =>
                    draftEnableIgnoreExt.set(!draftEnableIgnoreExt())
                  }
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

                <View style={{ marginLeft: 24, gap: 8 }}>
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
                              draftIgnoreExtTags().filter(
                                (tagItem) => tagItem !== tag,
                              ),
                            )
                          }
                        >
                          <Text style={{ fontSize: 11, color: p().textMuted }}>
                            ×
                          </Text>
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
                onPress={() =>
                  draftSelectiveEnabled.set(!draftSelectiveEnabled())
                }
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
                  <Text
                    style={{
                      fontSize: 12,
                      fontWeight: "700",
                      color: "#FFFFFF",
                    }}
                  >
                    {props.mode() === "twoWay"
                      ? "⇄"
                      : props.mode() === "downloadOnly"
                        ? "↓"
                        : "↑"}
                  </Text>
                </View>
                <Text
                  testID="selective-sync-mode-label"
                  style={{
                    fontSize: 14,
                    fontWeight: "600",
                    color: p().textPrimary,
                  }}
                >
                  {formatSyncModeLabel(props.mode())}
                </Text>
              </View>

              {props.nasPath() ? (
                <Text
                  style={{
                    fontSize: 12,
                    color: p().textMuted,
                    marginLeft: 26,
                  }}
                >
                  {t("wizard.syncRootPrefix", {
                    path: formatNasDisplayPath(props.nasPath()),
                  })}
                </Text>
              ) : null}
            </View>
          )}

          <View
            style={{ flexDirection: "row", justifyContent: "flex-end", gap: 10 }}
          >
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
              testID="filter-modal-confirm-btn"
              onPress={handleConfirm}
              style={{
                minWidth: 76,
                height: 36,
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
    </View>
  );
}
