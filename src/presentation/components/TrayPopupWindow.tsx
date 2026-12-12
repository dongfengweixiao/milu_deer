import { Image, openUrl, Scroll, Text, View } from "nsh";
import type { SyncLogEntryDto, SyncTaskDto } from "../../adapters/syncGateway";
import { ASSETS, getFileIcon } from "../assets";
import type { SyncStore } from "../state/createSyncStore";
import {
  formatBytes,
  formatSyncModeLabel,
  formatTaskStatus,
  getPalette,
} from "../theme";

export const FN_CONNECT_UPGRADE_URL = "https://fnnas.com/fn-connect";

export interface TrayPopupWindowProps {
  store: SyncStore;
  onOpenSettings: () => void;
  onOpenApp: () => void;
  onQuit: () => void;
  onClosePopup?: () => void;
}

type TrayGlobalStatus =
  | "noTask"
  | "syncing"
  | "completed"
  | "paused"
  | "accountError"
  | "permissionError"
  | "statusError"
  | "failed"
  | "connecting";

function resolveTrayGlobalStatus(tasks: SyncTaskDto[]): TrayGlobalStatus {
  if (tasks.length === 0) return "noTask";
  if (tasks.every((t) => t.status === 3)) return "paused";
  if (tasks.some((t) => t.status === 1)) return "connecting";
  if (tasks.some((t) => t.status === 9 || t.status === 17)) return "accountError";
  if (tasks.some((t) => t.status === 15)) return "permissionError";
  if (tasks.some((t) => t.status === 10 || t.status === 11 || t.status === 12)) {
    return "statusError";
  }
  if (tasks.some((t) => t.status === 5 || t.status === 7)) return "failed";
  if (tasks.some((t) => t.status === 2)) return "syncing";
  return "completed";
}

function formatTrayActionStatus(item: SyncLogEntryDto): {
  label: string;
  isError: boolean;
} {
  if (item.status === 0) {
    return {
      label: item.failedText ? `失败 · ${item.failedText}` : "失败",
      isError: true,
    };
  }
  switch (item.actionCode) {
    case 1:
      return { label: "已上传", isError: false };
    case 2:
      return { label: "已下载", isError: false };
    case 3:
      return { label: "已删除", isError: false };
    case 4:
      return { label: "已重命名", isError: false };
    case 5:
      return { label: "冲突副本", isError: false };
    case 6:
      return { label: "已创建目录", isError: false };
    case 7:
      return { label: "已移动", isError: false };
    default:
      return { label: item.actionLabel || "已完成", isError: false };
  }
}

