import { Image, Text, View } from "nsh";
import type { NavTab } from "../../adapters/syncGateway";
import { ASSETS } from "../assets";
import type { SyncStore } from "../state/createSyncStore";
import { getPalette } from "../theme";

export interface AppSidebarProps {
  store: SyncStore;
}

const NAV_ITEMS: { key: NavTab; title: string; badge: string }[] = [
  { key: "task", title: "同步任务", badge: "⇄" },
  { key: "log", title: "同步日志", badge: "≡" },
  { key: "setting", title: "设置", badge: "⚙" },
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
        borderRightWidth: 1,
        borderRightColor: p().border,
        paddingTop: 18,
        paddingBottom: 14,
        paddingHorizontal: 10,
        flexDirection: "column",
        justifyContent: "space-between",
      }}
    >
      {/* Top Brand + Primary Navigation */}
      <View style={{ gap: 18 }}>
        {/* Brand Header */}
        <View
          style={{
            flexDirection: "row",
            alignItems: "center",
            gap: 8,
            paddingHorizontal: 6,
            paddingVertical: 2,
          }}
        >
          <View
            style={{
              width: 28,
              height: 28,
              borderRadius: 7,
              backgroundColor: p().primary,
              alignItems: "center",
              justifyContent: "center",
            }}
          >
            <Text style={{ color: "#FFFFFF", fontSize: 14, fontWeight: "700" }}>
              M
            </Text>
          </View>
          <View style={{ flex: 1 }}>
            <Text
              style={{
                color: p().textPrimary,
                fontSize: 14,
                fontWeight: "700",
                numberOfLines: 1,
              }}
            >
              Milu Deer
            </Text>
            <Text
              style={{
                color: p().textMuted,
                fontSize: 10,
                numberOfLines: 1,
              }}
            >
              飞牛同步
            </Text>
          </View>
        </View>

        {/* Primary Navigation Links (active pill matches original solid primary blue) */}
        <View style={{ gap: 4 }}>
          {NAV_ITEMS.map((item) => (
            <View
              testID={`nav-${item.key}`}
              onPress={() => store.setActiveTab(item.key)}
              style={{
                flexDirection: "row",
                alignItems: "center",
                gap: 10,
                paddingHorizontal: 12,
                paddingVertical: 9,
                borderRadius: 6,
                backgroundColor:
                  store.activeTab() === item.key ? p().primary : "transparent",
              }}
            >
              <Text
                style={{
                  fontSize: 14,
                  fontWeight: "600",
                  color:
                    store.activeTab() === item.key
                      ? "#FFFFFF"
                      : p().primary,
                }}
              >
                {item.badge}
              </Text>
              <Text
                style={{
                  fontSize: 13,
                  fontWeight: store.activeTab() === item.key ? "600" : "500",
                  color:
                    store.activeTab() === item.key ? "#FFFFFF" : p().textPrimary,
                }}
              >
                {item.title}
              </Text>
            </View>
          ))}
        </View>
      </View>

      {/* Bottom Actions: Connected NAS, Mini Bar, Theme, and Original Create Task CTA */}
      <View style={{ gap: 8 }}>
        {store.accounts().length > 0 ? (
          <View
            testID="sidebar-nas-card"
            onPress={() => store.openConnectModal()}
            style={{
              padding: 9,
              borderRadius: 8,
              backgroundColor: p().surface,
              borderWidth: 1,
              borderColor: p().border,
              gap: 4,
            }}
          >
            <View style={{ flexDirection: "row", alignItems: "center", gap: 6 }}>
              <Image
                src={ASSETS.files.localNasIcon}
                style={{ width: 15, height: 15 }}
              />
              <Text
                style={{
                  flex: 1,
                  fontSize: 12,
                  fontWeight: "600",
                  color: p().textPrimary,
                  numberOfLines: 1,
                }}
              >
                {store.accounts()[0].nasName}
              </Text>
            </View>
            <View style={{ flexDirection: "row", alignItems: "center", gap: 5 }}>
              <View
                style={{
                  width: 6,
                  height: 6,
                  borderRadius: 3,
                  backgroundColor: p().success,
                }}
              />
              <Text
                style={{
                  fontSize: 11,
                  color: p().textMuted,
                  numberOfLines: 1,
                }}
              >
                {`已连接 ${store.summary().connectedAccounts} 台设备`}
              </Text>
            </View>
          </View>
        ) : null}

        {/* Compact Utility Row: Transfer Bar + Theme Switch */}
        <View style={{ flexDirection: "row", gap: 6 }}>
          <View
            testID="sidebar-minibar-btn"
            onPress={() => store.toggleMiniBar()}
            style={{
              flex: 1,
              paddingVertical: 6,
              paddingHorizontal: 6,
              borderRadius: 6,
              backgroundColor: store.miniBarOpen()
                ? p().primarySoft
                : p().surface,
              borderWidth: 1,
              borderColor: store.miniBarOpen() ? p().primary : p().border,
              alignItems: "center",
            }}
          >
            <Text
              style={{
                fontSize: 11,
                fontWeight: "600",
                color: store.miniBarOpen() ? p().primary : p().textSecondary,
                numberOfLines: 1,
              }}
            >
              传输状态栏
            </Text>
          </View>
          <View
            testID="sidebar-theme-btn"
            onPress={() => store.toggleDarkMode()}
            style={{
              paddingVertical: 6,
              paddingHorizontal: 8,
              borderRadius: 6,
              backgroundColor: p().surface,
              borderWidth: 1,
              borderColor: p().border,
              alignItems: "center",
              justifyContent: "center",
            }}
          >
            <Text style={{ fontSize: 11, color: p().textSecondary }}>
              {store.darkMode() ? "浅" : "深"}
            </Text>
          </View>
        </View>

        {/* Bottom-Left Create Sync Task Button (matches original screenshot footer) */}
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
            paddingHorizontal: 8,
            paddingVertical: 8,
            borderRadius: 6,
          }}
        >
          <View
            style={{
              width: 18,
              height: 18,
              borderRadius: 9,
              borderWidth: 1.5,
              borderColor: p().primary,
              alignItems: "center",
              justifyContent: "center",
            }}
          >
            <Text
              style={{
                fontSize: 12,
                fontWeight: "700",
                color: p().primary,
              }}
            >
              +
            </Text>
          </View>
          <Text
            style={{
              fontSize: 13,
              fontWeight: "600",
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
