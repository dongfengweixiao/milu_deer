import { Text, View, type Accessor } from "nsh";
import { Icon } from "nsh-icon";
import { Info, X } from "nsh-icon-lucide";
import {
  Alert,
  AlertDescription,
  Button,
  Input,
} from "nsh-longbridge";
import { t } from "../../i18n";

export interface ConnectAddressViewProps {
  address: Accessor<string>;
  preferHttps: Accessor<boolean>;
  showLinkTips: Accessor<boolean>;
  connectError: Accessor<string | null>;
  probing: Accessor<boolean>;
  canProceed: Accessor<boolean>;
  hasEnvPrefill: Accessor<boolean>;
  onAddressChange: (raw: string) => void;
  onToggleHttps: () => void;
  onToggleLinkTips: () => void;
  onFillEnv: () => void;
  onOpenDiscover: () => void;
  onConnect: () => void;
  onClose: () => void;
}

export function ConnectAddressView(props: ConnectAddressViewProps) {
  return (
    <View
      testID="connect-server-card"
      class="w-[440px] bg-card overflow-hidden"
    >
      {/* Centered Header with Close X */}
      <View class="h-12 px-4 border-b border-border flex-row items-center justify-between">
        <View class="w-7" />
        <Text class="text-sm font-bold text-foreground">
          {t("connect.title")}
        </Text>
        <Button
          testID="close-connect-modal"
          variant="ghost"
          size="xs"
          iconOnly
          accessibilityLabel={t("common.cancel")}
          onPress={props.onClose}
        >
          <Icon icon={X} size={15} class="text-muted-foreground" />
        </Button>
      </View>

      {/* Body */}
      <View class="p-5 gap-3.5">
        <Input
          cleanable
          inputTestID="input-nas-address"
          size="lg"
          value={props.address()}
          placeholder={t("connect.addressPlaceholder")}
          accessibilityLabel={t("connect.addressPlaceholder")}
          onChange={({ value }) => props.onAddressChange(value)}
        />

        <View class="flex-row items-center justify-between">
          <View class="flex-row items-center gap-1.5">
            <Button
              testID="btn-toggle-https"
              variant="ghost"
              size="xs"
              class="px-1.5"
              onPress={props.onToggleHttps}
            >
              <Text class="text-xs text-muted-foreground">
                {props.preferHttps()
                  ? t("connect.httpsOn")
                  : t("connect.httpsOff")}
              </Text>
            </Button>
            <Button
              testID="btn-toggle-link-tips"
              variant="ghost"
              size="xs"
              iconOnly
              accessibilityLabel={t("connect.linkTipsTitle")}
              onPress={props.onToggleLinkTips}
            >
              <Icon icon={Info} size={14} class="text-muted-foreground" />
            </Button>
          </View>

          {props.hasEnvPrefill() ? (
            <Button
              testID="btn-fill-env-address"
              variant="link"
              size="xs"
              class="px-0"
              onPress={props.onFillEnv}
            >
              {t("connect.fillTestAddress")}
            </Button>
          ) : null}
        </View>

        {props.showLinkTips() ? (
          <View
            testID="link-tips-box"
            class="p-3 rounded-md bg-muted border border-border gap-1"
          >
            <Text class="text-xs font-semibold text-foreground">
              {t("connect.linkTipsTitle")}
            </Text>
            <Text class="text-[11px] text-muted-foreground">
              {t("connect.linkTipsIp")}
            </Text>
            <Text class="text-[11px] text-muted-foreground">
              {t("connect.linkTipsDomain")}
            </Text>
            <Text class="text-[11px] text-muted-foreground">
              {t("connect.linkTipsFnId")}
            </Text>
          </View>
        ) : null}

        {props.connectError() ? (
          <Alert testID="connect-error-banner" variant="destructive">
            <AlertDescription>{props.connectError() ?? ""}</AlertDescription>
          </Alert>
        ) : null}

        <View class="mt-2 flex-row items-center justify-between">
          <Button
            testID="btn-open-discover-modal"
            variant="link"
            size="sm"
            class="px-0"
            onPress={props.onOpenDiscover}
          >
            {t("connect.discoverLan")}
          </Button>

          <Button
            testID="btn-next-to-login"
            variant="default"
            size="md"
            loading={props.probing()}
            disabled={!props.canProceed()}
            onPress={props.onConnect}
            class="min-w-28"
          >
            {props.probing() ? t("connect.connecting") : t("connect.connectBtn")}
          </Button>
        </View>
      </View>
    </View>
  );
}
