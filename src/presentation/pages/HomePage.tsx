import { effect, Text, View } from "nsh";
import { createNativeSyncGateway } from "../../adapters/syncGateway";
import { AppSidebar } from "../components/AppSidebar";
import { ConnectNasModal } from "../components/ConnectNasModal";
import { MiniBarDrawer } from "../components/MiniBarDrawer";
import { TaskWizardModal } from "../components/TaskWizardModal";
import { applyLanguagePreference } from "../i18n";
import { createSyncStore, type SyncStore } from "../state/createSyncStore";
import { getPalette } from "../theme";
import { LogsPage } from "./LogsPage";
import { SettingsPage } from "./SettingsPage";
import { TasksPage } from "./TasksPage";

export interface HomePageProps {
  store?: SyncStore;
}

/**
 * Root desktop shell for Milu Deer (飞牛同步 client rebuilt in Rust + NSH).
 */
export function HomePage(props: HomePageProps = {}) {
  const store = props.store ?? createSyncStore(createNativeSyncGateway());
  const p = () => getPalette(store.darkMode());

  effect(() => {
    applyLanguagePreference(store.settings().language);
  });

  return (
    <View
      testID="milu-shell-root"
      style={{
        flex: 1,
        flexDirection: "row",
        backgroundColor: p().canvas,
      }}
    >
      {/* Persistent 160px Left Sidebar */}
      <AppSidebar store={store} />

      {/* Main Content Workspace */}
      <View style={{ flex: 1, flexDirection: "row" }}>
        <View style={{ flex: 1 }}>
          {store.activeTab() === "log" ? (
            <LogsPage store={store} />
          ) : store.activeTab() === "setting" ? (
            <SettingsPage store={store} />
          ) : (
            <TasksPage store={store} />
          )}
        </View>

        {/* Optional Mini Transfer Bar Drawer (/bar-page equivalent) */}
        {store.miniBarOpen() ? <MiniBarDrawer store={store} /> : null}
      </View>

      {/* Modals */}
      {store.connectModalOpen() ? <ConnectNasModal store={store} /> : null}
      {store.taskWizardOpen() ? <TaskWizardModal store={store} /> : null}

      {/* Toast Notification Overlay */}
      {store.toast() ? (
        <View
          testID="toast-banner"
          onPress={() => store.clearToast()}
          style={{
            position: "absolute",
            bottom: 18,
            right: 20,
            paddingHorizontal: 14,
            paddingVertical: 9,
            borderRadius: 8,
            backgroundColor:
              store.toast()?.kind === "success"
                ? p().success
                : store.toast()?.kind === "error"
                  ? p().danger
                  : p().primary,
            maxWidth: 420,
          }}
        >
          <Text style={{ fontSize: 12, fontWeight: "600", color: "#FFFFFF" }}>
            {store.toast()?.text ?? ""}
          </Text>
        </View>
      ) : null}
    </View>
  );
}
