// `nsh test` runs this file against an isolated in-memory harness (zero host storage/keyring I/O).
import { expect, open, test } from "nsh/test";

const HARNESS = "./src/presentation/pages/__fixtures__/AppShellHarness.tsx";

test("empty state: walks 3-step onboarding, Connect NAS modal, LAN discovery, and sidebar checks", async () => {
  const app = await open(HARNESS, {
    platform: "windows",
    width: 960,
    height: 660,
    locale: "zh-CN",
    host: { params: { mode: "empty" } },
  });

  expect(app.texts()).toContain("麋鹿");
  expect(app.texts()).toContain("同步任务");
  expect(app.texts()).toContain("同步日志");
  expect(app.texts()).toContain("设置");

  // Empty-state 3-step onboarding flow
  expect(app.shows("id:tasks-empty-state")).toBe(true);
  expect(app.texts()).toContain("使用前准备");
  expect(app.texts()).toContain("1 / 3");
  await app.press("id:guide-learn-more-btn");
  expect(app.openedUrls()).toContain(
    "https://help.fnnas.com/articles/v1/sync/how-to-use",
  );

  await app.press("id:guide-next-btn");
  expect(app.texts()).toContain("2 / 3");
  await app.press("id:guide-next-btn");
  expect(app.texts()).toContain("3 / 3");

  // Step 3 opens Connect NAS modal -> Discover LAN modal -> back to IP connect
  await app.press("id:guide-create-task-btn");
  expect(app.texts()).toContain("连接 NAS 设备");
  expect(app.texts()).toContain("HTTPS 安全访问 ： 已开启");
  await app.press("id:btn-open-discover-modal");
  expect(app.texts()).toContain("发现局域网内设备");
  expect(app.texts()).toContain("找不到新设备？使用 IP 连接");
  await app.press("id:btn-use-ip-instead");
  expect(app.texts()).toContain("HTTPS 安全访问 ： 已开启");
  await app.press("id:close-connect-modal");

  // Verify sidebar keeps clean layout without extra utility widgets
  expect(app.shows("id:sidebar-nas-card")).toBe(false);
  expect(app.shows("id:sidebar-minibar-btn")).toBe(false);
  expect(app.shows("id:sidebar-theme-btn")).toBe(false);
  expect(app.shows("id:sidebar-create-task-btn")).toBe(true);
});

test("connected NAS: supports grouped tasks, 3-step wizard, sub-modals, logs, and settings", async () => {
  const app = await open(HARNESS, {
    platform: "windows",
    width: 960,
    height: 660,
    locale: "zh-CN",
    host: { params: { mode: "connected" } },
  });

  expect(app.shows("id:tasks-empty-state")).toBe(false);
  expect(app.texts()).toContain("DemoNAS");
  expect(app.texts()).toContain("Documents");

  // Open task wizard
  await app.press("id:sidebar-create-task-btn");
  expect(app.texts()).toContain("创建同步任务");
  expect(app.texts()).toContain("已连接 NAS");

  // Step 1 -> Step 2 (规则设置)
  await app.press("id:wizard-step1-next");
  expect(app.texts()).toContain("双向同步");
  expect(app.texts()).toContain("仅下载");
  expect(app.texts()).toContain("仅上传");
  expect(app.texts()).toContain("按需同步");
  expect(app.texts()).toContain("更多说明");

  // Clicking 更多说明 opens on-demand-sync help URL
  await app.press("id:wizard-on-demand-help-btn");
  expect(app.openedUrls()).toContain(
    "https://help.fnnas.com/articles/v1/sync/on-demand-sync",
  );

  // Switching to 仅下载 / 仅上传 displays 镜像同步 and dynamic hint copy
  await app.press("id:wizard-mode-downloadOnly");
  expect(app.texts()).toContain("镜像同步");
  expect(app.texts()).not.toContain("按需同步");
  expect(app.texts()).toContain(
    "* 仅NAS数据同步至计算机。删除NAS端文件时，电脑端文件将保留。",
  );
  await app.press("id:wizard-open-mirror-checkbox");
  expect(app.texts()).toContain(
    "* 仅NAS数据同步至计算机。删除NAS端文件时，电脑端文件将同步删除。",
  );

  await app.press("id:wizard-mode-uploadOnly");
  expect(app.texts()).toContain("镜像同步");
  expect(app.texts()).toContain(
    "* 仅设备端数据同步至NAS。删除设备端文件时，NAS端文件将同步删除。",
  );
  await app.press("id:wizard-open-mirror-checkbox");
  expect(app.texts()).toContain(
    "* 仅设备端数据同步至NAS。删除设备端文件时，NAS端文件将保留。",
  );

  // Back to 双向同步, enter task name, advance to Step 3 (同步路径)
  await app.press("id:wizard-mode-twoWay");
  await app.type("id:wizard-task-name-input", "DemoSync");
  await app.press("id:wizard-step2-next");
  expect(app.texts()).toContain("电脑文件路径");
  expect(app.texts()).toContain("NAS 文件路径");
  expect(app.texts()).toContain("过滤规则");

  // Open Filter Rules modal -> check 规则设置 & 选择性同步 tabs
  await app.press("id:wizard-open-filter-btn");
  expect(app.texts()).toContain("排除小于");
  expect(app.texts()).toContain("排除大于");
  expect(app.texts()).toContain("排除文件类型");
  await app.press("id:filter-tab-selective");
  expect(app.texts()).toContain("双向同步");
  await app.press("id:filter-modal-confirm-btn");

  // Open NAS Folder Picker modal -> open New Folder modal -> close cleanly
  await app.press("id:wizard-pick-nas-path");
  expect(app.texts()).toContain("选择文件夹");
  expect(app.texts()).toContain("我的文件");
  expect(app.texts()).toContain("团队文件");
  await app.press("id:nas-picker-new-folder-btn");
  expect(app.texts()).toContain("新建目录");
  expect(app.texts()).toContain("文件夹位置");
  await app.press("id:close-new-folder-modal");
  await app.press("id:close-nas-picker-modal");

  // Close wizard
  await app.press("id:close-task-wizard");

  // Verify Sync Logs and Settings tabs
  await app.press("id:nav-log");
  expect(app.texts()).toContain("导出日志文件");

  await app.press("id:nav-setting");
  expect(app.texts()).toContain("全局限速设置");
  expect(app.texts()).toContain("同步日志删除规则");
  expect(app.texts()).toContain("最大上传速度");
  expect(app.texts()).toContain("最大下载速度");
  expect(app.texts()).toContain("KB/s");
  expect(app.texts()).toContain("日志保存数量");
  expect(app.texts()).toContain("日志保存时间");

  // Verify speed limit checkbox toggles input field enabled/disabled state cleanly
  expect(app.enabled("label:最大上传速度")).toBe(false);
  await app.press("id:settings-upload-limit-checkbox");
  expect(app.enabled("label:最大上传速度")).toBe(true);
  await app.press("id:settings-upload-limit-checkbox");
  expect(app.enabled("label:最大上传速度")).toBe(false);

  // Verify log retention dropdowns open and display original preset options
  await app.press("id:settings-log-count-select");
  expect(app.texts()).toContain("300 万条");
  expect(app.texts()).toContain("500 万条");
  await app.keyboard.press("escape");
  await app.press("id:settings-log-day-select");
  expect(app.texts()).toContain("30 天");
  expect(app.texts()).toContain("360 天");
  await app.keyboard.press("escape");
});

