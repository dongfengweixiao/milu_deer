import { expect, open, test } from "nsh/test";
import { FN_CONNECT_UPGRADE_URL, formatRelativeTime } from "./TrayPopupWindow";

test("formatRelativeTime formats Chinese and English relative timestamps accurately", () => {
  const now = 1_750_000_000_000;
  expect(formatRelativeTime(now - 5_000, now, "zh-CN")).toBe("刚刚");
  expect(formatRelativeTime(now - 59_000, now, "zh-CN")).toBe("刚刚");
  expect(formatRelativeTime(now - 120_000, now, "zh-CN")).toBe("2分钟前");
  expect(formatRelativeTime(now - 3 * 3_600_000, now, "zh-CN")).toBe("3小时前");
  expect(formatRelativeTime(now - 2 * 86_400_000, now, "zh-CN")).toBe("2天前");

  expect(formatRelativeTime(now - 5_000, now, "en")).toBe("Just now");
  expect(formatRelativeTime(now - 120_000, now, "en")).toBe("2m ago");
  expect(formatRelativeTime(now - 3 * 3_600_000, now, "en")).toBe("3h ago");
  expect(formatRelativeTime(now - 2 * 86_400_000, now, "en")).toBe("2d ago");
});

test("TrayPopupWindow renders empty & populated layouts and wires all 4 footer actions", async () => {
  const app = await open("./__fixtures__/TrayPopupHarness.tsx", {
    platform: "windows",
    width: 320,
    height: 420,
    host: {},
  });

  // 1) Empty state (Screenshot 2026-12-12 173647.png)
  expect(app.shows("id:tray-popup-window")).toBe(true);
  expect(app.shows("id:tray-popup-empty")).toBe(true);
  expect(app.texts()).toContain("暂无同步任务");
  expect(app.texts()).toContain("设置");
  expect(app.texts()).toContain("打开应用");
  expect(app.texts()).toContain("升级FN权益");
  expect(app.texts()).toContain("退出");

  // 2) Populated task & recent transfer state (Screenshot 2026-12-12 180504.png)
  await app.host.send("setPopulated");
  expect(app.shows("id:tray-popup-list")).toBe(true);
  expect(app.texts()).toContain("同步完成");
  expect(app.texts()).toContain("milu_deer_icon.png");
  expect(app.texts()).toContain("tray_icon.svg");
  expect(app.texts()).toContain("已上传");
  expect(app.texts()).toContain("刚刚");

  // 3) 设置 -> switches store to settings tab and shows main window
  expect(app.window("target-main").state()?.visible ?? false).toBe(false);
  await app.press("id:tray-btn-settings");
  expect(app.window("target-main").state()?.visible).toBe(true);
  expect(app.accessibility("id:harness-telemetry")?.label).toContain("tab=setting");
  expect(app.accessibility("id:harness-telemetry")?.label).toContain("settings=1");

  // 4) 打开应用 -> restores hidden main window
  await app.host.send("hideTarget");
  expect(app.window("target-main").state()?.visible ?? false).toBe(false);
  await app.press("id:tray-btn-open-app");
  expect(app.window("target-main").state()?.visible).toBe(true);
  expect(app.accessibility("id:harness-telemetry")?.label).toContain("app=2");

  // 5) 升级FN权益 -> opens https://fnnas.com/fn-connect in system browser
  await app.press("id:tray-btn-upgrade-fn");
  expect(app.openedUrls()).toContain(FN_CONNECT_UPGRADE_URL);

  // 6) 退出 -> quits the application
  expect(app.quit()).toBe(false);
  await app.press("id:tray-btn-quit");
  expect(app.quit()).toBe(true);
});
