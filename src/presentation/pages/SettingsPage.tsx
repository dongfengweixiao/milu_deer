import { Image, Scroll, signal, Text, View } from "nsh";
import { Input } from "nsh/base";
import { ASSETS } from "../assets";
import type { SyncStore } from "../state/createSyncStore";
import { getPalette } from "../theme";

export interface SettingsPageProps {
  store: SyncStore;
}

export function SettingsPage(props: SettingsPageProps) {
  const { store } = props;
  const p = () => getPalette(store.darkMode());
  const initial = store.settings();

  const autoStart = signal<boolean>(initial.autoStart);
  const autoUpdate = signal<boolean>(initial.autoUpdate);
  const uploadUnlimited = signal<boolean>(initial.globalUploadSpeedLimit < 0);
  const uploadLimitText = signal<string>(
    initial.globalUploadSpeedLimit > 0
      ? String(initial.globalUploadSpeedLimit)
      : "1024",
  );
  const downloadUnlimited = signal<boolean>(initial.globalDownloadSpeedLimit < 0);
  const downloadLimitText = signal<string>(
    initial.globalDownloadSpeedLimit > 0
      ? String(initial.globalDownloadSpeedLimit)
      : "2048",
  );
  const logSaveDayText = signal<string>(String(initial.logSaveDay));
  const logSaveWanText = signal<string>(
    String(Math.max(1, Math.round(initial.logSaveSize / 10_000))),
  );

  const saveAll = () => {
    const upLimit = uploadUnlimited()
      ? -1
      : Math.max(1, Number.parseInt(uploadLimitText(), 10) || 1024);
    const downLimit = downloadUnlimited()
      ? -1
      : Math.max(1, Number.parseInt(downloadLimitText(), 10) || 2048);
    const days = Math.max(1, Number.parseInt(logSaveDayText(), 10) || 360);
    const wan = Math.max(1, Number.parseInt(logSaveWanText(), 10) || 100);

    store.updateSettings({
      autoStart: autoStart(),
      autoUpdate: autoUpdate(),
      language: store.settings().language,
      darkMode: store.darkMode(),
      logSaveDay: days,
      logSaveSize: wan * 10_000,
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
        <View style={{ gap: 14, paddingBottom: 16 }}>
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

            {[
              {
                label: "开机时自动启动",
                desc: "登录系统后自动在后台启动同步服务",
                value: autoStart,
                toggle: () => autoStart.set(!autoStart()),
              },
              {
                label: "有新版本时自动更新",
                desc: "后台检测 Milu Deer 新版本并提示升级",
                value: autoUpdate,
                toggle: () => autoUpdate.set(!autoUpdate()),
              },
              {
                label: "深色外观模式",
                desc: "切换浅色 / 深色界面主题",
                value: store.darkMode,
                toggle: () => store.toggleDarkMode(),
              },
            ].map((row) => (
              <View
                onPress={row.toggle}
                style={{
                  flexDirection: "row",
                  alignItems: "center",
                  justifyContent: "space-between",
                  paddingVertical: 6,
                  borderBottomWidth: 1,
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
                    {row.label}
                  </Text>
                  <Text style={{ fontSize: 11, color: p().textMuted }}>
                    {row.desc}
                  </Text>
                </View>
                <View
                  style={{
                    paddingHorizontal: 12,
                    paddingVertical: 4,
                    borderRadius: 999,
                    backgroundColor: row.value() ? p().primary : p().borderStrong,
                  }}
                >
                  <Text
                    style={{ fontSize: 11, fontWeight: "600", color: "#FFFFFF" }}
                  >
                    {row.value() ? "已开启" : "已关闭"}
                  </Text>
                </View>
              </View>
            ))}
          </View>

          {/* Global Speed Limit */}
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
              全局限速设置
            </Text>

            <View style={{ flexDirection: "row", gap: 14 }}>
              <View style={{ flex: 1, gap: 6 }}>
                <View
                  onPress={() => uploadUnlimited.set(!uploadUnlimited())}
                  style={{
                    flexDirection: "row",
                    justifyContent: "space-between",
                    alignItems: "center",
                  }}
                >
                  <Text
                    style={{
                      fontSize: 12,
                      fontWeight: "600",
                      color: p().textPrimary,
                    }}
                  >
                    最大上传速度 (KB/s)
                  </Text>
                  <Text
                    style={{
                      fontSize: 11,
                      fontWeight: "600",
                      color: p().primary,
                    }}
                  >
                    {uploadUnlimited() ? "当前：不限制" : "切换不限制"}
                  </Text>
                </View>
                <Input
                  value={uploadUnlimited() ? "不限制" : uploadLimitText()}
                  onChange={(e) => {
                    uploadUnlimited.set(false);
                    uploadLimitText.set(e.value);
                  }}
                />
              </View>

              <View style={{ flex: 1, gap: 6 }}>
                <View
                  onPress={() => downloadUnlimited.set(!downloadUnlimited())}
                  style={{
                    flexDirection: "row",
                    justifyContent: "space-between",
                    alignItems: "center",
                  }}
                >
                  <Text
                    style={{
                      fontSize: 12,
                      fontWeight: "600",
                      color: p().textPrimary,
                    }}
                  >
                    最大下载速度 (KB/s)
                  </Text>
                  <Text
                    style={{
                      fontSize: 11,
                      fontWeight: "600",
                      color: p().primary,
                    }}
                  >
                    {downloadUnlimited() ? "当前：不限制" : "切换不限制"}
                  </Text>
                </View>
                <Input
                  value={downloadUnlimited() ? "不限制" : downloadLimitText()}
                  onChange={(e) => {
                    downloadUnlimited.set(false);
                    downloadLimitText.set(e.value);
                  }}
                />
              </View>
            </View>
          </View>

          {/* Sync Log Cleanup Rules */}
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
              同步日志删除规则
            </Text>
            <View style={{ flexDirection: "row", gap: 14 }}>
              <View style={{ flex: 1, gap: 5 }}>
                <Text
                  style={{
                    fontSize: 12,
                    fontWeight: "600",
                    color: p().textSecondary,
                  }}
                >
                  日志保存时间（天，默认 360）
                </Text>
                <Input
                  value={logSaveDayText()}
                  onChange={(e) => logSaveDayText.set(e.value)}
                />
              </View>
              <View style={{ flex: 1, gap: 5 }}>
                <Text
                  style={{
                    fontSize: 12,
                    fontWeight: "600",
                    color: p().textSecondary,
                  }}
                >
                  日志保存数量（万条，默认 100 万条）
                </Text>
                <Input
                  value={logSaveWanText()}
                  onChange={(e) => logSaveWanText.set(e.value)}
                />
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

          {/* Version Info */}
          <View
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
                style={{
                  fontSize: 14,
                  fontWeight: "700",
                  color: p().textPrimary,
                }}
              >
                版本更新
              </Text>
              <Text style={{ fontSize: 12, color: p().textMuted }}>
                {`当前版本：Milu Deer v${store.appVersion()} (Rust + NSH Clean Architecture)`}
              </Text>
            </View>
            <View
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
          </View>
        </View>
      </Scroll>
    </View>
  );
}
