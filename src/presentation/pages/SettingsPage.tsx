import {
  computed,
  effect,
  Image,
  linkedSignal,
  Overlay,
  Scroll,
  signal,
  Text,
  View,
  type Accessor,
  type ViewRef,
} from "nsh";
import { Input, Switch } from "nsh/base";
import { ASSETS } from "../assets";
import {
  applyLanguagePreference,
  normalizeLanguageSetting,
  t,
  type LanguageSetting,
} from "../i18n";
import type { SyncStore } from "../state/createSyncStore";
import { getPalette } from "../theme";

export interface SettingsPageProps {
  store: SyncStore;
}

const LANGUAGE_OPTIONS: readonly {
  getLabel: () => string;
  value: LanguageSetting;
}[] = [
  { getLabel: () => t("settings.languageSystem"), value: "system" },
  { getLabel: () => t("settings.languageZhCN"), value: "zh-CN" },
  { getLabel: () => t("settings.languageEn"), value: "en" },
];

const LOG_COUNT_OPTIONS: readonly { getLabel: () => string; value: number }[] = [
  { getLabel: () => t("settings.logCount1M"), value: 1_000_000 },
  { getLabel: () => t("settings.logCount3M"), value: 3_000_000 },
  { getLabel: () => t("settings.logCount5M"), value: 5_000_000 },
];

const LOG_DAY_OPTIONS: readonly { getLabel: () => string; value: number }[] = [
  { getLabel: () => t("settings.logDay30"), value: 30 },
  { getLabel: () => t("settings.logDay90"), value: 90 },
  { getLabel: () => t("settings.logDay180"), value: 180 },
  { getLabel: () => t("settings.logDay360"), value: 360 },
];

function formatLanguageLabel(raw: string): string {
  const normalized = normalizeLanguageSetting(raw);
  const matched = LANGUAGE_OPTIONS.find((o) => o.value === normalized);
  return matched ? matched.getLabel() : t("settings.languageSystem");
}

function formatLogCountLabel(size: number): string {
  if (size <= 0) return t("common.unlimited");
  const matched = LOG_COUNT_OPTIONS.find((o) => o.value === size);
  if (matched) return matched.getLabel();
  return t("settings.logCountUnit", {
    count: String(Math.max(1, Math.round(size / 10_000))),
  });
}

function formatLogDayLabel(days: number): string {
  if (days <= 0) return t("common.unlimited");
  const matched = LOG_DAY_OPTIONS.find((o) => o.value === days);
  if (matched) return matched.getLabel();
  return t("settings.logDayUnit", { days: String(days) });
}

interface SettingSwitchRowProps {
  testID: string;
  label: Accessor<string>;
  desc: Accessor<string>;
  value: Accessor<boolean>;
  darkMode: Accessor<boolean>;
  showDivider: boolean;
  onChange: (checked: boolean) => void;
}

function SettingSwitchRow(props: SettingSwitchRowProps) {
  const p = () => getPalette(props.darkMode());

  return (
    <View
      style={{
        flexDirection: "row",
        alignItems: "center",
        justifyContent: "space-between",
        paddingVertical: 6,
        borderBottomWidth: props.showDivider ? 1 : 0,
        borderBottomColor: p().border,
      }}
    >
      <View style={{ gap: 2 }}>
        <Text
          style={{
            fontSize: 13,
            fontWeight: "600",
            color: p().textPrimary,
          }}
        >
          {props.label()}
        </Text>
        <Text style={{ fontSize: 11, color: p().textMuted }}>
          {props.desc()}
        </Text>
      </View>
      <Switch
        testID={props.testID}
        checked={props.value()}
        accessibilityLabel={props.label()}
        hitSlop={6}
        onChange={(e) => props.onChange(e.checked)}
        style={{ cursor: "pointer" }}
        trackStyle={{
          width: 40,
          height: 22,
          borderRadius: 11,
          padding: 2,
          flexDirection: "row",
          alignItems: "center",
          backgroundColor: props.value() ? p().primary : p().borderStrong,
          transitionProperty: "background-color",
          transitionDuration: 150,
        }}
        thumbStyle={{
          width: 18,
          height: 18,
          borderRadius: 9,
          backgroundColor: "#FFFFFF",
          boxShadow: [{ x: 0, y: 1, blur: 2, color: "rgba(0, 0, 0, 0.22)" }],
          transform: [{ translateX: props.value() ? 18 : 0 }],
          transitionProperty: "transform",
          transitionDuration: 150,
        }}
      />
    </View>
  );
}

