import { computed, Image, keymap, List, signal, Text, View } from "nsh";
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogMedia,
  AlertDialogTitle,
  Button,
  Empty,
  EmptyDescription,
  EmptyHeader,
  EmptyMedia,
  Icon as LongbridgeIcon,
  Input,
  InputGroup,
  InputGroupAddon,
  InputGroupButton,
  Kbd,
  Select,
  ToggleGroup,
  ToggleGroupItem,
  type InputRef,
  type SelectItem,
} from "nsh-longbridge";
import { PageHeader } from "../../ui/PageHeader";
import { StatusBadge } from "../../ui/StatusBadge";
import { ASSETS, getFileIcon } from "../assets";
import { t } from "../i18n";
import type { SyncStore } from "../state/createSyncStore";
import {
  formatBytes,
  formatLogActionLabel,
  formatTimestamp,
} from "../utils/format";

export interface LogsPageProps {
  store: SyncStore;
}

export function LogsPage(props: LogsPageProps) {
  const { store } = props;
  const filterTaskId = signal<number | null>(null);
  const filterStatus = signal<number | null>(null);
  const filterDays = signal<number | null>(null);
  const searchQuery = signal<string>("");
  const searchInputRef = signal<InputRef | null>(null);

  keymap.bind(
    "mod+f",
    () => {
      searchInputRef()?.focus();
    },
    { when: "always" },
  );

  const runQuery = () => {
    void store.queryLogs({
      taskId: filterTaskId(),
      status: filterStatus(),
      days: filterDays(),
      searchQuery: searchQuery(),
      limit: 200,
    });
  };

  const statusValue = () => {
    const s = filterStatus();
    if (s === 1) return "1";
    if (s === 0) return "0";
    return "all";
  };

  const daysValue = () => {
    const d = filterDays();
    return d === null ? "all" : String(d);
  };

  const taskItems = computed<SelectItem[]>(() => [
    { value: "all", title: t("logs.allTasks") },
    ...store.tasks().map((task) => ({
      value: String(task.id),
      title: task.name,
    })),
  ]);

  return (
    <View testID="logs-page" class="flex-1 p-5 gap-3.5 bg-background">
      <PageHeader
        title={t("logs.title")}
        subtitle={t("logs.totalCount", { count: String(store.logs().length) })}
        actions={
          <>
            <Button
              testID="btn-export-logs"
              variant="outline"
              size="sm"
              icon="download"
              onPress={() => void store.exportLogs()}
            >
              {t("logs.exportBtn")}
            </Button>

            <AlertDialog
              trigger={
                <Button
                  testID="btn-clear-logs"
                  variant="destructive"
                  size="sm"
                  icon="trash-2"
                >
                  {t("logs.clearBtn")}
                </Button>
              }
            >
              <AlertDialogContent size="sm">
                <AlertDialogHeader>
                  <AlertDialogMedia>
                    <LongbridgeIcon name="trash-2" />
                  </AlertDialogMedia>
                  <AlertDialogTitle>
                    {t("logs.confirmClearBtn")}
                  </AlertDialogTitle>
                  <AlertDialogDescription>
                    {t("logs.totalCount", {
                      count: String(store.logs().length),
                    })}
                  </AlertDialogDescription>
                </AlertDialogHeader>
                <AlertDialogFooter>
                  <AlertDialogCancel>{t("common.cancel")}</AlertDialogCancel>
                  <AlertDialogAction
                    testID="btn-confirm-clear-logs"
                    variant="destructive"
                    onPress={() => void store.clearLogs()}
                  >
                    {t("logs.confirmClearBtn")}
                  </AlertDialogAction>
                </AlertDialogFooter>
              </AlertDialogContent>
            </AlertDialog>
          </>
        }
      />

      {/* Filter Bar */}
      <View class="p-3 rounded-lg bg-card border border-border gap-2.5">
        <View class="flex-row gap-2 items-center">
          <InputGroup size="sm" class="flex-1">
            <InputGroupAddon align="inlineStart">
              <LongbridgeIcon name="search" />
            </InputGroupAddon>
            <Input
              ref={(node) => searchInputRef.set(node)}
              testID="input-search-logs"
              role="search"
              value={searchQuery()}
              placeholder={t("logs.searchPlaceholder")}
              accessibilityLabel={t("logs.searchPlaceholder")}
              onChange={({ value }) => {
                searchQuery.set(value);
                runQuery();
              }}
            />
            <InputGroupAddon align="inlineEnd">
              {searchQuery().length > 0 ? (
                <InputGroupButton
                  testID="btn-clear-log-search"
                  iconOnly
                  icon="x"
                  accessibilityLabel={t("common.cancel")}
                  onPress={() => {
                    searchQuery.set("");
                    runQuery();
                  }}
                />
              ) : (
                <Kbd>{keymap.label("mod+f")}</Kbd>
              )}
            </InputGroupAddon>
          </InputGroup>

          <ToggleGroup
            variant="outline"
            size="sm"
            role="radiogroup"
            value={[statusValue()]}
            accessibilityLabel={t("logs.colStatus")}
            onChange={({ value }) => {
              const next = value[0];
              if (!next) return;
              filterStatus.set(next === "1" ? 1 : next === "0" ? 0 : null);
              runQuery();
            }}
          >
            <ToggleGroupItem value="all">
              {t("logs.statusAll")}
            </ToggleGroupItem>
            <ToggleGroupItem value="1">
              {t("logs.statusSuccess")}
            </ToggleGroupItem>
            <ToggleGroupItem value="0">
              {t("logs.statusFailed")}
            </ToggleGroupItem>
          </ToggleGroup>
        </View>

        <View class="flex-row items-center justify-between flex-wrap gap-2">
          <View class="flex-row gap-2 items-center">
            <Text class="text-xs text-muted-foreground">
              {t("logs.timeRangeLabel")}
            </Text>
            <ToggleGroup
              variant="outline"
              size="xs"
              role="radiogroup"
              value={[daysValue()]}
              accessibilityLabel={t("logs.timeRangeLabel")}
              onChange={({ value }) => {
                const next = value[0];
                if (!next) return;
                filterDays.set(
                  next === "all" ? null : Number.parseInt(next, 10),
                );
                runQuery();
              }}
            >
              <ToggleGroupItem value="all">{t("logs.daysAll")}</ToggleGroupItem>
              <ToggleGroupItem value="7">{t("logs.days7")}</ToggleGroupItem>
              <ToggleGroupItem value="15">{t("logs.days15")}</ToggleGroupItem>
              <ToggleGroupItem value="30">{t("logs.days30")}</ToggleGroupItem>
            </ToggleGroup>
          </View>

          <Select
            triggerTestID="logs-task-filter-select"
            size="xs"
            class="w-44"
            items={taskItems()}
            value={filterTaskId() === null ? "all" : String(filterTaskId())}
            accessibilityLabel={t("logs.colTask")}
            onChange={({ value }) => {
              if (!value || value === "all") {
                filterTaskId.set(null);
              } else {
                filterTaskId.set(Number.parseInt(value, 10) || null);
              }
              runQuery();
            }}
          />
        </View>
      </View>

      {/* Virtualized Log Table */}
      <View class="flex-1 rounded-lg bg-card border border-border overflow-hidden">
        <View class="flex-row px-3.5 py-2.5 bg-muted border-b border-border">
          <Text class="flex-[2.2] text-xs font-semibold text-muted-foreground">
            {t("logs.colFileName")}
          </Text>
          <Text class="flex-[1.2] text-xs font-semibold text-muted-foreground">
            {t("logs.colTask")}
          </Text>
          <Text class="flex-[0.9] text-xs font-semibold text-muted-foreground">
            {t("logs.colEvent")}
          </Text>
          <Text class="flex-[0.8] text-xs font-semibold text-muted-foreground">
            {t("logs.colStatus")}
          </Text>
          <Text class="flex-[1.3] text-xs font-semibold text-muted-foreground">
            {t("logs.colTime")}
          </Text>
        </View>

        <List
          testID="logs-virtual-list"
          class="flex-1"
          each={store.logs()}
          estimatedItemSize={52}
          keyExtractor={(row) => String(row.id)}
          empty={
            <Empty testID="logs-empty-state" class="flex-1 py-12">
              <EmptyHeader>
                <EmptyMedia>
                  <Image
                    src={
                      searchQuery().trim()
                        ? store.darkMode()
                          ? ASSETS.empty.noSearchDark
                          : ASSETS.empty.noSearchLight
                        : store.darkMode()
                          ? ASSETS.empty.noLogDark
                          : ASSETS.empty.noLogLight
                    }
                    class="w-[120px] h-[100px]"
                  />
                </EmptyMedia>
                <EmptyDescription>
                  {searchQuery().trim()
                    ? t("logs.emptySearch")
                    : t("logs.emptyAll")}
                </EmptyDescription>
              </EmptyHeader>
            </Empty>
          }
        >
          {(row) => (
            <View class="flex-row items-center px-3.5 py-2.5 border-b border-border">
              <View class="flex-[2.2] flex-row items-center gap-2 pr-2">
                <Image
                  src={getFileIcon(row().name, row().isDir)}
                  class="w-5 h-5"
                />
                <View class="flex-1">
                  <Text class="text-xs font-semibold text-foreground truncate">
                    {row().name}
                  </Text>
                  <Text class="text-[11px] text-muted-foreground truncate">
                    {row().isDir
                      ? t("common.folder")
                      : formatBytes(row().fileSize)}
                  </Text>
                </View>
              </View>

              <Text class="flex-[1.2] text-xs text-muted-foreground truncate pr-2">
                {row().taskName}
              </Text>

              <Text class="flex-[0.9] text-xs text-foreground truncate">
                {formatLogActionLabel(row().actionCode, row().actionLabel)}
              </Text>

              <View class="flex-[0.8] items-start">
                <StatusBadge
                  tone={row().status === 1 ? "success" : "danger"}
                  label={
                    row().status === 1 ? t("common.success") : t("common.failed")
                  }
                  presentation="dot"
                />
              </View>

              <Text class="flex-[1.3] text-xs text-muted-foreground truncate">
                {formatTimestamp(row().createdAt)}
              </Text>
            </View>
          )}
        </List>
      </View>
    </View>
  );
}
