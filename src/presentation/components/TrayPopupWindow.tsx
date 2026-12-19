import { Image, openUrl, Scroll, Text, View } from "nsh";
import { Icon } from "nsh-icon";
import {
  AlertCircle,
  ArrowDown,
  ArrowUp,
  Ellipsis,
  Pause,
  RefreshCw,
  X,
} from "nsh-icon-lucide";
import {
  Button,
  Empty,
  EmptyDescription,
  EmptyHeader,
  EmptyMedia,
  Separator,
} from "nsh-longbridge";
import type { SyncLogEntryDto, SyncTaskDto } from "../../adapters/syncGateway";
import { ASSETS, getFileIcon } from "../assets";
import { t, type SupportedLocale } from "../i18n";
import type { SyncStore } from "../state/createSyncStore";
import {
  formatBytes,
  formatSyncModeLabel,
  formatTaskStatus,
} from "../utils/format";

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
  if (tasks.some((t) => t.status === 9 || t.status === 17))
    return "accountError";
  if (tasks.some((t) => t.status === 15)) return "permissionError";
  if (
    tasks.some((t) => t.status === 10 || t.status === 11 || t.status === 12)
  ) {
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
      label: item.failedText
        ? t("tray.action.failedWithReason", { reason: item.failedText })
        : t("tray.action.failed"),
      isError: true,
    };
  }
  switch (item.actionCode) {
    case 1:
      return { label: t("tray.action.uploaded"), isError: false };
    case 2:
      return { label: t("tray.action.downloaded"), isError: false };
    case 3:
      return { label: t("tray.action.deleted"), isError: false };
    case 4:
      return { label: t("tray.action.renamed"), isError: false };
    case 5:
      return { label: t("tray.action.conflict"), isError: false };
    case 6:
      return { label: t("tray.action.dirCreated"), isError: false };
    case 7:
      return { label: t("tray.action.moved"), isError: false };
    default:
      return {
        label: item.actionLabel || t("tray.action.completed"),
        isError: false,
      };
  }
}

