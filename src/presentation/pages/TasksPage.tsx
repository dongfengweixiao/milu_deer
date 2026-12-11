import { Image, openUrl, Scroll, signal, Text, View } from "nsh";
import { ASSETS, getSyncModeImage } from "../assets";
import type { SyncStore } from "../state/createSyncStore";
import {
  formatSyncModeLabel,
  formatTaskStatus,
  formatTimestamp,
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

export function TasksPage(props: TasksPageProps) {
  const { store } = props;
  const p = () => getPalette(store.darkMode());
  const confirmDeleteId = signal<number | null>(null);
  const guideStep = signal<number>(0);

  const visibleTasks = () => {
    const filterAcc = store.selectedAccountId();
    const all = store.tasks();
    return filterAcc === null ? all : all.filter((t) => t.nasAccId === filterAcc);
  };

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

  const isOnboarding = () => store.tasks().length === 0;

  return (
    <View testID="tasks-page" style={{ flex: 1, padding: 20, gap: 16 }}>
      {/* Header Toolbar */}
      <View
        style={{
          flexDirection: "row",
          alignItems: "center",
          justifyContent: "space-between",
        }}
      >
        <View style={{ gap: 3 }}>
          <Text
            style={{
              fontSize: 16,
              fontWeight: "700",
              color: p().textPrimary,
            }}
          >
            同步任务
          </Text>
          {!isOnboarding() ? (
            <Text style={{ fontSize: 12, color: p().textMuted }}>
              {`共 ${store.summary().totalTasks} 个任务 · 已连接 ${store.summary().connectedAccounts} 台 NAS · 最多支持 100 个任务`}
            </Text>
          ) : null}
        </View>

        {!isOnboarding() ? (
          <View style={{ flexDirection: "row", gap: 8 }}>
            <View
              testID="btn-open-connect"
              onPress={() => store.openConnectModal()}
              style={{
                paddingHorizontal: 14,
                paddingVertical: 8,
                borderRadius: 8,
                backgroundColor: p().surface,
                borderWidth: 1,
                borderColor: p().borderStrong,
              }}
            >
              <Text
                style={{
                  fontSize: 13,
                  fontWeight: "600",
                  color: p().textPrimary,
                }}
              >
                + 连接 NAS
              </Text>
            </View>

            <View
              testID="btn-create-task"
              onPress={() => store.openCreateTaskWizard()}
              style={{
                paddingHorizontal: 16,
                paddingVertical: 8,
                borderRadius: 8,
                backgroundColor: p().primary,
              }}
            >
              <Text style={{ fontSize: 13, fontWeight: "600", color: "#FFFFFF" }}>
                + 创建同步任务
              </Text>
            </View>
          </View>
        ) : null}
      </View>

      {/* Connected NAS Filter Strip (only shown once tasks exist) */}
      {!isOnboarding() && store.accounts().length > 0 ? (
        <View style={{ flexDirection: "row", gap: 8, flexWrap: "wrap" }}>
          <View
            onPress={() => store.setSelectedAccountId(null)}
            style={{
              paddingHorizontal: 12,
              paddingVertical: 6,
              borderRadius: 999,
              backgroundColor:
                store.selectedAccountId() === null ? p().primarySoft : p().surface,
              borderWidth: 1,
              borderColor:
                store.selectedAccountId() === null ? p().primary : p().border,
            }}
          >
            <Text
              style={{
                fontSize: 12,
                fontWeight: "600",
                color:
                  store.selectedAccountId() === null
                    ? p().primary
                    : p().textSecondary,
              }}
            >
              全部设备
            </Text>
          </View>
          {store.accounts().map((acc) => (
            <View
              onPress={() => store.setSelectedAccountId(acc.id)}
              style={{
                flexDirection: "row",
                alignItems: "center",
                gap: 6,
                paddingHorizontal: 12,
                paddingVertical: 6,
                borderRadius: 999,
                backgroundColor:
                  store.selectedAccountId() === acc.id
                    ? p().primarySoft
                    : p().surface,
                borderWidth: 1,
                borderColor:
                  store.selectedAccountId() === acc.id ? p().primary : p().border,
              }}
            >
              <View
                style={{
                  width: 6,
                  height: 6,
                  borderRadius: 3,
                  backgroundColor: acc.connected ? p().success : p().textMuted,
                }}
              />
              <Text
                style={{
                  fontSize: 12,
                  fontWeight: "600",
                  color:
                    store.selectedAccountId() === acc.id
                      ? p().primary
                      : p().textPrimary,
                }}
              >
                {`${acc.nasName} · ${acc.username}`}
              </Text>
              <Text style={{ fontSize: 11, color: p().textMuted }}>
                {acc.fnosVersion ? `fnOS ${acc.fnosVersion}` : acc.host}
              </Text>
            </View>
          ))}
        </View>
      ) : null}

      {/* Task List or 3-Step Onboarding Flow (matches original Empty component) */}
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
              {/* Full-bleed original step artwork */}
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
        <Scroll style={{ flex: 1 }}>
          {visibleTasks().length === 0 ? (
            <View
              style={{
                backgroundColor: p().surface,
                borderRadius: 12,
                borderWidth: 1,
                borderColor: p().border,
                padding: 28,
                alignItems: "center",
                gap: 12,
              }}
            >
              <Image
                src={
                  store.darkMode()
                    ? ASSETS.empty.noDataDark
                    : ASSETS.empty.noDataLight
                }
                style={{ width: 112, height: 112 }}
              />
              <Text
                style={{
                  fontSize: 14,
                  fontWeight: "600",
                  color: p().textSecondary,
                }}
              >
                该 NAS 设备下暂无同步任务
              </Text>
            </View>
          ) : (
            <View style={{ gap: 12 }}>
              {visibleTasks().map((task) => {
                const st = formatTaskStatus(task.status);
                const statusColor = () =>
                  st.tone === "success"
                  ? p().success
                  : st.tone === "warning"
                    ? p().warning
                    : st.tone === "danger"
                      ? p().danger
                      : st.tone === "primary"
                        ? p().primary
                        : p().textMuted;
              const statusBg = () =>
                st.tone === "success"
                  ? p().successSoft
                  : st.tone === "warning"
                    ? p().warningSoft
                    : st.tone === "danger"
                      ? p().dangerSoft
                      : st.tone === "primary"
                        ? p().primarySoft
                        : p().surfaceAlt;
              const isPaused = task.status === 3;

              return (
                <View
                  testID={`task-card-${task.id}`}
                  style={{
                    backgroundColor: p().surface,
                    borderRadius: 12,
                    borderWidth: 1,
                    borderColor: p().border,
                    padding: 16,
                    gap: 12,
                  }}
                >
                  {/* Card Top Row */}
                  <View
                    style={{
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
                      <Image
                        src={getSyncModeImage(task.mode, store.darkMode())}
                        style={{ width: 64, height: 46 }}
                      />
                      <View style={{ flex: 1, gap: 4 }}>
                        <View
                          style={{
                            flexDirection: "row",
                            alignItems: "center",
                            gap: 8,
                            flexWrap: "wrap",
                          }}
                        >
                          <Text
                            style={{
                              fontSize: 15,
                              fontWeight: "700",
                              color: p().textPrimary,
                            }}
                          >
                            {task.name}
                          </Text>
                          <View
                            style={{
                              paddingHorizontal: 8,
                              paddingVertical: 2,
                              borderRadius: 999,
                              backgroundColor: statusBg(),
                            }}
                          >
                            <Text
                              style={{
                                fontSize: 11,
                                fontWeight: "600",
                                color: statusColor(),
                              }}
                            >
                              {st.label}
                            </Text>
                          </View>
                          <View
                            style={{
                              paddingHorizontal: 8,
                              paddingVertical: 2,
                              borderRadius: 999,
                              backgroundColor: p().surfaceAlt,
                            }}
                          >
                            <Text
                              style={{ fontSize: 11, color: p().textSecondary }}
                            >
                              {formatSyncModeLabel(task.mode)}
                            </Text>
                          </View>
                          {task.openCloud ? (
                            <View
                              style={{
                                paddingHorizontal: 8,
                                paddingVertical: 2,
                                borderRadius: 999,
                                backgroundColor: p().primarySoft,
                              }}
                            >
                              <Text
                                style={{
                                  fontSize: 11,
                                  fontWeight: "600",
                                  color: p().primary,
                                }}
                              >
                                按需同步
                              </Text>
                            </View>
                          ) : null}
                        </View>

                        <Text
                          style={{
                            fontSize: 12,
                            color: p().textSecondary,
                            numberOfLines: 1,
                          }}
                        >
                          {`本地: ${task.pcPath}  ⇄  NAS: /${task.nasPath}`}
                        </Text>
                        <Text style={{ fontSize: 11, color: p().textMuted }}>
                          {`已同步 ${task.syncedItems}/${task.totalItems} 项 · 最近同步: ${formatTimestamp(task.lastSyncAt)}${task.lastError ? ` · 异常: ${task.lastError}` : ""}`}
                        </Text>
                      </View>
                    </View>
                  </View>

                  {/* Action Row */}
                  <View
                    style={{
                      flexDirection: "row",
                      alignItems: "center",
                      justifyContent: "space-between",
                      borderTopWidth: 1,
                      borderTopColor: p().border,
                      paddingTop: 10,
                    }}
                  >
                    <View style={{ flexDirection: "row", gap: 8 }}>
                      <View
                        onPress={() => store.runSyncNow(task.id)}
                        style={{
                          paddingHorizontal: 12,
                          paddingVertical: 6,
                          borderRadius: 6,
                          backgroundColor: p().primary,
                        }}
                      >
                        <Text
                          style={{
                            fontSize: 12,
                            fontWeight: "600",
                            color: "#FFFFFF",
                          }}
                        >
                          立即同步
                        </Text>
                      </View>

                      <View
                        onPress={() =>
                          isPaused
                            ? store.resumeTask(task.id)
                            : store.pauseTask(task.id)
                        }
                        style={{
                          paddingHorizontal: 12,
                          paddingVertical: 6,
                          borderRadius: 6,
                          backgroundColor: p().surfaceAlt,
                          borderWidth: 1,
                          borderColor: p().border,
                        }}
                      >
                        <Text
                          style={{
                            fontSize: 12,
                            fontWeight: "600",
                            color: p().textPrimary,
                          }}
                        >
                          {isPaused ? "继续任务" : "暂停任务"}
                        </Text>
                      </View>

                      <View
                        onPress={() =>
                          store.toggleOpenCloud(task.id, !task.openCloud)
                        }
                        style={{
                          paddingHorizontal: 10,
                          paddingVertical: 6,
                          borderRadius: 6,
                          backgroundColor: p().surfaceAlt,
                          borderWidth: 1,
                          borderColor: p().border,
                        }}
                      >
                        <Text style={{ fontSize: 12, color: p().textSecondary }}>
                          {task.openCloud ? "关闭按需" : "开启按需"}
                        </Text>
                      </View>

                      <View
                        onPress={() => store.openEditTaskWizard(task)}
                        style={{
                          paddingHorizontal: 10,
                          paddingVertical: 6,
                          borderRadius: 6,
                          backgroundColor: p().surfaceAlt,
                          borderWidth: 1,
                          borderColor: p().border,
                        }}
                      >
                        <Text style={{ fontSize: 12, color: p().textSecondary }}>
                          任务设置
                        </Text>
                      </View>
                    </View>

                    {confirmDeleteId() === task.id ? (
                      <View style={{ flexDirection: "row", gap: 6 }}>
                        <View
                          onPress={() => {
                            store.deleteTask(task.id);
                            confirmDeleteId.set(null);
                          }}
                          style={{
                            paddingHorizontal: 10,
                            paddingVertical: 6,
                            borderRadius: 6,
                            backgroundColor: p().danger,
                          }}
                        >
                          <Text
                            style={{
                              fontSize: 12,
                              fontWeight: "600",
                              color: "#FFFFFF",
                            }}
                          >
                            确认删除
                          </Text>
                        </View>
                        <View
                          onPress={() => confirmDeleteId.set(null)}
                          style={{
                            paddingHorizontal: 10,
                            paddingVertical: 6,
                            borderRadius: 6,
                            backgroundColor: p().surfaceAlt,
                          }}
                        >
                          <Text style={{ fontSize: 12, color: p().textSecondary }}>
                            取消
                          </Text>
                        </View>
                      </View>
                    ) : (
                      <View
                        onPress={() => confirmDeleteId.set(task.id)}
                        style={{
                          paddingHorizontal: 10,
                          paddingVertical: 6,
                          borderRadius: 6,
                          backgroundColor: p().dangerSoft,
                        }}
                      >
                        <Text
                          style={{
                            fontSize: 12,
                            fontWeight: "600",
                            color: p().danger,
                          }}
                        >
                          删除任务
                        </Text>
                      </View>
                    )}
                  </View>
                </View>
              );
            })}
            </View>
          )}
        </Scroll>
      )}
    </View>
  );
}
