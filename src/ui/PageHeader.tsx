import { Text, View, type JSX } from "nsh";

export interface PageHeaderProps {
  title: string;
  subtitle?: string;
  actions?: JSX.Element;
  testID?: string;
}

export function PageHeader(props: PageHeaderProps) {
  return (
    <View
      testID={props.testID}
      class="flex-row items-center justify-between gap-3"
    >
      <View class="gap-0.5 flex-1">
        <Text
          role="header"
          class="text-lg font-semibold text-foreground truncate"
        >
          {props.title}
        </Text>
        {props.subtitle ? (
          <Text class="text-xs text-muted-foreground truncate">
            {props.subtitle}
          </Text>
        ) : null}
      </View>
      {props.actions ? (
        <View class="flex-row items-center gap-2">{props.actions}</View>
      ) : null}
    </View>
  );
}
