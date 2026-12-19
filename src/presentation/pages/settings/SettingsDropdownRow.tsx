import {
  Overlay,
  signal,
  Text,
  View,
  type Accessor,
  type ViewRef,
} from "nsh";
import { getPalette } from "../../theme";

export interface DropdownOption<T extends string | number> {
  readonly getLabel: () => string;
  readonly value: T;
}

export interface SettingsCheckboxIndicatorProps {
  checked: Accessor<boolean>;
  darkMode: Accessor<boolean>;
}

export function SettingsCheckboxIndicator(
  props: SettingsCheckboxIndicatorProps,
) {
  const p = () => getPalette(props.darkMode());
  return (
    <View
      style={{
        width: 16,
        height: 16,
        borderRadius: 4,
        borderWidth: 1.5,
        borderColor: props.checked() ? p().primary : p().borderStrong,
        backgroundColor: props.checked() ? p().primary : p().surface,
        alignItems: "center",
        justifyContent: "center",
      }}
    >
      {props.checked() ? (
        <Text style={{ fontSize: 10, fontWeight: "700", color: "#FFFFFF" }}>
          ✓
        </Text>
      ) : null}
    </View>
  );
}

export interface SettingsDropdownTriggerProps<T extends string | number> {
  selectTestID: string;
  menuTestID: string;
  optionTestIDPrefix: string;
  width: number;
  height: number;
  align: "start" | "end";
  darkMode: Accessor<boolean>;
  enabled?: Accessor<boolean>;
  open: Accessor<boolean>;
  displayText: Accessor<string>;
  selectedValue: Accessor<T>;
  options: readonly DropdownOption<T>[];
  onToggle: () => void;
  onClose: () => void;
  onSelect: (value: T) => void;
}

export function SettingsDropdownTrigger<T extends string | number>(
  props: SettingsDropdownTriggerProps<T>,
) {
  const p = () => getPalette(props.darkMode());
  const anchorRef = signal<ViewRef | null>(null);
  const isEnabled = () => (props.enabled ? props.enabled() : true);

  return (
    <View>
      <View
        ref={(node) => {
          anchorRef.set(node);
        }}
        testID={props.selectTestID}
        onPress={() => {
          if (!isEnabled()) return;
          props.onToggle();
        }}
        style={{
          width: props.width,
          height: props.height,
          borderRadius: 6,
          borderWidth: 1,
          borderColor: isEnabled()
            ? props.open()
              ? p().primary
              : p().borderStrong
            : p().border,
          backgroundColor: isEnabled() ? p().surface : p().surfaceAlt,
          paddingHorizontal: 10,
          flexDirection: "row",
          alignItems: "center",
          justifyContent: "space-between",
        }}
      >
        <Text
          style={{
            fontSize: 13,
            color: isEnabled() ? p().textPrimary : p().textMuted,
          }}
        >
          {props.displayText()}
        </Text>
        <Text style={{ fontSize: 12, color: p().textMuted }}>
          {props.open() ? "▴" : "▾"}
        </Text>
      </View>

      <If when={props.open() && isEnabled()}>
        <Overlay
          anchor={anchorRef()}
          placement="bottom"
          align={props.align}
          offset={4}
          margin={8}
          onPressOutside={props.onClose}
          onCancel={props.onClose}
        >
          <View
            testID={props.menuTestID}
            style={{
              width: props.width,
              borderRadius: 6,
              borderWidth: 1,
              borderColor: p().borderStrong,
              backgroundColor: p().surface,
              paddingVertical: 4,
              boxShadow: [
                { x: 0, y: 8, blur: 20, color: "rgba(0, 0, 0, 0.24)" },
              ],
            }}
          >
            {props.options.map((opt) => {
              const selected = props.selectedValue() === opt.value;
              return (
                <View
                  testID={`${props.optionTestIDPrefix}${opt.value}`}
                  onPress={() => {
                    props.onSelect(opt.value);
                    props.onClose();
                  }}
                  style={{
                    paddingHorizontal: 12,
                    paddingVertical: 7,
                    backgroundColor: selected ? p().primarySoft : "transparent",
                    flexDirection: "row",
                    alignItems: "center",
                    justifyContent: "space-between",
                  }}
                >
                  <Text
                    style={{
                      fontSize: 13,
                      fontWeight: selected ? "600" : "400",
                      color: selected ? p().primary : p().textPrimary,
                    }}
                  >
                    {opt.getLabel()}
                  </Text>
                  {selected ? (
                    <Text
                      style={{
                        fontSize: 12,
                        fontWeight: "700",
                        color: p().primary,
                      }}
                    >
                      ✓
                    </Text>
                  ) : null}
                </View>
              );
            })}
          </View>
        </Overlay>
      </If>
    </View>
  );
}
