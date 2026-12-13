import { Image, Scroll, Text, View } from "nsh";
import { ASSETS, getFileIcon } from "../assets";
import { t } from "../i18n";
import type { SyncStore } from "../state/createSyncStore";
import {
  formatBytes,
  formatLogActionLabel,
  formatTimestamp,
  getPalette,
} from "../theme";

export interface MiniBarDrawerProps {
  store: SyncStore;
}

export function MiniBarDrawer(props: MiniBarDrawerProps) {
  const { store } = props;
  const p = () => getPalette(store.darkMode());

  const summaryTitle = () => {
    const s = store.summary();
    if (s.totalTasks === 0) return t("miniBar.noTasks");
    if (s.syncingTasks > 0) {
      return t("miniBar.syncingCount", { count: String(s.syncingTasks) });
    }
    if (s.pausedTasks === s.totalTasks) return t("miniBar.allPaused");
    if (s.errorTasks > 0) {
      return t("miniBar.errorCount", { count: String(s.errorTasks) });
    }
    return t("miniBar.allCompleted", { count: String(s.totalTasks) });
  };

  return (
    <View
      testID="mini-bar-drawer"
      style={{
        width: 280,
        backgroundColor: p().surface,
        borderLeftWidth: 1,
        borderLeftColor: p().border,
        padding: 14,
        gap: 12,
      }}
    >
      <View
        style={{
          flexDirection: "row",
          alignItems: "center",
          justifyContent: "space-between",
        }}
      >
        <Text
          style={{
            fontSize: 14,
            fontWeight: "700",
            color: p().textPrimary,
          }}
        >
          {t("miniBar.title")}
        </Text>
        <View
          onPress={() => store.closeMiniBar()}
          style={{
            paddingHorizontal: 8,
            paddingVertical: 4,
            borderRadius: 6,
            backgroundColor: p().surfaceAlt,
          }}
        >
          <Text style={{ fontSize: 11, color: p().textSecondary }}>
            {t("miniBar.collapse")}
          </Text>
        </View>
      </View>

      {/* Global Speed & Summary Strip */}
      <View
        style={{
          padding: 10,
          borderRadius: 10,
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
          {summaryTitle()}
        </Text>
        <Text style={{ fontSize: 11, color: p().textMuted }}>
          {`↑ ${formatBytes(store.summary().totalUploadBps)}/s · ↓ ${formatBytes(store.summary().totalDownloadBps)}/s`}
        </Text>
      </View>

      {/* Recent Completed List */}
      <Scroll style={{ flex: 1 }}>
        {store.logs().length === 0 ? (
          <View style={{ alignItems: "center", paddingTop: 40, gap: 10 }}>
            <Image
              src={
                store.darkMode()
                  ? ASSETS.empty.noLogDark
                  : ASSETS.empty.noLogLight
              }
              style={{ width: 92, height: 92 }}
            />
            <Text style={{ fontSize: 12, color: p().textMuted }}>
              {t("miniBar.empty")}
            </Text>
          </View>
        ) : (
          <View style={{ gap: 8 }}>
            {store
              .logs()
              .slice(0, 20)
              .map((item) => (
                <View
                  style={{
                    flexDirection: "row",
                    alignItems: "center",
                    gap: 8,
                    padding: 8,
                    borderRadius: 8,
                    backgroundColor: p().surfaceAlt,
                  }}
                >
                  <Image
                    src={getFileIcon(item.name, item.isDir)}
                    style={{ width: 22, height: 22 }}
                  />
                  <View style={{ flex: 1, gap: 2 }}>
                    <Text
                      style={{
                        fontSize: 12,
                        fontWeight: "600",
                        color: p().textPrimary,
                        numberOfLines: 1,
                      }}
                    >
                      {item.name}
                    </Text>
                    <Text
                      style={{
                        fontSize: 10,
                        color: p().textMuted,
                        numberOfLines: 1,
                      }}
                    >
                      {`${formatLogActionLabel(item.actionCode, item.actionLabel)} · ${formatBytes(item.fileSize)} · ${formatTimestamp(item.createdAt).slice(11)}`}
                    </Text>
                  </View>
                  <Text
                    style={{
                      fontSize: 11,
                      fontWeight: "600",
                      color: item.status === 1 ? p().success : p().danger,
                    }}
                  >
                    {item.status === 1 ? t("common.success") : t("common.failed")}
                  </Text>
                </View>
              ))}
          </View>
        )}
      </Scroll>
    </View>
  );
}
