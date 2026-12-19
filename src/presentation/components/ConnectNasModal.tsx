import { cleanup, Image, Scroll, signal, Text, untracked, View } from "nsh";
import { Input } from "nsh/base";
import type { DiscoveredDeviceDto } from "../../adapters/syncGateway";
import { ASSETS } from "../assets";
import { t } from "../i18n";
import type { SyncStore } from "../state/createSyncStore";
import { getPalette } from "../theme";

export interface ConnectNasModalProps {
  store: SyncStore;
}

type ConnectModalView = "connect" | "discover" | "login";

const SPINNER_FRAMES = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧"];

export function ConnectNasModal(props: ConnectNasModalProps) {
  const { store } = props;
  const p = () => getPalette(store.darkMode());

  const reloginTarget = untracked(() => store.reloginAccount());
  const isReloginMode = reloginTarget !== null;
  const reloginAddr = reloginTarget
    ? reloginTarget.connType === "fnid" && reloginTarget.address
      ? reloginTarget.address
      : `${reloginTarget.useHttps ? "https" : "http"}://${reloginTarget.host}:${reloginTarget.port}`
    : "";

  // 3-stage native modal state machine (zero WebView):
  //   "connect"  -> 连接 NAS 设备 (Screenshot 091342)
  //   "discover" -> 发现局域网内设备 (Screenshot 091552)
  //   "login"    -> 原生登录授权 (replaces WebView login page, modeled on leaping_tiger)
  const view = signal<ConnectModalView>(isReloginMode ? "login" : "connect");

  // Server connection state
  const address = signal<string>(reloginAddr);
  const preferHttps = signal<boolean>(reloginTarget ? reloginTarget.useHttps : true);
  const showLinkTips = signal<boolean>(false);
  const connectError = signal<string | null>(null);
  const probing = signal<boolean>(false);

  // Resolved server context for the native login view
  const resolvedHostName = signal<string>(
    reloginTarget ? reloginTarget.nasName || reloginTarget.host : "",
  );
  const resolvedEndpoint = signal<string>(
    reloginTarget ? `${reloginTarget.host}:${reloginTarget.port}` : "",
  );
  const resolvedEdition = signal<string>(reloginTarget?.osEdition ?? "");
  const resolvedFnId = signal<string>(reloginTarget?.fnId ?? "");
  const resolvedUseHttps = signal<boolean>(reloginTarget ? reloginTarget.useHttps : true);

  // Native login form state (modeled on leaping_tiger/src/views/LoginView.tsx)
  const username = signal<string>(reloginTarget?.username ?? "");
  const password = signal<string>("");
  const showPassword = signal<boolean>(false);
  const rememberPassword = signal<boolean>(true);
  const loginError = signal<string | null>(null);

  // LAN discovery scanning state (modeled on leaping_tiger/src/views/DiscoverDevicesView.tsx)
  const scanning = signal<boolean>(false);
  const scanCompleted = signal<boolean>(false);
  const spinFrame = signal<number>(0);

  let scanSeq = 0;
  let scanTimer: ReturnType<typeof setTimeout> | null = null;
  const spinTimer = setInterval(() => {
    if (scanning()) {
      spinFrame.update((n) => (n + 1) % SPINNER_FRAMES.length);
    }
  }, 140);

  cleanup(() => {
    scanSeq += 1;
    if (scanTimer !== null) {
      clearTimeout(scanTimer);
      scanTimer = null;
    }
    clearInterval(spinTimer);
  });

  const cancelDiscovery = () => {
    scanSeq += 1;
    if (scanTimer !== null) {
      clearTimeout(scanTimer);
      scanTimer = null;
    }
    scanning.set(false);
  };

  const triggerLanDiscovery = () => {
    cancelDiscovery();
    const mySeq = ++scanSeq;
    scanning.set(true);
    scanCompleted.set(false);
    scanTimer = setTimeout(() => {
      if (mySeq !== scanSeq) return;
      void (async () => {
        await store.discoverLanDevices();
        if (mySeq !== scanSeq) return;
        scanning.set(false);
        scanCompleted.set(true);
      })();
    }, 80);
  };

  const openDiscoverModal = () => {
    connectError.set(null);
    view.set("discover");
    triggerLanDiscovery();
  };

  const returnToConnectModal = () => {
    cancelDiscovery();
    loginError.set(null);
    view.set("connect");
  };

  const handleClose = () => {
    cancelDiscovery();
    store.closeConnectModal();
  };

  const handleAddressChange = (raw: string) => {
    address.set(raw);
    connectError.set(null);
    const trimmed = raw.trim().toLowerCase();
    if (trimmed.startsWith("http://")) {
      preferHttps.set(false);
    } else if (trimmed.startsWith("https://")) {
      preferHttps.set(true);
    }
  };

  const canProceedConnect = () => address().trim().length > 0 && !probing();

  const enterLoginForServer = (params: {
    addr: string;
    hostName: string;
    endpoint: string;
    useHttps: boolean;
    edition?: string | null;
    fnId?: string | null;
  }) => {
    address.set(params.addr);
    preferHttps.set(params.useHttps);
    resolvedHostName.set(params.hostName);
    resolvedEndpoint.set(params.endpoint);
    resolvedUseHttps.set(params.useHttps);
    resolvedEdition.set(params.edition ?? "");
    resolvedFnId.set(params.fnId ?? "");
    loginError.set(null);
    view.set("login");
  };

  const handleConnectServer = async () => {
    if (!canProceedConnect()) return;
    const raw = address().trim();
    const explicitHttp = raw.toLowerCase().startsWith("http://");
    const explicitHttps = raw.toLowerCase().startsWith("https://");
    const initialHttps = explicitHttp ? false : explicitHttps ? true : preferHttps();

    probing.set(true);
    connectError.set(null);

    try {
      let probe = await store.probeServer(raw, initialHttps);

      // Smart LAN fallback: if bare IP with HTTPS (5667) fails,
      // automatically probe local HTTP (5666) so LAN HTTP servers connect seamlessly.
      if ((!probe || !probe.reachable) && !explicitHttps && !raw.includes(":")) {
        const httpProbe = await store.probeServer(raw, false);
        if (httpProbe && httpProbe.reachable) {
          probe = httpProbe;
        }
      }

      if (!probe || !probe.reachable) {
        connectError.set(t("connect.deviceNotFound"));
        return;
      }

      if (!probe.syncAppInstalled) {
        connectError.set(t("connect.syncAppMissing"));
        return;
      }

      const effectiveAddr = probe.useHttps
        ? `https://${probe.host}:${probe.port}`
        : `http://${probe.host}:${probe.port}`;
      enterLoginForServer({
        addr: effectiveAddr,
        hostName: probe.fnId || probe.host,
        endpoint: `${probe.host}:${probe.port}`,
        useHttps: probe.useHttps,
        edition: probe.osEdition,
        fnId: probe.fnId,
      });
    } finally {
      probing.set(false);
    }
  };

  const handleSelectDiscoveredDevice = (dev: DiscoveredDeviceDto) => {
    cancelDiscovery();
    const isHttps = dev.port === 5667 || dev.port === 443;
    const effectiveAddr = isHttps
      ? `https://${dev.host}:${dev.port}`
      : `http://${dev.host}:${dev.port}`;
    enterLoginForServer({
      addr: effectiveAddr,
      hostName: dev.hostName || dev.host,
      endpoint: `${dev.host}:${dev.port}`,
      useHttps: isHttps,
      fnId: dev.fnId,
    });
  };

  const fillCredentialsFromEnv = () => {
    const env = store.envPrefill();
    if (!env) return;
    if (view() === "connect") {
      handleAddressChange(env.url);
    } else if (view() === "login") {
      if (!isReloginMode) {
        username.set(env.username);
      }
      password.set(env.password);
      loginError.set(null);
    }
  };

  const canSubmitLogin = () => {
    const effectiveUser = reloginTarget ? reloginTarget.username : username().trim();
    return effectiveUser.length > 0 && password().length > 0 && !store.busy();
  };

  const handleSubmitLogin = async () => {
    if (!canSubmitLogin()) return;
    loginError.set(null);
    const effectiveAddr = reloginTarget ? reloginAddr : address().trim();
    const effectiveUser = reloginTarget ? reloginTarget.username : username().trim();
    const effectiveHttps = reloginTarget ? reloginTarget.useHttps : resolvedUseHttps();
    const ok = await store.connectNas(
      effectiveAddr,
      effectiveUser,
      password(),
      effectiveHttps,
    );
    if (!ok) {
      loginError.set(store.toast()?.text || t("connect.loginFailed"));
    }
  };

  return (
    <View
      testID="connect-nas-modal"
      style={{
        position: "absolute",
        top: 0,
        right: 0,
        bottom: 0,
        left: 0,
        backgroundColor: p().backdrop,
        alignItems: "center",
        justifyContent: "center",
        padding: 20,
      }}
    >
      {/* VIEW 1: 连接 NAS 设备 (Matches Screenshot 091342.png) */}
      {view() === "connect" ? (
        <View
          testID="connect-server-card"
          style={{
            width: 440,
            backgroundColor: p().surface,
            borderRadius: 10,
            borderWidth: 1,
            borderColor: p().borderStrong,
            overflow: "hidden",
          }}
        >
          {/* Centered Header with Close X */}
          <View
            style={{
              height: 48,
              paddingHorizontal: 16,
              borderBottomWidth: 1,
              borderBottomColor: p().border,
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
              {t("connect.title")}
            </Text>
            <View
              testID="close-connect-modal"
              onPress={handleClose}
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

          {/* Body */}
          <View style={{ padding: 20, gap: 14 }}>
            {/* Address Input Box (bordered box matching Screenshot 091342) */}
            <View
              style={{
                height: 42,
                paddingHorizontal: 12,
                borderRadius: 6,
                borderWidth: 1,
                borderColor: p().borderStrong,
                backgroundColor: p().surfaceAlt,
                flexDirection: "row",
                alignItems: "center",
                gap: 6,
              }}
            >
              <View style={{ flex: 1 }}>
                <Input
                  testID="input-nas-address"
                  value={address()}
                  placeholder={t("connect.addressPlaceholder")}
                  onChange={(e) => handleAddressChange(e.value)}
                  style={{ fontSize: 13, color: p().textPrimary }}
                />
              </View>
              {address().length > 0 ? (
                <View
                  testID="btn-clear-address"
                  onPress={() => handleAddressChange("")}
                  style={{
                    width: 22,
                    height: 22,
                    borderRadius: 11,
                    backgroundColor: p().border,
                    alignItems: "center",
                    justifyContent: "center",
                  }}
                >
                  <Text style={{ fontSize: 12, color: p().textSecondary }}>×</Text>
                </View>
              ) : null}
            </View>

            {/* HTTPS Status + Info Tooltip Trigger (exact match to Screenshot 091342) */}
            <View
              style={{
                flexDirection: "row",
                alignItems: "center",
                justifyContent: "space-between",
              }}
            >
              <View style={{ flexDirection: "row", alignItems: "center", gap: 6 }}>
                <View
                  testID="btn-toggle-https"
                  onPress={() => preferHttps.set(!preferHttps())}
                >
                  <Text style={{ fontSize: 12, color: p().textMuted }}>
                    {preferHttps() ? t("connect.httpsOn") : t("connect.httpsOff")}
                  </Text>
                </View>
                <View
                  testID="btn-toggle-link-tips"
                  onPress={() => showLinkTips.set(!showLinkTips())}
                  style={{
                    width: 16,
                    height: 16,
                    borderRadius: 8,
                    borderWidth: 1,
                    borderColor: p().textMuted,
                    alignItems: "center",
                    justifyContent: "center",
                  }}
                >
                  <Text style={{ fontSize: 10, color: p().textMuted }}>i</Text>
                </View>
              </View>

              {store.envPrefill() ? (
                <View
                  testID="btn-fill-env-address"
                  onPress={fillCredentialsFromEnv}
                >
                  <Text
                    style={{
                      fontSize: 11,
                      fontWeight: "600",
                      color: p().primary,
                    }}
                  >
                    {t("connect.fillTestAddress")}
                  </Text>
                </View>
              ) : null}
            </View>

            {/* Expandable Connection Examples (original LinkTips tooltip copy) */}
            {showLinkTips() ? (
              <View
                testID="link-tips-box"
                style={{
                  padding: 12,
                  borderRadius: 8,
                  backgroundColor: p().surfaceAlt,
                  borderWidth: 1,
                  borderColor: p().border,
                  gap: 4,
                }}
              >
                <Text
                  style={{
                    fontSize: 12,
                    fontWeight: "600",
                    color: p().textPrimary,
                  }}
                >
                  {t("connect.linkTipsTitle")}
                </Text>
                <Text style={{ fontSize: 11, color: p().textSecondary }}>
                  {t("connect.linkTipsIp")}
                </Text>
                <Text style={{ fontSize: 11, color: p().textSecondary }}>
                  {t("connect.linkTipsDomain")}
                </Text>
                <Text style={{ fontSize: 11, color: p().textSecondary }}>
                  {t("connect.linkTipsFnId")}
                </Text>
              </View>
            ) : null}

            {/* Error Feedback */}
            {connectError() ? (
              <View
                testID="connect-error-banner"
                style={{
                  paddingHorizontal: 12,
                  paddingVertical: 8,
                  borderRadius: 6,
                  backgroundColor: p().dangerSoft,
                  borderWidth: 1,
                  borderColor: p().danger,
                }}
              >
                <Text style={{ fontSize: 12, color: p().danger }}>
                  {connectError() ?? ""}
                </Text>
              </View>
            ) : null}

            {/* Footer Action Row: 发现局域网内设备  |  连接 NAS 设备 */}
            <View
              style={{
                marginTop: 8,
                flexDirection: "row",
                alignItems: "center",
                justifyContent: "space-between",
              }}
            >
              <View
                testID="btn-open-discover-modal"
                onPress={openDiscoverModal}
                style={{ paddingVertical: 6 }}
              >
                <Text
                  style={{
                    fontSize: 13,
                    fontWeight: "500",
                    color: p().primary,
                  }}
                >
                  {t("connect.discoverLan")}
                </Text>
              </View>

              <View
                testID="btn-next-to-login"
                onPress={handleConnectServer}
                style={{
                  minWidth: 112,
                  paddingHorizontal: 16,
                  paddingVertical: 9,
                  borderRadius: 6,
                  backgroundColor: canProceedConnect()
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
                    color: canProceedConnect() ? "#FFFFFF" : p().textMuted,
                  }}
                >
                  {probing() ? t("connect.connecting") : t("connect.connectBtn")}
                </Text>
              </View>
            </View>
          </View>
        </View>
      ) : null}

      {/* VIEW 2: 发现局域网内设备 (Matches Screenshot 091552.png) */}
      {view() === "discover" ? (
        <View
          testID="discover-lan-modal"
          style={{
            width: 400,
            height: 500,
            backgroundColor: p().surface,
            borderRadius: 10,
            borderWidth: 1,
            borderColor: p().borderStrong,
            overflow: "hidden",
            flexDirection: "column",
          }}
        >
          {/* Centered Header with Close X */}
          <View
            style={{
              height: 48,
              paddingHorizontal: 16,
              borderBottomWidth: 1,
              borderBottomColor: p().border,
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
              {t("connect.discoverTitle")}
            </Text>
            <View
              testID="close-discover-modal"
              onPress={handleClose}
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

          {/* Status Strip: 正在查找 / 已发现 N 台设备 + Spinner */}
          <View
            style={{
              paddingHorizontal: 20,
              paddingTop: 16,
              paddingBottom: 8,
              flexDirection: "row",
              alignItems: "center",
              justifyContent: "space-between",
            }}
          >
            <View style={{ flexDirection: "row", alignItems: "center", gap: 8 }}>
              <Text
                testID="discover-status-text"
                style={{
                  fontSize: 14,
                  fontWeight: "600",
                  color: p().textPrimary,
                }}
              >
                {store.discoveredDevices().length === 0
                  ? t("connect.discoverScanning")
                  : t("connect.discoverFound", {
                      count: String(store.discoveredDevices().length),
                    })}
              </Text>
              {scanning() ? (
                <Text style={{ fontSize: 14, color: p().primary }}>
                  {SPINNER_FRAMES[spinFrame()]}
                </Text>
              ) : null}
            </View>

            {!scanning() ? (
              <View
                testID="btn-rescan-lan"
                onPress={triggerLanDiscovery}
                style={{ paddingVertical: 2, paddingHorizontal: 6 }}
              >
                <Text style={{ fontSize: 12, color: p().primary }}>
                  {t("connect.discoverRescan")}
                </Text>
              </View>
            ) : null}
          </View>

          {/* Scrollable Discovered Device List or Empty State */}
          {scanCompleted() && store.discoveredDevices().length === 0 ? (
            <View
              style={{
                flex: 1,
                alignItems: "center",
                justifyContent: "center",
                paddingHorizontal: 24,
                gap: 10,
              }}
            >
              <Image
                src={
                  store.darkMode()
                    ? ASSETS.empty.loadFailedDark
                    : ASSETS.empty.loadFailedLight
                }
                style={{ width: 112, height: 112 }}
              />
              <Text
                style={{
                  fontSize: 13,
                  color: p().textMuted,
                  textAlign: "center",
                }}
              >
                {t("connect.discoverEmptyHint")}
              </Text>
            </View>
          ) : (
            <Scroll style={{ flex: 1, paddingHorizontal: 20, paddingTop: 6 }}>
              <View style={{ gap: 10, paddingBottom: 12 }}>
                {store.discoveredDevices().map((dev) => (
                  <View
                    style={{
                      borderRadius: 8,
                      padding: 12,
                      borderWidth: 1,
                      borderColor: p().border,
                      backgroundColor: p().surfaceAlt,
                      flexDirection: "row",
                      alignItems: "center",
                      justifyContent: "space-between",
                      gap: 10,
                    }}
                  >
                    <View
                      style={{
                        flexDirection: "row",
                        alignItems: "center",
                        gap: 10,
                        flex: 1,
                      }}
                    >
                      <View
                        style={{
                          width: 40,
                          height: 40,
                          borderRadius: 20,
                          backgroundColor: "#F1F4F9",
                          alignItems: "center",
                          justifyContent: "center",
                        }}
                      >
                        <Image
                          src={ASSETS.files.localNasIcon}
                          style={{ width: 26, height: 26 }}
                        />
                      </View>
                      <View style={{ flex: 1, gap: 2 }}>
                        <Text
                          style={{
                            fontSize: 14,
                            fontWeight: "600",
                            color: p().textPrimary,
                            numberOfLines: 1,
                          }}
                        >
                          {dev.hostName}
                        </Text>
                        <Text
                          style={{
                            fontSize: 12,
                            color: p().textMuted,
                            numberOfLines: 1,
                          }}
                        >
                          {`${dev.host}:${dev.port}`}
                        </Text>
                      </View>
                    </View>

                    <View
                      onPress={() => handleSelectDiscoveredDevice(dev)}
                      style={{
                        paddingHorizontal: 12,
                        paddingVertical: 7,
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
                        {t("connect.connectBtn")}
                      </Text>
                    </View>
                  </View>
                ))}
              </View>
            </Scroll>
          )}

          {/* Bottom Centered Footer Link: 找不到新设备？使用 IP 连接 */}
          <View
            style={{
              paddingVertical: 14,
              borderTopWidth: 1,
              borderTopColor: p().border,
              alignItems: "center",
              justifyContent: "center",
            }}
          >
            <View
              testID="btn-use-ip-instead"
              onPress={returnToConnectModal}
              style={{ paddingVertical: 4, paddingHorizontal: 10 }}
            >
              <Text
                style={{
                  fontSize: 13,
                  fontWeight: "500",
                  color: p().primary,
                }}
              >
                {t("connect.discoverUseIp")}
              </Text>
            </View>
          </View>
        </View>
      ) : null}

      {/* VIEW 3: 原生登录 NAS 账号 (Replaces WebView OAuth, modeled on leaping_tiger/LoginView) */}
      {view() === "login" ? (
        <View
          testID="native-login-card"
          style={{
            width: 440,
            backgroundColor: p().surface,
            borderRadius: 10,
            borderWidth: 1,
            borderColor: p().borderStrong,
            overflow: "hidden",
          }}
        >
          {/* Header with Back Arrow (hidden during locked re-login) + Title + Close X */}
          <View
            style={{
              height: 48,
              paddingHorizontal: 14,
              borderBottomWidth: 1,
              borderBottomColor: p().border,
              flexDirection: "row",
              alignItems: "center",
              justifyContent: "space-between",
            }}
          >
            {isReloginMode ? (
              <View style={{ width: 28 }} />
            ) : (
              <View
                testID="btn-login-back"
                onPress={returnToConnectModal}
                style={{
                  width: 28,
                  height: 28,
                  borderRadius: 6,
                  alignItems: "center",
                  justifyContent: "center",
                }}
              >
                <Text style={{ fontSize: 16, color: p().textSecondary }}>←</Text>
              </View>
            )}
            <Text
              testID="login-modal-title"
              style={{
                fontSize: 15,
                fontWeight: "700",
                color: p().textPrimary,
              }}
            >
              {isReloginMode ? t("connect.reloginTitle") : t("connect.loginTitle")}
            </Text>
            <View
              testID="close-login-modal"
              onPress={handleClose}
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

          <View style={{ padding: 20, gap: 14 }}>
            {/* Target NAS Server Banner */}
            <View
              style={{
                flexDirection: "row",
                alignItems: "center",
                justifyContent: "space-between",
                padding: 12,
                borderRadius: 8,
                backgroundColor: p().surfaceAlt,
                borderWidth: 1,
                borderColor: p().border,
                gap: 10,
              }}
            >
              <View
                style={{
                  flexDirection: "row",
                  alignItems: "center",
                  gap: 10,
                  flex: 1,
                }}
              >
                <View
                  style={{
                    width: 36,
                    height: 36,
                    borderRadius: 18,
                    backgroundColor: "#F1F4F9",
                    alignItems: "center",
                    justifyContent: "center",
                  }}
                >
                  <Image
                    src={ASSETS.files.localNasIcon}
                    style={{ width: 22, height: 22 }}
                  />
                </View>
                <View style={{ flex: 1, gap: 2 }}>
                  <Text
                    style={{
                      fontSize: 13,
                      fontWeight: "700",
                      color: p().textPrimary,
                      numberOfLines: 1,
                    }}
                  >
                    {resolvedHostName() || resolvedEndpoint()}
                  </Text>
                  <Text
                    style={{
                      fontSize: 11,
                      color: p().textMuted,
                      numberOfLines: 1,
                    }}
                  >
                    {`${resolvedEndpoint()} · ${resolvedUseHttps() ? t("connect.httpsAccess") : t("connect.httpLanAccess")}${resolvedEdition() ? ` · ${resolvedEdition()}` : ""}`}
                  </Text>
                </View>
              </View>

              {isReloginMode ? null : (
                <View
                  testID="btn-change-server"
                  onPress={returnToConnectModal}
                  style={{ paddingHorizontal: 6, paddingVertical: 4 }}
                >
                  <Text style={{ fontSize: 12, color: p().primary }}>
                    {t("connect.changeServer")}
                  </Text>
                </View>
              )}
            </View>

            {/* Locked Re-login Notice */}
            {isReloginMode ? (
              <View
                testID="relogin-lock-notice"
                style={{
                  paddingHorizontal: 12,
                  paddingVertical: 8,
                  borderRadius: 6,
                  backgroundColor: p().primarySoft,
                  borderWidth: 1,
                  borderColor: p().border,
                }}
              >
                <Text style={{ fontSize: 12, color: p().textSecondary }}>
                  {t("connect.reloginLockNotice")}
                </Text>
              </View>
            ) : null}

            {/* Username Input (locked when re-authenticating an existing account) */}
            <View style={{ gap: 6 }}>
              <View
                style={{
                  flexDirection: "row",
                  alignItems: "center",
                  justifyContent: "space-between",
                }}
              >
                <Text
                  style={{
                    fontSize: 12,
                    fontWeight: "600",
                    color: p().textSecondary,
                  }}
                >
                  {t("connect.usernameLabel")}
                </Text>
                {isReloginMode ? (
                  <Text
                    testID="relogin-username-locked-badge"
                    style={{ fontSize: 11, color: p().textMuted }}
                  >
                    {t("connect.usernameLocked")}
                  </Text>
                ) : null}
              </View>
              <View
                style={{
                  height: 40,
                  paddingHorizontal: 12,
                  borderRadius: 6,
                  borderWidth: 1,
                  borderColor: isReloginMode ? p().border : p().borderStrong,
                  backgroundColor: p().surfaceAlt,
                  justifyContent: "center",
                  opacity: isReloginMode ? 0.75 : 1,
                }}
              >
                <Input
                  testID="input-nas-username"
                  value={username()}
                  readonly={isReloginMode}
                  disabled={isReloginMode}
                  placeholder={t("connect.usernamePlaceholder")}
                  onChange={(e) => {
                    if (isReloginMode) return;
                    username.set(e.value);
                    loginError.set(null);
                  }}
                  style={{
                    fontSize: 13,
                    color: isReloginMode ? p().textMuted : p().textPrimary,
                  }}
                />
              </View>
            </View>

            {/* Password Input + Visibility Toggle */}
            <View style={{ gap: 6 }}>
              <Text
                style={{
                  fontSize: 12,
                  fontWeight: "600",
                  color: p().textSecondary,
                }}
              >
                {t("connect.passwordLabel")}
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
                  gap: 8,
                }}
              >
                <View style={{ flex: 1 }}>
                  <Input
                    testID="input-nas-password"
                    value={password()}
                    masked={!showPassword()}
                    autoFocus={isReloginMode}
                    placeholder={
                      isReloginMode
                        ? t("connect.newPasswordPlaceholder")
                        : t("connect.passwordPlaceholder")
                    }
                    onChange={(e) => {
                      password.set(e.value);
                      loginError.set(null);
                    }}
                    style={{ fontSize: 13, color: p().textPrimary }}
                  />
                </View>
                <View
                  testID="btn-toggle-password"
                  onPress={() => showPassword.set(!showPassword())}
                  style={{
                    paddingHorizontal: 8,
                    paddingVertical: 4,
                    borderRadius: 4,
                    backgroundColor: p().surface,
                    borderWidth: 1,
                    borderColor: p().border,
                  }}
                >
                  <Text style={{ fontSize: 11, color: p().textSecondary }}>
                    {showPassword()
                      ? t("connect.hidePassword")
                      : t("connect.showPassword")}
                  </Text>
                </View>
              </View>
            </View>

            {/* Remember Password + Optional .env Test Credentials Helper */}
            <View
              style={{
                flexDirection: "row",
                alignItems: "center",
                justifyContent: "space-between",
              }}
            >
              <View
                testID="btn-remember-password"
                onPress={() => rememberPassword.set(!rememberPassword())}
                style={{ flexDirection: "row", alignItems: "center", gap: 7 }}
              >
                <View
                  style={{
                    width: 15,
                    height: 15,
                    borderRadius: 4,
                    borderWidth: 1,
                    borderColor: rememberPassword()
                      ? p().primary
                      : p().borderStrong,
                    backgroundColor: rememberPassword()
                      ? p().primary
                      : "transparent",
                    alignItems: "center",
                    justifyContent: "center",
                  }}
                >
                  <Text style={{ fontSize: 10, color: "#FFFFFF" }}>
                    {rememberPassword() ? "✓" : ""}
                  </Text>
                </View>
                <Text style={{ fontSize: 12, color: p().textSecondary }}>
                  {t("connect.rememberPassword")}
                </Text>
              </View>

              {store.envPrefill() ? (
                <View
                  testID="btn-fill-env"
                  onPress={fillCredentialsFromEnv}
                >
                  <Text
                    style={{
                      fontSize: 12,
                      fontWeight: "600",
                      color: p().primary,
                    }}
                  >
                    {t("connect.fillTestAccount")}
                  </Text>
                </View>
              ) : null}
            </View>

            {/* Login Error Feedback */}
            {loginError() ? (
              <View
                testID="login-error-banner"
                style={{
                  paddingHorizontal: 12,
                  paddingVertical: 8,
                  borderRadius: 6,
                  backgroundColor: p().dangerSoft,
                  borderWidth: 1,
                  borderColor: p().danger,
                }}
              >
                <Text style={{ fontSize: 12, color: p().danger }}>
                  {loginError() ?? ""}
                </Text>
              </View>
            ) : null}

            {/* Primary Login & Authorize Submit Button */}
            <View
              testID="btn-submit-connect"
              onPress={handleSubmitLogin}
              style={{
                height: 40,
                borderRadius: 6,
                backgroundColor: canSubmitLogin() ? p().primary : p().surfaceAlt,
                alignItems: "center",
                justifyContent: "center",
                marginTop: 4,
              }}
            >
              <Text
                style={{
                  fontSize: 14,
                  fontWeight: "600",
                  color: canSubmitLogin() ? "#FFFFFF" : p().textMuted,
                }}
              >
                {store.busy()
                  ? t("connect.loggingIn")
                  : isReloginMode
                    ? t("connect.submitRelogin")
                    : t("connect.submitLogin")}
              </Text>
            </View>
          </View>
        </View>
      ) : null}
    </View>
  );
}
