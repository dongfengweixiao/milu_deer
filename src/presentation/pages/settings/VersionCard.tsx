import {
  Button,
  Card,
  CardAction,
  CardDescription,
  CardHeader,
  CardTitle,
} from "nsh-longbridge";
import { t } from "../../i18n";
import type { SyncStore } from "../../state/createSyncStore";

export interface VersionCardProps {
  store: SyncStore;
}

export function VersionCard(props: VersionCardProps) {
  const { store } = props;

  return (
    <Card testID="settings-version-card">
      <CardHeader>
        <CardTitle testID="settings-version-card-title">
          {store.updateCheckEnabled()
            ? t("settings.versionTitle")
            : t("settings.aboutTitle")}
        </CardTitle>
        <CardDescription>
          {t("settings.currentVersion", { version: store.appVersion() })}
        </CardDescription>
        {store.updateCheckEnabled() ? (
          <CardAction>
            <Button
              testID="btn-check-update"
              variant="outline"
              size="sm"
              onPress={() =>
                store.showToast("info", t("settings.alreadyLatestToast"))
              }
            >
              {t("settings.checkUpdateBtn")}
            </Button>
          </CardAction>
        ) : null}
      </CardHeader>
    </Card>
  );
}
