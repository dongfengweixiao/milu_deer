import { computed, linkedSignal, Text, View } from "nsh";
import {
  Button,
  Card,
  CardContent,
  CardHeader,
  CardTitle,
  Checkbox,
  Field,
  FieldContent,
  FieldDescription,
  FieldLabel,
  NumberInput,
  ScrollArea,
  Select,
  type SelectItem,
} from "nsh-longbridge";
import { PageHeader } from "../../ui/PageHeader";
import {
  normalizeLanguageSetting,
  t,
  type LanguageSetting,
} from "../i18n";
import type { SyncStore } from "../state/createSyncStore";
import { DevicesCard } from "./settings/DevicesCard";
import { SettingSwitchRow } from "./settings/SettingSwitchRow";
import { VersionCard } from "./settings/VersionCard";

export interface SettingsPageProps {
  store: SyncStore;
}

const LOG_COUNT_VALUES = [1_000_000, 3_000_000, 5_000_000] as const;
const LOG_DAY_VALUES = [30, 90, 180, 360] as const;

export function SettingsPage(props: SettingsPageProps) {
  const { store } = props;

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

  const uploadLimited = linkedSignal(() => persistedUploadLimit() > 0);
  const uploadLimitValue = linkedSignal<number | null>(() =>
    persistedUploadLimit() > 0 ? persistedUploadLimit() : 1024,
  );
  const downloadLimited = linkedSignal(() => persistedDownloadLimit() > 0);
  const downloadLimitValue = linkedSignal<number | null>(() =>
    persistedDownloadLimit() > 0 ? persistedDownloadLimit() : 2048,
  );

  const logCountLimited = linkedSignal(() => persistedLogSaveSize() > 0);
  const logSaveSize = linkedSignal(() =>
    persistedLogSaveSize() > 0 ? persistedLogSaveSize() : 1_000_000,
  );
  const logDayLimited = linkedSignal(() => persistedLogSaveDay() > 0);
  const logSaveDay = linkedSignal(() =>
    persistedLogSaveDay() > 0 ? persistedLogSaveDay() : 360,
  );

  const languageItems = computed<SelectItem[]>(() => [
    { value: "system", title: t("settings.languageSystem") },
    { value: "zh-CN", title: t("settings.languageZhCN") },
    { value: "en", title: t("settings.languageEn") },
  ]);

  const logCountItems = computed<SelectItem[]>(() => {
    const base: SelectItem[] = [
      { value: "1000000", title: t("settings.logCount1M") },
      { value: "3000000", title: t("settings.logCount3M") },
      { value: "5000000", title: t("settings.logCount5M") },
    ];
    const cur = logSaveSize();
    if (cur > 0 && !LOG_COUNT_VALUES.includes(cur as 1_000_000)) {
      base.push({
        value: String(cur),
        title: t("settings.logCountUnit", {
          count: String(Math.max(1, Math.round(cur / 10_000))),
        }),
      });
    }
    return base;
  });

  const logDayItems = computed<SelectItem[]>(() => {
    const base: SelectItem[] = [
      { value: "30", title: t("settings.logDay30") },
      { value: "90", title: t("settings.logDay90") },
      { value: "180", title: t("settings.logDay180") },
      { value: "360", title: t("settings.logDay360") },
    ];
    const cur = logSaveDay();
    if (cur > 0 && !LOG_DAY_VALUES.includes(cur as 30)) {
      base.push({
        value: String(cur),
        title: t("settings.logDayUnit", { days: String(cur) }),
      });
    }
    return base;
  });

  const saveAll = async () => {
    const upLimit = uploadLimited()
      ? Math.max(1, Math.round(uploadLimitValue() ?? 1024))
      : -1;
    const downLimit = downloadLimited()
      ? Math.max(1, Math.round(downloadLimitValue() ?? 2048))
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
    <View testID="settings-page" class="flex-1 p-5 gap-4 bg-background">
      <PageHeader
        title={t("settings.title")}
        subtitle={t("settings.subtitle")}
        actions={
          <Button testID="btn-save-settings" size="md" onPress={saveAll}>
            {t("settings.saveBtn")}
          </Button>
        }
      />

      <ScrollArea class="flex-1">
        <View class="gap-4 pb-6">
          {/* General Preferences */}
          <Card testID="settings-general-card">
            <CardHeader>
              <CardTitle>{t("settings.generalTitle")}</CardTitle>
            </CardHeader>
            <CardContent class="gap-3">
              <SettingSwitchRow
                testID="settings-switch-auto-start"
                label={() => t("settings.autoStart")}
                desc={() => t("settings.autoStartDesc")}
                value={autoStart}
                showDivider={true}
                onChange={(checked) => autoStart.set(checked)}
              />
              {store.updateCheckEnabled() ? (
                <SettingSwitchRow
                  testID="settings-switch-auto-update"
                  label={() => t("settings.autoUpdate")}
                  desc={() => t("settings.autoUpdateDesc")}
                  value={autoUpdate}
                  showDivider={true}
                  onChange={(checked) => autoUpdate.set(checked)}
                />
              ) : null}
              <SettingSwitchRow
                testID="settings-switch-dark-mode"
                label={() => t("settings.darkMode")}
                desc={() => t("settings.darkModeDesc")}
                value={store.darkMode}
                showDivider={true}
                onChange={(checked) => {
                  if (checked !== store.darkMode()) {
                    void store.toggleDarkMode();
                  }
                }}
              />

              <Field
                orientation="horizontal"
                class="items-center justify-between"
              >
                <FieldContent class="flex-1 gap-0.5">
                  <FieldLabel>
                    <Text class="text-sm font-semibold text-foreground">
                      {t("settings.language")}
                    </Text>
                  </FieldLabel>
                  <FieldDescription>{t("settings.languageDesc")}</FieldDescription>
                </FieldContent>
                <Select
                  triggerTestID="settings-language-select"
                  class="w-44"
                  items={languageItems()}
                  value={normalizeLanguageSetting(store.settings().language)}
                  align="end"
                  accessibilityLabel={t("settings.language")}
                  onChange={({ value }) => {
                    if (value) {
                      void store.setLanguage(value as LanguageSetting);
                    }
                  }}
                />
              </Field>
            </CardContent>
          </Card>

          {/* Sync Log Cleanup Rules */}
          <Card testID="settings-log-rules-card">
            <CardHeader>
              <CardTitle>{t("settings.logRulesTitle")}</CardTitle>
            </CardHeader>
            <CardContent class="gap-3.5">
              <View class="flex-row items-center gap-3">
                <View class="w-40">
                  <Checkbox
                    testID="settings-log-count-checkbox"
                    checked={logCountLimited()}
                    onChange={({ checked }) => logCountLimited.set(checked)}
                  >
                    {t("settings.logCountLabel")}
                  </Checkbox>
                </View>
                <Select
                  triggerTestID="settings-log-count-select"
                  class="w-52"
                  disabled={!logCountLimited()}
                  items={logCountItems()}
                  value={logCountLimited() ? String(logSaveSize()) : null}
                  placeholder={t("common.unlimited")}
                  accessibilityLabel={t("settings.logCountLabel")}
                  onChange={({ value }) => {
                    if (value) {
                      logSaveSize.set(Number.parseInt(value, 10) || 1_000_000);
                    }
                  }}
                />
              </View>

              <View class="flex-row items-center gap-3">
                <View class="w-40">
                  <Checkbox
                    testID="settings-log-day-checkbox"
                    checked={logDayLimited()}
                    onChange={({ checked }) => logDayLimited.set(checked)}
                  >
                    {t("settings.logDayLabel")}
                  </Checkbox>
                </View>
                <Select
                  triggerTestID="settings-log-day-select"
                  class="w-52"
                  disabled={!logDayLimited()}
                  items={logDayItems()}
                  value={logDayLimited() ? String(logSaveDay()) : null}
                  placeholder={t("common.unlimited")}
                  accessibilityLabel={t("settings.logDayLabel")}
                  onChange={({ value }) => {
                    if (value) {
                      logSaveDay.set(Number.parseInt(value, 10) || 360);
                    }
                  }}
                />
              </View>
            </CardContent>
          </Card>

          {/* Global Speed Limit */}
          <Card testID="settings-speed-limit-card">
            <CardHeader>
              <CardTitle>{t("settings.speedLimitTitle")}</CardTitle>
            </CardHeader>
            <CardContent class="gap-3.5">
              <View class="flex-row items-center gap-3">
                <View class="w-40">
                  <Checkbox
                    testID="settings-upload-limit-checkbox"
                    checked={uploadLimited()}
                    onChange={({ checked }) => uploadLimited.set(checked)}
                  >
                    {t("settings.maxUploadSpeed")}
                  </Checkbox>
                </View>
                <NumberInput
                  testID="settings-upload-limit-input"
                  class="w-52"
                  controlsRight
                  min={1}
                  step={128}
                  disabled={!uploadLimited()}
                  value={uploadLimited() ? uploadLimitValue() : null}
                  placeholder={
                    uploadLimited()
                      ? t("settings.inputPlaceholder")
                      : t("common.unlimited")
                  }
                  suffix={<Text class="text-xs text-muted-foreground">KB/s</Text>}
                  accessibilityLabel={t("settings.maxUploadSpeed")}
                  onChange={({ value }) => uploadLimitValue.set(value)}
                />
              </View>

              <View class="flex-row items-center gap-3">
                <View class="w-40">
                  <Checkbox
                    testID="settings-download-limit-checkbox"
                    checked={downloadLimited()}
                    onChange={({ checked }) => downloadLimited.set(checked)}
                  >
                    {t("settings.maxDownloadSpeed")}
                  </Checkbox>
                </View>
                <NumberInput
                  testID="settings-download-limit-input"
                  class="w-52"
                  controlsRight
                  min={1}
                  step={128}
                  disabled={!downloadLimited()}
                  value={downloadLimited() ? downloadLimitValue() : null}
                  placeholder={
                    downloadLimited()
                      ? t("settings.inputPlaceholder")
                      : t("common.unlimited")
                  }
                  suffix={<Text class="text-xs text-muted-foreground">KB/s</Text>}
                  accessibilityLabel={t("settings.maxDownloadSpeed")}
                  onChange={({ value }) => downloadLimitValue.set(value)}
                />
              </View>
            </CardContent>
          </Card>

          <DevicesCard store={store} />
          <VersionCard store={store} />
        </View>
      </ScrollArea>
    </View>
  );
}
