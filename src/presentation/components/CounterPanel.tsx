import { Text, View, type Accessor } from "nsh";
import { Badge } from "milu-deer-native";

export interface CounterPanelProps {
  statusText: Accessor<string>;
  onIncrement: () => void;
  onReset: () => void;
}

/**
 * Pure presentational component for displaying counter state and actions.
 */
export function CounterPanel(props: CounterPanelProps) {
  return (
    <View style={{ alignItems: "center", gap: 16 }}>
      <Text class="text-foreground" style={{ fontSize: 22 }}>
        {props.statusText()}
      </Text>
      <View style={{ flexDirection: "row", gap: 12 }}>
        <Badge label="Press me" onPress={props.onIncrement} />
        <Badge label="Reset" onPress={props.onReset} />
      </View>
    </View>
  );
}
