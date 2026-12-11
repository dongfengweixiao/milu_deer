import { Image, Scroll, signal, Text, View } from "nsh";
import { Input } from "nsh/base";
import {
  defaultFilterRule,
  type LocalDirItemDto,
  type RemoteDirEntryDto,
  type SyncMode,
} from "../../adapters/syncGateway";
import { ASSETS, getSyncModeImage } from "../assets";
import type { SyncStore } from "../state/createSyncStore";
import { getPalette } from "../theme";

export interface TaskWizardModalProps {
  store: SyncStore;
}

const MODE_CARDS: { mode: SyncMode; title: string; desc: string }[] = [
  {
    mode: "twoWay",
    title: "双向同步",
    desc: "任意一端文件修改时，另外一端将会实时同步修改",
  },
  {
    mode: "uploadOnly",
    title: "仅上传",
    desc: "仅计算机数据同步至 NAS。删除电脑端文件时，NAS 端文件将保留",
  },
  {
    mode: "downloadOnly",
    title: "仅下载",
    desc: "仅 NAS 数据同步至计算机。删除 NAS 端文件时，电脑端文件将保留",
  },
];

export function TaskWizardModal(props: TaskWizardModalProps) {
  const { store } = props;
  const p = () => getPalette(store.darkMode());
  const editing = store.editingTask();
  const initialAccounts = store.accounts();
  const defaultRule = editing ? editing.filterRule : defaultFilterRule();

  const step = signal<1 | 2 | 3>(1);
  const nasAccId = signal<number>(
    editing ? editing.nasAccId : initialAccounts[0]?.id ?? 0,
  );
  const taskName = signal<string>(
    editing ? editing.name : `同步任务 ${store.tasks().length + 1}`,
  );
  const nasPath = signal<string>(editing ? editing.nasPath : "");
  const pcPath = signal<string>(editing ? editing.pcPath : "");
  const mode = signal<SyncMode>(editing ? editing.mode : "twoWay");
  const openCloud = signal<boolean>(editing ? editing.openCloud : true);

  const ignoreDotfiles = signal<boolean>(defaultRule.ignoreDotfiles);
  const enableIgnoreExt = signal<boolean>(defaultRule.enableIgnoreExt);
  const ignoreExtsText = signal<string>(defaultRule.ignoreExtensions.join(","));
  const enableSizeLower = signal<boolean>(defaultRule.enableSizeLower);
  const sizeLowerKb = signal<string>(
    String(Math.max(1, Math.round(defaultRule.sizeLowerBound / 1024))),
  );
  const enableSizeUpper = signal<boolean>(defaultRule.enableSizeUpper);
  const sizeUpperMb = signal<string>(
    String(Math.max(1, Math.round(defaultRule.sizeUpperBound / (1024 * 1024)))),
  );
  const selectiveText = signal<string>(
    editing ? editing.selectivePaths.join(",") : "",
  );

  const remoteTab = signal<"mine" | "team">("mine");
  const remoteBrowsePath = signal<string>("");
  const remoteEntries = signal<RemoteDirEntryDto[]>([]);
  const newFolderName = signal<string>("");

  const localBrowsePath = signal<string>("");
  const localEntries = signal<LocalDirItemDto[]>(store.listLocalDirs(""));

  const loadRemote = (path: string, isTeam: boolean) => {
    const accId = nasAccId();
    if (!accId) return;
    remoteBrowsePath.set(path);
    remoteEntries.set(store.listRemoteDirs(accId, path, isTeam));
  };

  const loadLocal = (path: string) => {
    localBrowsePath.set(path);
    localEntries.set(store.listLocalDirs(path));
  };

  if (nasAccId() > 0) {
    remoteEntries.set(store.listRemoteDirs(nasAccId(), "", false));
  }

  const handleSubmit = () => {
    const exts = ignoreExtsText()
      .split(",")
      .map((s) => s.trim().replace(/^\./, ""))
      .filter((s) => s.length > 0);
    const lowerKb = Math.max(1, Number.parseInt(sizeLowerKb(), 10) || 10);
    const upperMb = Math.max(1, Number.parseInt(sizeUpperMb(), 10) || 10240);
    const selective = selectiveText()
      .split(",")
      .map((s) => s.trim())
      .filter((s) => s.length > 0);

    const filterRule = {
      ignoreDotfiles: ignoreDotfiles(),
      enableIgnoreExt: enableIgnoreExt(),
      ignoreExtensions: exts,
      enableSizeLower: enableSizeLower(),
      sizeLowerBound: lowerKb * 1024,
      enableSizeUpper: enableSizeUpper(),
      sizeUpperBound: upperMb * 1024 * 1024,
    };

    if (editing) {
      store.updateTask({
        taskId: editing.id,
        name: taskName(),
        mode: mode(),
        nasPath: nasPath(),
        pcPath: pcPath(),
        openCloud: openCloud(),
        filterRule,
        selectivePaths: selective,
      });
    } else {
      store.createTask({
        nasAccId: nasAccId(),
        name: taskName(),
        mode: mode(),
        nasPath: nasPath(),
        pcPath: pcPath(),
        openCloud: openCloud(),
        filterRule,
        selectivePaths: selective,
      });
    }
  };

  return (
    <View
      testID="task-wizard-modal"
      style={{
        position: "absolute",
        top: 0,
        right: 0,
        bottom: 0,
        left: 0,
        backgroundColor: p().backdrop,
        alignItems: "center",
        justifyContent: "center",
        padding: 18,
      }}
    >
      <View
        style={{
          width: 720,
          maxHeight: 610,
          backgroundColor: p().surface,
          borderRadius: 12,
          borderWidth: 1,
          borderColor: p().border,
          padding: 20,
          gap: 14,
        }}
      >
        {/* Header + Stepper */}
        <View
          style={{
            flexDirection: "row",
            alignItems: "center",
            justifyContent: "space-between",
          }}
        >
          <Text
            style={{
              fontSize: 17,
              fontWeight: "700",
              color: p().textPrimary,
            }}
          >
            {editing ? "编辑同步任务" : "创建同步任务"}
          </Text>
          <View style={{ flexDirection: "row", gap: 6, alignItems: "center" }}>
            {[
              { id: 1 as const, label: "1. 同步路径" },
              { id: 2 as const, label: "2. 同步模式" },
              { id: 3 as const, label: "3. 过滤规则" },
            ].map((s) => (
              <View
                onPress={() => step.set(s.id)}
                style={{
                  paddingHorizontal: 10,
                  paddingVertical: 5,
                  borderRadius: 999,
                  backgroundColor:
                    step() === s.id ? p().primarySoft : p().surfaceAlt,
                }}
              >
                <Text
                  style={{
                    fontSize: 11,
                    fontWeight: "600",
                    color: step() === s.id ? p().primary : p().textMuted,
                  }}
                >
                  {s.label}
                </Text>
              </View>
            ))}
          </View>
        </View>

        <Scroll style={{ maxHeight: 455 }}>
          {step() === 1 ? (
            <View style={{ gap: 12 }}>
              {/* Task Name & Account Selector */}
              <View style={{ flexDirection: "row", gap: 12 }}>
                <View style={{ flex: 1, gap: 5 }}>
                  <Text
                    style={{
                      fontSize: 12,
                      fontWeight: "600",
                      color: p().textSecondary,
                    }}
                  >
                    任务名称（最多 32 字符）
                  </Text>
                  <Input
                    testID="input-task-name"
                    value={taskName()}
                    placeholder="请输入任务名称"
                    onChange={(e) => taskName.set(e.value)}
                  />
                </View>
                <View style={{ flex: 1, gap: 5 }}>
                  <Text
                    style={{
                      fontSize: 12,
                      fontWeight: "600",
                      color: p().textSecondary,
                    }}
                  >
                    同步设备
                  </Text>
                  <View style={{ flexDirection: "row", gap: 6, flexWrap: "wrap" }}>
                    {store.accounts().map((acc) => (
                      <View
                        onPress={() => {
                          nasAccId.set(acc.id);
                          loadRemote("", remoteTab() === "team");
                        }}
                        style={{
                          paddingHorizontal: 10,
                          paddingVertical: 8,
                          borderRadius: 8,
                          borderWidth: 1,
                          borderColor:
                            nasAccId() === acc.id ? p().primary : p().border,
                          backgroundColor:
                            nasAccId() === acc.id
                              ? p().primarySoft
                              : p().surfaceAlt,
                        }}
                      >
                        <Text
                          style={{
                            fontSize: 12,
                            fontWeight: "600",
                            color:
                              nasAccId() === acc.id
                                ? p().primary
                                : p().textPrimary,
                          }}
                        >
                          {`${acc.nasName} (${acc.username})`}
                        </Text>
                      </View>
                    ))}
                  </View>
                </View>
              </View>

              {/* Dual Path Inputs */}
              <View style={{ flexDirection: "row", gap: 12 }}>
                <View style={{ flex: 1, gap: 5 }}>
                  <Text
                    style={{
                      fontSize: 12,
                      fontWeight: "600",
                      color: p().textSecondary,
                    }}
                  >
                    NAS 文件路径
                  </Text>
                  <Input
                    testID="input-nas-path"
                    value={nasPath()}
                    placeholder="选择或输入 NAS 路径（如 vol1/1000/文档）"
                    onChange={(e) => nasPath.set(e.value)}
                  />
                </View>
                <View style={{ flex: 1, gap: 5 }}>
                  <Text
                    style={{
                      fontSize: 12,
                      fontWeight: "600",
                      color: p().textSecondary,
                    }}
                  >
                    电脑文件路径（不能为盘符根目录）
                  </Text>
                  <Input
                    testID="input-pc-path"
                    value={pcPath()}
                    placeholder="如 C:\Users\demo\MiluSync"
                    onChange={(e) => pcPath.set(e.value)}
                  />
                </View>
              </View>

              {/* Dual Directory Browsers */}
              <View style={{ flexDirection: "row", gap: 12 }}>
                {/* Remote NAS Folder Browser */}
                <View
                  style={{
                    flex: 1,
                    borderRadius: 10,
                    borderWidth: 1,
                    borderColor: p().border,
                    backgroundColor: p().surfaceAlt,
                    padding: 10,
                    gap: 8,
                  }}
                >
                  <View
                    style={{
                      flexDirection: "row",
                      justifyContent: "space-between",
                      alignItems: "center",
                    }}
                  >
                    <View style={{ flexDirection: "row", gap: 6 }}>
                      <View
                        onPress={() => {
                          remoteTab.set("mine");
                          loadRemote("", false);
                        }}
                        style={{
                          paddingHorizontal: 8,
                          paddingVertical: 4,
                          borderRadius: 6,
                          backgroundColor:
                            remoteTab() === "mine" ? p().primarySoft : p().surface,
                        }}
                      >
                        <Text
                          style={{
                            fontSize: 11,
                            fontWeight: "600",
                            color:
                              remoteTab() === "mine"
                                ? p().primary
                                : p().textSecondary,
                          }}
                        >
                          我的文件
                        </Text>
                      </View>
                      <View
                        onPress={() => {
                          remoteTab.set("team");
                          loadRemote("", true);
                        }}
                        style={{
                          paddingHorizontal: 8,
                          paddingVertical: 4,
                          borderRadius: 6,
                          backgroundColor:
                            remoteTab() === "team" ? p().primarySoft : p().surface,
                        }}
                      >
                        <Text
                          style={{
                            fontSize: 11,
                            fontWeight: "600",
                            color:
                              remoteTab() === "team"
                                ? p().primary
                                : p().textSecondary,
                          }}
                        >
                          团队文件
                        </Text>
                      </View>
                    </View>
                    {remoteBrowsePath() ? (
                      <View
                        onPress={() => loadRemote("", remoteTab() === "team")}
                        style={{ paddingHorizontal: 6, paddingVertical: 3 }}
                      >
                        <Text style={{ fontSize: 11, color: p().primary }}>
                          返回根目录
                        </Text>
                      </View>
                    ) : null}
                  </View>

                  <View style={{ gap: 4 }}>
                    {remoteEntries()
                      .filter((e) => e.isDir)
                      .slice(0, 8)
                      .map((entry) => (
                        <View
                          style={{
                            flexDirection: "row",
                            alignItems: "center",
                            justifyContent: "space-between",
                            paddingHorizontal: 8,
                            paddingVertical: 6,
                            borderRadius: 6,
                            backgroundColor:
                              nasPath() === entry.path
                                ? p().primarySoft
                                : p().surface,
                          }}
                        >
                          <View
                            onPress={() => nasPath.set(entry.path)}
                            style={{
                              flex: 1,
                              flexDirection: "row",
                              alignItems: "center",
                              gap: 6,
                            }}
                          >
                            <Image
                              src={
                                entry.isTeam
                                  ? ASSETS.files.teamFolderIcon
                                  : ASSETS.files.userFolderIcon
                              }
                              style={{ width: 16, height: 16 }}
                            />
                            <Text
                              style={{
                                fontSize: 12,
                                color: p().textPrimary,
                                numberOfLines: 1,
                              }}
                            >
                              {entry.name}
                            </Text>
                          </View>
                          <View
                            onPress={() => loadRemote(entry.path, entry.isTeam)}
                            style={{ paddingHorizontal: 6, paddingVertical: 2 }}
                          >
                            <Text style={{ fontSize: 11, color: p().primary }}>
                              进入 ›
                            </Text>
                          </View>
                        </View>
                      ))}
                    {remoteEntries().filter((e) => e.isDir).length === 0 ? (
                      <Text
                        style={{ fontSize: 11, color: p().textMuted, padding: 6 }}
                      >
                        当前目录下暂无子文件夹
                      </Text>
                    ) : null}
                  </View>

                  {/* Inline Create Remote Folder */}
                  <View style={{ flexDirection: "row", gap: 6, alignItems: "center" }}>
                    <View style={{ flex: 1 }}>
                      <Input
                        value={newFolderName()}
                        placeholder="新建 NAS 目录名"
                        onChange={(e) => newFolderName.set(e.value)}
                      />
                    </View>
                    <View
                      onPress={() => {
                        const name = newFolderName().trim();
                        const base =
                          remoteBrowsePath() ||
                          nasPath() ||
                          `vol1/${store.accounts().find((a) => a.id === nasAccId())?.uid ?? 1000}`;
                        if (!name) return;
                        const full = `${base.replace(/\/$/, "")}/${name}`;
                        if (store.createRemoteDir(nasAccId(), full)) {
                          newFolderName.set("");
                          nasPath.set(full);
                          loadRemote(remoteBrowsePath(), remoteTab() === "team");
                        }
                      }}
                      style={{
                        paddingHorizontal: 10,
                        paddingVertical: 8,
                        borderRadius: 6,
                        backgroundColor: p().primarySoft,
                      }}
                    >
                      <Text
                        style={{
                          fontSize: 11,
                          fontWeight: "600",
                          color: p().primary,
                        }}
                      >
                        新建目录
                      </Text>
                    </View>
                  </View>
                </View>

                {/* Local PC Folder Browser */}
                <View
                  style={{
                    flex: 1,
                    borderRadius: 10,
                    borderWidth: 1,
                    borderColor: p().border,
                    backgroundColor: p().surfaceAlt,
                    padding: 10,
                    gap: 8,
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
                        fontSize: 12,
                        fontWeight: "600",
                        color: p().textPrimary,
                      }}
                    >
                      本地电脑文件夹
                    </Text>
                    {localBrowsePath() ? (
                      <View onPress={() => loadLocal("")}>
                        <Text style={{ fontSize: 11, color: p().primary }}>
                          常用位置
                        </Text>
                      </View>
                    ) : null}
                  </View>

                  <View style={{ gap: 4 }}>
                    {localEntries()
                      .slice(0, 8)
                      .map((item) => (
                        <View
                          style={{
                            flexDirection: "row",
                            alignItems: "center",
                            justifyContent: "space-between",
                            paddingHorizontal: 8,
                            paddingVertical: 6,
                            borderRadius: 6,
                            backgroundColor:
                              pcPath() === item.path
                                ? p().primarySoft
                                : p().surface,
                          }}
                        >
                          <View
                            onPress={() => pcPath.set(item.path)}
                            style={{
                              flex: 1,
                              flexDirection: "row",
                              alignItems: "center",
                              gap: 6,
                            }}
                          >
                            <Image
                              src={ASSETS.files.folderIcon}
                              style={{ width: 16, height: 16 }}
                            />
                            <Text
                              style={{
                                fontSize: 12,
                                color: p().textPrimary,
                                numberOfLines: 1,
                              }}
                            >
                              {item.name}
                            </Text>
                          </View>
                          <View
                            onPress={() => loadLocal(item.path)}
                            style={{ paddingHorizontal: 6, paddingVertical: 2 }}
                          >
                            <Text style={{ fontSize: 11, color: p().primary }}>
                              打开 ›
                            </Text>
                          </View>
                        </View>
                      ))}
                  </View>
                </View>
              </View>
            </View>
          ) : step() === 2 ? (
            <View style={{ gap: 14 }}>
              <Text
                style={{
                  fontSize: 13,
                  fontWeight: "600",
                  color: p().textPrimary,
                }}
              >
                选择同步方向
              </Text>
              <View style={{ flexDirection: "row", gap: 12 }}>
                {MODE_CARDS.map((card) => (
                  <View
                    testID={`mode-card-${card.mode}`}
                    onPress={() => mode.set(card.mode)}
                    style={{
                      flex: 1,
                      padding: 14,
                      borderRadius: 12,
                      borderWidth: mode() === card.mode ? 2 : 1,
                      borderColor:
                        mode() === card.mode ? p().primary : p().border,
                      backgroundColor:
                        mode() === card.mode ? p().primarySoft : p().surfaceAlt,
                      alignItems: "center",
                      gap: 10,
                    }}
                  >
                    <Image
                      src={getSyncModeImage(card.mode, store.darkMode())}
                      style={{ width: 150, height: 105 }}
                    />
                    <Text
                      style={{
                        fontSize: 14,
                        fontWeight: "700",
                        color:
                          mode() === card.mode ? p().primary : p().textPrimary,
                      }}
                    >
                      {card.title}
                    </Text>
                    <Text
                      style={{
                        fontSize: 11,
                        color: p().textSecondary,
                        textAlign: "center",
                      }}
                    >
                      {card.desc}
                    </Text>
                  </View>
                ))}
              </View>

              {/* On-demand Cloud Sync Toggle */}
              <View
                onPress={() => openCloud.set(!openCloud())}
                style={{
                  flexDirection: "row",
                  alignItems: "center",
                  justifyContent: "space-between",
                  padding: 14,
                  borderRadius: 10,
                  backgroundColor: p().surfaceAlt,
                  borderWidth: 1,
                  borderColor: p().border,
                }}
              >
                <View style={{ gap: 3 }}>
                  <Text
                    style={{
                      fontSize: 13,
                      fontWeight: "600",
                      color: p().textPrimary,
                    }}
                  >
                    按需同步（释放电脑磁盘空间）
                  </Text>
                  <Text style={{ fontSize: 11, color: p().textMuted }}>
                    开启后仅下载文件元数据占位，访问时按需拉取完整文件内容
                  </Text>
                </View>
                <View
                  style={{
                    paddingHorizontal: 12,
                    paddingVertical: 5,
                    borderRadius: 999,
                    backgroundColor: openCloud() ? p().primary : p().borderStrong,
                  }}
                >
                  <Text
                    style={{ fontSize: 11, fontWeight: "600", color: "#FFFFFF" }}
                  >
                    {openCloud() ? "已开启" : "已关闭"}
                  </Text>
                </View>
              </View>
            </View>
          ) : (
            <View style={{ gap: 12 }}>
              {/* Dotfiles */}
              <View
                onPress={() => ignoreDotfiles.set(!ignoreDotfiles())}
                style={{
                  flexDirection: "row",
                  alignItems: "center",
                  justifyContent: "space-between",
                  padding: 12,
                  borderRadius: 10,
                  backgroundColor: p().surfaceAlt,
                  borderWidth: 1,
                  borderColor: p().border,
                }}
              >
                <View style={{ gap: 2 }}>
                  <Text
                    style={{
                      fontSize: 13,
                      fontWeight: "600",
                      color: p().textPrimary,
                    }}
                  >
                    排除隐藏文件
                  </Text>
                  <Text style={{ fontSize: 11, color: p().textMuted }}>
                    排除前缀带 “.” 的隐藏文件和文件夹（如 .DS_Store、.git）
                  </Text>
                </View>
                <Text
                  style={{
                    fontSize: 12,
                    fontWeight: "700",
                    color: ignoreDotfiles() ? p().primary : p().textMuted,
                  }}
                >
                  {ignoreDotfiles() ? "已启用" : "未启用"}
                </Text>
              </View>

              {/* Extensions */}
              <View
                style={{
                  padding: 12,
                  borderRadius: 10,
                  backgroundColor: p().surfaceAlt,
                  borderWidth: 1,
                  borderColor: p().border,
                  gap: 8,
                }}
              >
                <View
                  onPress={() => enableIgnoreExt.set(!enableIgnoreExt())}
                  style={{
                    flexDirection: "row",
                    justifyContent: "space-between",
                    alignItems: "center",
                  }}
                >
                  <Text
                    style={{
                      fontSize: 13,
                      fontWeight: "600",
                      color: p().textPrimary,
                    }}
                  >
                    排除文件类型
                  </Text>
                  <Text
                    style={{
                      fontSize: 12,
                      fontWeight: "700",
                      color: enableIgnoreExt() ? p().primary : p().textMuted,
                    }}
                  >
                    {enableIgnoreExt() ? "已启用" : "未启用"}
                  </Text>
                </View>
                <Input
                  value={ignoreExtsText()}
                  placeholder="多个扩展名用英文逗号分隔，如 lnk,pst,swp"
                  onChange={(e) => ignoreExtsText.set(e.value)}
                />
                <Text style={{ fontSize: 11, color: p().textMuted }}>
                  提示：tmp 和 temp 临时文件会始终由系统自动过滤。
                </Text>
              </View>

              {/* File Size Bounds */}
              <View style={{ flexDirection: "row", gap: 12 }}>
                <View
                  style={{
                    flex: 1,
                    padding: 12,
                    borderRadius: 10,
                    backgroundColor: p().surfaceAlt,
                    borderWidth: 1,
                    borderColor: p().border,
                    gap: 8,
                  }}
                >
                  <View
                    onPress={() => enableSizeLower.set(!enableSizeLower())}
                    style={{
                      flexDirection: "row",
                      justifyContent: "space-between",
                    }}
                  >
                    <Text
                      style={{
                        fontSize: 12,
                        fontWeight: "600",
                        color: p().textPrimary,
                      }}
                    >
                      排除小于 (KB)
                    </Text>
                    <Text
                      style={{
                        fontSize: 11,
                        fontWeight: "700",
                        color: enableSizeLower() ? p().primary : p().textMuted,
                      }}
                    >
                      {enableSizeLower() ? "启用" : "关闭"}
                    </Text>
                  </View>
                  <Input
                    value={sizeLowerKb()}
                    placeholder="10"
                    onChange={(e) => sizeLowerKb.set(e.value)}
                  />
                </View>

                <View
                  style={{
                    flex: 1,
                    padding: 12,
                    borderRadius: 10,
                    backgroundColor: p().surfaceAlt,
                    borderWidth: 1,
                    borderColor: p().border,
                    gap: 8,
                  }}
                >
                  <View
                    onPress={() => enableSizeUpper.set(!enableSizeUpper())}
                    style={{
                      flexDirection: "row",
                      justifyContent: "space-between",
                    }}
                  >
                    <Text
                      style={{
                        fontSize: 12,
                        fontWeight: "600",
                        color: p().textPrimary,
                      }}
                    >
                      排除大于 (MB，上限 &lt; 100GB)
                    </Text>
                    <Text
                      style={{
                        fontSize: 11,
                        fontWeight: "700",
                        color: enableSizeUpper() ? p().primary : p().textMuted,
                      }}
                    >
                      {enableSizeUpper() ? "启用" : "关闭"}
                    </Text>
                  </View>
                  <Input
                    value={sizeUpperMb()}
                    placeholder="10240"
                    onChange={(e) => sizeUpperMb.set(e.value)}
                  />
                </View>
              </View>

              {/* Selective Sync */}
              <View
                style={{
                  padding: 12,
                  borderRadius: 10,
                  backgroundColor: p().surfaceAlt,
                  borderWidth: 1,
                  borderColor: p().border,
                  gap: 6,
                }}
              >
                <Text
                  style={{
                    fontSize: 13,
                    fontWeight: "600",
                    color: p().textPrimary,
                  }}
                >
                  选择性同步子目录（留空则同步全部子目录）
                </Text>
                <Input
                  value={selectiveText()}
                  placeholder="用逗号分隔需要同步的相对路径，例如：文档,照片/2026"
                  onChange={(e) => selectiveText.set(e.value)}
                />
              </View>
            </View>
          )}
        </Scroll>

        {/* Footer Buttons */}
        <View
          style={{
            flexDirection: "row",
            justifyContent: "space-between",
            alignItems: "center",
            paddingTop: 4,
          }}
        >
          <View
            onPress={() => store.closeTaskWizard()}
            style={{
              paddingHorizontal: 14,
              paddingVertical: 8,
              borderRadius: 8,
              backgroundColor: p().surfaceAlt,
            }}
          >
            <Text style={{ fontSize: 13, color: p().textSecondary }}>取消</Text>
          </View>

          <View style={{ flexDirection: "row", gap: 8 }}>
            {step() > 1 ? (
              <View
                onPress={() => step.set((step() - 1) as 1 | 2 | 3)}
                style={{
                  paddingHorizontal: 14,
                  paddingVertical: 8,
                  borderRadius: 8,
                  backgroundColor: p().surfaceAlt,
                }}
              >
                <Text style={{ fontSize: 13, color: p().textPrimary }}>
                  上一步
                </Text>
              </View>
            ) : null}

            {step() < 3 ? (
              <View
                testID="wizard-next-btn"
                onPress={() => step.set((step() + 1) as 1 | 2 | 3)}
                style={{
                  paddingHorizontal: 18,
                  paddingVertical: 8,
                  borderRadius: 8,
                  backgroundColor: p().primary,
                }}
              >
                <Text style={{ fontSize: 13, fontWeight: "600", color: "#FFFFFF" }}>
                  下一步
                </Text>
              </View>
            ) : (
              <View
                testID="wizard-submit-btn"
                onPress={handleSubmit}
                style={{
                  paddingHorizontal: 20,
                  paddingVertical: 8,
                  borderRadius: 8,
                  backgroundColor: p().primary,
                }}
              >
                <Text style={{ fontSize: 13, fontWeight: "600", color: "#FFFFFF" }}>
                  {editing ? "保存修改" : "创建任务"}
                </Text>
              </View>
            )}
          </View>
        </View>
      </View>
    </View>
  );
}
