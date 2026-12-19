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
import type { NasAccountDto, SyncTaskDto } from "../../adapters/syncGateway";
import { ASSETS } from "../assets";
import { t } from "../i18n";
import type { SyncStore } from "../state/createSyncStore";
import { getPalette } from "../theme";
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
  const p = () => getPalette(store.darkMode());

  const nasName = computed(() => props.group().nasName);
  const connLabel = computed(() => props.group().connLabel);
  const endpoint = computed(() => props.group().endpoint);
  const groupAccount = computed(() => props.group().account);
  const groupTasks = computed(() => props.group().tasks);

  return (
    <View testID={`device-group-${deviceId}`} style={{ gap: 12 }}>
      <View
        style={{
          flexDirection: "row",
          alignItems: "center",
          gap: 8,
          paddingHorizontal: 2,
        }}
      >
        <Image
          src={ASSETS.files.localNasIcon}
          style={{ width: 16, height: 16 }}
        />
        <Text
          style={{
            fontSize: 13,
            fontWeight: "600",
            color: p().textPrimary,
          }}
        >
          {nasName()}
        </Text>
        <Text style={{ fontSize: 12, color: p().textMuted }}>
          {connLabel()}
        </Text>
        <View
          style={{
            width: 1,
            height: 10,
            backgroundColor: p().borderStrong,
          }}
        />
        <Text style={{ fontSize: 12, color: p().textMuted }}>
          {endpoint()}
        </Text>
        <View
          onPress={() => store.openConnectModal()}
          style={{ paddingHorizontal: 4, paddingVertical: 2 }}
        >
          <Text style={{ fontSize: 12, color: p().textMuted }}>✎</Text>
        </View>
      </View>

      <View style={{ gap: 14 }}>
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
  const p = () => getPalette(store.darkMode());
  const openMenuTaskId = signal<number | null>(null);
  const confirmDeleteId = signal<number | null>(null);

  const isOnboarding = computed(() => store.tasks().length === 0);

  // Group sync tasks by server unique device ID (`account.nasId`),
  // reusing unchanged group and task-list references so refreshes only update affected cards.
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
    <View testID="tasks-page" style={{ flex: 1, padding: 20, gap: 16 }}>
      <View
        style={{
          flexDirection: "row",
          alignItems: "center",
          justifyContent: "space-between",
        }}
      >
        <Text
          style={{
            fontSize: 16,
            fontWeight: "700",
            color: p().textPrimary,
          }}
        >
          {t("tasks.title")}
        </Text>
      </View>

      <If
        when={isOnboarding()}
        else={
          <Scroll testID="tasks-list-scroll" style={{ flex: 1 }}>
            <View style={{ gap: 20, paddingBottom: 24 }}>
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
