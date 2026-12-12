import { Image, openUrl, Scroll, signal, Text, View } from "nsh";
import type { NasAccountDto, SyncTaskDto } from "../../adapters/syncGateway";
import { ASSETS, formatNasDisplayPath } from "../assets";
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
  readonly title: string;
  readonly desc1: string;
  readonly desc2: string;
}

const GUIDE_STEPS: readonly GuideStepSpec[] = [
  {
    title: "使用前准备",
    desc1: "请先前往网页应用中心",
    desc2: "下载 【飞牛同步】",
  },
  {
    title: "飞牛同步可以",
    desc1: "将电脑与 NAS 连接",
    desc2: "保持数据一致性",
  },
  {
    title: "飞牛同步 还可以",
    desc1: "文件支持按需同步",
    desc2: "释放电脑磁盘",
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
  if (!account) return "局域网";
  if (account.connType === "fnid") return "FN ID";
  if (account.connType === "domain") return "域名";
  return isPrivateIp(account.host) ? "局域网" : "公网 IP";
}

export function TasksPage(props: TasksPageProps) {
  const { store } = props;
  const p = () => getPalette(store.darkMode());
  const guideStep = signal<number>(0);
  const openMenuTaskId = signal<number | null>(null);
  const confirmDeleteId = signal<number | null>(null);

  const isOnboarding = () => store.tasks().length === 0;

  const currentGuideImage = () => {
    const step = guideStep();
    const dark = store.darkMode();
    if (step === 0) return dark ? ASSETS.guide.guideDark0 : ASSETS.guide.guideLight0;
    if (step === 1) return dark ? ASSETS.guide.guideDark1 : ASSETS.guide.guideLight1;
    return dark ? ASSETS.guide.guideDark2 : ASSETS.guide.guideLight2;
  };

  const handleLearnMore = () => {
    void openUrl(GUIDE_HELP_URL).catch(() => {
      store.showToast("info", `请在浏览器打开：${GUIDE_HELP_URL}`);
    });
  };

  // Group sync tasks by the server's unique device ID (`account.nasId`)
  const deviceGroups = (): DeviceTaskGroup[] => {
    const accMap = new Map<number, NasAccountDto>();
    for (const acc of store.accounts()) {
      accMap.set(acc.id, acc);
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
          nasName: acc?.nasName || task.address || "飞牛 NAS",
          connLabel: formatConnLabel(acc),
          endpoint: acc ? `${acc.host}:${acc.port}` : task.address,
          tasks: [task],
        });
      }
    }
    return Array.from(groups.values());
  };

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
          同步任务
        </Text>
      </View>

      {/* 3-Step Onboarding Flow when there are 0 tasks */}
      {isOnboarding() ? (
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
                  {GUIDE_STEPS[guideStep()].title}
                </Text>
                <Text
                  style={{
                    fontSize: 15,
                    fontWeight: "700",
                    color: p().textPrimary,
                  }}
                >
                  {GUIDE_STEPS[guideStep()].desc1}
                </Text>
                <Text
                  style={{
                    fontSize: 15,
                    fontWeight: "700",
                    color: p().textPrimary,
                  }}
                >
                  {GUIDE_STEPS[guideStep()].desc2}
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
                  了解更多
                </Text>
              </View>

              <View style={{ flexDirection: "row", alignItems: "center", gap: 10 }}>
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
                      上一步
                    </Text>
                  </View>
                ) : null}

                {guideStep() < GUIDE_STEPS.length - 1 ? (
                  <View
                    testID="guide-next-btn"
                    onPress={() =>
                      guideStep.set(Math.min(GUIDE_STEPS.length - 1, guideStep() + 1))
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
                      下一步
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
                      创建同步任务
                    </Text>
                  </View>
                )}
              </View>
            </View>
          </View>
        </View>
      ) : (
        /* Sync Tasks Grouped by Server Unique Device ID (Screenshots 095936 & 101044) */
        <Scroll style={{ flex: 1 }}>
          <View style={{ gap: 20, paddingBottom: 24 }}>
            {deviceGroups().map((group) => (
              <View
                testID={`device-group-${group.deviceId}`}
                style={{ gap: 12 }}
              >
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
                    {group.nasName}
                  </Text>
                  <Text style={{ fontSize: 12, color: p().textMuted }}>
                    {group.connLabel}
                  </Text>
                  <View
                    style={{
                      width: 1,
                      height: 10,
                      backgroundColor: p().borderStrong,
                    }}
                  />
                  <Text style={{ fontSize: 12, color: p().textMuted }}>
                    {group.endpoint}
                  </Text>
                  <View
                    onPress={() => store.openConnectModal()}
                    style={{ paddingHorizontal: 4, paddingVertical: 2 }}
                  >
                    <Text style={{ fontSize: 12, color: p().textMuted }}>✎</Text>
                  </View>
                </View>

                {/* Task Cards inside this Device Group */}
                <View style={{ gap: 14 }}>
                  {group.tasks.map((task) => {
                    const st = formatTaskStatus(task.status);
                    const isPaused = task.status === 3;
                    const menuOpen = () => openMenuTaskId() === task.id;
                    const badgeBg =
                      st.tone === "success"
                        ? p().success
                        : st.tone === "primary"
                          ? p().primary
                          : st.tone === "danger"
                            ? p().danger
                            : p().textMuted;
                    const badgeGlyph =
                      st.tone === "success"
                        ? "✓"
                        : isPaused
                          ? "⏸"
                          : st.tone === "danger"
                            ? "!"
                            : "↻";

                    return (
                      <View
                        testID={`task-card-${task.id}`}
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
                                  backgroundColor: badgeBg,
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
                                  {badgeGlyph}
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
                                {task.name}
                              </Text>
                              <Text
                                style={{
                                  fontSize: 12,
                                  color: p().textMuted,
                                  numberOfLines: 1,
                                }}
                              >
                                {st.label}
                              </Text>
                            </View>
                          </View>

                          {/* Right Controls: Circular Pause/Resume + More Menu (...) */}
                          <View style={{ flexDirection: "row", alignItems: "center", gap: 10 }}>
                            <View
                              testID={`task-toggle-pause-${task.id}`}
                              onPress={() => {
                                openMenuTaskId.set(null);
                                if (isPaused) {
                                  store.resumeTask(task.id);
                                } else {
                                  store.pauseTask(task.id);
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
                                {isPaused ? "▶" : "■"}
                              </Text>
                            </View>

                            <View
                              testID={`task-more-btn-${task.id}`}
                              onPress={() => {
                                confirmDeleteId.set(null);
                                openMenuTaskId.set(menuOpen() ? null : task.id);
                              }}
                              style={{
                                width: 28,
                                height: 28,
                                borderRadius: 14,
                                backgroundColor: menuOpen()
                                  ? p().surfaceHover
                                  : p().surfaceAlt,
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
                              电脑文件路径
                            </Text>
                            <Text
                              style={{
                                fontSize: 13,
                                color: p().textPrimary,
                                numberOfLines: 1,
                              }}
                            >
                              {task.pcPath}
                            </Text>
                          </View>

                          <View style={{ flex: 1.35, gap: 4 }}>
                            <Text style={{ fontSize: 11, color: p().textMuted }}>
                              NAS 文件路径
                            </Text>
                            <Text
                              style={{
                                fontSize: 13,
                                color: p().textPrimary,
                                numberOfLines: 1,
                              }}
                            >
                              {formatNasDisplayPath(task.nasPath)}
                            </Text>
                          </View>

                          <View style={{ width: 110, gap: 4 }}>
                            <Text style={{ fontSize: 11, color: p().textMuted }}>
                              规则设置
                            </Text>
                            <View style={{ flexDirection: "row", alignItems: "center", gap: 6 }}>
                              <Text style={{ fontSize: 13, color: p().textSecondary }}>
                                {formatSyncModeLabel(task.mode)}
                              </Text>
                              {task.mode === "twoWay" && task.openCloud ? (
                                <Text
                                  testID={`task-cloud-badge-${task.id}`}
                                  style={{ fontSize: 13, color: p().primary }}
                                >
                                  ☁
                                </Text>
                              ) : null}
                              {task.mode !== "twoWay" && task.openMirror ? (
                                <Text
                                  style={{
                                    fontSize: 11,
                                    color: p().primary,
                                  }}
                                >
                                  镜像
                                </Text>
                              ) : null}
                            </View>
                          </View>
                        </View>

                        {/* Inline Popover Menu under "..." (matches Screenshot 095936.png) */}
                        {menuOpen() ? (
                          <View
                            testID={`task-menu-${task.id}`}
                            style={{
                              position: "absolute",
                              top: 48,
                              right: 16,
                              width: 118,
                              borderRadius: 8,
                              borderWidth: 1,
                              borderColor: p().borderStrong,
                              backgroundColor: p().surfaceAlt,
                              paddingVertical: 6,
                              gap: 2,
                            }}
                          >
                            <View
                              onPress={() => {
                                openMenuTaskId.set(null);
                                store.runSyncNow(task.id);
                              }}
                              style={{ paddingHorizontal: 14, paddingVertical: 8 }}
                            >
                              <Text style={{ fontSize: 13, color: p().textPrimary }}>
                                立即同步
                              </Text>
                            </View>
                            <View
                              onPress={() => {
                                openMenuTaskId.set(null);
                                store.openEditTaskWizard(task);
                              }}
                              style={{ paddingHorizontal: 14, paddingVertical: 8 }}
                            >
                              <Text style={{ fontSize: 13, color: p().textPrimary }}>
                                任务设置
                              </Text>
                            </View>
                            <View
                              onPress={() => {
                                openMenuTaskId.set(null);
                                store.openLogsForTask(task.id);
                              }}
                              style={{ paddingHorizontal: 14, paddingVertical: 8 }}
                            >
                              <Text style={{ fontSize: 13, color: p().textPrimary }}>
                                同步日志
                              </Text>
                            </View>
                            {confirmDeleteId() === task.id ? (
                              <View
                                onPress={() => {
                                  openMenuTaskId.set(null);
                                  confirmDeleteId.set(null);
                                  store.deleteTask(task.id);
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
                                  确认删除
                                </Text>
                              </View>
                            ) : (
                              <View
                                onPress={() => confirmDeleteId.set(task.id)}
                                style={{ paddingHorizontal: 14, paddingVertical: 8 }}
                              >
                                <Text style={{ fontSize: 13, color: p().danger }}>
                                  删除
                                </Text>
                              </View>
                            )}
                          </View>
                        ) : null}
                      </View>
                    );
                  })}
                </View>
              </View>
            ))}
          </View>
        </Scroll>
      )}
    </View>
  );
}