export function formatRelativeTime(createdAtMs: number | null, nowMs = Date.now()): string {
  if (!createdAtMs) return "刚刚";
  const diffSec = Math.max(0, Math.floor((nowMs - createdAtMs) / 1000));
  if (diffSec < 60) return "刚刚";
  const diffMin = Math.floor(diffSec / 60);
  if (diffMin < 60) return `${diffMin}分钟前`;
  const diffHour = Math.floor(diffMin / 60);
  if (diffHour < 24) return `${diffHour}小时前`;
  const diffDay = Math.floor(diffHour / 24);
  if (diffDay < 7) return `${diffDay}天前`;
  const d = new Date(createdAtMs);
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

/**
 * Tray popover window matching the original 飞牛同步 `/bar-page` layout:
 * - Header: global sync status icon + title (+ optional pause/resume all)
 * - Body: centered empty state when there are no sync tasks, or scrollable transfer/task list
 * - Footer: 设置 | 打开应用 | 升级FN权益  ...  退出
 */
export function TrayPopupWindow(props: TrayPopupWindowProps) {
  const { store, onOpenSettings, onOpenApp, onQuit, onClosePopup } = props;
  const p = () => getPalette(store.darkMode());

  const globalStatus = () => resolveTrayGlobalStatus(store.tasks());

  const headerMeta = () => {
    const status = globalStatus();
    switch (status) {
      case "noTask":
        return {
          title: "暂无同步任务",
          titleColor: p().textMuted,
          kind: "cloud" as const,
          badgeBg: "transparent",
          glyph: "",
        };
      case "completed":
        return {
          title: "同步完成",
          titleColor: p().textPrimary,
          kind: "completed" as const,
          badgeBg: "#4BA84F",
          glyph: "✓",
        };
      case "syncing":
        return {
          title: "正在同步",
          titleColor: p().textPrimary,
          kind: "circle" as const,
          badgeBg: p().primary,
          glyph: "↻",
        };
      case "paused":
        return {
          title: "已暂停",
          titleColor: p().textPrimary,
          kind: "circle" as const,
          badgeBg: p().textMuted,
          glyph: "⏸",
        };
      case "connecting":
        return {
          title: "连接中...",
          titleColor: p().textPrimary,
          kind: "circle" as const,
          badgeBg: p().primary,
          glyph: "···",
        };
      case "accountError":
        return {
          title: "账号异常",
          titleColor: p().textPrimary,
          kind: "circle" as const,
          badgeBg: p().danger,
          glyph: "!",
        };
      case "permissionError":
        return {
          title: "权限异常",
          titleColor: p().textPrimary,
          kind: "circle" as const,
          badgeBg: p().danger,
          glyph: "!",
        };
      case "statusError":
        return {
          title: "状态异常",
          titleColor: p().textPrimary,
          kind: "circle" as const,
          badgeBg: p().danger,
          glyph: "!",
        };
      case "failed":
        return {
          title: "同步失败",
          titleColor: p().textPrimary,
          kind: "circle" as const,
          badgeBg: p().danger,
          glyph: "×",
        };
    }
  };

  const handleUpgradeFn = () => {
    onClosePopup?.();
    void openUrl(FN_CONNECT_UPGRADE_URL).catch(() => {
      store.showToast("info", `请在浏览器打开：${FN_CONNECT_UPGRADE_URL}`);
    });
  };

  const handlePauseAll = () => {
    for (const task of store.tasks()) {
      if (task.status !== 3) {
        store.pauseTask(task.id);
      }
    }
  };

  const handleResumeAll = () => {
    for (const task of store.tasks()) {
      if (task.status === 3) {
        store.resumeTask(task.id);
      }
    }
  };

  return (
    <View
      testID="tray-popup-backdrop"
      style={{
        flex: 1,
        padding: 10,
        backgroundColor: "transparent",
      }}
    >
      <View
        testID="tray-popup-window"
        style={{
          flex: 1,
          backgroundColor: p().surface,
          borderWidth: 1,
          borderColor: p().border,
          borderRadius: 10,
          overflow: "hidden",
          boxShadow: [
            {
              x: 0,
              y: 4,
              blur: 14,
              color: store.darkMode()
                ? "rgba(0, 0, 0, 0.45)"
                : "rgba(15, 23, 42, 0.16)",
            },
          ],
        }}
      >
      {/* Top Status Header */}
      <View
        testID="tray-popup-header"
        style={{
          height: 60,
          paddingHorizontal: 18,
          borderBottomWidth: 1,
          borderBottomColor: p().border,
          flexDirection: "row",
          alignItems: "center",
          justifyContent: "space-between",
          gap: 10,
        }}
      >
        <View
          style={{
            flex: 1,
            flexDirection: "row",
            alignItems: "center",
            gap: 10,
          }}
        >
          {headerMeta().kind === "cloud" ? (
            <Image
              src={ASSETS.tray.cloudIdle}
              style={{ width: 28, height: 28 }}
            />
          ) : headerMeta().kind === "completed" ? (
            <Image
              src={ASSETS.tray.statusCompleted}
              style={{ width: 28, height: 28 }}
            />
          ) : (
            <View
              style={{
                width: 28,
                height: 28,
                borderRadius: 14,
                backgroundColor: headerMeta().badgeBg,
                alignItems: "center",
                justifyContent: "center",
              }}
            >
              <Text
                style={{
                  fontSize: 14,
                  fontWeight: "700",
                  color: "#FFFFFF",
                }}
              >
                {headerMeta().glyph}
              </Text>
            </View>
          )}

          <View style={{ flex: 1, gap: 2 }}>
            <Text
              testID="tray-popup-status-title"
              style={{
                fontSize: 16,
                fontWeight: "700",
                color: headerMeta().titleColor,
              }}
            >
              {headerMeta().title}
            </Text>
            {globalStatus() === "syncing" &&
            (store.summary().totalUploadBps > 0 ||
              store.summary().totalDownloadBps > 0) ? (
              <Text style={{ fontSize: 10, color: p().textMuted }}>
                {`↑ ${formatBytes(store.summary().totalUploadBps)}/s  ↓ ${formatBytes(store.summary().totalDownloadBps)}/s`}
              </Text>
            ) : null}
          </View>
        </View>

        {globalStatus() === "syncing" ? (
          <View
            testID="tray-btn-pause-all"
            onPress={handlePauseAll}
            style={{
              paddingHorizontal: 8,
              paddingVertical: 4,
              borderRadius: 6,
            }}
          >
            <Text
              style={{
                fontSize: 12,
                fontWeight: "500",
                color: p().textSecondary,
              }}
            >
              暂停
            </Text>
          </View>
        ) : globalStatus() === "paused" ? (
          <View
            testID="tray-btn-resume-all"
            onPress={handleResumeAll}
            style={{
              paddingHorizontal: 8,
              paddingVertical: 4,
              borderRadius: 6,
            }}
          >
            <Text
              style={{
                fontSize: 12,
                fontWeight: "500",
                color: p().primary,
              }}
            >
              继续
            </Text>
          </View>
        ) : null}
      </View>

      {/* Main Content Area: Empty State vs Recent Synced File / Task List */}
      <View
        style={{
          flex: 1,
          borderBottomWidth: 1,
          borderBottomColor: p().border,
        }}
      >
        {store.tasks().length === 0 ? (
          <View
            testID="tray-popup-empty"
            style={{
              flex: 1,
              alignItems: "center",
              justifyContent: "center",
              paddingBottom: 16,
              gap: 4,
            }}
          >
            <Image
              src={
                store.darkMode()
                  ? ASSETS.tray.noTasksDark
                  : ASSETS.tray.noTasksLight
              }
              style={{ width: 132, height: 124 }}
            />
            <Text
              style={{
                fontSize: 13,
                color: p().textMuted,
              }}
            >
              暂无同步任务
            </Text>
          </View>
        ) : store.logs().length > 0 ? (
          <Scroll testID="tray-popup-list" style={{ flex: 1 }}>
            <View style={{ paddingVertical: 6 }}>
              {store
                .logs()
                .slice(0, 30)
                .map((item) => {
                  const action = formatTrayActionStatus(item);
                  return (
                    <View
                      testID={`tray-log-item-${item.id}`}
                      style={{
                        flexDirection: "row",
                        alignItems: "center",
                        paddingHorizontal: 18,
                        paddingVertical: 10,
                        gap: 12,
                      }}
                    >
                      <Image
                        src={getFileIcon(item.name, item.isDir)}
                        style={{ width: 32, height: 32 }}
                      />
                      <View style={{ flex: 1, gap: 3 }}>
                        <Text
                          style={{
                            fontSize: 14,
                            fontWeight: "700",
                            color: p().textPrimary,
                            numberOfLines: 1,
                          }}
                        >
                          {item.name}
                        </Text>
                        <View
                          style={{
                            flexDirection: "row",
                            alignItems: "center",
                            justifyContent: "space-between",
                            gap: 8,
                          }}
                        >
                          <Text
                            style={{
                              flex: 1,
                              fontSize: 12,
                              color: action.isError ? p().danger : p().textMuted,
                              numberOfLines: 1,
                            }}
                          >
                            {action.label}
                          </Text>
                          <Text
                            style={{
                              fontSize: 12,
                              color: p().textMuted,
                            }}
                          >
                            {formatRelativeTime(item.createdAt)}
                          </Text>
                        </View>
                      </View>
                    </View>
                  );
                })}
            </View>
          </Scroll>
        ) : (
          <Scroll testID="tray-popup-task-list" style={{ flex: 1 }}>
            <View style={{ paddingVertical: 6 }}>
              {store.tasks().map((task) => {
                const st = formatTaskStatus(task.status);
                return (
                  <View
                    testID={`tray-task-item-${task.id}`}
                    onPress={onOpenApp}
                    style={{
                      flexDirection: "row",
                      alignItems: "center",
                      paddingHorizontal: 18,
                      paddingVertical: 10,
                      gap: 12,
                    }}
                  >
                    <Image
                      src={ASSETS.files.folderIcon}
                      style={{ width: 32, height: 32 }}
                    />
                    <View style={{ flex: 1, gap: 3 }}>
                      <Text
                        style={{
                          fontSize: 14,
                          fontWeight: "700",
                          color: p().textPrimary,
                          numberOfLines: 1,
                        }}
                      >
                        {task.name}
                      </Text>
                      <View
                        style={{
                          flexDirection: "row",
                          alignItems: "center",
                          justifyContent: "space-between",
                          gap: 8,
                        }}
                      >
                        <Text
                          style={{
                            flex: 1,
                            fontSize: 12,
                            color:
                              st.tone === "danger" ? p().danger : p().textMuted,
                            numberOfLines: 1,
                          }}
                        >
                          {`${formatSyncModeLabel(task.mode)} · ${st.label}`}
                        </Text>
                        <Text
                          style={{
                            fontSize: 12,
                            color: p().textMuted,
                          }}
                        >
                          {formatRelativeTime(task.lastSyncAt ?? task.updatedAt)}
                        </Text>
                      </View>
                    </View>
                  </View>
                );
              })}
            </View>
          </Scroll>
        )}
      </View>

      {/* Bottom Footer Action Bar: 设置 | 打开应用 | 升级FN权益     退出 */}
      <View
        testID="tray-popup-footer"
        style={{
          height: 46,
          paddingHorizontal: 18,
          flexDirection: "row",
          alignItems: "center",
          justifyContent: "space-between",
        }}
      >
        <View
          style={{
            flexDirection: "row",
            alignItems: "center",
            gap: 8,
          }}
        >
          <View
            testID="tray-btn-settings"
            onPress={onOpenSettings}
            style={{ paddingVertical: 4 }}
          >
            <Text style={{ fontSize: 13, color: p().textSecondary }}>设置</Text>
          </View>
          <View
            style={{
              width: 1,
              height: 12,
              backgroundColor: p().borderStrong,
            }}
          />
          <View
            testID="tray-btn-open-app"
            onPress={onOpenApp}
            style={{ paddingVertical: 4 }}
          >
            <Text style={{ fontSize: 13, color: p().textSecondary }}>
              打开应用
            </Text>
          </View>
          <View
            style={{
              width: 1,
              height: 12,
              backgroundColor: p().borderStrong,
            }}
          />
          <View
            testID="tray-btn-upgrade-fn"
            onPress={handleUpgradeFn}
            style={{ paddingVertical: 4 }}
          >
            <Text style={{ fontSize: 13, color: p().textSecondary }}>
              升级FN权益
            </Text>
          </View>
        </View>

        <View
          testID="tray-btn-quit"
          onPress={onQuit}
          style={{ paddingVertical: 4 }}
        >
          <Text style={{ fontSize: 13, color: p().textSecondary }}>退出</Text>
        </View>
      </View>
      </View>
    </View>
  );
}
