import { Image, Text, View } from "nsh";
import { ASSETS } from "../../assets";
import { t } from "../../i18n";
import type { SyncStore } from "../../state/createSyncStore";
import { getPalette } from "../../theme";

export interface DevicesCardProps {
  store: SyncStore;
}

export function DevicesCard(props: DevicesCardProps) {
  const { store } = props;
  const p = () => getPalette(store.darkMode());

  return (
    <View
      style={{
        backgroundColor: p().surface,
        borderRadius: 12,
        borderWidth: 1,
        borderColor: p().border,
        padding: 16,
        gap: 10,
      }}
    >
      <View
        style={{
          flexDirection: "row",
          justifyContent: "space-between",
          alignItems: "center",
        }}
      >
        <Text
          style={{
            fontSize: 14,
            fontWeight: "700",
            color: p().textPrimary,
          }}
        >
          {t("settings.devicesTitle")}
        </Text>
        <View
          onPress={() => store.openConnectModal()}
          style={{
            paddingHorizontal: 10,
            paddingVertical: 5,
            borderRadius: 6,
            backgroundColor: p().primarySoft,
          }}
        >
          <Text
            style={{
              fontSize: 12,
              fontWeight: "600",
              color: p().primary,
            }}
          >
            {t("settings.addDeviceBtn")}
          </Text>
        </View>
      </View>

      {store.accounts().length === 0 ? (
        <View style={{ alignItems: "center", paddingVertical: 14, gap: 8 }}>
          <Image
            src={
              store.darkMode()
                ? ASSETS.empty.noDeviceDark
                : ASSETS.empty.noDeviceLight
            }
            style={{ width: 96, height: 80 }}
          />
          <Text style={{ fontSize: 12, color: p().textMuted }}>
            {t("settings.noDevices")}
          </Text>
        </View>
      ) : (
        <View style={{ gap: 8 }}>
          {store.accounts().map((acc) => (
            <View
              style={{
                flexDirection: "row",
                alignItems: "center",
                justifyContent: "space-between",
                padding: 10,
                borderRadius: 8,
                backgroundColor: p().surfaceAlt,
                borderWidth: 1,
                borderColor: p().border,
              }}
            >
              <View
                style={{
                  flexDirection: "row",
                  alignItems: "center",
                  gap: 10,
                }}
              >
                <Image
                  src={ASSETS.files.ssdIcon}
                  style={{ width: 22, height: 22 }}
                />
                <View style={{ gap: 2 }}>
                  <Text
                    style={{
                      fontSize: 13,
                      fontWeight: "600",
                      color: p().textPrimary,
                    }}
                  >
                    {`${acc.nasName} (${acc.username})`}
                  </Text>
                  <Text style={{ fontSize: 11, color: p().textMuted }}>
                    {`${acc.host}:${acc.port} · fnOS ${acc.fnosVersion || t("common.unknown")} · ${acc.osEdition}${acc.fnId ? ` · FN ID: ${acc.fnId}` : ""}`}
                  </Text>
                </View>
              </View>
              <View
                onPress={() => store.deleteAccount(acc.id)}
                style={{
                  paddingHorizontal: 10,
                  paddingVertical: 5,
                  borderRadius: 6,
                  backgroundColor: p().dangerSoft,
                }}
              >
                <Text
                  style={{
                    fontSize: 11,
                    fontWeight: "600",
                    color: p().danger,
                  }}
                >
                  {t("settings.deleteDeviceBtn")}
                </Text>
              </View>
            </View>
          ))}
        </View>
      )}
    </View>
  );
}
