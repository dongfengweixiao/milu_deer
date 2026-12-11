import { Image, Scroll, signal, Text, View } from "nsh";
import { Input } from "nsh/base";
import { ASSETS, getFileIcon } from "../assets";
import type { SyncStore } from "../state/createSyncStore";
import { formatBytes, formatTimestamp, getPalette } from "../theme";

export interface LogsPageProps {
  store: SyncStore;
}

const STATUS_OPTS = [
  { val: null as number | null, label: "全部状态" },
  { val: 1 as number | null, label: "成功" },
  { val: 0 as number | null, label: "失败" },
];

const DAY_OPTS = [
  { days: null as number | null, label: "全部" },
  { days: 7 as number | null, label: "最近7天" },
  { days: 15 as number | null, label: "最近15天" },
  { days: 30 as number | null, label: "最近30天" },
];

export function LogsPage(props: LogsPageProps) {
  const { store } = props;
  const p = () => getPalette(store.darkMode());
  const filterTaskId = signal<number | null>(null);
  const filterStatus = signal<number | null>(null);
  const filterDays = signal<number | null>(null);
  const searchQuery = signal<string>("");
  const confirmClear = signal<boolean>(false);

  const runQuery = () => {
    store.queryLogs({
      taskId: filterTaskId(),
      status: filterStatus(),
      days: filterDays(),
      searchQuery: searchQuery(),
      limit: 200,
    });
  };

  return (
    <View testID="logs-page" style={{ flex: 1, padding: 20, gap: 14 }}>
      {/* Header */}
      <View
        style={{
          flexDirection: "row",
          alignItems: "center",
          justifyContent: "space-between",
        }}
      >
        <View style={{ gap: 2 }}>
          <Text
            style={{
              fontSize: 20,
              fontWeight: "700",
              color: p().textPrimary,
            }}
          >
            同步日志
          </Text>
          <Text style={{ fontSize: 12, color: p().textMuted }}>
            {`共 ${store.logs().length} 条记录`}
          </Text>
        </View>

        <View style={{ flexDirection: "row", gap: 8 }}>
          <View
            testID="btn-export-logs"
            onPress={() => store.exportLogs()}
            style={{
              paddingHorizontal: 12,
              paddingVertical: 7,
              borderRadius: 8,
              backgroundColor: p().surface,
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
              导出日志文件
            </Text>
          </View>

          {confirmClear() ? (
            <View style={{ flexDirection: "row", gap: 6 }}>
              <View
                testID="btn-confirm-clear-logs"
                onPress={() => {
                  store.clearLogs();
                  confirmClear.set(false);
                }}
                style={{
                  paddingHorizontal: 12,
                  paddingVertical: 7,
                  borderRadius: 8,
                  backgroundColor: p().danger,
                }}
              >
                <Text
                  style={{ fontSize: 12, fontWeight: "600", color: "#FFFFFF" }}
                >
                  确定清除
                </Text>
              </View>
              <View
                onPress={() => confirmClear.set(false)}
                style={{
                  paddingHorizontal: 10,
                  paddingVertical: 7,
                  borderRadius: 8,
                  backgroundColor: p().surfaceAlt,
                }}
              >
                <Text style={{ fontSize: 12, color: p().textSecondary }}>
                  取消
                </Text>
              </View>
            </View>
          ) : (
            <View
              testID="btn-clear-logs"
              onPress={() => confirmClear.set(true)}
              style={{
                paddingHorizontal: 12,
                paddingVertical: 7,
                borderRadius: 8,
                backgroundColor: p().dangerSoft,
              }}
            >
              <Text
                style={{ fontSize: 12, fontWeight: "600", color: p().danger }}
              >
                清空所有日志
              </Text>
            </View>
          )}
        </View>
      </View>

      {/* Filter Bar */}
      <View
        style={{
          padding: 12,
          borderRadius: 10,
          backgroundColor: p().surface,
          borderWidth: 1,
          borderColor: p().border,
          gap: 10,
        }}
      >
        <View style={{ flexDirection: "row", gap: 8, alignItems: "center" }}>
          <View style={{ flex: 1 }}>
            <Input
              testID="input-search-logs"
              value={searchQuery()}
              placeholder="搜索文件名称或路径"
              onChange={(e) => {
                searchQuery.set(e.value);
                runQuery();
              }}
            />
          </View>

          {STATUS_OPTS.map((opt) => (
            <View
              onPress={() => {
                filterStatus.set(opt.val);
                runQuery();
              }}
              style={{
                paddingHorizontal: 10,
                paddingVertical: 7,
                borderRadius: 6,
                backgroundColor:
                  filterStatus() === opt.val ? p().primarySoft : p().surfaceAlt,
              }}
            >
              <Text
                style={{
                  fontSize: 12,
                  fontWeight: "600",
                  color:
                    filterStatus() === opt.val ? p().primary : p().textSecondary,
                }}
              >
                {opt.label}
              </Text>
            </View>
          ))}
        </View>

        <View
          style={{
            flexDirection: "row",
            alignItems: "center",
            justifyContent: "space-between",
            flexWrap: "wrap",
            gap: 8,
          }}
        >
          <View style={{ flexDirection: "row", gap: 6, alignItems: "center" }}>
            <Text style={{ fontSize: 11, color: p().textMuted }}>时间范围:</Text>
            {DAY_OPTS.map((d) => (
              <View
                onPress={() => {
                  filterDays.set(d.days);
                  runQuery();
                }}
                style={{
                  paddingHorizontal: 8,
                  paddingVertical: 4,
                  borderRadius: 6,
                  backgroundColor:
                    filterDays() === d.days ? p().primarySoft : p().surfaceAlt,
                }}
              >
                <Text
                  style={{
                    fontSize: 11,
                    fontWeight: "600",
                    color:
                      filterDays() === d.days ? p().primary : p().textSecondary,
                  }}
                >
                  {d.label}
                </Text>
              </View>
            ))}
          </View>

          <View style={{ flexDirection: "row", gap: 6, alignItems: "center" }}>
            <View
              onPress={() => {
                filterTaskId.set(null);
                runQuery();
              }}
              style={{
                paddingHorizontal: 8,
                paddingVertical: 4,
                borderRadius: 6,
                backgroundColor:
                  filterTaskId() === null ? p().primarySoft : p().surfaceAlt,
              }}
            >
              <Text
                style={{
                  fontSize: 11,
                  color:
                    filterTaskId() === null ? p().primary : p().textSecondary,
                }}
              >
                全部任务
              </Text>
            </View>
            {store.tasks().map((t) => (
              <View
                onPress={() => {
                  filterTaskId.set(t.id);
                  runQuery();
                }}
                style={{
                  paddingHorizontal: 8,
                  paddingVertical: 4,
                  borderRadius: 6,
                  backgroundColor:
                    filterTaskId() === t.id ? p().primarySoft : p().surfaceAlt,
                }}
              >
                <Text
                  style={{
                    fontSize: 11,
                    color:
                      filterTaskId() === t.id ? p().primary : p().textSecondary,
                  }}
                >
                  {t.name}
                </Text>
              </View>
            ))}
          </View>
        </View>
      </View>

      {/* Log Table */}
      <View
        style={{
          flex: 1,
          borderRadius: 12,
          backgroundColor: p().surface,
          borderWidth: 1,
          borderColor: p().border,
          overflow: "hidden",
        }}
      >
        {/* Table Header */}
        <View
          style={{
            flexDirection: "row",
            paddingHorizontal: 14,
            paddingVertical: 10,
            backgroundColor: p().surfaceAlt,
            borderBottomWidth: 1,
            borderBottomColor: p().border,
          }}
        >
          <Text
            style={{
              flex: 2.2,
              fontSize: 11,
              fontWeight: "700",
              color: p().textMuted,
            }}
          >
            文件名称
          </Text>
          <Text
            style={{
              flex: 1.2,
              fontSize: 11,
              fontWeight: "700",
              color: p().textMuted,
            }}
          >
            任务
          </Text>
          <Text
            style={{
              flex: 0.9,
              fontSize: 11,
              fontWeight: "700",
              color: p().textMuted,
            }}
          >
            事件
          </Text>
          <Text
            style={{
              flex: 0.8,
              fontSize: 11,
              fontWeight: "700",
              color: p().textMuted,
            }}
          >
            状态
          </Text>
          <Text
            style={{
              flex: 1.3,
              fontSize: 11,
              fontWeight: "700",
              color: p().textMuted,
            }}
          >
            时间
          </Text>
        </View>

        <Scroll style={{ flex: 1 }}>
          {store.logs().length === 0 ? (
            <View style={{ alignItems: "center", paddingVertical: 54, gap: 10 }}>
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
                style={{ width: 120, height: 100 }}
              />
              <Text style={{ fontSize: 13, color: p().textMuted }}>
                {searchQuery().trim() ? "没有匹配的日志记录" : "暂无日志"}
              </Text>
            </View>
          ) : (
            <View>
              {store.logs().map((row) => (
                <View
                  style={{
                    flexDirection: "row",
                    alignItems: "center",
                    paddingHorizontal: 14,
                    paddingVertical: 10,
                    borderBottomWidth: 1,
                    borderBottomColor: p().border,
                  }}
                >
                  <View
                    style={{
                      flex: 2.2,
                      flexDirection: "row",
                      alignItems: "center",
                      gap: 8,
                    }}
                  >
                    <Image
                      src={getFileIcon(row.name, row.isDir)}
                      style={{ width: 20, height: 20 }}
                    />
                    <View style={{ flex: 1 }}>
                      <Text
                        style={{
                          fontSize: 12,
                          fontWeight: "600",
                          color: p().textPrimary,
                          numberOfLines: 1,
                        }}
                      >
                        {row.name}
                      </Text>
                      <Text
                        style={{
                          fontSize: 10,
                          color: p().textMuted,
                          numberOfLines: 1,
                        }}
                      >
                        {row.isDir ? "目录" : formatBytes(row.fileSize)}
                      </Text>
                    </View>
                  </View>

                  <Text
                    style={{
                      flex: 1.2,
                      fontSize: 12,
                      color: p().textSecondary,
                      numberOfLines: 1,
                    }}
                  >
                    {row.taskName}
                  </Text>

                  <Text
                    style={{ flex: 0.9, fontSize: 12, color: p().textPrimary }}
                  >
                    {row.actionLabel}
                  </Text>

                  <View style={{ flex: 0.8 }}>
                    <Text
                      style={{
                        fontSize: 12,
                        fontWeight: "600",
                        color: row.status === 1 ? p().success : p().danger,
                      }}
                    >
                      {row.status === 1 ? "成功" : "失败"}
                    </Text>
                  </View>

                  <Text
                    style={{ flex: 1.3, fontSize: 11, color: p().textMuted }}
                  >
                    {formatTimestamp(row.createdAt)}
                  </Text>
                </View>
              ))}
            </View>
          )}
        </Scroll>
      </View>
    </View>
  );
}
