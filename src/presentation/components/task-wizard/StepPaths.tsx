import { Text, View, type Accessor } from "nsh";
import { formatNasDisplayPath } from "../../assets";
import { t } from "../../i18n";
import { getPalette } from "../../theme";

export interface StepPathsProps {
  darkMode: Accessor<boolean>;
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
  const p = () => getPalette(props.darkMode());

  return (
    <View
      testID="wizard-step-paths"
      style={{
        flex: 1,
        paddingHorizontal: 22,
        paddingTop: 26,
        paddingBottom: 18,
        justifyContent: "space-between",
      }}
    >
      <View style={{ gap: 18 }}>
        <View style={{ flexDirection: "row", alignItems: "center", gap: 16 }}>
          <Text
            style={{
              width: 100,
              fontSize: 13,
              fontWeight: "600",
              color: p().textPrimary,
            }}
          >
            {t("wizard.pcPathLabel")}
          </Text>
          <View
            testID="wizard-pick-pc-path"
            onPress={props.onPickPcPath}
            style={{
              flex: 1,
              height: 40,
              paddingHorizontal: 12,
              borderRadius: 6,
              borderWidth: 1,
              borderColor: p().borderStrong,
              backgroundColor: p().surfaceAlt,
              flexDirection: "row",
              alignItems: "center",
              justifyContent: "space-between",
              gap: 8,
            }}
          >
            <Text
              style={{
                flex: 1,
                fontSize: 13,
                color: props.pcPath() ? p().textPrimary : p().textMuted,
                numberOfLines: 1,
              }}
            >
              {props.pcPath() || t("wizard.pcPathPlaceholder")}
            </Text>
            <Text style={{ fontSize: 15, color: p().textMuted }}>📁</Text>
          </View>
        </View>

        <View style={{ flexDirection: "row", alignItems: "center", gap: 16 }}>
          <Text
            style={{
              width: 100,
              fontSize: 13,
              fontWeight: "600",
              color: p().textPrimary,
            }}
          >
            {t("wizard.nasPathLabel")}
          </Text>
          <View
            testID="wizard-pick-nas-path"
            onPress={props.onOpenNasPicker}
            style={{
              flex: 1,
              height: 40,
              paddingHorizontal: 12,
              borderRadius: 6,
              borderWidth: 1,
              borderColor: p().borderStrong,
              backgroundColor: p().surfaceAlt,
              flexDirection: "row",
              alignItems: "center",
              justifyContent: "space-between",
              gap: 8,
            }}
          >
            <Text
              style={{
                flex: 1,
                fontSize: 13,
                color: props.nasPath() ? p().textPrimary : p().textMuted,
                numberOfLines: 1,
              }}
            >
              {props.nasPath()
                ? formatNasDisplayPath(props.nasPath())
                : t("wizard.nasPathPlaceholder")}
            </Text>
            <Text style={{ fontSize: 15, color: p().textMuted }}>📁</Text>
          </View>
        </View>
      </View>

      <View
        style={{
          flexDirection: "row",
          alignItems: "center",
          justifyContent: "space-between",
          paddingTop: 12,
        }}
      >
        <View style={{ flexDirection: "row", gap: 10 }}>
          <View
            testID="wizard-step3-prev"
            onPress={props.onPrev}
            style={{
              minWidth: 84,
              height: 36,
              borderRadius: 6,
              borderWidth: 1,
              borderColor: p().borderStrong,
              alignItems: "center",
              justifyContent: "center",
            }}
          >
            <Text style={{ fontSize: 13, color: p().textPrimary }}>
              {t("common.prevStep")}
            </Text>
          </View>
          <View
            testID="wizard-open-filter-btn"
            onPress={props.onOpenFilter}
            style={{
              minWidth: 84,
              height: 36,
              paddingHorizontal: 14,
              borderRadius: 6,
              borderWidth: 1,
              borderColor: p().borderStrong,
              alignItems: "center",
              justifyContent: "center",
            }}
          >
            <Text style={{ fontSize: 13, color: p().textPrimary }}>
              {t("wizard.filterRulesBtn")}
            </Text>
          </View>
        </View>

        <View style={{ flexDirection: "row", gap: 10 }}>
          <View
            onPress={props.onCancel}
            style={{
              minWidth: 84,
              height: 36,
              borderRadius: 6,
              borderWidth: 1,
              borderColor: p().borderStrong,
              alignItems: "center",
              justifyContent: "center",
            }}
          >
            <Text style={{ fontSize: 13, color: p().textPrimary }}>
              {t("common.cancel")}
            </Text>
          </View>
          <View
            testID="wizard-submit-btn"
            onPress={props.onSubmit}
            style={{
              minWidth: 84,
              height: 36,
              borderRadius: 6,
              backgroundColor: props.canSubmit() ? p().primary : p().surfaceAlt,
              alignItems: "center",
              justifyContent: "center",
            }}
          >
            <Text
              style={{
                fontSize: 13,
                fontWeight: "600",
                color: props.canSubmit() ? "#FFFFFF" : p().textMuted,
              }}
            >
              {props.isEditing ? t("common.save") : t("common.create")}
            </Text>
          </View>
        </View>
      </View>
    </View>
  );
}
