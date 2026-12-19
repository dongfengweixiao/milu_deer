import {
  computed,
  Image,
  Scroll,
  signal,
  Text,
  untracked,
  View,
  type Accessor,
  type Signal,
} from "nsh";
import { Icon } from "nsh-icon";
import { Pencil } from "nsh-icon-lucide";
import { Button, Separator, Tooltip } from "nsh-longbridge";
import type { NasAccountDto, SyncTaskDto } from "../../adapters/syncGateway";
import { PageHeader } from "../../ui/PageHeader";
import { ASSETS } from "../assets";
import { t } from "../i18n";
import type { SyncStore } from "../state/createSyncStore";
import { OnboardingGuide } from "./tasks/OnboardingGuide";
import { TaskCard } from "./tasks/TaskCard";

export interface TasksPageProps {
  store: SyncStore;
}

interface DeviceTaskGroup {
  readonly deviceId: string;
  readonly account: NasAccountDto | null;
  readonly nasName: string;
  readonly connLabel: string;
  readonly endpoint: string;
  readonly tasks: SyncTaskDto[];
}

function isPrivateIp(host: string): boolean {
  return (
    host.startsWith("10.") ||
    host.startsWith("192.168.") ||
    host.startsWith("127.") ||
    /^172\.(1[6-9]|2\d|3[0-1])\./.test(host)
  );
}

function formatConnLabel(account: NasAccountDto | null): string {
  if (!account) return t("conn.lan");
  if (account.connType === "fnid") return t("conn.fnid");
  if (account.connType === "domain") return t("conn.domain");
  return isPrivateIp(account.host) ? t("conn.lan") : t("conn.publicIp");
}

function sameTaskRefList(
  a: readonly SyncTaskDto[],
  b: readonly SyncTaskDto[],
): boolean {
  if (a === b) return true;
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i += 1) {
    if (a[i] !== b[i]) return false;
  }
  return true;
}

interface DeviceGroupSectionProps {
  group: Accessor<DeviceTaskGroup>;
  store: SyncStore;
  openMenuTaskId: Signal<number | null>;
  confirmDeleteId: Signal<number | null>;
}

function DeviceGroupSection(props: DeviceGroupSectionProps) {
  const { store, openMenuTaskId, confirmDeleteId } = props;
  const deviceId = untracked(() => props.group().deviceId);

  const nasName = computed(() => props.group().nasName);
  const connLabel = computed(() => props.group().connLabel);
  const endpoint = computed(() => props.group().endpoint);
  const groupAccount = computed(() => props.group().account);
  const groupTasks = computed(() => props.group().tasks);

  return (
    <View testID={`device-group-${deviceId}`} class="gap-3">
      <View class="flex-row items-center gap-2 px-0.5">
        <Image src={ASSETS.files.localNasIcon} class="w-4 h-4" />
        <Text class="text-sm font-semibold text-foreground">{nasName()}</Text>
        <Text class="text-xs text-muted-foreground">{connLabel()}</Text>
        <Separator orientation="vertical" class="h-3" />
        <Text class="text-xs text-muted-foreground">{endpoint()}</Text>
        <Button
          variant="ghost"
          size="xs"
          iconOnly
          accessibilityLabel={t("connect.title")}
          tooltip={<Tooltip>{t("connect.title")}</Tooltip>}
          onPress={() => store.openConnectModal()}
        >
          <Icon icon={Pencil} size={12} class="text-muted-foreground" />
        </Button>
      </View>

      <View class="gap-3.5">
        <Each of={groupTasks()} key={(t) => t.id}>
          {(task) => (
            <TaskCard
              task={task}
              account={groupAccount}
              store={store}
              openMenuTaskId={openMenuTaskId}
              confirmDeleteId={confirmDeleteId}
            />
          )}
        </Each>
      </View>
    </View>
  );
}

export function TasksPage(props: TasksPageProps) {
  const { store } = props;
  const openMenuTaskId = signal<number | null>(null);
  const confirmDeleteId = signal<number | null>(null);

  const isOnboarding = computed(() => store.tasks().length === 0);

  const deviceGroups = computed<DeviceTaskGroup[]>((prev) => {
    const accMap = new Map<number, NasAccountDto>();
    for (const acc of store.accounts()) {
      accMap.set(acc.id, acc);
    }

    const prevById = new Map<string, DeviceTaskGroup>();
    if (prev) {
      for (const g of prev) {
        prevById.set(g.deviceId, g);
      }
    }

    const groups = new Map<string, DeviceTaskGroup>();
    for (const task of store.tasks()) {
      const acc = accMap.get(task.nasAccId) ?? null;
      const deviceId =
        acc && acc.nasId.trim().length > 0
          ? acc.nasId.trim()
          : `acc-${task.nasAccId}`;
      const existing = groups.get(deviceId);
      if (existing) {
        existing.tasks.push(task);
      } else {
        groups.set(deviceId, {
          deviceId,
          account: acc,
          nasName: acc?.nasName || task.address || t("common.fnosNas"),
          connLabel: formatConnLabel(acc),
          endpoint: acc ? `${acc.host}:${acc.port}` : task.address,
          tasks: [task],
        });
      }
    }

    const nextGroups: DeviceTaskGroup[] = [];
    let changed = !prev || prev.length !== groups.size;
    let idx = 0;
    for (const next of groups.values()) {
      const old = prevById.get(next.deviceId);
      let chosen = next;
      if (old) {
        const tasksUnchanged = sameTaskRefList(old.tasks, next.tasks);
        const headerUnchanged =
          old.account === next.account &&
          old.nasName === next.nasName &&
          old.connLabel === next.connLabel &&
          old.endpoint === next.endpoint;
        if (tasksUnchanged && headerUnchanged) {
          chosen = old;
        } else if (tasksUnchanged) {
          chosen = { ...next, tasks: old.tasks };
        }
      }
      nextGroups.push(chosen);
      if (!changed && prev && prev[idx] !== chosen) {
        changed = true;
      }
      idx += 1;
    }

    return !changed && prev ? prev : nextGroups;
  });

  return (
    <View testID="tasks-page" class="flex-1 p-5 gap-4 bg-background">
      <PageHeader title={t("tasks.title")} />

      <If
        when={isOnboarding()}
        else={
          <Scroll testID="tasks-list-scroll" class="flex-1">
            <View class="gap-5 pb-6">
              <Each of={deviceGroups()} key={(g) => g.deviceId}>
                {(group) => (
                  <DeviceGroupSection
                    group={group}
                    store={store}
                    openMenuTaskId={openMenuTaskId}
                    confirmDeleteId={confirmDeleteId}
                  />
                )}
              </Each>
            </View>
          </Scroll>
        }
      >
        <OnboardingGuide store={store} />
      </If>
    </View>
  );
}
