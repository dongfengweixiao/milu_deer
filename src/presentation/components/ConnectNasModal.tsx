import { cleanup, signal, untracked, View } from "nsh";
import { Dialog, DialogContent } from "nsh-longbridge";
import type { DiscoveredDeviceDto } from "../../adapters/syncGateway";
import { t } from "../i18n";
import type { SyncStore } from "../state/createSyncStore";
import { ConnectAddressView } from "./connect-nas/ConnectAddressView";
import { DiscoverLanView } from "./connect-nas/DiscoverLanView";
import { NativeLoginView } from "./connect-nas/NativeLoginView";

export interface ConnectNasModalProps {
  store: SyncStore;
}

type ConnectModalView = "connect" | "discover" | "login";

export function ConnectNasModal(props: ConnectNasModalProps) {
  const { store } = props;

  const reloginTarget = untracked(() => store.reloginAccount());
  const isReloginMode = reloginTarget !== null;
  const reloginAddr = reloginTarget
    ? reloginTarget.connType === "fnid" && reloginTarget.address
      ? reloginTarget.address
      : `${reloginTarget.useHttps ? "https" : "http"}://${reloginTarget.host}:${reloginTarget.port}`
    : "";

  const view = signal<ConnectModalView>(isReloginMode ? "login" : "connect");

  const address = signal<string>(reloginAddr);
  const preferHttps = signal<boolean>(
    reloginTarget ? reloginTarget.useHttps : true,
  );
  const showLinkTips = signal<boolean>(false);
  const connectError = signal<string | null>(null);
  const probing = signal<boolean>(false);

  const resolvedHostName = signal<string>(
    reloginTarget ? reloginTarget.nasName || reloginTarget.host : "",
  );
  const resolvedEndpoint = signal<string>(
    reloginTarget ? `${reloginTarget.host}:${reloginTarget.port}` : "",
  );
  const resolvedEdition = signal<string>(reloginTarget?.osEdition ?? "");
  const resolvedFnId = signal<string>(reloginTarget?.fnId ?? "");
  const resolvedUseHttps = signal<boolean>(
    reloginTarget ? reloginTarget.useHttps : true,
  );

  const username = signal<string>(reloginTarget?.username ?? "");
  const password = signal<string>("");
  const showPassword = signal<boolean>(false);
  const rememberPassword = signal<boolean>(true);
  const loginError = signal<string | null>(null);

  const scanning = signal<boolean>(false);
  const scanCompleted = signal<boolean>(false);

  let scanSeq = 0;
  let scanTimer: ReturnType<typeof setTimeout> | null = null;

  cleanup(() => {
    scanSeq += 1;
    if (scanTimer !== null) {
      clearTimeout(scanTimer);
      scanTimer = null;
    }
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
    const initialHttps = explicitHttp
      ? false
      : explicitHttps
        ? true
        : preferHttps();

    probing.set(true);
    connectError.set(null);

    try {
      let probe = await store.probeServer(raw, initialHttps);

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
    const effectiveUser = reloginTarget
      ? reloginTarget.username
      : username().trim();
    return effectiveUser.length > 0 && password().length > 0 && !store.busy();
  };

  const handleSubmitLogin = async () => {
    if (!canSubmitLogin()) return;
    loginError.set(null);
    const effectiveAddr = reloginTarget ? reloginAddr : address().trim();
    const effectiveUser = reloginTarget
      ? reloginTarget.username
      : username().trim();
    const effectiveHttps = reloginTarget
      ? reloginTarget.useHttps
      : resolvedUseHttps();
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

  void resolvedFnId;

  return (
    <Dialog
      open={true}
      accessibilityLabel={
        view() === "discover"
          ? t("connect.discoverTitle")
          : view() === "login"
            ? isReloginMode
              ? t("connect.reloginTitle")
              : t("connect.loginTitle")
            : t("connect.title")
      }
      onOpenChange={({ open }) => {
        if (!open) handleClose();
      }}
    >
      <DialogContent
        showCloseButton={false}
        class="p-0 gap-0 overflow-hidden max-w-none w-auto"
      >
        <View testID="connect-nas-modal">
          {view() === "connect" ? (
            <ConnectAddressView
              address={address}
              preferHttps={preferHttps}
              showLinkTips={showLinkTips}
              connectError={connectError}
              probing={probing}
              canProceed={canProceedConnect}
              hasEnvPrefill={() => store.envPrefill() !== null}
              onAddressChange={handleAddressChange}
              onToggleHttps={() => preferHttps.set(!preferHttps())}
              onToggleLinkTips={() => showLinkTips.set(!showLinkTips())}
              onFillEnv={fillCredentialsFromEnv}
              onOpenDiscover={openDiscoverModal}
              onConnect={handleConnectServer}
              onClose={handleClose}
            />
          ) : null}

          {view() === "discover" ? (
            <DiscoverLanView
              darkMode={store.darkMode}
              devices={store.discoveredDevices}
              scanning={scanning}
              scanCompleted={scanCompleted}
              onRescan={triggerLanDiscovery}
              onSelectDevice={handleSelectDiscoveredDevice}
              onUseIp={returnToConnectModal}
              onClose={handleClose}
            />
          ) : null}

          {view() === "login" ? (
            <NativeLoginView
              isReloginMode={isReloginMode}
              hostName={resolvedHostName}
              endpoint={resolvedEndpoint}
              useHttps={resolvedUseHttps}
              edition={resolvedEdition}
              username={username}
              password={password}
              showPassword={showPassword}
              rememberPassword={rememberPassword}
              loginError={loginError}
              busy={store.busy}
              canSubmit={canSubmitLogin}
              hasEnvPrefill={() => store.envPrefill() !== null}
              onBack={returnToConnectModal}
              onClose={handleClose}
              onUsernameChange={(val) => {
                username.set(val);
                loginError.set(null);
              }}
              onPasswordChange={(val) => {
                password.set(val);
                loginError.set(null);
              }}
              onToggleShowPassword={(shown) => showPassword.set(shown)}
              onToggleRememberPassword={(checked) =>
                rememberPassword.set(checked)
              }
              onFillEnv={fillCredentialsFromEnv}
              onSubmit={handleSubmitLogin}
            />
          ) : null}
        </View>
      </DialogContent>
    </Dialog>
  );
}
