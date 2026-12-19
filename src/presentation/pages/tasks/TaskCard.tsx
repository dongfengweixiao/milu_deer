import {
  computed,
  Image,
  Text,
  untracked,
  View,
  type Accessor,
  type Signal,
} from "nsh";
import { Icon } from "nsh-icon";
import {
  AlertCircle,
  Check,
  Cloud,
  LogIn,
  Pause,
  Play,
  RefreshCw,
  ScrollText,
  Settings,
  Square,
  Trash2,
} from "nsh-icon-lucide";
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogMedia,
  AlertDialogTitle,
  Badge,
  Button,
  DropdownMenu,
  DropdownMenuGroup,
  DropdownMenuItem,
  DropdownMenuSeparator,
  Icon as LongbridgeIcon,
  Tooltip,
} from "nsh-longbridge";
import type { NasAccountDto, SyncTaskDto } from "../../../adapters/syncGateway";
import { ASSETS, formatNasDisplayPath } from "../../assets";
import { t } from "../../i18n";
import type { SyncStore } from "../../state/createSyncStore";
import { formatSyncModeLabel, formatTaskStatus } from "../../utils/format";

export interface TaskCardProps {
  task: Accessor<SyncTaskDto>;
  account: Accessor<NasAccountDto | null>;
  store: SyncStore;
  openMenuTaskId: Signal<number | null>;
  confirmDeleteId: Signal<number | null>;
}

