import { Scroll, Text, View, type Accessor } from "nsh";
import type { NasAccountDto } from "../../../adapters/syncGateway";
import { t } from "../../i18n";
import { getPalette } from "../../theme";

export interface StepDeviceProps {
  darkMode: Accessor<boolean>;
  accounts: Accessor<NasAccountDto[]>;
  selectedAccountId: Accessor<number>;
  onSelectAccount: (accountId: number) => void;
  onAddNas: () => void;
  onCancel: () => void;
  onNext: () => void;
}

export function StepDevice(props: StepDeviceProps) {
  const p = () => getPalette(props.darkMode());

  return (
    <View
      style={{
        flex: 1,
        paddingHorizontal: 22,
        paddingTop: 20,
        paddingBottom: 18,
        justifyContent: "space-between",
      }}
    >
      <View style={{ flex: 1, gap: 14 }}>
        <Text
          style={{
            fontSize: 14,
            fontWeight: "700",
            color: p().textPrimary,
          }}
        >
          {t("wizard.connectedNas")}
        </Text>
        <Scroll style={{ flex: 1 }}>
          <View style={{ gap: 10 }}>
            {props.accounts().map((acc) => {
              const selected = () => props.selectedAccountId() === acc.id;
              const initial = (acc.username || acc.nasName || "N")
                .slice(0, 1)
                .toLowerCase();
              return (
                <View
                  onPress={() => props.onSelectAccount(acc.id)}
                  style={{
                    flexDirection: "row",
                    alignItems: "center",
                    gap: 12,
                    paddingHorizontal: 10,
                    paddingVertical: 10,
                    borderRadius: 8,
                    backgroundColor: selected()
                      ? p().surfaceAlt
                      : "transparent",
                  }}
                >
                  <View
                    style={{
                      width: 16,
                      height: 16,
                      borderRadius: 8,
                      borderWidth: selected() ? 5 : 1.5,
                      borderColor: selected() ? p().primary : p().borderStrong,
                      backgroundColor: selected() ? "#FFFFFF" : "transparent",
                    }}
                  />
                  <View
                    style={{
                      width: 34,
                      height: 34,
                      borderRadius: 17,
                      backgroundColor: "#6B908C",
                      alignItems: "center",
                      justifyContent: "center",
                    }}
                  >
                    <Text
                      style={{
                        fontSize: 14,
                        fontWeight: "700",
                        color: "#FFFFFF",
                      }}
                    >
                      {initial}
                    </Text>
                  </View>
                  <View style={{ flex: 1, gap: 2 }}>
                    <Text
                      style={{
                        fontSize: 13,
                        fontWeight: "600",
                        color: p().textPrimary,
                      }}
                    >
                      {acc.username}
                    </Text>
                    <Text style={{ fontSize: 12, color: p().textMuted }}>
                      {`${acc.host}:${acc.port}`}
                    </Text>
                  </View>
                </View>
              );
            })}
          </View>
        </Scroll>
      </View>

      <View
        style={{
          flexDirection: "row",
          alignItems: "center",
          justifyContent: "space-between",
          paddingTop: 12,
        }}
      >
        <View
          testID="wizard-add-nas-btn"
          onPress={props.onAddNas}
          style={{
            paddingHorizontal: 16,
            height: 36,
            borderRadius: 6,
            borderWidth: 1,
            borderColor: p().borderStrong,
            alignItems: "center",
            justifyContent: "center",
          }}
        >
          <Text
            style={{
              fontSize: 13,
              fontWeight: "600",
              color: p().primary,
            }}
          >
            {t("wizard.connectNasBtn")}
          </Text>
        </View>

        <View style={{ flexDirection: "row", gap: 10 }}>
          <View
            onPress={props.onCancel}
            style={{
              minWidth: 84,
              height: 36,
              borderRadius: 6,
              borderWidth: 1,
              borderColor: p().borderStrong,
              alignItems: "center",
              justifyContent: "center",
            }}
          >
            <Text style={{ fontSize: 13, color: p().textPrimary }}>
              {t("common.cancel")}
            </Text>
          </View>
          <View
            testID="wizard-step1-next"
            onPress={props.onNext}
            style={{
              minWidth: 84,
              height: 36,
              borderRadius: 6,
              backgroundColor:
                props.selectedAccountId() > 0 ? p().primary : p().surfaceAlt,
              alignItems: "center",
              justifyContent: "center",
            }}
          >
            <Text
              style={{
                fontSize: 13,
                fontWeight: "600",
                color:
                  props.selectedAccountId() > 0 ? "#FFFFFF" : p().textMuted,
              }}
            >
              {t("common.nextStep")}
            </Text>
          </View>
        </View>
      </View>
    </View>
  );
}
