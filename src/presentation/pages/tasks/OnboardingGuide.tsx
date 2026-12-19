import { Image, openUrl, signal, Text, View } from "nsh";
import { ASSETS } from "../../assets";
import { t } from "../../i18n";
import type { SyncStore } from "../../state/createSyncStore";
import { getPalette } from "../../theme";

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

export interface OnboardingGuideProps {
  store: SyncStore;
}

export function OnboardingGuide(props: OnboardingGuideProps) {
  const { store } = props;
  const p = () => getPalette(store.darkMode());
  const guideStep = signal<number>(0);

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

  return (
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
  );
}