export function TaskCard(props: TaskCardProps) {
  const { store, openMenuTaskId, confirmDeleteId } = props;
  const taskId = untracked(() => props.task().id);

  const taskName = computed(() => props.task().name);
  const pcPath = computed(() => props.task().pcPath);
  const nasDisplayPath = computed(() =>
    formatNasDisplayPath(props.task().nasPath),
  );
  const statusCode = computed(() => props.task().status);
  const statusInfo = computed(() => formatTaskStatus(statusCode()));
  const statusLabel = computed(() => statusInfo().label);
  const isPaused = computed(() => statusCode() === 3);
  const isAccountError = computed(
    () =>
      statusCode() === 9 ||
      (props.account() !== null && !props.account()!.connected),
  );
  const syncModeLabel = computed(() => formatSyncModeLabel(props.task().mode));
  const showCloudBadge = computed(
    () => props.task().mode === "twoWay" && props.task().openCloud,
  );
  const showMirrorBadge = computed(
    () => props.task().mode !== "twoWay" && props.task().openMirror,
  );
  const menuOpen = computed(() => openMenuTaskId() === taskId);
  const isConfirmDelete = computed(() => confirmDeleteId() === taskId);

  const badgeToneClass = computed(() => {
    const tone = statusInfo().tone;
    if (tone === "success") return "bg-success";
    if (tone === "primary") return "bg-primary";
    if (tone === "danger") return "bg-destructive";
    return "bg-muted-foreground";
  });

  const badgeIcon = computed(() => {
    const tone = statusInfo().tone;
    if (tone === "success") return Check;
    if (isPaused()) return Pause;
    if (tone === "danger") return AlertCircle;
    return RefreshCw;
  });

  const pauseIcon = computed(() => (isPaused() ? Play : Square));

  return (
    <View
      testID={`task-card-${taskId}`}
      class="rounded-lg border border-border bg-card"
    >
      {/* Top Row: Folder Icon + Name/Status | Pause/Resume + More (...) */}
      <View class="px-4 py-3.5 border-b border-border flex-row items-center justify-between gap-3">
        <View class="flex-row items-center gap-3 flex-1">
          <View class="w-[38px] h-[34px]">
            <Image src={ASSETS.files.folderIcon} class="w-[34px] h-[32px]" />
            <View
              class={`absolute right-0 bottom-0 w-4 h-4 rounded-full border border-card items-center justify-center ${badgeToneClass()}`}
            >
              <Icon
                icon={badgeIcon()}
                size={9}
                strokeWidth={2.5}
                class="text-primary-foreground"
              />
            </View>
          </View>

          <View class="flex-1 gap-0.5">
            <Text class="text-sm font-bold text-foreground truncate">
              {taskName()}
            </Text>
            <Text
              testID={`task-status-${taskId}`}
              class="text-xs text-muted-foreground truncate"
            >
              {statusLabel()}
            </Text>
          </View>
        </View>

        {/* Right Controls */}
        <View class="flex-row items-center gap-2">
          <Button
            testID={`task-toggle-pause-${taskId}`}
            variant="outline"
            size="xs"
            iconOnly
            accessibilityLabel={
              isPaused() ? t("tasks.menu.syncNow") : t("taskStatus.paused")
            }
            tooltip={
              <Tooltip>
                {isPaused() ? t("tasks.menu.syncNow") : t("taskStatus.paused")}
              </Tooltip>
            }
            onPress={() => {
              openMenuTaskId.set(null);
              if (isPaused()) {
                void store.resumeTask(taskId);
              } else {
                void store.pauseTask(taskId);
              }
            }}
            class="rounded-full"
          >
            <Icon icon={pauseIcon()} size={11} class="text-foreground" />
          </Button>

          <DropdownMenu
            open={menuOpen()}
            onOpenChange={({ open }) => {
              if (open) {
                confirmDeleteId.set(null);
                openMenuTaskId.set(taskId);
              } else if (openMenuTaskId() === taskId) {
                openMenuTaskId.set(null);
              }
            }}
            placement="bottom"
            align="end"
            trigger={
              <Button
                testID={`task-more-btn-${taskId}`}
                variant="ghost"
                size="xs"
                iconOnly
                icon="ellipsis"
                accessibilityLabel={t("tasks.menu.taskSettings")}
                tooltip={<Tooltip>{t("tasks.menu.taskSettings")}</Tooltip>}
                class="rounded-full"
              />
            }
          >
            <DropdownMenuGroup testID={`task-menu-${taskId}`}>
              <If when={isAccountError()}>
                <DropdownMenuItem
                  testID={`task-relogin-btn-${taskId}`}
                  onSelect={() => {
                    openMenuTaskId.set(null);
                    confirmDeleteId.set(null);
                    const acc =
                      props.account() ??
                      store
                        .accounts()
                        .find((a) => a.id === props.task().nasAccId) ??
                      null;
                    if (acc) {
                      store.openReloginModal(acc);
                    } else {
                      store.openConnectModal();
                    }
                  }}
                >
                  <Icon icon={LogIn} size={14} class="text-primary" />
                  <Text class="text-primary font-semibold">
                    {t("tasks.menu.relogin")}
                  </Text>
                </DropdownMenuItem>
              </If>

              <DropdownMenuItem
                testID={`task-sync-now-btn-${taskId}`}
                onSelect={() => {
                  openMenuTaskId.set(null);
                  void store.runSyncNow(taskId);
                }}
              >
                <Icon icon={RefreshCw} size={14} />
                {t("tasks.menu.syncNow")}
              </DropdownMenuItem>

              <DropdownMenuItem
                testID={`task-edit-btn-${taskId}`}
                onSelect={() => {
                  openMenuTaskId.set(null);
                  store.openEditTaskWizard(props.task());
                }}
              >
                <Icon icon={Settings} size={14} />
                {t("tasks.menu.taskSettings")}
              </DropdownMenuItem>

              <DropdownMenuItem
                testID={`task-logs-btn-${taskId}`}
                onSelect={() => {
                  openMenuTaskId.set(null);
                  store.openLogsForTask(taskId);
                }}
              >
                <Icon icon={ScrollText} size={14} />
                {t("tasks.menu.syncLogs")}
              </DropdownMenuItem>

              <DropdownMenuSeparator />

              <DropdownMenuItem
                testID={`task-delete-btn-${taskId}`}
                variant="destructive"
                onSelect={() => {
                  openMenuTaskId.set(null);
                  confirmDeleteId.set(taskId);
                }}
              >
                <Icon icon={Trash2} size={14} class="text-destructive" />
                {t("tasks.menu.delete")}
              </DropdownMenuItem>
            </DropdownMenuGroup>
          </DropdownMenu>
        </View>
      </View>

      {/* Bottom 3-Column Info Strip */}
      <View class="px-4 py-3.5 flex-row items-start gap-4">
        <View class="flex-[1.35] gap-1">
          <Text class="text-xs text-muted-foreground">
            {t("tasks.localPath")}
          </Text>
          <Text class="text-sm text-foreground truncate">{pcPath()}</Text>
        </View>

        <View class="flex-[1.35] gap-1">
          <Text class="text-xs text-muted-foreground">
            {t("tasks.nasPath")}
          </Text>
          <Text class="text-sm text-foreground truncate">
            {nasDisplayPath()}
          </Text>
        </View>

        <View class="w-36 gap-1">
          <Text class="text-xs text-muted-foreground">
            {t("tasks.ruleSettings")}
          </Text>
          <View class="flex-row items-center gap-1.5">
            <Text class="text-sm text-muted-foreground">{syncModeLabel()}</Text>
            <If when={showCloudBadge()}>
              <View
                testID={`task-cloud-badge-${taskId}`}
                accessibilityLabel={t("wizard.onDemandSync")}
              >
                <Icon icon={Cloud} size={14} class="text-primary" />
              </View>
            </If>
            <If when={showMirrorBadge()}>
              <Badge variant="info">{t("mode.mirrorBadge")}</Badge>
            </If>
          </View>
        </View>
      </View>

      {/* Destructive Delete Confirmation AlertDialog */}
      <AlertDialog
        open={isConfirmDelete()}
        onOpenChange={({ open }) => {
          if (!open && confirmDeleteId() === taskId) {
            confirmDeleteId.set(null);
          }
        }}
      >
        <AlertDialogContent size="sm">
          <AlertDialogHeader>
            <AlertDialogMedia>
              <LongbridgeIcon name="trash-2" />
            </AlertDialogMedia>
            <AlertDialogTitle>{t("tasks.menu.confirmDelete")}</AlertDialogTitle>
            <AlertDialogDescription>{taskName()}</AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>{t("common.cancel")}</AlertDialogCancel>
            <AlertDialogAction
              testID={`task-confirm-delete-btn-${taskId}`}
              variant="destructive"
              onPress={() => {
                confirmDeleteId.set(null);
                void store.deleteTask(taskId);
              }}
            >
              {t("tasks.menu.delete")}
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </View>
  );
}
