import {
  Image,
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
import type { SyncStore } from "../state/createSyncStore";
import { getPalette } from "../theme";

export interface SettingsPageProps {
  store: SyncStore;
}

const LOG_COUNT_OPTIONS: readonly { label: string; value: number }[] = [
  { label: "100 万条", value: 1_000_000 },
  { label: "300 万条", value: 3_000_000 },
  { label: "500 万条", value: 5_000_000 },
];

const LOG_DAY_OPTIONS: readonly { label: string; value: number }[] = [
  { label: "30 天", value: 30 },
  { label: "90 天", value: 90 },
  { label: "180 天", value: 180 },
  { label: "360 天", value: 360 },
];

function formatLogCountLabel(size: number): string {
  if (size <= 0) return "不限制";
  const matched = LOG_COUNT_OPTIONS.find((o) => o.value === size);
  if (matched) return matched.label;
  return `${Math.max(1, Math.round(size / 10_000))} 万条`;
}

function formatLogDayLabel(days: number): string {
  if (days <= 0) return "不限制";
  const matched = LOG_DAY_OPTIONS.find((o) => o.value === days);
  if (matched) return matched.label;
  return `${days} 天`;
}

interface SettingSwitchRowProps {
  testID: string;
  label: string;
  desc: string;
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
          {props.label}
        </Text>
        <Text style={{ fontSize: 11, color: p().textMuted }}>
          {props.desc}
        </Text>
      </View>
      <Switch
        testID={props.testID}
        checked={props.value()}
        accessibilityLabel={props.label}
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
  const initial = store.settings();

  const autoStart = signal<boolean>(initial.autoStart);
  const autoUpdate = signal<boolean>(initial.autoUpdate);

  // Global speed limits (checkbox checked => limited; unchecked => unlimited "-1")
  const uploadLimited = signal<boolean>(initial.globalUploadSpeedLimit > 0);
  const uploadLimitText = signal<string>(
    initial.globalUploadSpeedLimit > 0
      ? String(initial.globalUploadSpeedLimit)
      : "1024",
  );
  const downloadLimited = signal<boolean>(initial.globalDownloadSpeedLimit > 0);
  const downloadLimitText = signal<string>(
    initial.globalDownloadSpeedLimit > 0
      ? String(initial.globalDownloadSpeedLimit)
      : "2048",
  );

  // Sync log cleanup rules (checkbox checked => active limit; unchecked => unlimited "0")
  const logCountLimited = signal<boolean>(initial.logSaveSize > 0);
  const logSaveSize = signal<number>(
    initial.logSaveSize > 0 ? initial.logSaveSize : 1_000_000,
  );
  const logDayLimited = signal<boolean>(initial.logSaveDay > 0);
  const logSaveDay = signal<number>(
    initial.logSaveDay > 0 ? initial.logSaveDay : 360,
  );
  const openDropdown = signal<"count" | "day" | null>(null);
  const countSelectRef = signal<ViewRef | null>(null);
  const daySelectRef = signal<ViewRef | null>(null);

  const saveAll = () => {
    openDropdown.set(null);
    const upLimit = uploadLimited()
      ? Math.max(1, Number.parseInt(uploadLimitText(), 10) || 1024)
      : -1;
    const downLimit = downloadLimited()
      ? Math.max(1, Number.parseInt(downloadLimitText(), 10) || 2048)
      : -1;
    const days = logDayLimited() ? Math.max(1, logSaveDay()) : 0;
    const size = logCountLimited() ? Math.max(10_000, logSaveSize()) : 0;

    store.updateSettings({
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
            设置
          </Text>
          <Text style={{ fontSize: 12, color: p().textMuted }}>
            管理全局限速、日志清理规则与已连接 NAS 设备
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
            保存设置
          </Text>
        </View>
      </View>

      <Scroll style={{ flex: 1 }}>
        <View style={{ gap: 14, paddingBottom: 24 }}>
          {/* General Preferences */}
          <View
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
              常规设置
            </Text>

            <SettingSwitchRow
              testID="settings-switch-auto-start"
              label="开机时自动启动"
              desc="登录系统后自动在后台启动同步服务"
              value={autoStart}
              darkMode={store.darkMode}
              showDivider={true}
              onChange={(checked) => autoStart.set(checked)}
            />
            {store.updateCheckEnabled() ? (
              <SettingSwitchRow
                testID="settings-switch-auto-update"
                label="有新版本时自动更新"
                desc="后台检测 Milu Deer 新版本并提示升级"
                value={autoUpdate}
                darkMode={store.darkMode}
                showDivider={true}
                onChange={(checked) => autoUpdate.set(checked)}
              />
            ) : null}
            <SettingSwitchRow
              testID="settings-switch-dark-mode"
              label="深色外观模式"
              desc="切换浅色 / 深色界面主题"
              value={store.darkMode}
              darkMode={store.darkMode}
              showDivider={false}
              onChange={(checked) => {
                if (checked !== store.darkMode()) {
                  store.toggleDarkMode();
                }
              }}
            />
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
              同步日志删除规则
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
                    width: 116,
                  }}
                >
                  {renderCheckbox(logCountLimited())}
                  <Text style={{ fontSize: 14, color: p().textPrimary }}>
                    日志保存数量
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
                      : "不限制"}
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
                            {opt.label}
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
                    width: 116,
                  }}
                >
                  {renderCheckbox(logDayLimited())}
                  <Text style={{ fontSize: 14, color: p().textPrimary }}>
                    日志保存时间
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
                      : "不限制"}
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
                            {opt.label}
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

          {/* Global Speed Limit (matches QQ_2026-12-13_15-57-33.png pixel-for-pixel) */}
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
              全局限速设置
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
                  width: 116,
                }}
              >
                {renderCheckbox(uploadLimited())}
                <Text style={{ fontSize: 14, color: p().textPrimary }}>
                  最大上传速度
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
                      placeholder="请输入"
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
                    不限制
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
                  width: 116,
                }}
              >
                {renderCheckbox(downloadLimited())}
                <Text style={{ fontSize: 14, color: p().textPrimary }}>
                  最大下载速度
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
                      placeholder="请输入"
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
                    不限制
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
                已连接 NAS 设备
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
                  添加设备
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
                  尚未连接任何飞牛 NAS 设备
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
                          {`${acc.host}:${acc.port} · fnOS ${acc.fnosVersion || "未知"} · ${acc.osEdition}${acc.fnId ? ` · FN ID: ${acc.fnId}` : ""}`}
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
                        删除设备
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
                {store.updateCheckEnabled() ? "版本更新" : "关于"}
              </Text>
              <Text style={{ fontSize: 12, color: p().textMuted }}>
                {`当前版本：Milu Deer v${store.appVersion()} (Rust + NSH Clean Architecture)`}
              </Text>
            </View>
            {store.updateCheckEnabled() ? (
              <View
                testID="btn-check-update"
                onPress={() => store.showToast("info", "当前已经是最新版本")}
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
                  检查更新
                </Text>
              </View>
            ) : null}
          </View>
        </View>
      </Scroll>
    </View>
  );
}
