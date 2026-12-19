import { keymap, View } from "nsh";
import { Toaster } from "nsh-longbridge";
import { createNativeSyncGateway } from "../../adapters/syncGateway";
import { AppErrorBoundary } from "../../ui/AppErrorBoundary";
import { AppSidebar } from "../components/AppSidebar";
import { ConnectNasModal } from "../components/ConnectNasModal";
import { TaskWizardModal } from "../components/TaskWizardModal";
import { createSyncStore, type SyncStore } from "../state/createSyncStore";
import { LogsPage } from "./LogsPage";
import { SettingsPage } from "./SettingsPage";
import { TasksPage } from "./TasksPage";

export interface HomePageProps {
  store?: SyncStore;
}

/**
 * Root desktop shell for Milu Deer (fnOS sync client rebuilt in Rust + NSH).
 */
export function HomePage(props: HomePageProps = {}) {
  const store = props.store ?? createSyncStore(createNativeSyncGateway());

  const modalOpen = () => store.connectModalOpen() || store.taskWizardOpen();

  keymap.bind({
    "mod+1": () => {
      if (!modalOpen()) store.setActiveTab("task");
    },
    "mod+2": () => {
      if (!modalOpen()) store.setActiveTab("log");
    },
    "mod+3": () => {
      if (!modalOpen()) store.setActiveTab("setting");
    },
    "mod+,": () => {
      if (!modalOpen()) store.setActiveTab("setting");
    },
    "mod+n": () => {
      if (modalOpen()) return;
      if (store.accounts().length > 0) {
        store.openCreateTaskWizard();
      } else {
        store.openConnectModal();
      }
    },
    "mod+f": () => {
      if (!modalOpen() && store.activeTab() !== "log") {
        store.setActiveTab("log");
      }
    },
  });

  return (
    <View testID="milu-shell-root" class="flex-1 flex-row bg-background">
      <AppSidebar store={store} />

      <View class="flex-1">
        <AppErrorBoundary>
          {() =>
            store.activeTab() === "log" ? (
              <LogsPage store={store} />
            ) : store.activeTab() === "setting" ? (
              <SettingsPage store={store} />
            ) : (
              <TasksPage store={store} />
            )
          }
        </AppErrorBoundary>
      </View>

      {store.connectModalOpen() ? <ConnectNasModal store={store} /> : null}
      {store.taskWizardOpen() ? <TaskWizardModal store={store} /> : null}

      <Toaster />
    </View>
  );
}