test("keeps app alive in system tray when main window closes and restores on reopen", async () => {
  const app = await open(HARNESS, {
    platform: "windows",
    width: 960,
    height: 660,
    locale: "zh-CN",
    host: { params: { mode: "empty" } },
  });

  expect(app.windowIds()).toEqual(["main"]);
  expect(app.window("main").state()?.visible).toBe(true);

  await app.window("main").pressClose();
  expect(app.quit()).toBe(false);
  expect(app.window("main").state()?.visible).toBe(false);

  await app.reopen();
  expect(app.window("main").state()?.visible).toBe(true);
});

test("supports desktop keyboard shortcuts and light/dark semantic token switching", async () => {
  const app = await open(HARNESS, {
    platform: "windows",
    width: 960,
    height: 660,
    locale: "zh-CN",
    host: { params: { mode: "connected" } },
  });

  // Start on Tasks tab in dark mode (mock default)
  expect(app.shows("id:tasks-page")).toBe(true);
  const darkBg = app.viewStyle("id:milu-shell-root")?.backgroundColor;
  expect(darkBg).toBe("#171a1fff");

  // mod+2 -> Logs tab, mod+3 -> Settings tab, mod+1 -> Tasks tab, mod+, -> Settings tab
  await app.keyboard.press("mod+2");
  expect(app.shows("id:logs-page")).toBe(true);

  await app.keyboard.press("mod+3");
  expect(app.shows("id:settings-page")).toBe(true);

  // Toggle dark mode off -> root surface background switches to light semantic token
  await app.press("id:settings-switch-dark-mode");
  const lightBg = app.viewStyle("id:milu-shell-root")?.backgroundColor;
  expect(lightBg).toBe("#ffffffff");

  await app.keyboard.press("mod+1");
  expect(app.shows("id:tasks-page")).toBe(true);

  await app.keyboard.press("mod+,");
  expect(app.shows("id:settings-page")).toBe(true);

  // mod+f jumps to Logs tab
  await app.keyboard.press("mod+f");
  expect(app.shows("id:logs-page")).toBe(true);

  // mod+n opens Task Wizard when an account is connected; Escape closes it
  await app.keyboard.press("mod+n");
  expect(app.shows("id:task-wizard-modal")).toBe(true);
  await app.keyboard.press("escape");
  await app.waitFor("id:task-wizard-modal", { state: "gone" });
});
