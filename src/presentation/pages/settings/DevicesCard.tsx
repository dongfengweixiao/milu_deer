import { Image } from "nsh";
import {
  Button,
  Card,
  CardAction,
  CardContent,
  CardHeader,
  CardTitle,
  Empty,
  EmptyDescription,
  EmptyHeader,
  EmptyMedia,
  Item,
  ItemActions,
  ItemContent,
  ItemDescription,
  ItemGroup,
  ItemMedia,
  ItemTitle,
} from "nsh-longbridge";
import { ASSETS } from "../../assets";
import { t } from "../../i18n";
import type { SyncStore } from "../../state/createSyncStore";

export interface DevicesCardProps {
  store: SyncStore;
}

export function DevicesCard(props: DevicesCardProps) {
  const { store } = props;

  return (
    <Card>
      <CardHeader>
        <CardTitle>{t("settings.devicesTitle")}</CardTitle>
        <CardAction>
          <Button
            variant="secondary"
            size="sm"
            icon="plus"
            onPress={() => store.openConnectModal()}
          >
            {t("settings.addDeviceBtn")}
          </Button>
        </CardAction>
      </CardHeader>

      <CardContent>
        {store.accounts().length === 0 ? (
          <Empty class="py-4">
            <EmptyHeader>
              <EmptyMedia>
                <Image
                  src={
                    store.darkMode()
                      ? ASSETS.empty.noDeviceDark
                      : ASSETS.empty.noDeviceLight
                  }
                  class="w-24 h-20"
                />
              </EmptyMedia>
              <EmptyDescription>{t("settings.noDevices")}</EmptyDescription>
            </EmptyHeader>
          </Empty>
        ) : (
          <ItemGroup class="gap-2">
            {store.accounts().map((acc) => (
              <Item variant="outline" size="sm">
                <ItemMedia>
                  <Image src={ASSETS.files.ssdIcon} class="w-5 h-5" />
                </ItemMedia>
                <ItemContent>
                  <ItemTitle>{`${acc.nasName} (${acc.username})`}</ItemTitle>
                  <ItemDescription>
                    {`${acc.host}:${acc.port} · fnOS ${acc.fnosVersion || t("common.unknown")} · ${acc.osEdition}${acc.fnId ? ` · FN ID: ${acc.fnId}` : ""}`}
                  </ItemDescription>
                </ItemContent>
                <ItemActions>
                  <Button
                    variant="destructive"
                    size="xs"
                    icon="trash-2"
                    onPress={() => store.deleteAccount(acc.id)}
                  >
                    {t("settings.deleteDeviceBtn")}
                  </Button>
                </ItemActions>
              </Item>
            ))}
          </ItemGroup>
        )}
      </CardContent>
    </Card>
  );
}