export function formatRelativeTime(
  createdAtMs: number | null,
  nowMs = Date.now(),
  targetLocale?: SupportedLocale,
): string {
  const locOpt = targetLocale ? { locale: targetLocale } : undefined;
  if (!createdAtMs) return t("time.justNow", locOpt);
  const diffSec = Math.max(0, Math.floor((nowMs - createdAtMs) / 1000));
  if (diffSec < 60) return t("time.justNow", locOpt);
  const diffMin = Math.floor(diffSec / 60);
  if (diffMin < 60) {
    return t("time.minutesAgo", {
      count: String(diffMin),
      ...(targetLocale ? { locale: targetLocale } : {}),
    });
  }
  const diffHour = Math.floor(diffMin / 60);
  if (diffHour < 24) {
    return t("time.hoursAgo", {
      count: String(diffHour),
      ...(targetLocale ? { locale: targetLocale } : {}),
    });
  }
  const diffDay = Math.floor(diffHour / 24);
  if (diffDay < 7) {
    return t("time.daysAgo", {
      count: String(diffDay),
      ...(targetLocale ? { locale: targetLocale } : {}),
    });
  }
  const d = new Date(createdAtMs);
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

export function TrayPopupWindow(props: TrayPopupWindowProps) {
  const { store, onOpenSettings, onOpenApp, onQuit, onClosePopup } = props;

  const globalStatus = () => resolveTrayGlobalStatus(store.tasks());

  const headerMeta = () => {
    const status = globalStatus();
    switch (status) {
      case "noTask":
        return {
          title: t("tray.status.noTask"),
          titleClass: "text-muted-foreground",
          kind: "cloud" as const,
          badgeClass: "",
          icon: RefreshCw,
        };
      case "completed":
        return {
          title: t("tray.status.completed"),
          titleClass: "text-foreground",
          kind: "completed" as const,
          badgeClass: "bg-success",
          icon: RefreshCw,
        };
      case "syncing":
        return {
          title: t("tray.status.syncing"),
          titleClass: "text-foreground",
          kind: "circle" as const,
          badgeClass: "bg-primary",
          icon: RefreshCw,
        };
      case "paused":
        return {
          title: t("tray.status.paused"),
          titleClass: "text-foreground",
          kind: "circle" as const,
          badgeClass: "bg-muted-foreground",
          icon: Pause,
        };
      case "connecting":
        return {
          title: t("tray.status.connecting"),
          titleClass: "text-foreground",
          kind: "circle" as const,
          badgeClass: "bg-primary",
          icon: Ellipsis,
        };
      case "accountError":
        return {
          title: t("tray.status.accountError"),
          titleClass: "text-foreground",
          kind: "circle" as const,
          badgeClass: "bg-destructive",
          icon: AlertCircle,
        };
      case "permissionError":
        return {
          title: t("tray.status.permissionError"),
          titleClass: "text-foreground",
          kind: "circle" as const,
          badgeClass: "bg-destructive",
          icon: AlertCircle,
        };
      case "statusError":
        return {
          title: t("tray.status.statusError"),
          titleClass: "text-foreground",
          kind: "circle" as const,
          badgeClass: "bg-destructive",
          icon: AlertCircle,
        };
      case "failed":
        return {
          title: t("tray.status.failed"),
          titleClass: "text-foreground",
          kind: "circle" as const,
          badgeClass: "bg-destructive",
          icon: X,
        };
    }
  };

  const handleUpgradeFn = () => {
    onClosePopup?.();
    void openUrl(FN_CONNECT_UPGRADE_URL).catch(() => {
      store.showToast(
        "info",
        t("common.openInBrowser", { url: FN_CONNECT_UPGRADE_URL }),
      );
    });
  };

  const handlePauseAll = () => {
    for (const task of store.tasks()) {
      if (task.status !== 3) {
        void store.pauseTask(task.id);
      }
    }
  };

  const handleResumeAll = () => {
    for (const task of store.tasks()) {
      if (task.status === 3) {
        void store.resumeTask(task.id);
      }
    }
  };

  return (
    <View testID="tray-popup-backdrop" class="flex-1 p-2.5 bg-transparent">
      <View
        testID="tray-popup-window"
        class="flex-1 bg-card border border-border rounded-lg overflow-hidden shadow-md"
      >
        {/* Top Status Header */}
        <View
          testID="tray-popup-header"
          class="h-[60px] px-4 border-b border-border flex-row items-center justify-between gap-2.5"
        >
          <View class="flex-1 flex-row items-center gap-2.5">
            {headerMeta().kind === "cloud" ? (
              <Image src={ASSETS.tray.cloudIdle} class="w-7 h-7" />
            ) : headerMeta().kind === "completed" ? (
              <Image src={ASSETS.tray.statusCompleted} class="w-7 h-7" />
            ) : (
              <View
                class={`w-7 h-7 rounded-full items-center justify-center ${headerMeta().badgeClass}`}
              >
                <Icon
                  icon={headerMeta().icon}
                  size={14}
                  class="text-primary-foreground"
                />
              </View>
            )}

            <View class="flex-1 gap-0.5">
              <Text
                testID="tray-popup-status-title"
                class={`text-base font-bold truncate ${headerMeta().titleClass}`}
              >
                {headerMeta().title}
              </Text>
              {globalStatus() === "syncing" &&
              (store.summary().totalUploadBps > 0 ||
                store.summary().totalDownloadBps > 0) ? (
                <View class="flex-row items-center gap-2">
                  <View class="flex-row items-center gap-0.5">
                    <Icon
                      icon={ArrowUp}
                      size={10}
                      class="text-muted-foreground"
                    />
                    <Text class="text-[11px] text-muted-foreground">
                      {`${formatBytes(store.summary().totalUploadBps)}/s`}
                    </Text>
                  </View>
                  <View class="flex-row items-center gap-0.5">
                    <Icon
                      icon={ArrowDown}
                      size={10}
                      class="text-muted-foreground"
                    />
                    <Text class="text-[11px] text-muted-foreground">
                      {`${formatBytes(store.summary().totalDownloadBps)}/s`}
                    </Text>
                  </View>
                </View>
              ) : null}
            </View>
          </View>

          {globalStatus() === "syncing" ? (
            <Button
              testID="tray-btn-pause-all"
              variant="ghost"
              size="xs"
              onPress={handlePauseAll}
            >
              {t("tray.pause")}
            </Button>
          ) : globalStatus() === "paused" ? (
            <Button
              testID="tray-btn-resume-all"
              variant="ghost"
              size="xs"
              onPress={handleResumeAll}
            >
              {t("tray.resume")}
            </Button>
          ) : null}
        </View>

        {/* Main Content Area */}
        <View class="flex-1 border-b border-border">
          {store.tasks().length === 0 ? (
            <Empty testID="tray-popup-empty" class="flex-1 pb-4">
              <EmptyHeader>
                <EmptyMedia>
                  <Image
                    src={
                      store.darkMode()
                        ? ASSETS.tray.noTasksDark
                        : ASSETS.tray.noTasksLight
                    }
                    class="w-[132px] h-[124px]"
                  />
                </EmptyMedia>
                <EmptyDescription>{t("tray.status.noTask")}</EmptyDescription>
              </EmptyHeader>
            </Empty>
          ) : store.logs().length > 0 ? (
            <Scroll testID="tray-popup-list" class="flex-1">
              <View class="py-1.5">
                {store
                  .logs()
                  .slice(0, 30)
                  .map((item) => {
                    const action = formatTrayActionStatus(item);
                    return (
                      <View
                        testID={`tray-log-item-${item.id}`}
                        class="flex-row items-center px-4 py-2.5 gap-3"
                      >
                        <Image
                          src={getFileIcon(item.name, item.isDir)}
                          class="w-8 h-8"
                        />
                        <View class="flex-1 gap-0.5">
                          <Text class="text-sm font-semibold text-foreground truncate">
                            {item.name}
                          </Text>
                          <View class="flex-row items-center justify-between gap-2">
                            <Text
                              class={
                                action.isError
                                  ? "flex-1 text-xs text-destructive truncate"
                                  : "flex-1 text-xs text-muted-foreground truncate"
                              }
                            >
                              {action.label}
                            </Text>
                            <Text class="text-xs text-muted-foreground">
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
            <Scroll testID="tray-popup-task-list" class="flex-1">
              <View class="py-1.5">
                {store.tasks().map((task) => {
                  const st = formatTaskStatus(task.status);
                  return (
                    <View
                      testID={`tray-task-item-${task.id}`}
                      onPress={onOpenApp}
                      class="flex-row items-center px-4 py-2.5 gap-3"
                    >
                      <Image
                        src={ASSETS.files.folderIcon}
                        class="w-8 h-8"
                      />
                      <View class="flex-1 gap-0.5">
                        <Text class="text-sm font-semibold text-foreground truncate">
                          {task.name}
                        </Text>
                        <View class="flex-row items-center justify-between gap-2">
                          <Text
                            class={
                              st.tone === "danger"
                                ? "flex-1 text-xs text-destructive truncate"
                                : "flex-1 text-xs text-muted-foreground truncate"
                            }
                          >
                            {`${formatSyncModeLabel(task.mode)} · ${st.label}`}
                          </Text>
                          <Text class="text-xs text-muted-foreground">
                            {formatRelativeTime(
                              task.lastSyncAt ?? task.updatedAt,
                            )}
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

        {/* Bottom Footer Action Bar */}
        <View
          testID="tray-popup-footer"
          class="h-11 px-3 flex-row items-center justify-between"
        >
          <View class="flex-row items-center gap-1">
            <Button
              testID="tray-btn-settings"
              variant="ghost"
              size="xs"
              class="px-1.5"
              onPress={onOpenSettings}
            >
              {t("tray.settings")}
            </Button>
            <Separator orientation="vertical" class="h-3" />
            <Button
              testID="tray-btn-open-app"
              variant="ghost"
              size="xs"
              class="px-1.5"
              onPress={onOpenApp}
            >
              {t("tray.openApp")}
            </Button>
            <Separator orientation="vertical" class="h-3" />
            <Button
              testID="tray-btn-upgrade-fn"
              variant="ghost"
              size="xs"
              class="px-1.5"
              onPress={handleUpgradeFn}
            >
              {t("tray.upgradeFn")}
            </Button>
          </View>

          <Button
            testID="tray-btn-quit"
            variant="ghost"
            size="xs"
            class="px-1.5"
            onPress={onQuit}
          >
            {t("tray.quit")}
          </Button>
        </View>
      </View>
    </View>
  );
}
