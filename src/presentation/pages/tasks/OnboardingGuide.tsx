import { Image, openUrl, signal, Text, View } from "nsh";
import { Icon } from "nsh-icon";
import { ExternalLink } from "nsh-icon-lucide";
import { Button, Stepper, StepperItem } from "nsh-longbridge";
import { ASSETS } from "../../assets";
import { t } from "../../i18n";
import type { SyncStore } from "../../state/createSyncStore";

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
      class="flex-1 items-center justify-center px-10 pb-6"
    >
      <View class="w-[616px] gap-4">
        <Stepper
          step={guideStep() + 1}
          selectable
          onChange={({ step }) => guideStep.set(Math.max(0, step - 1))}
          accessibilityLabel={t("tasks.title")}
        >
          <StepperItem step={1}>{t("tasks.guide.step1Title")}</StepperItem>
          <StepperItem step={2}>{t("tasks.guide.step2Title")}</StepperItem>
          <StepperItem step={3}>{t("tasks.guide.step3Title")}</StepperItem>
        </Stepper>

        <View
          testID={`guide-card-step-${guideStep() + 1}`}
          class="w-[616px] h-[264px] rounded-lg border border-border bg-card overflow-hidden"
        >
          <Image src={currentGuideImage()} class="w-[616px] h-[264px]" />

          <View class="absolute top-5 left-5 gap-1">
            <Text class="text-xs font-semibold text-muted-foreground mb-1">
              {GUIDE_STEPS[guideStep()].getTitle()}
            </Text>
            <Text class="text-sm font-bold text-foreground">
              {GUIDE_STEPS[guideStep()].getDesc1()}
            </Text>
            <Text class="text-sm font-bold text-foreground">
              {GUIDE_STEPS[guideStep()].getDesc2()}
            </Text>
          </View>

          <View class="absolute bottom-4 left-5">
            <Text
              testID="guide-step-counter"
              class="text-xs font-semibold text-muted-foreground"
            >
              {`${guideStep() + 1} / ${GUIDE_STEPS.length}`}
            </Text>
          </View>
        </View>

        <View class="flex-row items-center justify-between">
          <Button
            testID="guide-learn-more-btn"
            variant="link"
            size="sm"
            onPress={handleLearnMore}
            class="px-0 gap-1.5"
          >
            <Text class="text-sm font-medium text-primary">
              {t("tasks.guide.learnMore")}
            </Text>
            <Icon icon={ExternalLink} size={13} class="text-primary" />
          </Button>

          <View class="flex-row items-center gap-2.5">
            {guideStep() > 0 ? (
              <Button
                testID="guide-prev-btn"
                variant="outline"
                size="md"
                class="w-36"
                onPress={() => guideStep.set(Math.max(0, guideStep() - 1))}
              >
                {t("common.prevStep")}
              </Button>
            ) : null}

            {guideStep() < GUIDE_STEPS.length - 1 ? (
              <Button
                testID="guide-next-btn"
                variant="default"
                size="md"
                class="w-36"
                onPress={() =>
                  guideStep.set(
                    Math.min(GUIDE_STEPS.length - 1, guideStep() + 1),
                  )
                }
              >
                {t("common.nextStep")}
              </Button>
            ) : (
              <Button
                testID="guide-create-task-btn"
                variant="default"
                size="md"
                icon="plus"
                class="w-40"
                onPress={() => store.openConnectModal()}
              >
                {t("nav.createTask")}
              </Button>
            )}
          </View>
        </View>
      </View>
    </View>
  );
}
