import { cleanup, host, mount, signal, View } from "nsh";
import { Window } from "nsh/desktop";
import type {
  AppSettingsDto,
  BootstrapDto,
  SyncGateway,
} from "../../../adapters/syncGateway";
import { createSyncStore } from "../../state/createSyncStore";
import { SettingsPage } from "../SettingsPage";

function createSettingsHarnessGateway(
  updateCheckEnabled: boolean,
  initialLanguage: string,
  onSaved: (next: AppSettingsDto) => void,
): SyncGateway {
  let settings: AppSettingsDto = {
    autoStart: false,
    autoUpdate: false,
    language: initialLanguage,
    darkMode: true,
    logSaveDay: 360,
    logSaveSize: 1_000_000,
    globalUploadSpeedLimit: -1,
    globalDownloadSpeedLimit: -1,
  };

  const snapshot = (): BootstrapDto =>
    JSON.parse(
      JSON.stringify({
        accounts: [],
        tasks: [],
        recentLogs: [],
        settings,
        summary: {
          totalTasks: 0,
          syncingTasks: 0,
          pausedTasks: 0,
          completedTasks: 0,
          errorTasks: 0,
          connectedAccounts: 0,
          totalUploadBps: 0,
          totalDownloadBps: 0,
          globalStatus: "no_task",
        },
        envPrefill: null,
        appVersion: "0.1.0",
        updateCheckEnabled,
      }),
    ) as BootstrapDto;

  return {
    getBootstrap: async () => ({ ok: true, data: snapshot() }),
    probeServer: async () => ({ ok: false, error: "unused" }),
    connectNas: async () => ({ ok: false, error: "unused" }),
    deleteAccount: async () => ({ ok: false, error: "unused" }),
    discoverLanDevices: async () => ({ ok: true, data: [] }),
    listRemoteDirs: async () => ({ ok: true, data: [] }),
    createRemoteDir: async () => ({ ok: false, error: "unused" }),
    listLocalDirs: async () => ({ ok: true, data: [] }),
    pickLocalFolder: async () => ({ ok: true, data: { path: null } }),
    createTask: async () => ({ ok: false, error: "unused" }),
    updateTask: async () => ({ ok: false, error: "unused" }),
    pauseTask: async () => ({ ok: false, error: "unused" }),
    resumeTask: async () => ({ ok: false, error: "unused" }),
    setOpenCloud: async () => ({ ok: false, error: "unused" }),
    deleteTask: async () => ({ ok: false, error: "unused" }),
    runSyncNow: async () => ({ ok: false, error: "unused" }),
    queryLogs: async () => ({ ok: true, data: [] }),
    clearLogs: async () => ({ ok: true, data: { cleared: true } }),
    exportLogs: async () => ({ ok: false, error: "unused" }),
    updateSettings: async (next) => {
      settings = { ...next };
      onSaved(settings);
      return { ok: true, data: { ...settings } };
    },
    subscribeState: () => () => {},
  };
}

function SettingsPageHarnessApp() {
  const updateCheckEnabled = host.params?.updateCheckEnabled !== false;
  const initialLanguage =
    typeof host.params?.language === "string" ? host.params.language : "zh-CN";
  const savedSummary = signal<string>("initial");
  const savedLogRules = signal<string>("initial");
  const gateway = createSettingsHarnessGateway(
    updateCheckEnabled,
    initialLanguage,
    (next) => {
      savedSummary.set(
        `autoStart=${next.autoStart},autoUpdate=${next.autoUpdate},darkMode=${next.darkMode}`,
      );
      savedLogRules.set(
        `logSaveSize=${next.logSaveSize},logSaveDay=${next.logSaveDay}`,
      );
    },
  );
  const store = createSyncStore(gateway);
  cleanup(() => store.dispose());

  return (
    <View style={{ flex: 1, backgroundColor: store.darkMode() ? "#171A1F" : "#FFFFFF" }}>
      <SettingsPage store={store} />
      <View
        testID="settings-harness-telemetry"
        accessibilityLabel={`${savedSummary()};uiDark=${store.darkMode()}`}
        style={{ position: "absolute", top: 0, left: 0, width: 1, height: 1, opacity: 0 }}
      />
      <View
        testID="settings-log-rules-telemetry"
        accessibilityLabel={savedLogRules()}
        style={{ position: "absolute", top: 0, left: 0, width: 1, height: 1, opacity: 0 }}
      />
      <View
        testID="settings-language-telemetry"
        accessibilityLabel={`lang=${store.settings().language}`}
        style={{ position: "absolute", top: 0, left: 0, width: 1, height: 1, opacity: 0 }}
      />
    </View>
  );
}

mount(() => (
  <Window
    id="main"
    title="SettingsPage Harness"
    defaultSize={{ width: 960, height: 660 }}
  >
    {SettingsPageHarnessApp}
  </Window>
));
