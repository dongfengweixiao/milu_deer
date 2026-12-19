import { ErrorBoundary, Text, View, type JSX } from "nsh";
import { Icon } from "nsh-icon";
import { TriangleAlert } from "nsh-icon-lucide";
import { Button } from "nsh-longbridge";
import { t } from "../presentation/i18n";

export interface AppErrorBoundaryProps {
  children: () => JSX.Element;
}

export function AppErrorBoundary(props: AppErrorBoundaryProps) {
  return (
    <ErrorBoundary
      fallback={(error, reset) => (
        <View
          testID="app-error-boundary-fallback"
          class="flex-1 items-center justify-center p-6 bg-background"
        >
          <View class="w-96 items-center gap-3 rounded-lg border border-border bg-card p-6">
            <View class="w-10 h-10 rounded-lg bg-destructive/10 items-center justify-center">
              <Icon icon={TriangleAlert} size={20} class="text-destructive" />
            </View>
            <Text class="text-base font-semibold text-foreground">
              {t("errorBoundary.title")}
            </Text>
            <Text class="text-xs text-muted-foreground text-center">
              {error instanceof Error && error.message
                ? error.message
                : t("errorBoundary.desc")}
            </Text>
            <Button variant="outline" size="sm" onPress={reset}>
              {t("errorBoundary.retry")}
            </Button>
          </View>
        </View>
      )}
    >
      <View class="flex-1">{props.children()}</View>
    </ErrorBoundary>
  );
}
