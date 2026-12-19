import { Image, openUrl, Text, View, type Accessor } from "nsh";
import { Input } from "nsh/base";
import type { SyncMode } from "../../../adapters/syncGateway";
import { getSyncModeImage } from "../../assets";
import { t } from "../../i18n";
import { getPalette } from "../../theme";

const ON_DEMAND_HELP_URL =
  "https://help.fnnas.com/articles/v1/sync/on-demand-sync";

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

export interface StepRulesProps {
  darkMode: Accessor<boolean>;
  skipDeviceStep: boolean;
  taskName: Accessor<string>;
  mode: Accessor<SyncMode>;
  openCloud: Accessor<boolean>;
  openMirror: Accessor<boolean>;
  onTaskNameChange: (val: string) => void;
  onModeChange: (val: SyncMode) => void;
  onToggleCloud: () => void;
  onToggleMirror: () => void;
  onShowToast: (type: "info" | "success" | "error", text: string) => void;
  onPrev: () => void;
  onCancel: () => void;
  onNext: () => void;
}

export function StepRules(props: StepRulesProps) {
  const p = () => getPalette(props.darkMode());

  const currentModeDesc = () => {
    const spec =
      MODE_OPTIONS.find((m) => m.mode === props.mode()) ?? MODE_OPTIONS[0];
    if (spec.mode !== "twoWay" && props.openMirror() && spec.getMirrorDesc) {
      return spec.getMirrorDesc();
    }
    return spec.getDesc();
  };

  return (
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
                value={props.taskName()}
                placeholder={t("wizard.taskNamePlaceholder")}
                onChange={(e) => props.onTaskNameChange(e.value.slice(0, 32))}
                style={{ fontSize: 13, color: p().textPrimary }}
              />
            </View>
            <Text
              testID="wizard-task-name-counter"
              style={{ fontSize: 12, color: p().textMuted }}
            >
              {`${props.taskName().length} / 32`}
            </Text>
          </View>
        </View>

        <View
          style={{ flexDirection: "row", alignItems: "flex-start", gap: 14 }}
        >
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
                const active = () => props.mode() === opt.mode;
                return (
                  <View
                    testID={`wizard-mode-${opt.mode}`}
                    onPress={() => props.onModeChange(opt.mode)}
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
                          borderColor: active()
                            ? p().primary
                            : p().borderStrong,
                          backgroundColor: active() ? "#FFFFFF" : "transparent",
                        }}
                      />
                    </View>

                    <View
                      style={{
                        alignItems: "center",
                        justifyContent: "center",
                        paddingBottom: 4,
                      }}
                    >
                      <Image
                        src={getSyncModeImage(
                          opt.mode,
                          props.darkMode(),
                          active(),
                        )}
                        style={{ width: 108, height: 78 }}
                      />
                    </View>
                  </View>
                );
              })}
            </View>

            <Text
              testID="wizard-mode-desc"
              style={{ fontSize: 12, color: p().textMuted }}
            >
              {currentModeDesc()}
            </Text>

            <View style={{ height: 1, backgroundColor: p().border }} />

            {props.mode() === "twoWay" ? (
              <View
                style={{ flexDirection: "row", alignItems: "center", gap: 10 }}
              >
                <View
                  testID="wizard-open-cloud-checkbox"
                  onPress={props.onToggleCloud}
                  style={{ flexDirection: "row", alignItems: "center", gap: 8 }}
                >
                  <View
                    style={{
                      width: 16,
                      height: 16,
                      borderRadius: 4,
                      borderWidth: 1,
                      borderColor: props.openCloud()
                        ? p().primary
                        : p().borderStrong,
                      backgroundColor: props.openCloud()
                        ? p().primary
                        : "transparent",
                      alignItems: "center",
                      justifyContent: "center",
                    }}
                  >
                    <Text style={{ fontSize: 10, color: "#FFFFFF" }}>
                      {props.openCloud() ? "✓" : ""}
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
                      props.onShowToast(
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
                onPress={props.onToggleMirror}
                style={{ flexDirection: "row", alignItems: "center", gap: 8 }}
              >
                <View
                  style={{
                    width: 16,
                    height: 16,
                    borderRadius: 4,
                    borderWidth: 1,
                    borderColor: props.openMirror()
                      ? p().primary
                      : p().borderStrong,
                    backgroundColor: props.openMirror()
                      ? p().primary
                      : "transparent",
                    alignItems: "center",
                    justifyContent: "center",
                  }}
                >
                  <Text style={{ fontSize: 10, color: "#FFFFFF" }}>
                    {props.openMirror() ? "✓" : ""}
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

      <View
        style={{
          flexDirection: "row",
          alignItems: "center",
          justifyContent: "space-between",
          paddingTop: 12,
        }}
      >
        {!props.skipDeviceStep ? (
          <View
            testID="wizard-step2-prev"
            onPress={props.onPrev}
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
            onPress={props.onCancel}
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
            onPress={props.onNext}
            style={{
              minWidth: 84,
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
              {t("common.nextStep")}
            </Text>
          </View>
        </View>
      </View>
    </View>
  );
}