export function SettingsPage(props: SettingsPageProps) {
  const { store } = props;
  const p = () => getPalette(store.darkMode());

  const persistedAutoStart = computed(() => store.settings().autoStart);
  const persistedAutoUpdate = computed(() => store.settings().autoUpdate);
  const persistedUploadLimit = computed(
    () => store.settings().globalUploadSpeedLimit,
  );
  const persistedDownloadLimit = computed(
    () => store.settings().globalDownloadSpeedLimit,
  );
  const persistedLogSaveSize = computed(() => store.settings().logSaveSize);
  const persistedLogSaveDay = computed(() => store.settings().logSaveDay);

  const autoStart = linkedSignal(() => persistedAutoStart());
  const autoUpdate = linkedSignal(() => persistedAutoUpdate());

  // Global speed limits (checkbox checked => limited; unchecked => unlimited "-1")
  const uploadLimited = linkedSignal(() => persistedUploadLimit() > 0);
  const uploadLimitText = linkedSignal(() =>
    persistedUploadLimit() > 0 ? String(persistedUploadLimit()) : "1024",
  );
  const downloadLimited = linkedSignal(() => persistedDownloadLimit() > 0);
  const downloadLimitText = linkedSignal(() =>
    persistedDownloadLimit() > 0 ? String(persistedDownloadLimit()) : "2048",
  );

  // Sync log cleanup rules (checkbox checked => active limit; unchecked => unlimited "0")
  const logCountLimited = linkedSignal(() => persistedLogSaveSize() > 0);
  const logSaveSize = linkedSignal(() =>
    persistedLogSaveSize() > 0 ? persistedLogSaveSize() : 1_000_000,
  );
  const logDayLimited = linkedSignal(() => persistedLogSaveDay() > 0);
  const logSaveDay = linkedSignal(() =>
    persistedLogSaveDay() > 0 ? persistedLogSaveDay() : 360,
  );
  const openDropdown = signal<"language" | "count" | "day" | null>(null);
  const languageSelectRef = signal<ViewRef | null>(null);
  const countSelectRef = signal<ViewRef | null>(null);
  const daySelectRef = signal<ViewRef | null>(null);

  effect(() => {
    applyLanguagePreference(store.settings().language);
  });

  const saveAll = async () => {
    openDropdown.set(null);
    const upLimit = uploadLimited()
      ? Math.max(1, Number.parseInt(uploadLimitText(), 10) || 1024)
      : -1;
    const downLimit = downloadLimited()
      ? Math.max(1, Number.parseInt(downloadLimitText(), 10) || 2048)
      : -1;
    const days = logDayLimited() ? Math.max(1, logSaveDay()) : 0;
    const size = logCountLimited() ? Math.max(10_000, logSaveSize()) : 0;

    await store.updateSettings({
      autoStart: autoStart(),
      autoUpdate: store.updateCheckEnabled() ? autoUpdate() : false,
      language: store.settings().language,
      darkMode: store.darkMode(),
      logSaveDay: days,
      logSaveSize: size,
      globalUploadSpeedLimit: upLimit,
      globalDownloadSpeedLimit: downLimit,
    });
  };

  const renderCheckbox = (checked: boolean) => (
    <View
      style={{
        width: 16,
        height: 16,
        borderRadius: 4,
        borderWidth: 1.5,
        borderColor: checked ? p().primary : p().borderStrong,
        backgroundColor: checked ? p().primary : p().surface,
        alignItems: "center",
        justifyContent: "center",
      }}
    >
      {checked ? (
        <Text style={{ fontSize: 10, fontWeight: "700", color: "#FFFFFF" }}>
          ✓
        </Text>
      ) : null}
    </View>
  );

  return (
    <View testID="settings-page" style={{ flex: 1, padding: 20, gap: 14 }}>
      <View
        style={{
          flexDirection: "row",
          alignItems: "center",
          justifyContent: "space-between",
        }}
      >
        <View style={{ gap: 2 }}>
          <Text
            style={{
              fontSize: 20,
              fontWeight: "700",
              color: p().textPrimary,
            }}
          >
            {t("settings.title")}
          </Text>
          <Text style={{ fontSize: 12, color: p().textMuted }}>
            {t("settings.subtitle")}
          </Text>
        </View>
        <View
          testID="btn-save-settings"
          onPress={saveAll}
          style={{
            paddingHorizontal: 18,
            paddingVertical: 8,
            borderRadius: 8,
            backgroundColor: p().primary,
          }}
        >
          <Text style={{ fontSize: 13, fontWeight: "600", color: "#FFFFFF" }}>
            {t("settings.saveBtn")}
          </Text>
        </View>
      </View>

      <Scroll style={{ flex: 1 }}>
        <View style={{ gap: 14, paddingBottom: 24 }}>
          {/* General Preferences */}
          <View
            testID="settings-general-card"
            style={{
              backgroundColor: p().surface,
              borderRadius: 12,
              borderWidth: 1,
              borderColor: p().border,
              padding: 16,
              gap: 12,
            }}
          >
            <Text
              style={{
                fontSize: 14,
                fontWeight: "700",
                color: p().textPrimary,
              }}
            >
              {t("settings.generalTitle")}
            </Text>

            <SettingSwitchRow
              testID="settings-switch-auto-start"
              label={() => t("settings.autoStart")}
              desc={() => t("settings.autoStartDesc")}
              value={autoStart}
              darkMode={store.darkMode}
              showDivider={true}
              onChange={(checked) => autoStart.set(checked)}
            />
            {store.updateCheckEnabled() ? (
              <SettingSwitchRow
                testID="settings-switch-auto-update"
                label={() => t("settings.autoUpdate")}
                desc={() => t("settings.autoUpdateDesc")}
                value={autoUpdate}
                darkMode={store.darkMode}
                showDivider={true}
                onChange={(checked) => autoUpdate.set(checked)}
              />
            ) : null}
            <SettingSwitchRow
              testID="settings-switch-dark-mode"
              label={() => t("settings.darkMode")}
              desc={() => t("settings.darkModeDesc")}
              value={store.darkMode}
              darkMode={store.darkMode}
              showDivider={true}
              onChange={(checked) => {
                if (checked !== store.darkMode()) {
                  store.toggleDarkMode();
                }
              }}
            />

            {/* Display Language Selector */}
            <View>
              <View
                style={{
                  flexDirection: "row",
                  alignItems: "center",
                  justifyContent: "space-between",
                  paddingVertical: 6,
                }}
              >
                <View style={{ gap: 2 }}>
                  <Text
                    style={{
                      fontSize: 13,
                      fontWeight: "600",
                      color: p().textPrimary,
                    }}
                  >
                    {t("settings.language")}
                  </Text>
                  <Text style={{ fontSize: 11, color: p().textMuted }}>
                    {t("settings.languageDesc")}
                  </Text>
                </View>

                <View
                  ref={(node) => {
                    languageSelectRef.set(node);
                  }}
                  testID="settings-language-select"
                  onPress={() => {
                    openDropdown.set(
                      openDropdown() === "language" ? null : "language",
                    );
                  }}
                  style={{
                    width: 168,
                    height: 32,
                    borderRadius: 6,
                    borderWidth: 1,
                    borderColor:
                      openDropdown() === "language"
                        ? p().primary
                        : p().borderStrong,
                    backgroundColor: p().surface,
                    paddingHorizontal: 10,
                    flexDirection: "row",
                    alignItems: "center",
                    justifyContent: "space-between",
                  }}
                >
                  <Text style={{ fontSize: 13, color: p().textPrimary }}>
                    {formatLanguageLabel(store.settings().language)}
                  </Text>
                  <Text style={{ fontSize: 12, color: p().textMuted }}>
                    {openDropdown() === "language" ? "▴" : "▾"}
                  </Text>
                </View>
              </View>

              <If when={openDropdown() === "language"}>
                <Overlay
                  anchor={languageSelectRef()}
                  placement="bottom"
                  align="end"
                  offset={4}
                  margin={8}
                  onPressOutside={() => {
                    if (openDropdown() === "language") {
                      openDropdown.set(null);
                    }
                  }}
                  onCancel={() => {
                    if (openDropdown() === "language") {
                      openDropdown.set(null);
                    }
                  }}
                >
                  <View
                    testID="settings-language-menu"
                    style={{
                      width: 168,
                      borderRadius: 6,
                      borderWidth: 1,
                      borderColor: p().borderStrong,
                      backgroundColor: p().surface,
                      paddingVertical: 4,
                      boxShadow: [
                        { x: 0, y: 8, blur: 20, color: "rgba(0, 0, 0, 0.24)" },
                      ],
                    }}
                  >
                    {LANGUAGE_OPTIONS.map((opt) => {
                      const selected =
                        normalizeLanguageSetting(store.settings().language) ===
                        opt.value;
                      return (
                        <View
                          testID={`settings-language-opt-${opt.value}`}
                          onPress={() => {
                            store.setLanguage(opt.value);
                            openDropdown.set(null);
                          }}
                          style={{
                            paddingHorizontal: 12,
                            paddingVertical: 7,
                            backgroundColor: selected
                              ? p().primarySoft
                              : "transparent",
                            flexDirection: "row",
                            alignItems: "center",
                            justifyContent: "space-between",
                          }}
                        >
                          <Text
                            style={{
                              fontSize: 13,
                              fontWeight: selected ? "600" : "400",
                              color: selected ? p().primary : p().textPrimary,
                            }}
                          >
                            {opt.getLabel()}
                          </Text>
                          {selected ? (
                            <Text
                              style={{
                                fontSize: 12,
                                fontWeight: "700",
                                color: p().primary,
                              }}
                            >
                              ✓
                            </Text>
                          ) : null}
                        </View>
                      );
                    })}
                  </View>
                </Overlay>
              </If>
            </View>
          </View>

          {/* Sync Log Cleanup Rules (matches original stacked checkbox + 200px Select rows) */}
          <View
            testID="settings-log-rules-card"
            style={{
              backgroundColor: p().surface,
              borderRadius: 12,
              borderWidth: 1,
              borderColor: p().border,
              padding: 18,
              gap: 14,
            }}
          >
            <Text
              style={{
                fontSize: 14,
                fontWeight: "700",
                color: p().textPrimary,
              }}
            >
              {t("settings.logRulesTitle")}
            </Text>

            {/* Row 1: 日志保存数量 */}
            <View>
              <View
                style={{
                  flexDirection: "row",
                  alignItems: "center",
                  gap: 10,
                }}
              >
                <View
                  testID="settings-log-count-checkbox"
                  onPress={() => {
                    const next = !logCountLimited();
                    logCountLimited.set(next);
                    if (!next && openDropdown() === "count") {
                      openDropdown.set(null);
                    }
                  }}
                  style={{
                    flexDirection: "row",
                    alignItems: "center",
                    gap: 8,
                    width: 152,
                  }}
                >
                  {renderCheckbox(logCountLimited())}
                  <Text style={{ fontSize: 14, color: p().textPrimary }}>
                    {t("settings.logCountLabel")}
                  </Text>
                </View>

                <View
                  ref={(node) => {
                    countSelectRef.set(node);
                  }}
                  testID="settings-log-count-select"
                  onPress={() => {
                    if (!logCountLimited()) return;
                    openDropdown.set(openDropdown() === "count" ? null : "count");
                  }}
                  style={{
                    width: 210,
                    height: 34,
                    borderRadius: 6,
                    borderWidth: 1,
                    borderColor: logCountLimited()
                      ? openDropdown() === "count"
                        ? p().primary
                        : p().borderStrong
                      : p().border,
                    backgroundColor: logCountLimited()
                      ? p().surface
                      : p().surfaceAlt,
                    paddingHorizontal: 10,
                    flexDirection: "row",
                    alignItems: "center",
                    justifyContent: "space-between",
                  }}
                >
                  <Text
                    style={{
                      fontSize: 13,
                      color: logCountLimited()
                        ? p().textPrimary
                        : p().textMuted,
                    }}
                  >
                    {logCountLimited()
                      ? formatLogCountLabel(logSaveSize())
                      : t("common.unlimited")}
                  </Text>
                  <Text
                    style={{
                      fontSize: 12,
                      color: p().textMuted,
                    }}
                  >
                    {openDropdown() === "count" ? "▴" : "▾"}
                  </Text>
                </View>
              </View>

              <If when={openDropdown() === "count" && logCountLimited()}>
                <Overlay
                  anchor={countSelectRef()}
                  placement="bottom"
                  align="start"
                  offset={4}
                  margin={8}
                  onPressOutside={() => {
                    if (openDropdown() === "count") {
                      openDropdown.set(null);
                    }
                  }}
                  onCancel={() => {
                    if (openDropdown() === "count") {
                      openDropdown.set(null);
                    }
                  }}
                >
                  <View
                    testID="settings-log-count-menu"
                    style={{
                      width: 210,
                      borderRadius: 6,
                      borderWidth: 1,
                      borderColor: p().borderStrong,
                      backgroundColor: p().surface,
                      paddingVertical: 4,
                      boxShadow: [
                        { x: 0, y: 8, blur: 20, color: "rgba(0, 0, 0, 0.24)" },
                      ],
                    }}
                  >
                    {LOG_COUNT_OPTIONS.map((opt) => {
                      const selected = logSaveSize() === opt.value;
                      return (
                        <View
                          testID={`settings-log-count-opt-${opt.value}`}
                          onPress={() => {
                            logSaveSize.set(opt.value);
                            openDropdown.set(null);
                          }}
                          style={{
                            paddingHorizontal: 12,
                            paddingVertical: 7,
                            backgroundColor: selected
                              ? p().primarySoft
                              : "transparent",
                            flexDirection: "row",
                            alignItems: "center",
                            justifyContent: "space-between",
                          }}
                        >
                          <Text
                            style={{
                              fontSize: 13,
                              fontWeight: selected ? "600" : "400",
                              color: selected ? p().primary : p().textPrimary,
                            }}
                          >
                            {opt.getLabel()}
                          </Text>
                          {selected ? (
                            <Text
                              style={{
                                fontSize: 12,
                                fontWeight: "700",
                                color: p().primary,
                              }}
                            >
                              ✓
                            </Text>
                          ) : null}
                        </View>
                      );
                    })}
                  </View>
                </Overlay>
              </If>
            </View>

            {/* Row 2: 日志保存时间 */}
            <View>
              <View
                style={{
                  flexDirection: "row",
                  alignItems: "center",
                  gap: 10,
                }}
              >
                <View
                  testID="settings-log-day-checkbox"
                  onPress={() => {
                    const next = !logDayLimited();
                    logDayLimited.set(next);
                    if (!next && openDropdown() === "day") {
                      openDropdown.set(null);
                    }
                  }}
                  style={{
                    flexDirection: "row",
                    alignItems: "center",
                    gap: 8,
                    width: 152,
                  }}
                >
                  {renderCheckbox(logDayLimited())}
                  <Text style={{ fontSize: 14, color: p().textPrimary }}>
                    {t("settings.logDayLabel")}
                  </Text>
                </View>

                <View
                  ref={(node) => {
                    daySelectRef.set(node);
                  }}
                  testID="settings-log-day-select"
                  onPress={() => {
                    if (!logDayLimited()) return;
                    openDropdown.set(openDropdown() === "day" ? null : "day");
                  }}
                  style={{
                    width: 210,
                    height: 34,
                    borderRadius: 6,
                    borderWidth: 1,
                    borderColor: logDayLimited()
                      ? openDropdown() === "day"
                        ? p().primary
                        : p().borderStrong
                      : p().border,
                    backgroundColor: logDayLimited()
                      ? p().surface
                      : p().surfaceAlt,
                    paddingHorizontal: 10,
                    flexDirection: "row",
                    alignItems: "center",
                    justifyContent: "space-between",
                  }}
                >
                  <Text
                    style={{
                      fontSize: 13,
                      color: logDayLimited() ? p().textPrimary : p().textMuted,
                    }}
                  >
                    {logDayLimited()
                      ? formatLogDayLabel(logSaveDay())
                      : t("common.unlimited")}
                  </Text>
                  <Text
                    style={{
                      fontSize: 12,
                      color: p().textMuted,
                    }}
                  >
                    {openDropdown() === "day" ? "▴" : "▾"}
                  </Text>
                </View>
              </View>

              <If when={openDropdown() === "day" && logDayLimited()}>
                <Overlay
                  anchor={daySelectRef()}
                  placement="bottom"
                  align="start"
                  offset={4}
                  margin={8}
                  onPressOutside={() => {
                    if (openDropdown() === "day") {
                      openDropdown.set(null);
                    }
                  }}
                  onCancel={() => {
                    if (openDropdown() === "day") {
                      openDropdown.set(null);
                    }
                  }}
                >
                  <View
                    testID="settings-log-day-menu"
                    style={{
                      width: 210,
                      borderRadius: 6,
                      borderWidth: 1,
                      borderColor: p().borderStrong,
                      backgroundColor: p().surface,
                      paddingVertical: 4,
                      boxShadow: [
                        { x: 0, y: 8, blur: 20, color: "rgba(0, 0, 0, 0.24)" },
                      ],
                    }}
                  >
                    {LOG_DAY_OPTIONS.map((opt) => {
                      const selected = logSaveDay() === opt.value;
                      return (
                        <View
                          testID={`settings-log-day-opt-${opt.value}`}
                          onPress={() => {
                            logSaveDay.set(opt.value);
                            openDropdown.set(null);
                          }}
                          style={{
                            paddingHorizontal: 12,
                            paddingVertical: 7,
                            backgroundColor: selected
                              ? p().primarySoft
                              : "transparent",
                            flexDirection: "row",
                            alignItems: "center",
                            justifyContent: "space-between",
                          }}
                        >
                          <Text
                            style={{
                              fontSize: 13,
                              fontWeight: selected ? "600" : "400",
                              color: selected ? p().primary : p().textPrimary,
                            }}
                          >
                            {opt.getLabel()}
                          </Text>
                          {selected ? (
                            <Text
                              style={{
                                fontSize: 12,
                                fontWeight: "700",
                                color: p().primary,
                              }}
                            >
                              ✓
                            </Text>
                          ) : null}
                        </View>
                      );
                    })}
                  </View>
                </Overlay>
              </If>
            </View>
          </View>

          {/* Global Speed Limit */}
          <View
            testID="settings-speed-limit-card"
            style={{
              backgroundColor: p().surface,
              borderRadius: 12,
              borderWidth: 1,
              borderColor: p().border,
              padding: 18,
              gap: 14,
            }}
          >
            <Text
              style={{
                fontSize: 14,
                fontWeight: "700",
                color: p().textPrimary,
              }}
            >
              {t("settings.speedLimitTitle")}
            </Text>

            {/* Row 1: 最大上传速度 */}
            <View
              style={{
                flexDirection: "row",
                alignItems: "center",
                gap: 10,
              }}
            >
              <View
                testID="settings-upload-limit-checkbox"
                onPress={() => uploadLimited.set(!uploadLimited())}
                style={{
                  flexDirection: "row",
                  alignItems: "center",
                  gap: 8,
                  width: 152,
                }}
              >
                {renderCheckbox(uploadLimited())}
                <Text style={{ fontSize: 14, color: p().textPrimary }}>
                  {t("settings.maxUploadSpeed")}
                </Text>
              </View>

              <View
                style={{
                  width: 210,
                  height: 34,
                  borderRadius: 6,
                  borderWidth: 1,
                  borderColor: uploadLimited() ? p().borderStrong : p().border,
                  backgroundColor: uploadLimited()
                    ? p().surface
                    : p().surfaceAlt,
                  paddingHorizontal: 10,
                  flexDirection: "row",
                  alignItems: "center",
                  justifyContent: "space-between",
                  gap: 8,
                }}
              >
                {uploadLimited() ? (
                  <View style={{ flex: 1 }}>
                    <Input
                      testID="settings-upload-limit-input"
                      value={uploadLimitText()}
                      placeholder={t("settings.inputPlaceholder")}
                      onChange={(e) =>
                        uploadLimitText.set(e.value.replace(/[^\d]/g, ""))
                      }
                      style={{ fontSize: 13, color: p().textPrimary }}
                    />
                  </View>
                ) : (
                  <Text
                    style={{
                      flex: 1,
                      fontSize: 13,
                      color: p().textMuted,
                    }}
                  >
                    {t("common.unlimited")}
                  </Text>
                )}
                <Text
                  style={{
                    fontSize: 13,
                    fontWeight: "500",
                    color: p().textMuted,
                  }}
                >
                  KB/s
                </Text>
              </View>
            </View>

            {/* Row 2: 最大下载速度 */}
            <View
              style={{
                flexDirection: "row",
                alignItems: "center",
                gap: 10,
              }}
            >
              <View
                testID="settings-download-limit-checkbox"
                onPress={() => downloadLimited.set(!downloadLimited())}
                style={{
                  flexDirection: "row",
                  alignItems: "center",
                  gap: 8,
                  width: 152,
                }}
              >
                {renderCheckbox(downloadLimited())}
                <Text style={{ fontSize: 14, color: p().textPrimary }}>
                  {t("settings.maxDownloadSpeed")}
                </Text>
              </View>

              <View
                style={{
                  width: 210,
                  height: 34,
                  borderRadius: 6,
                  borderWidth: 1,
                  borderColor: downloadLimited()
                    ? p().borderStrong
                    : p().border,
                  backgroundColor: downloadLimited()
                    ? p().surface
                    : p().surfaceAlt,
                  paddingHorizontal: 10,
                  flexDirection: "row",
                  alignItems: "center",
                  justifyContent: "space-between",
                  gap: 8,
                }}
              >
                {downloadLimited() ? (
                  <View style={{ flex: 1 }}>
                    <Input
                      testID="settings-download-limit-input"
                      value={downloadLimitText()}
                      placeholder={t("settings.inputPlaceholder")}
                      onChange={(e) =>
                        downloadLimitText.set(e.value.replace(/[^\d]/g, ""))
                      }
                      style={{ fontSize: 13, color: p().textPrimary }}
                    />
                  </View>
                ) : (
                  <Text
                    style={{
                      flex: 1,
                      fontSize: 13,
                      color: p().textMuted,
                    }}
                  >
                    {t("common.unlimited")}
                  </Text>
                )}
                <Text
                  style={{
                    fontSize: 13,
                    fontWeight: "500",
                    color: p().textMuted,
                  }}
                >
                  KB/s
                </Text>
              </View>
            </View>
          </View>

          {/* Connected NAS Devices */}
          <View
            style={{
              backgroundColor: p().surface,
              borderRadius: 12,
              borderWidth: 1,
              borderColor: p().border,
              padding: 16,
              gap: 10,
            }}
          >
            <View
              style={{
                flexDirection: "row",
                justifyContent: "space-between",
                alignItems: "center",
              }}
            >
              <Text
                style={{
                  fontSize: 14,
                  fontWeight: "700",
                  color: p().textPrimary,
                }}
              >
                {t("settings.devicesTitle")}
              </Text>
              <View
                onPress={() => store.openConnectModal()}
                style={{
                  paddingHorizontal: 10,
                  paddingVertical: 5,
                  borderRadius: 6,
                  backgroundColor: p().primarySoft,
                }}
              >
                <Text
                  style={{
                    fontSize: 12,
                    fontWeight: "600",
                    color: p().primary,
                  }}
                >
                  {t("settings.addDeviceBtn")}
                </Text>
              </View>
            </View>

            {store.accounts().length === 0 ? (
              <View style={{ alignItems: "center", paddingVertical: 14, gap: 8 }}>
                <Image
                  src={
                    store.darkMode()
                      ? ASSETS.empty.noDeviceDark
                      : ASSETS.empty.noDeviceLight
                  }
                  style={{ width: 96, height: 80 }}
                />
                <Text style={{ fontSize: 12, color: p().textMuted }}>
                  {t("settings.noDevices")}
                </Text>
              </View>
            ) : (
              <View style={{ gap: 8 }}>
                {store.accounts().map((acc) => (
                  <View
                    style={{
                      flexDirection: "row",
                      alignItems: "center",
                      justifyContent: "space-between",
                      padding: 10,
                      borderRadius: 8,
                      backgroundColor: p().surfaceAlt,
                      borderWidth: 1,
                      borderColor: p().border,
                    }}
                  >
                    <View
                      style={{
                        flexDirection: "row",
                        alignItems: "center",
                        gap: 10,
                      }}
                    >
                      <Image
                        src={ASSETS.files.ssdIcon}
                        style={{ width: 22, height: 22 }}
                      />
                      <View style={{ gap: 2 }}>
                        <Text
                          style={{
                            fontSize: 13,
                            fontWeight: "600",
                            color: p().textPrimary,
                          }}
                        >
                          {`${acc.nasName} (${acc.username})`}
                        </Text>
                        <Text style={{ fontSize: 11, color: p().textMuted }}>
                          {`${acc.host}:${acc.port} · fnOS ${acc.fnosVersion || t("common.unknown")} · ${acc.osEdition}${acc.fnId ? ` · FN ID: ${acc.fnId}` : ""}`}
                        </Text>
                      </View>
                    </View>
                    <View
                      onPress={() => store.deleteAccount(acc.id)}
                      style={{
                        paddingHorizontal: 10,
                        paddingVertical: 5,
                        borderRadius: 6,
                        backgroundColor: p().dangerSoft,
                      }}
                    >
                      <Text
                        style={{
                          fontSize: 11,
                          fontWeight: "600",
                          color: p().danger,
                        }}
                      >
                        {t("settings.deleteDeviceBtn")}
                      </Text>
                    </View>
                  </View>
                ))}
              </View>
            )}
          </View>

          {/* Version Info / About */}
          <View
            testID="settings-version-card"
            style={{
              backgroundColor: p().surface,
              borderRadius: 12,
              borderWidth: 1,
              borderColor: p().border,
              padding: 16,
              flexDirection: "row",
              justifyContent: "space-between",
              alignItems: "center",
            }}
          >
            <View style={{ gap: 2 }}>
              <Text
                testID="settings-version-card-title"
                style={{
                  fontSize: 14,
                  fontWeight: "700",
                  color: p().textPrimary,
                }}
              >
                {store.updateCheckEnabled()
                  ? t("settings.versionTitle")
                  : t("settings.aboutTitle")}
              </Text>
              <Text style={{ fontSize: 12, color: p().textMuted }}>
                {t("settings.currentVersion", { version: store.appVersion() })}
              </Text>
            </View>
            {store.updateCheckEnabled() ? (
              <View
                testID="btn-check-update"
                onPress={() =>
                  store.showToast("info", t("settings.alreadyLatestToast"))
                }
                style={{
                  paddingHorizontal: 12,
                  paddingVertical: 7,
                  borderRadius: 8,
                  backgroundColor: p().surfaceAlt,
                  borderWidth: 1,
                  borderColor: p().borderStrong,
                }}
              >
                <Text
                  style={{
                    fontSize: 12,
                    fontWeight: "600",
                    color: p().textPrimary,
                  }}
                >
                  {t("settings.checkUpdateBtn")}
                </Text>
              </View>
            ) : null}
          </View>
        </View>
      </Scroll>
    </View>
  );
}
