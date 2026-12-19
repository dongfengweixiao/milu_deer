import {
  computed,
  Image,
  Overlay,
  signal,
  Text,
  untracked,
  View,
  type Accessor,
  type Signal,
  type ViewRef,
} from "nsh";
import type { NasAccountDto, SyncTaskDto } from "../../../adapters/syncGateway";
import { ASSETS, formatNasDisplayPath } from "../../assets";
import { t } from "../../i18n";
import type { SyncStore } from "../../state/createSyncStore";
import {
  formatSyncModeLabel,
  formatTaskStatus,
  getPalette,
} from "../../theme";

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
  const p = () => getPalette(store.darkMode());
  const moreBtnRef = signal<ViewRef | null>(null);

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

  const badgeBg = computed(() => {
    const tone = statusInfo().tone;
    const pal = p();
    if (tone === "success") return pal.success;
    if (tone === "primary") return pal.primary;
    if (tone === "danger") return pal.danger;
    return pal.textMuted;
  });

  const badgeGlyph = computed(() => {
    const tone = statusInfo().tone;
    if (tone === "success") return "✓";
    if (isPaused()) return "⏸";
    if (tone === "danger") return "!";
    return "↻";
  });

  const pauseGlyph = computed(() => (isPaused() ? "▶" : "■"));

  return (
    <View
      testID={`task-card-${taskId}`}
      style={{
        borderRadius: 10,
        borderWidth: 1,
        borderColor: p().border,
        backgroundColor: p().surface,
      }}
    >
      {/* Top Row: Folder Icon + Name/Status | Pause/Resume + More (...) */}
      <View
        style={{
          paddingHorizontal: 18,
          paddingVertical: 14,
          borderBottomWidth: 1,
          borderBottomColor: p().border,
          flexDirection: "row",
          alignItems: "center",
          justifyContent: "space-between",
          gap: 12,
        }}
      >
        <View
          style={{
            flexDirection: "row",
            alignItems: "center",
            gap: 12,
            flex: 1,
          }}
        >
          <View style={{ width: 38, height: 34 }}>
            <Image
              src={ASSETS.files.folderIcon}
              style={{ width: 34, height: 32 }}
            />
            <View
              style={{
                position: "absolute",
                right: 0,
                bottom: 0,
                width: 15,
                height: 15,
                borderRadius: 8,
                backgroundColor: badgeBg(),
                borderWidth: 1.5,
                borderColor: p().surface,
                alignItems: "center",
                justifyContent: "center",
              }}
            >
              <Text
                style={{
                  fontSize: 9,
                  fontWeight: "700",
                  color: "#FFFFFF",
                }}
              >
                {badgeGlyph()}
              </Text>
            </View>
          </View>

          <View style={{ flex: 1, gap: 2 }}>
            <Text
              style={{
                fontSize: 14,
                fontWeight: "700",
                color: p().textPrimary,
                numberOfLines: 1,
              }}
            >
              {taskName()}
            </Text>
            <Text
              testID={`task-status-${taskId}`}
              style={{
                fontSize: 12,
                color: p().textMuted,
                numberOfLines: 1,
              }}
            >
              {statusLabel()}
            </Text>
          </View>
        </View>

        {/* Right Controls: Circular Pause/Resume + More Menu (...) */}
        <View style={{ flexDirection: "row", alignItems: "center", gap: 10 }}>
          <View
            testID={`task-toggle-pause-${taskId}`}
            onPress={() => {
              openMenuTaskId.set(null);
              if (isPaused()) {
                store.resumeTask(taskId);
              } else {
                store.pauseTask(taskId);
              }
            }}
            style={{
              width: 28,
              height: 28,
              borderRadius: 14,
              borderWidth: 1.5,
              borderColor: p().textSecondary,
              alignItems: "center",
              justifyContent: "center",
            }}
          >
            <Text
              style={{
                fontSize: 10,
                fontWeight: "700",
                color: p().textPrimary,
              }}
            >
              {pauseGlyph()}
            </Text>
          </View>

          <View
            ref={(node) => {
              moreBtnRef.set(node);
            }}
            testID={`task-more-btn-${taskId}`}
            onPress={() => {
              confirmDeleteId.set(null);
              openMenuTaskId.set(menuOpen() ? null : taskId);
            }}
            style={{
              width: 28,
              height: 28,
              borderRadius: 14,
              backgroundColor: menuOpen() ? p().surfaceHover : p().surfaceAlt,
              alignItems: "center",
              justifyContent: "center",
            }}
          >
            <Text
              style={{
                fontSize: 13,
                fontWeight: "700",
                color: p().textPrimary,
              }}
            >
              ···
            </Text>
          </View>
        </View>
      </View>

      {/* Bottom 3-Column Info Strip */}
      <View
        style={{
          paddingHorizontal: 18,
          paddingVertical: 14,
          flexDirection: "row",
          alignItems: "flex-start",
          gap: 16,
        }}
      >
        <View style={{ flex: 1.35, gap: 4 }}>
          <Text style={{ fontSize: 11, color: p().textMuted }}>
            {t("tasks.localPath")}
          </Text>
          <Text
            style={{
              fontSize: 13,
              color: p().textPrimary,
              numberOfLines: 1,
            }}
          >
            {pcPath()}
          </Text>
        </View>

        <View style={{ flex: 1.35, gap: 4 }}>
          <Text style={{ fontSize: 11, color: p().textMuted }}>
            {t("tasks.nasPath")}
          </Text>
          <Text
            style={{
              fontSize: 13,
              color: p().textPrimary,
              numberOfLines: 1,
            }}
          >
            {nasDisplayPath()}
          </Text>
        </View>

        <View style={{ width: 136, gap: 4 }}>
          <Text style={{ fontSize: 11, color: p().textMuted }}>
            {t("tasks.ruleSettings")}
          </Text>
          <View style={{ flexDirection: "row", alignItems: "center", gap: 6 }}>
            <Text style={{ fontSize: 13, color: p().textSecondary }}>
              {syncModeLabel()}
            </Text>
            <If when={showCloudBadge()}>
              <Text
                testID={`task-cloud-badge-${taskId}`}
                style={{ fontSize: 13, color: p().primary }}
              >
                ☁
              </Text>
            </If>
            <If when={showMirrorBadge()}>
              <Text style={{ fontSize: 11, color: p().primary }}>
                {t("mode.mirrorBadge")}
              </Text>
            </If>
          </View>
        </View>
      </View>

      {/* Floating Dropdown Menu rendered in root Overlay */}
      <If when={menuOpen()}>
        <Overlay
          anchor={moreBtnRef()}
          placement="bottom"
          align="end"
          offset={6}
          margin={8}
          onPressOutside={() => {
            openMenuTaskId.set(null);
            confirmDeleteId.set(null);
          }}
          onCancel={() => {
            openMenuTaskId.set(null);
            confirmDeleteId.set(null);
          }}
        >
          <View
            testID={`task-menu-${taskId}`}
            style={{
              width: 144,
              borderRadius: 8,
              borderWidth: 1,
              borderColor: p().borderStrong,
              backgroundColor: p().surfaceAlt,
              paddingVertical: 6,
              gap: 2,
              boxShadow: [{ x: 0, y: 8, blur: 20, color: "rgba(0, 0, 0, 0.28)" }],
            }}
          >
            <If when={isAccountError()}>
              <View
                testID={`task-relogin-btn-${taskId}`}
                onPress={() => {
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
                style={{ paddingHorizontal: 14, paddingVertical: 8 }}
              >
                <Text
                  style={{
                    fontSize: 13,
                    fontWeight: "600",
                    color: p().primary,
                  }}
                >
                  {t("tasks.menu.relogin")}
                </Text>
              </View>
            </If>
            <View
              testID={`task-sync-now-btn-${taskId}`}
              onPress={() => {
                openMenuTaskId.set(null);
                store.runSyncNow(taskId);
              }}
              style={{ paddingHorizontal: 14, paddingVertical: 8 }}
            >
              <Text style={{ fontSize: 13, color: p().textPrimary }}>
                {t("tasks.menu.syncNow")}
              </Text>
            </View>
            <View
              testID={`task-edit-btn-${taskId}`}
              onPress={() => {
                openMenuTaskId.set(null);
                store.openEditTaskWizard(props.task());
              }}
              style={{ paddingHorizontal: 14, paddingVertical: 8 }}
            >
              <Text style={{ fontSize: 13, color: p().textPrimary }}>
                {t("tasks.menu.taskSettings")}
              </Text>
            </View>
            <View
              testID={`task-logs-btn-${taskId}`}
              onPress={() => {
                openMenuTaskId.set(null);
                store.openLogsForTask(taskId);
              }}
              style={{ paddingHorizontal: 14, paddingVertical: 8 }}
            >
              <Text style={{ fontSize: 13, color: p().textPrimary }}>
                {t("tasks.menu.syncLogs")}
              </Text>
            </View>
            <If
              when={isConfirmDelete()}
              else={
                <View
                  testID={`task-delete-btn-${taskId}`}
                  onPress={() => confirmDeleteId.set(taskId)}
                  style={{ paddingHorizontal: 14, paddingVertical: 8 }}
                >
                  <Text style={{ fontSize: 13, color: p().danger }}>
                    {t("tasks.menu.delete")}
                  </Text>
                </View>
              }
            >
              <View
                testID={`task-confirm-delete-btn-${taskId}`}
                onPress={() => {
                  openMenuTaskId.set(null);
                  confirmDeleteId.set(null);
                  store.deleteTask(taskId);
                }}
                style={{
                  paddingHorizontal: 14,
                  paddingVertical: 8,
                  backgroundColor: p().dangerSoft,
                }}
              >
                <Text
                  style={{
                    fontSize: 13,
                    fontWeight: "700",
                    color: p().danger,
                  }}
                >
                  {t("tasks.menu.confirmDelete")}
                </Text>
              </View>
            </If>
          </View>
        </Overlay>
      </If>
    </View>
  );
}
