import { Image, Text, View, type Accessor } from "nsh";
import { Icon } from "nsh-icon";
import { ArrowLeft, X } from "nsh-icon-lucide";
import {
  Alert,
  AlertDescription,
  Button,
  Checkbox,
  Input,
  InputGroup,
  InputGroupAddon,
  InputGroupPasswordToggle,
} from "nsh-longbridge";
import { ASSETS } from "../../assets";
import { t } from "../../i18n";

export interface NativeLoginViewProps {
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
  onToggleShowPassword: (shown: boolean) => void;
  onToggleRememberPassword: (checked: boolean) => void;
  onFillEnv: () => void;
  onSubmit: () => void;
}

export function NativeLoginView(props: NativeLoginViewProps) {
  return (
    <View
      testID="native-login-card"
      class="w-[440px] bg-card overflow-hidden"
    >
      {/* Header */}
      <View class="h-12 px-3.5 border-b border-border flex-row items-center justify-between">
        {props.isReloginMode ? (
          <View class="w-7" />
        ) : (
          <Button
            testID="btn-login-back"
            variant="ghost"
            size="xs"
            iconOnly
            accessibilityLabel={t("common.prevStep")}
            onPress={props.onBack}
          >
            <Icon icon={ArrowLeft} size={15} class="text-muted-foreground" />
          </Button>
        )}
        <Text
          testID="login-modal-title"
          class="text-sm font-bold text-foreground"
        >
          {props.isReloginMode
            ? t("connect.reloginTitle")
            : t("connect.loginTitle")}
        </Text>
        <Button
          testID="close-login-modal"
          variant="ghost"
          size="xs"
          iconOnly
          accessibilityLabel={t("common.cancel")}
          onPress={props.onClose}
        >
          <Icon icon={X} size={15} class="text-muted-foreground" />
        </Button>
      </View>

      <View class="p-5 gap-3.5">
        {/* Target NAS Server Banner */}
        <View class="flex-row items-center justify-between p-3 rounded-md bg-muted border border-border gap-2.5">
          <View class="flex-row items-center gap-2.5 flex-1">
            <View class="w-9 h-9 rounded-full bg-accent items-center justify-center">
              <Image src={ASSETS.files.localNasIcon} class="w-5 h-5" />
            </View>
            <View class="flex-1 gap-0.5">
              <Text class="text-sm font-semibold text-foreground truncate">
                {props.hostName() || props.endpoint()}
              </Text>
              <Text class="text-[11px] text-muted-foreground truncate">
                {`${props.endpoint()} · ${props.useHttps() ? t("connect.httpsAccess") : t("connect.httpLanAccess")}${props.edition() ? ` · ${props.edition()}` : ""}`}
              </Text>
            </View>
          </View>

          {props.isReloginMode ? null : (
            <Button
              testID="btn-change-server"
              variant="link"
              size="xs"
              class="px-1"
              onPress={props.onBack}
            >
              {t("connect.changeServer")}
            </Button>
          )}
        </View>

        {props.isReloginMode ? (
          <Alert testID="relogin-lock-notice" variant="info">
            <AlertDescription>{t("connect.reloginLockNotice")}</AlertDescription>
          </Alert>
        ) : null}

        {/* Username Input */}
        <View class="gap-1.5">
          <View class="flex-row items-center justify-between">
            <Text class="text-xs font-semibold text-foreground">
              {t("connect.usernameLabel")}
            </Text>
            {props.isReloginMode ? (
              <Text
                testID="relogin-username-locked-badge"
                class="text-[11px] text-muted-foreground"
              >
                {t("connect.usernameLocked")}
              </Text>
            ) : null}
          </View>
          <Input
            testID="input-nas-username"
            size="lg"
            value={props.username()}
            readonly={props.isReloginMode}
            disabled={props.isReloginMode}
            placeholder={t("connect.usernamePlaceholder")}
            accessibilityLabel={t("connect.usernameLabel")}
            onChange={({ value }) => {
              if (props.isReloginMode) return;
              props.onUsernameChange(value);
            }}
          />
        </View>

        {/* Password Input + Visibility Toggle */}
        <View class="gap-1.5">
          <Text class="text-xs font-semibold text-foreground">
            {t("connect.passwordLabel")}
          </Text>
          <InputGroup size="lg">
            <Input
              testID="input-nas-password"
              value={props.password()}
              masked
              autoFocus={props.isReloginMode}
              placeholder={
                props.isReloginMode
                  ? t("connect.newPasswordPlaceholder")
                  : t("connect.passwordPlaceholder")
              }
              accessibilityLabel={t("connect.passwordLabel")}
              onChange={({ value }) => props.onPasswordChange(value)}
            />
            <InputGroupAddon align="inlineEnd">
              <InputGroupPasswordToggle
                testID="btn-toggle-password"
                shown={props.showPassword()}
                accessibilityLabel={
                  props.showPassword()
                    ? t("connect.hidePassword")
                    : t("connect.showPassword")
                }
                onChange={({ shown }) => props.onToggleShowPassword(shown)}
              />
            </InputGroupAddon>
          </InputGroup>
        </View>

        {/* Remember Password + Optional .env Test Credentials Helper */}
        <View class="flex-row items-center justify-between">
          <Checkbox
            testID="btn-remember-password"
            checked={props.rememberPassword()}
            onChange={({ checked }) => props.onToggleRememberPassword(checked)}
          >
            {t("connect.rememberPassword")}
          </Checkbox>

          {props.hasEnvPrefill() ? (
            <Button
              testID="btn-fill-env"
              variant="link"
              size="xs"
              class="px-0"
              onPress={props.onFillEnv}
            >
              {t("connect.fillTestAccount")}
            </Button>
          ) : null}
        </View>

        {props.loginError() ? (
          <Alert testID="login-error-banner" variant="destructive">
            <AlertDescription>{props.loginError() ?? ""}</AlertDescription>
          </Alert>
        ) : null}

        <Button
          testID="btn-submit-connect"
          variant="default"
          size="lg"
          loading={props.busy()}
          disabled={!props.canSubmit()}
          onPress={props.onSubmit}
          class="w-full mt-1"
        >
          {props.busy()
            ? t("connect.loggingIn")
            : props.isReloginMode
              ? t("connect.submitRelogin")
              : t("connect.submitLogin")}
        </Button>
      </View>
    </View>
  );
}
