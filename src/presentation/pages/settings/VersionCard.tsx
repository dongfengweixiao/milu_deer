import { Text, View } from "nsh";
import { t } from "../../i18n";
import type { SyncStore } from "../../state/createSyncStore";
import { getPalette } from "../../theme";

export interface VersionCardProps {
  store: SyncStore;
}

export function VersionCard(props: VersionCardProps) {
  const { store } = props;
  const p = () => getPalette(store.darkMode());

  return (
    <View
      testID="settings-version-card"
      style={{
        backgroundColor: p().surface,
        borderRadius: 12,
        borderWidth: 1,
        borderColor: p().border,
        padding: 16,
        flexDirection: "row",
        justifyContent: "space-between",
        alignItems: "center",
      }}
    >
      <View style={{ gap: 2 }}>
        <Text
          testID="settings-version-card-title"
          style={{
            fontSize: 14,
            fontWeight: "700",
            color: p().textPrimary,
          }}
        >
          {store.updateCheckEnabled()
            ? t("settings.versionTitle")
            : t("settings.aboutTitle")}
        </Text>
        <Text style={{ fontSize: 12, color: p().textMuted }}>
          {t("settings.currentVersion", { version: store.appVersion() })}
        </Text>
      </View>
      {store.updateCheckEnabled() ? (
        <View
          testID="btn-check-update"
          onPress={() =>
            store.showToast("info", t("settings.alreadyLatestToast"))
          }
          style={{
            paddingHorizontal: 12,
            paddingVertical: 7,
            borderRadius: 8,
            backgroundColor: p().surfaceAlt,
            borderWidth: 1,
            borderColor: p().borderStrong,
          }}
        >
          <Text
            style={{
              fontSize: 12,
              fontWeight: "600",
              color: p().textPrimary,
            }}
          >
            {t("settings.checkUpdateBtn")}
          </Text>
        </View>
      ) : null}
    </View>
  );
}
