import { Image, Text, View, type Accessor } from "nsh";
import { Icon } from "nsh-icon";
import { RefreshCw, X } from "nsh-icon-lucide";
import {
  Button,
  Empty,
  EmptyDescription,
  EmptyHeader,
  EmptyMedia,
  ScrollArea,
  Spinner,
} from "nsh-longbridge";
import type { DiscoveredDeviceDto } from "../../../adapters/syncGateway";
import { ASSETS } from "../../assets";
import { t } from "../../i18n";

export interface DiscoverLanViewProps {
  darkMode: Accessor<boolean>;
  devices: Accessor<DiscoveredDeviceDto[]>;
  scanning: Accessor<boolean>;
  scanCompleted: Accessor<boolean>;
  onRescan: () => void;
  onSelectDevice: (dev: DiscoveredDeviceDto) => void;
  onUseIp: () => void;
  onClose: () => void;
}

export function DiscoverLanView(props: DiscoverLanViewProps) {
  return (
    <View
      testID="discover-lan-modal"
      class="w-[400px] h-[500px] bg-card overflow-hidden flex-col"
    >
      {/* Centered Header with Close X */}
      <View class="h-12 px-4 border-b border-border flex-row items-center justify-between">
        <View class="w-7" />
        <Text class="text-sm font-bold text-foreground">
          {t("connect.discoverTitle")}
        </Text>
        <Button
          testID="close-discover-modal"
          variant="ghost"
          size="xs"
          iconOnly
          accessibilityLabel={t("common.cancel")}
          onPress={props.onClose}
        >
          <Icon icon={X} size={15} class="text-muted-foreground" />
        </Button>
      </View>

      {/* Status Strip */}
      <View class="px-5 pt-4 pb-2 flex-row items-center justify-between">
        <View class="flex-row items-center gap-2">
          <Text
            testID="discover-status-text"
            class="text-sm font-semibold text-foreground"
          >
            {props.devices().length === 0
              ? t("connect.discoverScanning")
              : t("connect.discoverFound", {
                  count: String(props.devices().length),
                })}
          </Text>
          {props.scanning() ? (
            <Spinner
              size="sm"
              class="text-primary"
              accessibilityLabel={t("connect.discoverScanning")}
            />
          ) : null}
        </View>

        {!props.scanning() ? (
          <Button
            testID="btn-rescan-lan"
            variant="ghost"
            size="xs"
            onPress={props.onRescan}
            class="gap-1"
          >
            <Icon icon={RefreshCw} size={12} class="text-primary" />
            <Text class="text-xs text-primary">
              {t("connect.discoverRescan")}
            </Text>
          </Button>
        ) : null}
      </View>

      {/* Scrollable Discovered Device List or Empty State */}
      {props.scanCompleted() && props.devices().length === 0 ? (
        <Empty class="flex-1 px-6">
          <EmptyHeader>
            <EmptyMedia>
              <Image
                src={
                  props.darkMode()
                    ? ASSETS.empty.loadFailedDark
                    : ASSETS.empty.loadFailedLight
                }
                class="w-28 h-28"
              />
            </EmptyMedia>
            <EmptyDescription>
              {t("connect.discoverEmptyHint")}
            </EmptyDescription>
          </EmptyHeader>
        </Empty>
      ) : (
        <ScrollArea class="flex-1 px-5 pt-1.5">
          <View class="gap-2.5 pb-3">
            {props.devices().map((dev) => (
              <View class="rounded-md p-3 border border-border bg-muted flex-row items-center justify-between gap-2.5">
                <View class="flex-row items-center gap-2.5 flex-1">
                  <View class="w-10 h-10 rounded-full bg-accent items-center justify-center">
                    <Image src={ASSETS.files.localNasIcon} class="w-6 h-6" />
                  </View>
                  <View class="flex-1 gap-0.5">
                    <Text class="text-sm font-semibold text-foreground truncate">
                      {dev.hostName}
                    </Text>
                    <Text class="text-xs text-muted-foreground truncate">
                      {`${dev.host}:${dev.port}`}
                    </Text>
                  </View>
                </View>

                <Button
                  variant="secondary"
                  size="sm"
                  onPress={() => props.onSelectDevice(dev)}
                >
                  {t("connect.connectBtn")}
                </Button>
              </View>
            ))}
          </View>
        </ScrollArea>
      )}

      {/* Bottom Centered Footer Link */}
      <View class="py-3 border-t border-border items-center justify-center">
        <Button
          testID="btn-use-ip-instead"
          variant="link"
          size="sm"
          onPress={props.onUseIp}
        >
          {t("connect.discoverUseIp")}
        </Button>
      </View>
    </View>
  );
}
