import { Text, View, type Accessor } from "nsh";
import { Icon } from "nsh-icon";
import { Folder, SlidersHorizontal } from "nsh-icon-lucide";
import { Button } from "nsh-longbridge";
import { formatNasDisplayPath } from "../../assets";
import { t } from "../../i18n";

export interface StepPathsProps {
  isEditing: boolean;
  pcPath: Accessor<string>;
  nasPath: Accessor<string>;
  canSubmit: Accessor<boolean>;
  onPickPcPath: () => void;
  onOpenNasPicker: () => void;
  onPrev: () => void;
  onOpenFilter: () => void;
  onCancel: () => void;
  onSubmit: () => void;
}

export function StepPaths(props: StepPathsProps) {
  return (
    <View
      testID="wizard-step-paths"
      class="flex-1 px-5 pt-6 pb-4 justify-between"
    >
      <View class="gap-4">
        <View class="flex-row items-center gap-4">
          <Text class="w-28 text-sm font-semibold text-foreground">
            {t("wizard.pcPathLabel")}
          </Text>
          <Button
            testID="wizard-pick-pc-path"
            variant="outline"
            size="lg"
            onPress={props.onPickPcPath}
            class="flex-1 justify-between px-3 bg-muted"
          >
            <Text
              class={
                props.pcPath()
                  ? "flex-1 text-sm text-foreground truncate"
                  : "flex-1 text-sm text-muted-foreground truncate"
              }
            >
              {props.pcPath() || t("wizard.pcPathPlaceholder")}
            </Text>
            <Icon icon={Folder} size={16} class="text-muted-foreground" />
          </Button>
        </View>

        <View class="flex-row items-center gap-4">
          <Text class="w-28 text-sm font-semibold text-foreground">
            {t("wizard.nasPathLabel")}
          </Text>
          <Button
            testID="wizard-pick-nas-path"
            variant="outline"
            size="lg"
            onPress={props.onOpenNasPicker}
            class="flex-1 justify-between px-3 bg-muted"
          >
            <Text
              class={
                props.nasPath()
                  ? "flex-1 text-sm text-foreground truncate"
                  : "flex-1 text-sm text-muted-foreground truncate"
              }
            >
              {props.nasPath()
                ? formatNasDisplayPath(props.nasPath())
                : t("wizard.nasPathPlaceholder")}
            </Text>
            <Icon icon={Folder} size={16} class="text-muted-foreground" />
          </Button>
        </View>
      </View>

      <View class="flex-row items-center justify-between pt-3">
        <View class="flex-row gap-2.5">
          <Button
            testID="wizard-step3-prev"
            variant="outline"
            size="md"
            onPress={props.onPrev}
          >
            {t("common.prevStep")}
          </Button>
          <Button
            testID="wizard-open-filter-btn"
            variant="outline"
            size="md"
            onPress={props.onOpenFilter}
            class="gap-1.5"
          >
            <Icon icon={SlidersHorizontal} size={14} class="text-foreground" />
            <Text class="text-sm text-foreground">
              {t("wizard.filterRulesBtn")}
            </Text>
          </Button>
        </View>

        <View class="flex-row gap-2.5">
          <Button variant="outline" size="md" onPress={props.onCancel}>
            {t("common.cancel")}
          </Button>
          <Button
            testID="wizard-submit-btn"
            variant="default"
            size="md"
            disabled={!props.canSubmit()}
            onPress={props.onSubmit}
          >
            {props.isEditing ? t("common.save") : t("common.create")}
          </Button>
        </View>
      </View>
    </View>
  );
}
