import { Text, View, type Accessor } from "nsh";
import {
  Field,
  FieldContent,
  FieldDescription,
  FieldLabel,
  Separator,
  Switch,
} from "nsh-longbridge";

export interface SettingSwitchRowProps {
  testID: string;
  label: Accessor<string>;
  desc: Accessor<string>;
  value: Accessor<boolean>;
  showDivider: boolean;
  onChange: (checked: boolean) => void;
}

export function SettingSwitchRow(props: SettingSwitchRowProps) {
  return (
    <View class="gap-3">
      <Field orientation="horizontal" class="items-center justify-between">
        <FieldContent class="flex-1 gap-0.5">
          <FieldLabel>
            <Text class="text-sm font-semibold text-foreground">
              {props.label()}
            </Text>
          </FieldLabel>
          <FieldDescription>{props.desc()}</FieldDescription>
        </FieldContent>
        <Switch
          testID={props.testID}
          checked={props.value()}
          accessibilityLabel={props.label()}
          onChange={({ checked }) => props.onChange(checked)}
        />
      </Field>
      {props.showDivider ? <Separator /> : null}
    </View>
  );
}
