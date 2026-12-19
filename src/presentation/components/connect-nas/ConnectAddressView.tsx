import { Text, View, type Accessor } from "nsh";
import { Input } from "nsh/base";
import { t } from "../../i18n";
import { getPalette } from "../../theme";

export interface ConnectAddressViewProps {
  darkMode: Accessor<boolean>;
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
  const p = () => getPalette(props.darkMode());

  return (
    <View
      testID="connect-server-card"
      style={{
        width: 440,
        backgroundColor: p().surface,
        borderRadius: 10,
        borderWidth: 1,
        borderColor: p().borderStrong,
        overflow: "hidden",
      }}
    >
      {/* Centered Header with Close X */}
      <View
        style={{
          height: 48,
          paddingHorizontal: 16,
          borderBottomWidth: 1,
          borderBottomColor: p().border,
          flexDirection: "row",
          alignItems: "center",
          justifyContent: "space-between",
        }}
      >
        <View style={{ width: 28 }} />
        <Text
          style={{
            fontSize: 15,
            fontWeight: "700",
            color: p().textPrimary,
          }}
        >
          {t("connect.title")}
        </Text>
        <View
          testID="close-connect-modal"
          onPress={props.onClose}
          style={{
            width: 28,
            height: 28,
            borderRadius: 6,
            alignItems: "center",
            justifyContent: "center",
          }}
        >
          <Text style={{ fontSize: 16, color: p().textSecondary }}>×</Text>
        </View>
      </View>

      {/* Body */}
      <View style={{ padding: 20, gap: 14 }}>
        <View
          style={{
            height: 42,
            paddingHorizontal: 12,
            borderRadius: 6,
            borderWidth: 1,
            borderColor: p().borderStrong,
            backgroundColor: p().surfaceAlt,
            flexDirection: "row",
            alignItems: "center",
            gap: 6,
          }}
        >
          <View style={{ flex: 1 }}>
            <Input
              testID="input-nas-address"
              value={props.address()}
              placeholder={t("connect.addressPlaceholder")}
              onChange={(e) => props.onAddressChange(e.value)}
              style={{ fontSize: 13, color: p().textPrimary }}
            />
          </View>
          {props.address().length > 0 ? (
            <View
              testID="btn-clear-address"
              onPress={() => props.onAddressChange("")}
              style={{
                width: 22,
                height: 22,
                borderRadius: 11,
                backgroundColor: p().border,
                alignItems: "center",
                justifyContent: "center",
              }}
            >
              <Text style={{ fontSize: 12, color: p().textSecondary }}>×</Text>
            </View>
          ) : null}
        </View>

        <View
          style={{
            flexDirection: "row",
            alignItems: "center",
            justifyContent: "space-between",
          }}
        >
          <View style={{ flexDirection: "row", alignItems: "center", gap: 6 }}>
            <View testID="btn-toggle-https" onPress={props.onToggleHttps}>
              <Text style={{ fontSize: 12, color: p().textMuted }}>
                {props.preferHttps()
                  ? t("connect.httpsOn")
                  : t("connect.httpsOff")}
              </Text>
            </View>
            <View
              testID="btn-toggle-link-tips"
              onPress={props.onToggleLinkTips}
              style={{
                width: 16,
                height: 16,
                borderRadius: 8,
                borderWidth: 1,
                borderColor: p().textMuted,
                alignItems: "center",
                justifyContent: "center",
              }}
            >
              <Text style={{ fontSize: 10, color: p().textMuted }}>i</Text>
            </View>
          </View>

          {props.hasEnvPrefill() ? (
            <View testID="btn-fill-env-address" onPress={props.onFillEnv}>
              <Text
                style={{
                  fontSize: 11,
                  fontWeight: "600",
                  color: p().primary,
                }}
              >
                {t("connect.fillTestAddress")}
              </Text>
            </View>
          ) : null}
        </View>

        {props.showLinkTips() ? (
          <View
            testID="link-tips-box"
            style={{
              padding: 12,
              borderRadius: 8,
              backgroundColor: p().surfaceAlt,
              borderWidth: 1,
              borderColor: p().border,
              gap: 4,
            }}
          >
            <Text
              style={{
                fontSize: 12,
                fontWeight: "600",
                color: p().textPrimary,
              }}
            >
              {t("connect.linkTipsTitle")}
            </Text>
            <Text style={{ fontSize: 11, color: p().textSecondary }}>
              {t("connect.linkTipsIp")}
            </Text>
            <Text style={{ fontSize: 11, color: p().textSecondary }}>
              {t("connect.linkTipsDomain")}
            </Text>
            <Text style={{ fontSize: 11, color: p().textSecondary }}>
              {t("connect.linkTipsFnId")}
            </Text>
          </View>
        ) : null}

        {props.connectError() ? (
          <View
            testID="connect-error-banner"
            style={{
              paddingHorizontal: 12,
              paddingVertical: 8,
              borderRadius: 6,
              backgroundColor: p().dangerSoft,
              borderWidth: 1,
              borderColor: p().danger,
            }}
          >
            <Text style={{ fontSize: 12, color: p().danger }}>
              {props.connectError() ?? ""}
            </Text>
          </View>
        ) : null}

        <View
          style={{
            marginTop: 8,
            flexDirection: "row",
            alignItems: "center",
            justifyContent: "space-between",
          }}
        >
          <View
            testID="btn-open-discover-modal"
            onPress={props.onOpenDiscover}
            style={{ paddingVertical: 6 }}
          >
            <Text
              style={{
                fontSize: 13,
                fontWeight: "500",
                color: p().primary,
              }}
            >
              {t("connect.discoverLan")}
            </Text>
          </View>

          <View
            testID="btn-next-to-login"
            onPress={props.onConnect}
            style={{
              minWidth: 112,
              paddingHorizontal: 16,
              paddingVertical: 9,
              borderRadius: 6,
              backgroundColor: props.canProceed()
                ? p().primary
                : p().surfaceAlt,
              alignItems: "center",
              justifyContent: "center",
            }}
          >
            <Text
              style={{
                fontSize: 13,
                fontWeight: "600",
                color: props.canProceed() ? "#FFFFFF" : p().textMuted,
              }}
            >
              {props.probing()
                ? t("connect.connecting")
                : t("connect.connectBtn")}
            </Text>
          </View>
        </View>
      </View>
    </View>
  );
}
