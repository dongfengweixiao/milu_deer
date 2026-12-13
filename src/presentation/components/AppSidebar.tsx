import { Image, Text, View, type ImageAsset } from "nsh";
import type { NavTab } from "../../adapters/syncGateway";
import { ASSETS } from "../assets";
import type { SyncStore } from "../state/createSyncStore";
import { getPalette } from "../theme";

export interface AppSidebarProps {
  store: SyncStore;
}

interface NavItemSpec {
  key: NavTab;
  title: string;
  iconActive: ImageAsset;
  iconInactive: ImageAsset;
}

const NAV_ITEMS: readonly NavItemSpec[] = [
  {
    key: "task",
    title: "同步任务",
    iconActive: ASSETS.nav.taskWhite,
    iconInactive: ASSETS.nav.taskBlue,
  },
  {
    key: "log",
    title: "同步日志",
    iconActive: ASSETS.nav.logWhite,
    iconInactive: ASSETS.nav.logBlue,
  },
  {
    key: "setting",
    title: "设置",
    iconActive: ASSETS.nav.settingWhite,
    iconInactive: ASSETS.nav.settingBlue,
  },
];

export function AppSidebar(props: AppSidebarProps) {
  const { store } = props;
  const p = () => getPalette(store.darkMode());

  return (
    <View
      testID="app-sidebar"
      style={{
        width: 160,
        backgroundColor: p().sidebarBg,
        paddingTop: 16,
        paddingBottom: 16,
        flexDirection: "column",
        justifyContent: "space-between",
      }}
    >
      {/* Top Brand Header + Primary Navigation (matches original AppSidebar) */}
      <View style={{ gap: 16 }}>
        {/* Single-line Brand Header */}
        <View
          style={{
            flexDirection: "row",
            alignItems: "center",
            gap: 8,
            paddingHorizontal: 16,
            paddingVertical: 2,
          }}
        >
          <Image
            src={ASSETS.app.brandIcon}
            style={{ width: 24, height: 24, borderRadius: 6 }}
          />
          <Text
            style={{
              flex: 1,
              color: p().textPrimary,
              fontSize: 15,
              fontWeight: "700",
              numberOfLines: 1,
            }}
          >
            Milu Deer
          </Text>
        </View>

        {/* Primary Navigation Links */}
        <View style={{ paddingHorizontal: 8, gap: 4 }}>
          {NAV_ITEMS.map((item) => {
            const isActive = () => store.activeTab() === item.key;
            return (
              <View
                testID={`nav-${item.key}`}
                onPress={() => store.setActiveTab(item.key)}
                style={{
                  height: 34,
                  flexDirection: "row",
                  alignItems: "center",
                  gap: 9,
                  paddingHorizontal: 10,
                  borderRadius: 6,
                  backgroundColor: isActive() ? p().primary : "transparent",
                }}
              >
                <Image
                  src={isActive() ? item.iconActive : item.iconInactive}
                  style={{ width: 17, height: 17 }}
                />
                <Text
                  style={{
                    fontSize: 14,
                    fontWeight: isActive() ? "600" : "400",
                    color: isActive() ? "#FFFFFF" : p().textPrimary,
                  }}
                >
                  {item.title}
                </Text>
              </View>
            );
          })}
        </View>
      </View>

      {/* Bottom-Left Create Sync Task Action */}
      <View style={{ paddingHorizontal: 14 }}>
        <View
          testID="sidebar-create-task-btn"
          onPress={() =>
            store.accounts().length > 0
              ? store.openCreateTaskWizard()
              : store.openConnectModal()
          }
          style={{
            flexDirection: "row",
            alignItems: "center",
            gap: 8,
            paddingVertical: 6,
            paddingHorizontal: 2,
            borderRadius: 6,
          }}
        >
          <Image
            src={ASSETS.nav.addCircleBlue}
            style={{ width: 18, height: 18 }}
          />
          <Text
            style={{
              fontSize: 14,
              fontWeight: "400",
              color: p().textPrimary,
            }}
          >
            创建同步任务
          </Text>
        </View>
      </View>
    </View>
  );
}
