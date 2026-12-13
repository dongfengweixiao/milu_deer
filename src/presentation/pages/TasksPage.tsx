import {
  computed,
  Image,
  openUrl,
  Overlay,
  Scroll,
  signal,
  Text,
  untracked,
  View,
  type Accessor,
  type Signal,
  type ViewRef,
} from "nsh";
import type { NasAccountDto, SyncTaskDto } from "../../adapters/syncGateway";
import { ASSETS, formatNasDisplayPath } from "../assets";
import { t } from "../i18n";
import type { SyncStore } from "../state/createSyncStore";
import {
  formatSyncModeLabel,
  formatTaskStatus,
  getPalette,
} from "../theme";

export interface TasksPageProps {
  store: SyncStore;
}

const GUIDE_HELP_URL = "https://help.fnnas.com/articles/v1/sync/how-to-use";

interface GuideStepSpec {
  readonly getTitle: () => string;
  readonly getDesc1: () => string;
  readonly getDesc2: () => string;
}

const GUIDE_STEPS: readonly GuideStepSpec[] = [
  {
    getTitle: () => t("tasks.guide.step1Title"),
    getDesc1: () => t("tasks.guide.step1Desc1"),
    getDesc2: () => t("tasks.guide.step1Desc2"),
  },
  {
    getTitle: () => t("tasks.guide.step2Title"),
    getDesc1: () => t("tasks.guide.step2Desc1"),
    getDesc2: () => t("tasks.guide.step2Desc2"),
  },
  {
    getTitle: () => t("tasks.guide.step3Title"),
    getDesc1: () => t("tasks.guide.step3Desc1"),
    getDesc2: () => t("tasks.guide.step3Desc2"),
  },
];

interface DeviceTaskGroup {
  readonly deviceId: string;
  readonly account: NasAccountDto | null;
  readonly nasName: string;
  readonly connLabel: string;
  readonly endpoint: string;
  readonly tasks: SyncTaskDto[];
}

function isPrivateIp(host: string): boolean {
  return (
    host.startsWith("10.") ||
    host.startsWith("192.168.") ||
    host.startsWith("127.") ||
    /^172\.(1[6-9]|2\d|3[0-1])\./.test(host)
  );
}

function formatConnLabel(account: NasAccountDto | null): string {
  if (!account) return t("conn.lan");
  if (account.connType === "fnid") return t("conn.fnid");
  if (account.connType === "domain") return t("conn.domain");
  return isPrivateIp(account.host) ? t("conn.lan") : t("conn.publicIp");
}

function sameTaskRefList(
  a: readonly SyncTaskDto[],
  b: readonly SyncTaskDto[],
): boolean {
  if (a === b) return true;
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i += 1) {
    if (a[i] !== b[i]) return false;
  }
  return true;
}

interface TaskCardProps {
  task: Accessor<SyncTaskDto>;
  account: Accessor<NasAccountDto | null>;
  store: SyncStore;
  openMenuTaskId: Signal<number | null>;
  confirmDeleteId: Signal<number | null>;
}

