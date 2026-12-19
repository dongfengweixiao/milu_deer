import { Text, View, type Accessor } from "nsh";
import { Switch } from "nsh/base";
import { getPalette } from "../../theme";

export interface SettingSwitchRowProps {
  testID: string;
  label: Accessor<string>;
  desc: Accessor<string>;
  value: Accessor<boolean>;
  darkMode: Accessor<boolean>;
  showDivider: boolean;
  onChange: (checked: boolean) => void;
}

export function SettingSwitchRow(props: SettingSwitchRowProps) {
  const p = () => getPalette(props.darkMode());

  return (
    <View
      style={{
        flexDirection: "row",
        alignItems: "center",
        justifyContent: "space-between",
        paddingVertical: 6,
        borderBottomWidth: props.showDivider ? 1 : 0,
        borderBottomColor: p().border,
      }}
    >
      <View style={{ gap: 2 }}>
        <Text
          style={{
            fontSize: 13,
            fontWeight: "600",
            color: p().textPrimary,
          }}
        >
          {props.label()}
        </Text>
        <Text style={{ fontSize: 11, color: p().textMuted }}>
          {props.desc()}
        </Text>
      </View>
      <Switch
        testID={props.testID}
        checked={props.value()}
        accessibilityLabel={props.label()}
        hitSlop={6}
        onChange={(e) => props.onChange(e.checked)}
        style={{ cursor: "pointer" }}
        trackStyle={{
          width: 40,
          height: 22,
          borderRadius: 11,
          padding: 2,
          flexDirection: "row",
          alignItems: "center",
          backgroundColor: props.value() ? p().primary : p().borderStrong,
          transitionProperty: "background-color",
          transitionDuration: 150,
        }}
        thumbStyle={{
          width: 18,
          height: 18,
          borderRadius: 9,
          backgroundColor: "#FFFFFF",
          boxShadow: [{ x: 0, y: 1, blur: 2, color: "rgba(0, 0, 0, 0.22)" }],
          transform: [{ translateX: props.value() ? 18 : 0 }],
          transitionProperty: "transform",
          transitionDuration: 150,
        }}
      />
    </View>
  );
}
