import { Image, openUrl, Text, View, type Accessor } from "nsh";
import { Icon } from "nsh-icon";
import { ExternalLink } from "nsh-icon-lucide";
import {
  Button,
  Checkbox,
  Input,
  InputGroup,
  InputGroupAddon,
  RadioGroup,
  RadioGroupItem,
  Separator,
} from "nsh-longbridge";
import type { SyncMode } from "../../../adapters/syncGateway";
import { getSyncModeImage } from "../../assets";
import { t } from "../../i18n";

const ON_DEMAND_HELP_URL =
  "https://help.fnnas.com/articles/v1/sync/on-demand-sync";

const MODE_OPTIONS: readonly {
  mode: SyncMode;
  getTitle: () => string;
  getDesc: () => string;
  getMirrorDesc?: () => string;
}[] = [
  {
    mode: "twoWay",
    getTitle: () => t("mode.twoWay"),
    getDesc: () => t("mode.twoWayDesc"),
  },
  {
    mode: "downloadOnly",
    getTitle: () => t("mode.downloadOnly"),
    getDesc: () => t("mode.downloadOnlyDesc"),
    getMirrorDesc: () => t("mode.downloadMirrorDesc"),
  },
  {
    mode: "uploadOnly",
    getTitle: () => t("mode.uploadOnly"),
    getDesc: () => t("mode.uploadOnlyDesc"),
    getMirrorDesc: () => t("mode.uploadMirrorDesc"),
  },
];

export interface StepRulesProps {
  darkMode: Accessor<boolean>;
  skipDeviceStep: boolean;
  taskName: Accessor<string>;
  mode: Accessor<SyncMode>;
  openCloud: Accessor<boolean>;
  openMirror: Accessor<boolean>;
  onTaskNameChange: (val: string) => void;
  onModeChange: (val: SyncMode) => void;
  onToggleCloud: (checked: boolean) => void;
  onToggleMirror: (checked: boolean) => void;
  onShowToast: (type: "info" | "success" | "error", text: string) => void;
  onPrev: () => void;
  onCancel: () => void;
  onNext: () => void;
}

export function StepRules(props: StepRulesProps) {
  const currentModeDesc = () => {
    const spec =
      MODE_OPTIONS.find((m) => m.mode === props.mode()) ?? MODE_OPTIONS[0];
    if (spec.mode !== "twoWay" && props.openMirror() && spec.getMirrorDesc) {
      return spec.getMirrorDesc();
    }
    return spec.getDesc();
  };

  return (
    <View
      testID="wizard-step-rules"
      class="flex-1 px-5 pt-5 pb-4 justify-between"
    >
      <View class="gap-4">
        {/* Task Name Row */}
        <View class="flex-row items-center gap-3.5">
          <Text class="w-24 text-sm font-semibold text-foreground">
            {t("wizard.taskNameLabel")}
          </Text>
          <InputGroup size="md" class="flex-1">
            <Input
              testID="wizard-task-name-input"
              value={props.taskName()}
              maxLength={32}
              placeholder={t("wizard.taskNamePlaceholder")}
              accessibilityLabel={t("wizard.taskNameLabel")}
              onChange={({ value }) =>
                props.onTaskNameChange(value.slice(0, 32))
              }
            />
            <InputGroupAddon align="inlineEnd">
              <Text
                testID="wizard-task-name-counter"
                class="text-xs text-muted-foreground"
              >
                {`${props.taskName().length} / 32`}
              </Text>
            </InputGroupAddon>
          </InputGroup>
        </View>

        {/* Sync Mode Selector */}
        <View class="flex-row items-start gap-3.5">
          <Text class="w-24 text-sm font-semibold text-foreground pt-1.5">
            {t("wizard.syncModeLabel")}
          </Text>
          <View class="flex-1 gap-3">
            <RadioGroup
              value={props.mode()}
              accessibilityLabel={t("wizard.syncModeLabel")}
              onChange={({ value }) => props.onModeChange(value as SyncMode)}
              class="flex-row gap-3"
            >
              {MODE_OPTIONS.map((opt) => {
                const active = () => props.mode() === opt.mode;
                return (
                  <View
                    testID={`wizard-mode-${opt.mode}`}
                    onPress={() => props.onModeChange(opt.mode)}
                    class={
                      active()
                        ? "flex-1 h-[156px] rounded-lg border border-primary bg-card p-3 justify-between"
                        : "flex-1 h-[156px] rounded-lg border border-border bg-card p-3 justify-between"
                    }
                  >
                    <View class="flex-row items-center justify-between">
                      <Text class="text-sm font-bold text-foreground">
                        {opt.getTitle()}
                      </Text>
                      <RadioGroupItem
                        value={opt.mode}
                        accessibilityLabel={opt.getTitle()}
                      />
                    </View>

                    <View class="items-center justify-center pb-1">
                      <Image
                        src={getSyncModeImage(
                          opt.mode,
                          props.darkMode(),
                          active(),
                        )}
                        class="w-[108px] h-[78px]"
                      />
                    </View>
                  </View>
                );
              })}
            </RadioGroup>

            <Text
              testID="wizard-mode-desc"
              class="text-xs text-muted-foreground"
            >
              {currentModeDesc()}
            </Text>

            <Separator />

            {props.mode() === "twoWay" ? (
              <View class="flex-row items-center gap-2.5">
                <Checkbox
                  testID="wizard-open-cloud-checkbox"
                  checked={props.openCloud()}
                  onChange={({ checked }) => props.onToggleCloud(checked)}
                >
                  {t("wizard.onDemandSync")}
                </Checkbox>

                <Button
                  testID="wizard-on-demand-help-btn"
                  variant="link"
                  size="xs"
                  class="px-0 gap-1"
                  onPress={() => {
                    void openUrl(ON_DEMAND_HELP_URL).catch(() => {
                      props.onShowToast(
                        "info",
                        t("common.openInBrowser", {
                          url: ON_DEMAND_HELP_URL,
                        }),
                      );
                    });
                  }}
                >
                  <Text class="text-xs text-primary">
                    {t("wizard.moreInfo")}
                  </Text>
                  <Icon icon={ExternalLink} size={12} class="text-primary" />
                </Button>
              </View>
            ) : (
              <Checkbox
                testID="wizard-open-mirror-checkbox"
                checked={props.openMirror()}
                onChange={({ checked }) => props.onToggleMirror(checked)}
              >
                {t("wizard.mirrorSync")}
              </Checkbox>
            )}
          </View>
        </View>
      </View>

      <View class="flex-row items-center justify-between pt-3">
        {!props.skipDeviceStep ? (
          <Button
            testID="wizard-step2-prev"
            variant="outline"
            size="md"
            onPress={props.onPrev}
          >
            {t("common.prevStep")}
          </Button>
        ) : (
          <View />
        )}

        <View class="flex-row gap-2.5">
          <Button variant="outline" size="md" onPress={props.onCancel}>
            {t("common.cancel")}
          </Button>
          <Button
            testID="wizard-step2-next"
            variant="default"
            size="md"
            onPress={props.onNext}
          >
            {t("common.nextStep")}
          </Button>
        </View>
      </View>
    </View>
  );
}
