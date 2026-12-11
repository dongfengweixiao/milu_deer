// `nsh test` runs this file in a headless runner built with `milu-deer-native`.
import { expect, open, test } from "nsh/test";

test("walks 3-step onboarding, opens help URL, Connect NAS modal, LAN discovery modal, and tabs", async () => {
  const app = await open("./App.tsx", {
    platform: "windows",
    width: 960,
    height: 660,
  });

  // Shell & Step 1 of 3-step empty-state onboarding
  expect(app.texts()).toContain("Milu Deer");
  expect(app.texts()).toContain("同步任务");
  expect(app.texts()).toContain("同步日志");
  expect(app.texts()).toContain("设置");
  expect(app.texts()).toContain("使用前准备");
  expect(app.texts()).toContain("请先前往网页应用中心");
  expect(app.texts()).toContain("下载 【飞牛同步】");
  expect(app.texts()).toContain("1 / 3");
  expect(app.texts()).toContain("了解更多");
  expect(app.texts()).toContain("下一步");

  // Clicking 了解更多 opens the exact help page URL in the browser
  await app.press("id:guide-learn-more-btn");
  expect(app.openedUrls()).toContain("https://help.fnnas.com/articles/v1/sync/how-to-use");

  // Step 1 -> Step 2 -> back to Step 1 -> Step 2 -> Step 3
  await app.press("id:guide-next-btn");
  expect(app.texts()).toContain("飞牛同步可以");
  expect(app.texts()).toContain("将电脑与 NAS 连接");
  expect(app.texts()).toContain("保持数据一致性");
  expect(app.texts()).toContain("2 / 3");
  expect(app.texts()).toContain("上一步");

  await app.press("id:guide-prev-btn");
  expect(app.texts()).toContain("1 / 3");

  await app.press("id:guide-next-btn");
  await app.press("id:guide-next-btn");
  expect(app.texts()).toContain("飞牛同步 还可以");
  expect(app.texts()).toContain("文件支持按需同步");
  expect(app.texts()).toContain("释放电脑磁盘");
  expect(app.texts()).toContain("3 / 3");
  expect(app.texts()).toContain("创建同步任务");

  // Step 3: Clicking 创建同步任务 opens the "连接 NAS 设备" modal
  await app.press("id:guide-create-task-btn");
  expect(app.texts()).toContain("连接 NAS 设备");
  expect(app.texts()).toContain("HTTPS 安全访问 ： 已开启");
  expect(app.texts()).toContain("发现局域网内设备");

  // Toggle connection examples tooltip
  await app.press("id:btn-toggle-link-tips");
  expect(app.texts()).toContain("连接方式示例：");

  // Clicking 发现局域网内设备 opens the LAN discovery modal
  await app.press("id:btn-open-discover-modal");
  expect(app.texts()).toContain("发现局域网内设备");
  expect(app.texts()).toContain("找不到新设备？使用 IP 连接");

  // Clicking 找不到新设备？使用 IP 连接 returns to the "连接 NAS 设备" modal
  await app.press("id:btn-use-ip-instead");
  expect(app.texts()).toContain("HTTPS 安全访问 ： 已开启");
  expect(app.texts()).toContain("发现局域网内设备");

  // Close modal
  await app.press("id:close-connect-modal");
  expect(app.texts()).not.toContain("HTTPS 安全访问 ： 已开启");

  // Open Mini Transfer Bar drawer (/bar-page equivalent)
  await app.press("id:sidebar-minibar-btn");
  expect(app.texts()).toContain("传输与最近完成");
  await app.press("收起");

  // Switch to Sync Logs & Settings tabs
  await app.press("id:nav-log");
  expect(app.texts()).toContain("导出日志文件");
  expect(app.texts()).toContain("清空所有日志");

  await app.press("id:nav-setting");
  expect(app.texts()).toContain("全局限速设置");
  expect(app.texts()).toContain("同步日志删除规则");
  expect(app.texts()).toContain("保存设置");
});
