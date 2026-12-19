import { Image, Scroll, Text, View, type Accessor } from "nsh";
import type { DiscoveredDeviceDto } from "../../../adapters/syncGateway";
import { ASSETS } from "../../assets";
import { t } from "../../i18n";
import { getPalette } from "../../theme";

export interface DiscoverLanViewProps {
  darkMode: Accessor<boolean>;
  devices: Accessor<DiscoveredDeviceDto[]>;
  scanning: Accessor<boolean>;
  scanCompleted: Accessor<boolean>;
  spinnerGlyph: Accessor<string>;
  onRescan: () => void;
  onSelectDevice: (dev: DiscoveredDeviceDto) => void;
  onUseIp: () => void;
  onClose: () => void;
}

export function DiscoverLanView(props: DiscoverLanViewProps) {
  const p = () => getPalette(props.darkMode());

  return (
    <View
      testID="discover-lan-modal"
      style={{
        width: 400,
        height: 500,
        backgroundColor: p().surface,
        borderRadius: 10,
        borderWidth: 1,
        borderColor: p().borderStrong,
        overflow: "hidden",
        flexDirection: "column",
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
          {t("connect.discoverTitle")}
        </Text>
        <View
          testID="close-discover-modal"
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

      {/* Status Strip */}
      <View
        style={{
          paddingHorizontal: 20,
          paddingTop: 16,
          paddingBottom: 8,
          flexDirection: "row",
          alignItems: "center",
          justifyContent: "space-between",
        }}
      >
        <View style={{ flexDirection: "row", alignItems: "center", gap: 8 }}>
          <Text
            testID="discover-status-text"
            style={{
              fontSize: 14,
              fontWeight: "600",
              color: p().textPrimary,
            }}
          >
            {props.devices().length === 0
              ? t("connect.discoverScanning")
              : t("connect.discoverFound", {
                  count: String(props.devices().length),
                })}
          </Text>
          {props.scanning() ? (
            <Text style={{ fontSize: 14, color: p().primary }}>
              {props.spinnerGlyph()}
            </Text>
          ) : null}
        </View>

        {!props.scanning() ? (
          <View
            testID="btn-rescan-lan"
            onPress={props.onRescan}
            style={{ paddingVertical: 2, paddingHorizontal: 6 }}
          >
            <Text style={{ fontSize: 12, color: p().primary }}>
              {t("connect.discoverRescan")}
            </Text>
          </View>
        ) : null}
      </View>

      {/* Scrollable Discovered Device List or Empty State */}
      {props.scanCompleted() && props.devices().length === 0 ? (
        <View
          style={{
            flex: 1,
            alignItems: "center",
            justifyContent: "center",
            paddingHorizontal: 24,
            gap: 10,
          }}
        >
          <Image
            src={
              props.darkMode()
                ? ASSETS.empty.loadFailedDark
                : ASSETS.empty.loadFailedLight
            }
            style={{ width: 112, height: 112 }}
          />
          <Text
            style={{
              fontSize: 13,
              color: p().textMuted,
              textAlign: "center",
            }}
          >
            {t("connect.discoverEmptyHint")}
          </Text>
        </View>
      ) : (
        <Scroll style={{ flex: 1, paddingHorizontal: 20, paddingTop: 6 }}>
          <View style={{ gap: 10, paddingBottom: 12 }}>
            {props.devices().map((dev) => (
              <View
                style={{
                  borderRadius: 8,
                  padding: 12,
                  borderWidth: 1,
                  borderColor: p().border,
                  backgroundColor: p().surfaceAlt,
                  flexDirection: "row",
                  alignItems: "center",
                  justifyContent: "space-between",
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
                      width: 40,
                      height: 40,
                      borderRadius: 20,
                      backgroundColor: "#F1F4F9",
                      alignItems: "center",
                      justifyContent: "center",
                    }}
                  >
                    <Image
                      src={ASSETS.files.localNasIcon}
                      style={{ width: 26, height: 26 }}
                    />
                  </View>
                  <View style={{ flex: 1, gap: 2 }}>
                    <Text
                      style={{
                        fontSize: 14,
                        fontWeight: "600",
                        color: p().textPrimary,
                        numberOfLines: 1,
                      }}
                    >
                      {dev.hostName}
                    </Text>
                    <Text
                      style={{
                        fontSize: 12,
                        color: p().textMuted,
                        numberOfLines: 1,
                      }}
                    >
                      {`${dev.host}:${dev.port}`}
                    </Text>
                  </View>
                </View>

                <View
                  onPress={() => props.onSelectDevice(dev)}
                  style={{
                    paddingHorizontal: 12,
                    paddingVertical: 7,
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
                    {t("connect.connectBtn")}
                  </Text>
                </View>
              </View>
            ))}
          </View>
        </Scroll>
      )}

      {/* Bottom Centered Footer Link */}
      <View
        style={{
          paddingVertical: 14,
          borderTopWidth: 1,
          borderTopColor: p().border,
          alignItems: "center",
          justifyContent: "center",
        }}
      >
        <View
          testID="btn-use-ip-instead"
          onPress={props.onUseIp}
          style={{ paddingVertical: 4, paddingHorizontal: 10 }}
        >
          <Text
            style={{
              fontSize: 13,
              fontWeight: "500",
              color: p().primary,
            }}
          >
            {t("connect.discoverUseIp")}
          </Text>
        </View>
      </View>
    </View>
  );
}