function TaskCard(props: TaskCardProps) {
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
          {/* Folder Icon with Status Badge */}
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

      {/* Bottom 3-Column Info Strip (Screenshot 095936 & 101044) */}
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
              <Text
                style={{
                  fontSize: 11,
                  color: p().primary,
                }}
              >
                {t("mode.mirrorBadge")}
              </Text>
            </If>
          </View>
        </View>
      </View>

      {/* Floating Dropdown Menu rendered in root Overlay so sibling cards never cover or clip it */}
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

interface DeviceGroupSectionProps {
  group: Accessor<DeviceTaskGroup>;
  store: SyncStore;
  openMenuTaskId: Signal<number | null>;
  confirmDeleteId: Signal<number | null>;
}

function DeviceGroupSection(props: DeviceGroupSectionProps) {
  const { store, openMenuTaskId, confirmDeleteId } = props;
  const deviceId = untracked(() => props.group().deviceId);
  const p = () => getPalette(store.darkMode());

  const nasName = computed(() => props.group().nasName);
  const connLabel = computed(() => props.group().connLabel);
  const endpoint = computed(() => props.group().endpoint);
  const groupAccount = computed(() => props.group().account);
  const groupTasks = computed(() => props.group().tasks);

  return (
    <View testID={`device-group-${deviceId}`} style={{ gap: 12 }}>
      {/* Device Group Header: [icon] NanoPiR5C 局域网 | 192.168.10.156:5667 ✎ */}
      <View
        style={{
          flexDirection: "row",
          alignItems: "center",
          gap: 8,
          paddingHorizontal: 2,
        }}
      >
        <Image
          src={ASSETS.files.localNasIcon}
          style={{ width: 16, height: 16 }}
        />
        <Text
          style={{
            fontSize: 13,
            fontWeight: "600",
            color: p().textPrimary,
          }}
        >
          {nasName()}
        </Text>
        <Text style={{ fontSize: 12, color: p().textMuted }}>
          {connLabel()}
        </Text>
        <View
          style={{
            width: 1,
            height: 10,
            backgroundColor: p().borderStrong,
          }}
        />
        <Text style={{ fontSize: 12, color: p().textMuted }}>
          {endpoint()}
        </Text>
        <View
          onPress={() => store.openConnectModal()}
          style={{ paddingHorizontal: 4, paddingVertical: 2 }}
        >
          <Text style={{ fontSize: 12, color: p().textMuted }}>✎</Text>
        </View>
      </View>

      {/* Task Cards inside this Device Group (keyed by task.id for partial updates) */}
      <View style={{ gap: 14 }}>
        <Each of={groupTasks()} key={(t) => t.id}>
          {(task) => (
            <TaskCard
              task={task}
              account={groupAccount}
              store={store}
              openMenuTaskId={openMenuTaskId}
              confirmDeleteId={confirmDeleteId}
            />
          )}
        </Each>
      </View>
    </View>
  );
}

export function TasksPage(props: TasksPageProps) {
  const { store } = props;
  const p = () => getPalette(store.darkMode());
  const guideStep = signal<number>(0);
  const openMenuTaskId = signal<number | null>(null);
  const confirmDeleteId = signal<number | null>(null);

  const isOnboarding = computed(() => store.tasks().length === 0);

  const currentGuideImage = () => {
    const step = guideStep();
    const dark = store.darkMode();
    if (step === 0)
      return dark ? ASSETS.guide.guideDark0 : ASSETS.guide.guideLight0;
    if (step === 1)
      return dark ? ASSETS.guide.guideDark1 : ASSETS.guide.guideLight1;
    return dark ? ASSETS.guide.guideDark2 : ASSETS.guide.guideLight2;
  };

  const handleLearnMore = () => {
    void openUrl(GUIDE_HELP_URL).catch(() => {
      store.showToast(
        "info",
        t("common.openInBrowser", { url: GUIDE_HELP_URL }),
      );
    });
  };

  // Group sync tasks by the server's unique device ID (`account.nasId`),
  // reusing unchanged group and task-list references so refreshes only update affected cards.
  const deviceGroups = computed<DeviceTaskGroup[]>((prev) => {
    const accMap = new Map<number, NasAccountDto>();
    for (const acc of store.accounts()) {
      accMap.set(acc.id, acc);
    }

    const prevById = new Map<string, DeviceTaskGroup>();
    if (prev) {
      for (const g of prev) {
        prevById.set(g.deviceId, g);
      }
    }

    const groups = new Map<string, DeviceTaskGroup>();
    for (const task of store.tasks()) {
      const acc = accMap.get(task.nasAccId) ?? null;
      const deviceId =
        acc && acc.nasId.trim().length > 0
          ? acc.nasId.trim()
          : `acc-${task.nasAccId}`;
      const existing = groups.get(deviceId);
      if (existing) {
        existing.tasks.push(task);
      } else {
        groups.set(deviceId, {
          deviceId,
          account: acc,
          nasName: acc?.nasName || task.address || t("common.fnosNas"),
          connLabel: formatConnLabel(acc),
          endpoint: acc ? `${acc.host}:${acc.port}` : task.address,
          tasks: [task],
        });
      }
    }

    const nextGroups: DeviceTaskGroup[] = [];
    let changed = !prev || prev.length !== groups.size;
    let idx = 0;
    for (const next of groups.values()) {
      const old = prevById.get(next.deviceId);
      let chosen = next;
      if (old) {
        const tasksUnchanged = sameTaskRefList(old.tasks, next.tasks);
        const headerUnchanged =
          old.account === next.account &&
          old.nasName === next.nasName &&
          old.connLabel === next.connLabel &&
          old.endpoint === next.endpoint;
        if (tasksUnchanged && headerUnchanged) {
          chosen = old;
        } else if (tasksUnchanged) {
          chosen = { ...next, tasks: old.tasks };
        }
      }
      nextGroups.push(chosen);
      if (!changed && prev && prev[idx] !== chosen) {
        changed = true;
      }
      idx += 1;
    }

    return !changed && prev ? prev : nextGroups;
  });

  return (
    <View testID="tasks-page" style={{ flex: 1, padding: 20, gap: 16 }}>
      {/* Header Title (matches Screenshots 091021 / 095936 / 101044) */}
      <View
        style={{
          flexDirection: "row",
          alignItems: "center",
          justifyContent: "space-between",
        }}
      >
        <Text
          style={{
            fontSize: 16,
            fontWeight: "700",
            color: p().textPrimary,
          }}
        >
          {t("tasks.title")}
        </Text>
      </View>

      {/* 3-Step Onboarding Flow when there are 0 tasks; persistent Scroll list otherwise */}
      <If
        when={isOnboarding()}
        else={
          /* Sync Tasks Grouped by Server Unique Device ID (Screenshots 095936 & 101044) */
          <Scroll testID="tasks-list-scroll" style={{ flex: 1 }}>
            <View style={{ gap: 20, paddingBottom: 24 }}>
              <Each of={deviceGroups()} key={(g) => g.deviceId}>
                {(group) => (
                  <DeviceGroupSection
                    group={group}
                    store={store}
                    openMenuTaskId={openMenuTaskId}
                    confirmDeleteId={confirmDeleteId}
                  />
                )}
              </Each>
            </View>
          </Scroll>
        }
      >
        <View
          testID="tasks-empty-state"
          style={{
            flex: 1,
            alignItems: "center",
            justifyContent: "center",
            paddingHorizontal: 44,
            paddingBottom: 24,
          }}
        >
          <View style={{ width: 616, gap: 18 }}>
            {/* Guide Showcase Card (aspect 706/304 -> 616x264) */}
            <View
              testID={`guide-card-step-${guideStep() + 1}`}
              style={{
                width: 616,
                height: 264,
                borderRadius: 8,
                borderWidth: 1,
                borderColor: p().border,
                backgroundColor: p().surface,
                overflow: "hidden",
              }}
            >
              <Image
                src={currentGuideImage()}
                style={{ width: 616, height: 264 }}
              />

              {/* Top-left Step Heading Overlay */}
              <View
                style={{
                  position: "absolute",
                  top: 22,
                  left: 22,
                  gap: 4,
                }}
              >
                <Text
                  style={{
                    fontSize: 12,
                    fontWeight: "600",
                    color: p().textMuted,
                    marginBottom: 4,
                  }}
                >
                  {GUIDE_STEPS[guideStep()].getTitle()}
                </Text>
                <Text
                  style={{
                    fontSize: 15,
                    fontWeight: "700",
                    color: p().textPrimary,
                  }}
                >
                  {GUIDE_STEPS[guideStep()].getDesc1()}
                </Text>
                <Text
                  style={{
                    fontSize: 15,
                    fontWeight: "700",
                    color: p().textPrimary,
                  }}
                >
                  {GUIDE_STEPS[guideStep()].getDesc2()}
                </Text>
              </View>

              {/* Bottom-left Step Indicator */}
              <View
                style={{
                  position: "absolute",
                  bottom: 18,
                  left: 22,
                }}
              >
                <Text
                  testID="guide-step-counter"
                  style={{
                    fontSize: 12,
                    fontWeight: "600",
                    color: p().textMuted,
                  }}
                >
                  {`${guideStep() + 1} / ${GUIDE_STEPS.length}`}
                </Text>
              </View>
            </View>

            {/* Bottom Action Bar: 了解更多 + 上一步 / 下一步 / + 创建同步任务 */}
            <View
              style={{
                flexDirection: "row",
                alignItems: "center",
                justifyContent: "space-between",
              }}
            >
              <View
                testID="guide-learn-more-btn"
                onPress={handleLearnMore}
                style={{ paddingVertical: 6, paddingRight: 8 }}
              >
                <Text
                  style={{
                    fontSize: 13,
                    fontWeight: "500",
                    color: p().primary,
                  }}
                >
                  {t("tasks.guide.learnMore")}
                </Text>
              </View>

              <View
                style={{ flexDirection: "row", alignItems: "center", gap: 10 }}
              >
                {guideStep() > 0 ? (
                  <View
                    testID="guide-prev-btn"
                    onPress={() => guideStep.set(Math.max(0, guideStep() - 1))}
                    style={{
                      width: 152,
                      height: 36,
                      borderRadius: 6,
                      borderWidth: 1,
                      borderColor: p().primary,
                      backgroundColor: "transparent",
                      alignItems: "center",
                      justifyContent: "center",
                    }}
                  >
                    <Text
                      style={{
                        fontSize: 13,
                        fontWeight: "600",
                        color: p().primary,
                      }}
                    >
                      {t("common.prevStep")}
                    </Text>
                  </View>
                ) : null}

                {guideStep() < GUIDE_STEPS.length - 1 ? (
                  <View
                    testID="guide-next-btn"
                    onPress={() =>
                      guideStep.set(
                        Math.min(GUIDE_STEPS.length - 1, guideStep() + 1),
                      )
                    }
                    style={{
                      width: 152,
                      height: 36,
                      borderRadius: 6,
                      backgroundColor: p().primary,
                      alignItems: "center",
                      justifyContent: "center",
                    }}
                  >
                    <Text
                      style={{
                        fontSize: 13,
                        fontWeight: "600",
                        color: "#FFFFFF",
                      }}
                    >
                      {t("common.nextStep")}
                    </Text>
                  </View>
                ) : (
                  <View
                    testID="guide-create-task-btn"
                    onPress={() => store.openConnectModal()}
                    style={{
                      width: 152,
                      height: 36,
                      borderRadius: 6,
                      backgroundColor: p().primary,
                      flexDirection: "row",
                      alignItems: "center",
                      justifyContent: "center",
                      gap: 6,
                    }}
                  >
                    <Text
                      style={{
                        fontSize: 15,
                        fontWeight: "700",
                        color: "#FFFFFF",
                      }}
                    >
                      +
                    </Text>
                    <Text
                      style={{
                        fontSize: 13,
                        fontWeight: "600",
                        color: "#FFFFFF",
                      }}
                    >
                      {t("nav.createTask")}
                    </Text>
                  </View>
                )}
              </View>
            </View>
          </View>
        </View>
      </If>
    </View>
  );
}
