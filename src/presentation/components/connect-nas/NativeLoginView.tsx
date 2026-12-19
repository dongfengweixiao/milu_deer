import { Image, Text, View, type Accessor } from "nsh";
import { Input } from "nsh/base";
import { ASSETS } from "../../assets";
import { t } from "../../i18n";
import { getPalette } from "../../theme";

export interface NativeLoginViewProps {
  darkMode: Accessor<boolean>;
  isReloginMode: boolean;
  hostName: Accessor<string>;
  endpoint: Accessor<string>;
  useHttps: Accessor<boolean>;
  edition: Accessor<string>;
  username: Accessor<string>;
  password: Accessor<string>;
  showPassword: Accessor<boolean>;
  rememberPassword: Accessor<boolean>;
  loginError: Accessor<string | null>;
  busy: Accessor<boolean>;
  canSubmit: Accessor<boolean>;
  hasEnvPrefill: Accessor<boolean>;
  onBack: () => void;
  onClose: () => void;
  onUsernameChange: (val: string) => void;
  onPasswordChange: (val: string) => void;
  onToggleShowPassword: () => void;
  onToggleRememberPassword: () => void;
  onFillEnv: () => void;
  onSubmit: () => void;
}

export function NativeLoginView(props: NativeLoginViewProps) {
  const p = () => getPalette(props.darkMode());

  return (
    <View
      testID="native-login-card"
      style={{
        width: 440,
        backgroundColor: p().surface,
        borderRadius: 10,
        borderWidth: 1,
        borderColor: p().borderStrong,
        overflow: "hidden",
      }}
    >
      {/* Header with Back Arrow (hidden during locked re-login) + Title + Close X */}
      <View
        style={{
          height: 48,
          paddingHorizontal: 14,
          borderBottomWidth: 1,
          borderBottomColor: p().border,
          flexDirection: "row",
          alignItems: "center",
          justifyContent: "space-between",
        }}
      >
        {props.isReloginMode ? (
          <View style={{ width: 28 }} />
        ) : (
          <View
            testID="btn-login-back"
            onPress={props.onBack}
            style={{
              width: 28,
              height: 28,
              borderRadius: 6,
              alignItems: "center",
              justifyContent: "center",
            }}
          >
            <Text style={{ fontSize: 16, color: p().textSecondary }}>←</Text>
          </View>
        )}
        <Text
          testID="login-modal-title"
          style={{
            fontSize: 15,
            fontWeight: "700",
            color: p().textPrimary,
          }}
        >
          {props.isReloginMode
            ? t("connect.reloginTitle")
            : t("connect.loginTitle")}
        </Text>
        <View
          testID="close-login-modal"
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

      <View style={{ padding: 20, gap: 14 }}>
        {/* Target NAS Server Banner */}
        <View
          style={{
            flexDirection: "row",
            alignItems: "center",
            justifyContent: "space-between",
            padding: 12,
            borderRadius: 8,
            backgroundColor: p().surfaceAlt,
            borderWidth: 1,
            borderColor: p().border,
            gap: 10,
          }}
        >
          <View
            style={{
              flexDirection: "row",
              alignItems: "center",
              gap: 10,
              flex: 1,
            }}
          >
            <View
              style={{
                width: 36,
                height: 36,
                borderRadius: 18,
                backgroundColor: "#F1F4F9",
                alignItems: "center",
                justifyContent: "center",
              }}
            >
              <Image
                src={ASSETS.files.localNasIcon}
                style={{ width: 22, height: 22 }}
              />
            </View>
            <View style={{ flex: 1, gap: 2 }}>
              <Text
                style={{
                  fontSize: 13,
                  fontWeight: "700",
                  color: p().textPrimary,
                  numberOfLines: 1,
                }}
              >
                {props.hostName() || props.endpoint()}
              </Text>
              <Text
                style={{
                  fontSize: 11,
                  color: p().textMuted,
                  numberOfLines: 1,
                }}
              >
                {`${props.endpoint()} · ${props.useHttps() ? t("connect.httpsAccess") : t("connect.httpLanAccess")}${props.edition() ? ` · ${props.edition()}` : ""}`}
              </Text>
            </View>
          </View>

          {props.isReloginMode ? null : (
            <View
              testID="btn-change-server"
              onPress={props.onBack}
              style={{ paddingHorizontal: 6, paddingVertical: 4 }}
            >
              <Text style={{ fontSize: 12, color: p().primary }}>
                {t("connect.changeServer")}
              </Text>
            </View>
          )}
        </View>

        {props.isReloginMode ? (
          <View
            testID="relogin-lock-notice"
            style={{
              paddingHorizontal: 12,
              paddingVertical: 8,
              borderRadius: 6,
              backgroundColor: p().primarySoft,
              borderWidth: 1,
              borderColor: p().border,
            }}
          >
            <Text style={{ fontSize: 12, color: p().textSecondary }}>
              {t("connect.reloginLockNotice")}
            </Text>
          </View>
        ) : null}

        {/* Username Input */}
        <View style={{ gap: 6 }}>
          <View
            style={{
              flexDirection: "row",
              alignItems: "center",
              justifyContent: "space-between",
            }}
          >
            <Text
              style={{
                fontSize: 12,
                fontWeight: "600",
                color: p().textSecondary,
              }}
            >
              {t("connect.usernameLabel")}
            </Text>
            {props.isReloginMode ? (
              <Text
                testID="relogin-username-locked-badge"
                style={{ fontSize: 11, color: p().textMuted }}
              >
                {t("connect.usernameLocked")}
              </Text>
            ) : null}
          </View>
          <View
            style={{
              height: 40,
              paddingHorizontal: 12,
              borderRadius: 6,
              borderWidth: 1,
              borderColor: props.isReloginMode ? p().border : p().borderStrong,
              backgroundColor: p().surfaceAlt,
              justifyContent: "center",
              opacity: props.isReloginMode ? 0.75 : 1,
            }}
          >
            <Input
              testID="input-nas-username"
              value={props.username()}
              readonly={props.isReloginMode}
              disabled={props.isReloginMode}
              placeholder={t("connect.usernamePlaceholder")}
              onChange={(e) => {
                if (props.isReloginMode) return;
                props.onUsernameChange(e.value);
              }}
              style={{
                fontSize: 13,
                color: props.isReloginMode ? p().textMuted : p().textPrimary,
              }}
            />
          </View>
        </View>

        {/* Password Input + Visibility Toggle */}
        <View style={{ gap: 6 }}>
          <Text
            style={{
              fontSize: 12,
              fontWeight: "600",
              color: p().textSecondary,
            }}
          >
            {t("connect.passwordLabel")}
          </Text>
          <View
            style={{
              height: 40,
              paddingHorizontal: 12,
              borderRadius: 6,
              borderWidth: 1,
              borderColor: p().borderStrong,
              backgroundColor: p().surfaceAlt,
              flexDirection: "row",
              alignItems: "center",
              gap: 8,
            }}
          >
            <View style={{ flex: 1 }}>
              <Input
                testID="input-nas-password"
                value={props.password()}
                masked={!props.showPassword()}
                autoFocus={props.isReloginMode}
                placeholder={
                  props.isReloginMode
                    ? t("connect.newPasswordPlaceholder")
                    : t("connect.passwordPlaceholder")
                }
                onChange={(e) => props.onPasswordChange(e.value)}
                style={{ fontSize: 13, color: p().textPrimary }}
              />
            </View>
            <View
              testID="btn-toggle-password"
              onPress={props.onToggleShowPassword}
              style={{
                paddingHorizontal: 8,
                paddingVertical: 4,
                borderRadius: 4,
                backgroundColor: p().surface,
                borderWidth: 1,
                borderColor: p().border,
              }}
            >
              <Text style={{ fontSize: 11, color: p().textSecondary }}>
                {props.showPassword()
                  ? t("connect.hidePassword")
                  : t("connect.showPassword")}
              </Text>
            </View>
          </View>
        </View>

        {/* Remember Password + Optional .env Test Credentials Helper */}
        <View
          style={{
            flexDirection: "row",
            alignItems: "center",
            justifyContent: "space-between",
          }}
        >
          <View
            testID="btn-remember-password"
            onPress={props.onToggleRememberPassword}
            style={{ flexDirection: "row", alignItems: "center", gap: 7 }}
          >
            <View
              style={{
                width: 15,
                height: 15,
                borderRadius: 4,
                borderWidth: 1,
                borderColor: props.rememberPassword()
                  ? p().primary
                  : p().borderStrong,
                backgroundColor: props.rememberPassword()
                  ? p().primary
                  : "transparent",
                alignItems: "center",
                justifyContent: "center",
              }}
            >
              <Text style={{ fontSize: 10, color: "#FFFFFF" }}>
                {props.rememberPassword() ? "✓" : ""}
              </Text>
            </View>
            <Text style={{ fontSize: 12, color: p().textSecondary }}>
              {t("connect.rememberPassword")}
            </Text>
          </View>

          {props.hasEnvPrefill() ? (
            <View testID="btn-fill-env" onPress={props.onFillEnv}>
              <Text
                style={{
                  fontSize: 12,
                  fontWeight: "600",
                  color: p().primary,
                }}
              >
                {t("connect.fillTestAccount")}
              </Text>
            </View>
          ) : null}
        </View>

        {props.loginError() ? (
          <View
            testID="login-error-banner"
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
              {props.loginError() ?? ""}
            </Text>
          </View>
        ) : null}

        <View
          testID="btn-submit-connect"
          onPress={props.onSubmit}
          style={{
            height: 40,
            borderRadius: 6,
            backgroundColor: props.canSubmit() ? p().primary : p().surfaceAlt,
            alignItems: "center",
            justifyContent: "center",
            marginTop: 4,
          }}
        >
          <Text
            style={{
              fontSize: 14,
              fontWeight: "600",
              color: props.canSubmit() ? "#FFFFFF" : p().textMuted,
            }}
          >
            {props.busy()
              ? t("connect.loggingIn")
              : props.isReloginMode
                ? t("connect.submitRelogin")
                : t("connect.submitLogin")}
          </Text>
        </View>
      </View>
    </View>
  );
}
