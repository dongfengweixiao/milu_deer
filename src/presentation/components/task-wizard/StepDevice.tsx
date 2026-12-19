import { Text, View, type Accessor } from "nsh";
import {
  Avatar,
  Button,
  RadioGroup,
  RadioGroupItem,
  ScrollArea,
} from "nsh-longbridge";
import type { NasAccountDto } from "../../../adapters/syncGateway";
import { t } from "../../i18n";

export interface StepDeviceProps {
  accounts: Accessor<NasAccountDto[]>;
  selectedAccountId: Accessor<number>;
  onSelectAccount: (accountId: number) => void;
  onAddNas: () => void;
  onCancel: () => void;
  onNext: () => void;
}

export function StepDevice(props: StepDeviceProps) {
  return (
    <View class="flex-1 px-5 pt-5 pb-4 justify-between">
      <View class="flex-1 gap-3.5">
        <Text class="text-sm font-bold text-foreground">
          {t("wizard.connectedNas")}
        </Text>
        <ScrollArea class="flex-1">
          <RadioGroup
            value={String(props.selectedAccountId())}
            accessibilityLabel={t("wizard.connectedNas")}
            onChange={({ value }) => {
              const parsed = Number.parseInt(value, 10);
              if (!Number.isNaN(parsed)) {
                props.onSelectAccount(parsed);
              }
            }}
            class="gap-2"
          >
            {props.accounts().map((acc) => {
              const selected = () => props.selectedAccountId() === acc.id;
              const initial = (acc.username || acc.nasName || "N")
                .slice(0, 1)
                .toUpperCase();
              return (
                <View
                  class={
                    selected()
                      ? "px-3 py-2.5 rounded-md bg-muted border border-primary/40"
                      : "px-3 py-2.5 rounded-md border border-transparent"
                  }
                >
                  <RadioGroupItem
                    value={String(acc.id)}
                    accessibilityLabel={`${acc.username} ${acc.host}:${acc.port}`}
                    class="items-center gap-3"
                  >
                    <View class="flex-row items-center gap-3 flex-1">
                      <Avatar
                        size="sm"
                        fallback={
                          <Text class="text-xs font-semibold text-foreground">
                            {initial}
                          </Text>
                        }
                      />
                      <View class="flex-1 gap-0.5">
                        <Text class="text-sm font-semibold text-foreground truncate">
                          {acc.username}
                        </Text>
                        <Text class="text-xs text-muted-foreground truncate">
                          {`${acc.host}:${acc.port}`}
                        </Text>
                      </View>
                    </View>
                  </RadioGroupItem>
                </View>
              );
            })}
          </RadioGroup>
        </ScrollArea>
      </View>

      <View class="flex-row items-center justify-between pt-3">
        <Button
          testID="wizard-add-nas-btn"
          variant="outline"
          size="md"
          icon="plus"
          onPress={props.onAddNas}
        >
          {t("wizard.connectNasBtn")}
        </Button>

        <View class="flex-row gap-2.5">
          <Button variant="outline" size="md" onPress={props.onCancel}>
            {t("common.cancel")}
          </Button>
          <Button
            testID="wizard-step1-next"
            variant="default"
            size="md"
            disabled={props.selectedAccountId() <= 0}
            onPress={props.onNext}
          >
            {t("common.nextStep")}
          </Button>
        </View>
      </View>
    </View>
  );
}
