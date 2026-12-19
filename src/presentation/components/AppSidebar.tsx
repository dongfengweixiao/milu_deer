import { Image, keymap, Text, View, type JSX } from "nsh";
import { Icon } from "nsh-icon";
import { CirclePlus, FolderSync, ScrollText, Settings } from "nsh-icon-lucide";
import { Button, Kbd, Tooltip } from "nsh-longbridge";
import type { NavTab } from "../../adapters/syncGateway";
import { ASSETS } from "../assets";
import { t } from "../i18n";
import type { SyncStore } from "../state/createSyncStore";

export interface AppSidebarProps {
  store: SyncStore;
}

const NAV_ITEMS: readonly {
  key: NavTab;
  shortcut: string;
  getTitle: () => string;
  renderIcon: (active: boolean) => JSX.Element;
}[] = [
  {
    key: "task",
    shortcut: "mod+1",
    getTitle: () => t("nav.tasks"),
    renderIcon: (active) => (
      <Icon
        icon={FolderSync}
        size={16}
        class={active ? "text-primary-foreground" : "text-primary"}
      />
    ),
  },
  {
    key: "log",
    shortcut: "mod+2",
    getTitle: () => t("nav.logs"),
    renderIcon: (active) => (
      <Icon
        icon={ScrollText}
        size={16}
        class={active ? "text-primary-foreground" : "text-primary"}
      />
    ),
  },
  {
    key: "setting",
    shortcut: "mod+,",
    getTitle: () => t("nav.settings"),
    renderIcon: (active) => (
      <Icon
        icon={Settings}
        size={16}
        class={active ? "text-primary-foreground" : "text-primary"}
      />
    ),
  },
];

export function AppSidebar(props: AppSidebarProps) {
  const { store } = props;

  return (
    <View
      testID="app-sidebar"
      role="navigation"
      accessibilityLabel={t("app.name")}
      class="w-40 bg-sidebar border-r border-sidebar-border py-4 flex-col justify-between"
    >
      <View class="gap-4">
        <View class="flex-row items-center gap-2 px-4 py-0.5">
          <Image src={ASSETS.app.brandIcon} class="w-6 h-6 rounded-md" />
          <Text
            testID="sidebar-brand-title"
            class="flex-1 text-foreground text-sm font-bold truncate"
          >
            {t("app.name")}
          </Text>
        </View>

        <View class="px-2 gap-1">
          {NAV_ITEMS.map((item) => {
            const isActive = () => store.activeTab() === item.key;
            return (
              <Button
                testID={`nav-${item.key}`}
                variant={isActive() ? "default" : "ghost"}
                size="md"
                selected={isActive()}
                tooltip={
                  <Tooltip>
                    <View class="flex-row items-center gap-2">
                      <Text>{item.getTitle()}</Text>
                      <Kbd>{keymap.label(item.shortcut)}</Kbd>
                    </View>
                  </Tooltip>
                }
                onPress={() => store.setActiveTab(item.key)}
                class="w-full justify-start gap-2.5 px-2.5"
              >
                {item.renderIcon(isActive())}
                <Text
                  class={
                    isActive()
                      ? "text-sm font-semibold text-primary-foreground truncate"
                      : "text-sm font-normal text-sidebar-foreground truncate"
                  }
                >
                  {item.getTitle()}
                </Text>
              </Button>
            );
          })}
        </View>
      </View>

      <View class="px-2">
        <Button
          testID="sidebar-create-task-btn"
          variant="ghost"
          size="md"
          tooltip={
            <Tooltip>
              <View class="flex-row items-center gap-2">
                <Text>{t("nav.createTask")}</Text>
                <Kbd>{keymap.label("mod+n")}</Kbd>
              </View>
            </Tooltip>
          }
          onPress={() =>
            store.accounts().length > 0
              ? store.openCreateTaskWizard()
              : store.openConnectModal()
          }
          class="w-full justify-start gap-2 px-2.5"
        >
          <Icon icon={CirclePlus} size={17} class="text-primary" />
          <Text class="text-sm font-medium text-sidebar-foreground truncate">
            {t("nav.createTask")}
          </Text>
        </Button>
      </View>
    </View>
  );
}
