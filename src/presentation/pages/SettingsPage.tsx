import { computed, linkedSignal, Scroll, signal, Text, View } from "nsh";
import { Input } from "nsh/base";
import {
  normalizeLanguageSetting,
  t,
  type LanguageSetting,
} from "../i18n";
import type { SyncStore } from "../state/createSyncStore";
import { getPalette } from "../theme";
import { DevicesCard } from "./settings/DevicesCard";
import { SettingSwitchRow } from "./settings/SettingSwitchRow";
import {
  SettingsCheckboxIndicator,
  SettingsDropdownTrigger,
  type DropdownOption,
} from "./settings/SettingsDropdownRow";
import { VersionCard } from "./settings/VersionCard";

export interface SettingsPageProps {
  store: SyncStore;
}

const LANGUAGE_OPTIONS: readonly DropdownOption<LanguageSetting>[] = [
  { getLabel: () => t("settings.languageSystem"), value: "system" },
  { getLabel: () => t("settings.languageZhCN"), value: "zh-CN" },
  { getLabel: () => t("settings.languageEn"), value: "en" },
];

const LOG_COUNT_OPTIONS: readonly DropdownOption<number>[] = [
  { getLabel: () => t("settings.logCount1M"), value: 1_000_000 },
  { getLabel: () => t("settings.logCount3M"), value: 3_000_000 },
  { getLabel: () => t("settings.logCount5M"), value: 5_000_000 },
];

const LOG_DAY_OPTIONS: readonly DropdownOption<number>[] = [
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

              <SettingsDropdownTrigger<LanguageSetting>
                selectTestID="settings-language-select"
                menuTestID="settings-language-menu"
                optionTestIDPrefix="settings-language-opt-"
                width={168}
                height={32}
                align="end"
                darkMode={store.darkMode}
                open={() => openDropdown() === "language"}
                displayText={() =>
                  formatLanguageLabel(store.settings().language)
                }
                selectedValue={() =>
                  normalizeLanguageSetting(store.settings().language)
                }
                options={LANGUAGE_OPTIONS}
                onToggle={() =>
                  openDropdown.set(
                    openDropdown() === "language" ? null : "language",
                  )
                }
                onClose={() => {
                  if (openDropdown() === "language") openDropdown.set(null);
                }}
                onSelect={(val) => store.setLanguage(val)}
              />
            </View>
          </View>

          {/* Sync Log Cleanup Rules */}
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

            <View
              style={{ flexDirection: "row", alignItems: "center", gap: 10 }}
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
                <SettingsCheckboxIndicator
                  checked={logCountLimited}
                  darkMode={store.darkMode}
                />
                <Text style={{ fontSize: 14, color: p().textPrimary }}>
                  {t("settings.logCountLabel")}
                </Text>
              </View>

              <SettingsDropdownTrigger<number>
                selectTestID="settings-log-count-select"
                menuTestID="settings-log-count-menu"
                optionTestIDPrefix="settings-log-count-opt-"
                width={210}
                height={34}
                align="start"
                darkMode={store.darkMode}
                enabled={logCountLimited}
                open={() => openDropdown() === "count"}
                displayText={() =>
                  logCountLimited()
                    ? formatLogCountLabel(logSaveSize())
                    : t("common.unlimited")
                }
                selectedValue={logSaveSize}
                options={LOG_COUNT_OPTIONS}
                onToggle={() =>
                  openDropdown.set(openDropdown() === "count" ? null : "count")
                }
                onClose={() => {
                  if (openDropdown() === "count") openDropdown.set(null);
                }}
                onSelect={(val) => logSaveSize.set(val)}
              />
            </View>

            <View
              style={{ flexDirection: "row", alignItems: "center", gap: 10 }}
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
                <SettingsCheckboxIndicator
                  checked={logDayLimited}
                  darkMode={store.darkMode}
                />
                <Text style={{ fontSize: 14, color: p().textPrimary }}>
                  {t("settings.logDayLabel")}
                </Text>
              </View>

              <SettingsDropdownTrigger<number>
                selectTestID="settings-log-day-select"
                menuTestID="settings-log-day-menu"
                optionTestIDPrefix="settings-log-day-opt-"
                width={210}
                height={34}
                align="start"
                darkMode={store.darkMode}
                enabled={logDayLimited}
                open={() => openDropdown() === "day"}
                displayText={() =>
                  logDayLimited()
                    ? formatLogDayLabel(logSaveDay())
                    : t("common.unlimited")
                }
                selectedValue={logSaveDay}
                options={LOG_DAY_OPTIONS}
                onToggle={() =>
                  openDropdown.set(openDropdown() === "day" ? null : "day")
                }
                onClose={() => {
                  if (openDropdown() === "day") openDropdown.set(null);
                }}
                onSelect={(val) => logSaveDay.set(val)}
              />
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

            <View
              style={{ flexDirection: "row", alignItems: "center", gap: 10 }}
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
                <SettingsCheckboxIndicator
                  checked={uploadLimited}
                  darkMode={store.darkMode}
                />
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
                  <Text style={{ flex: 1, fontSize: 13, color: p().textMuted }}>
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

            <View
              style={{ flexDirection: "row", alignItems: "center", gap: 10 }}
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
                <SettingsCheckboxIndicator
                  checked={downloadLimited}
                  darkMode={store.darkMode}
                />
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
                  <Text style={{ flex: 1, fontSize: 13, color: p().textMuted }}>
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

          <DevicesCard store={store} />
          <VersionCard store={store} />
        </View>
      </Scroll>
    </View>
  );
}
