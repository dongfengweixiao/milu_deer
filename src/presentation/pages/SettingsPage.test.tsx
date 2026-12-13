import { expect, open, test } from "nsh/test";

test("SettingsPage general options use Switch controls and toggle accurately", async () => {
  const app = await open("./__fixtures__/SettingsPageHarness.tsx", {
    platform: "windows",
    width: 960,
    height: 660,
  });

  expect(app.shows("id:settings-page")).toBe(true);

  // Old flip-button text must not appear
  expect(app.texts()).not.toContain("已开启");
  expect(app.texts()).not.toContain("已关闭");

  // All 3 items render as accessible switches with proper layout
  const autoStartNode = app.accessibility("id:settings-switch-auto-start");
  const autoUpdateNode = app.accessibility("id:settings-switch-auto-update");
  const darkModeNode = app.accessibility("id:settings-switch-dark-mode");

  expect(autoStartNode).not.toBeNull();
  expect(autoStartNode!.role).toBe("switch");
  expect(autoStartNode!.name).toBe("开机时自动启动");
  expect(autoStartNode!.checked).toBe("false");

  expect(autoUpdateNode).not.toBeNull();
  expect(autoUpdateNode!.role).toBe("switch");
  expect(autoUpdateNode!.name).toBe("有新版本时自动更新");
  expect(autoUpdateNode!.checked).toBe("false");

  expect(darkModeNode).not.toBeNull();
  expect(darkModeNode!.role).toBe("switch");
  expect(darkModeNode!.name).toBe("深色外观模式");
  expect(darkModeNode!.checked).toBe("true");

  const switchLayout = app.layout("id:settings-switch-auto-start");
  expect(switchLayout).not.toBeNull();
  expect(switchLayout!.width).toBe(40);
  expect(switchLayout!.height).toBe(22);

  // Toggle 开机时自动启动 -> true
  await app.press("id:settings-switch-auto-start");
  expect(app.accessibility("id:settings-switch-auto-start")?.checked).toBe("true");

  // Toggle 有新版本时自动更新 -> true
  await app.press("id:settings-switch-auto-update");
  expect(app.accessibility("id:settings-switch-auto-update")?.checked).toBe("true");

  // Toggle 深色外观模式 -> false (takes effect immediately)
  await app.press("id:settings-switch-dark-mode");
  expect(app.accessibility("id:settings-switch-dark-mode")?.checked).toBe("false");
  expect(app.accessibility("id:settings-harness-telemetry")?.label).toContain("uiDark=false");
  expect(app.accessibility("id:settings-harness-telemetry")?.label).toContain("darkMode=false");

  // Save settings persists autoStart & autoUpdate along with darkMode
  await app.press("id:btn-save-settings");
  expect(app.accessibility("id:settings-harness-telemetry")?.label).toBe(
    "autoStart=true,autoUpdate=true,darkMode=false;uiDark=false",
  );

  // Bottom card shows "版本更新" and "检查更新" when update checking is enabled
  expect(app.shows("id:settings-version-card")).toBe(true);
  expect(app.texts()).toContain("版本更新");
  expect(app.texts()).not.toContain("关于");
  expect(app.shows("id:btn-check-update")).toBe(true);
  expect(app.texts()).toContain("检查更新");

  // Toggling 开机时自动启动 back off -> false
  await app.press("id:settings-switch-auto-start");
  expect(app.accessibility("id:settings-switch-auto-start")?.checked).toBe("false");
});

test("SettingsPage hides auto-update and check-update UI when update checking is disabled at build time", async () => {
  const app = await open("./__fixtures__/SettingsPageHarness.tsx", {
    platform: "windows",
    width: 960,
    height: 660,
    host: {
      params: { updateCheckEnabled: false },
    },
  });

  expect(app.shows("id:settings-page")).toBe(true);

  // "有新版本时自动更新" switch is hidden; the other two switches remain
  expect(app.shows("id:settings-switch-auto-start")).toBe(true);
  expect(app.shows("id:settings-switch-auto-update")).toBe(false);
  expect(app.shows("id:settings-switch-dark-mode")).toBe(true);
  expect(app.texts()).not.toContain("有新版本时自动更新");

  // Bottom card title becomes "关于" and hides "检查更新" button
  expect(app.shows("id:settings-version-card")).toBe(true);
  expect(app.texts()).toContain("关于");
  expect(app.texts()).not.toContain("版本更新");
  expect(app.shows("id:btn-check-update")).toBe(false);
  expect(app.texts()).not.toContain("检查更新");

  // Saving settings keeps autoUpdate=false
  await app.press("id:settings-switch-auto-start");
  await app.press("id:btn-save-settings");
  expect(app.accessibility("id:settings-harness-telemetry")?.label).toBe(
    "autoStart=true,autoUpdate=false,darkMode=true;uiDark=true",
  );
});

test("SettingsPage sync log retention dropdowns render in Overlay without changing card height", async () => {
  const app = await open("./__fixtures__/SettingsPageHarness.tsx", {
    platform: "windows",
    width: 960,
    height: 660,
  });

  const initialCard = app.layout("id:settings-log-rules-card");
  const initialSpeedCard = app.layout("id:settings-speed-limit-card");
  expect(initialCard).not.toBeNull();
  expect(initialSpeedCard).not.toBeNull();

  // 1) Open "日志保存数量" dropdown -> menu floats in Overlay, card height & sibling Y stay unchanged
  await app.press("id:settings-log-count-select");
  expect(app.shows("id:settings-log-count-menu")).toBe(true);
  expect(app.layout("id:settings-log-count-menu")?.clipped).toBe(false);
  expect(app.layout("id:settings-log-rules-card")?.height).toBe(initialCard!.height);
  expect(app.layout("id:settings-speed-limit-card")?.y).toBe(initialSpeedCard!.y);

  // Select "300 万条" -> closes menu and keeps card height unchanged
  await app.press("id:settings-log-count-opt-3000000");
  expect(app.shows("id:settings-log-count-menu")).toBe(false);
  expect(app.layout("id:settings-log-rules-card")?.height).toBe(initialCard!.height);
  expect(app.texts()).toContain("300 万条");

  // 2) Open "日志保存时间" dropdown -> menu floats in Overlay, card height & sibling Y stay unchanged
  await app.press("id:settings-log-day-select");
  expect(app.shows("id:settings-log-day-menu")).toBe(true);
  expect(app.layout("id:settings-log-day-menu")?.clipped).toBe(false);
  expect(app.layout("id:settings-log-rules-card")?.height).toBe(initialCard!.height);
  expect(app.layout("id:settings-speed-limit-card")?.y).toBe(initialSpeedCard!.y);

  // Select "90 天" -> closes menu
  await app.press("id:settings-log-day-opt-90");
  expect(app.shows("id:settings-log-day-menu")).toBe(false);
  expect(app.texts()).toContain("90 天");

  // 3) Escape closes open dropdown cleanly
  await app.press("id:settings-log-day-select");
  expect(app.shows("id:settings-log-day-menu")).toBe(true);
  await app.keyboard.press("escape");
  expect(app.shows("id:settings-log-day-menu")).toBe(false);

  // 4) Saving persists the selected log retention options
  await app.press("id:btn-save-settings");
  expect(app.accessibility("id:settings-log-rules-telemetry")?.label).toBe(
    "logSaveSize=3000000,logSaveDay=90",
  );
});

test("SettingsPage language dropdown switches between Simplified Chinese (麋鹿) and English (Milu Deer) live", async () => {
  const app = await open("./__fixtures__/SettingsPageHarness.tsx", {
    platform: "windows",
    width: 960,
    height: 660,
    locale: "zh-CN",
  });

  expect(app.texts()).toContain("设置");
  expect(app.texts()).toContain("当前版本：麋鹿 v0.1.0");

  const initialGeneralCard = app.layout("id:settings-general-card");
  expect(initialGeneralCard).not.toBeNull();

  // Open language menu in Overlay without changing general card height
  await app.press("id:settings-language-select");
  expect(app.shows("id:settings-language-menu")).toBe(true);
  expect(app.layout("id:settings-language-menu")?.clipped).toBe(false);
  expect(app.layout("id:settings-general-card")?.height).toBe(
    initialGeneralCard!.height,
  );

  // Switch to English -> immediate reactive translation
  await app.press("id:settings-language-opt-en");
  expect(app.shows("id:settings-language-menu")).toBe(false);
  expect(app.texts()).toContain("Settings");
  expect(app.texts()).toContain("General");
  expect(app.texts()).toContain("Sync Log Cleanup Rules");
  expect(app.texts()).toContain("Current version: Milu Deer v0.1.0");
  expect(app.accessibility("id:settings-language-telemetry")?.label).toBe(
    "lang=en",
  );

  // Switch back to Simplified Chinese
  await app.press("id:settings-language-select");
  await app.press("id:settings-language-opt-zh-CN");
  expect(app.texts()).toContain("设置");
  expect(app.texts()).toContain("当前版本：麋鹿 v0.1.0");
  expect(app.accessibility("id:settings-language-telemetry")?.label).toBe(
    "lang=zh-CN",
  );
});

test("SettingsPage follows system locale dynamically when language is set to system", async () => {
  const app = await open("./__fixtures__/SettingsPageHarness.tsx", {
    platform: "windows",
    width: 960,
    height: 660,
    locale: "en-US",
    host: {
      params: { language: "system" },
    },
  });

  expect(app.texts()).toContain("Settings");
  expect(app.texts()).toContain("Current version: Milu Deer v0.1.0");

  await app.setLocaleSettings({ languages: ["zh-CN"] });
  expect(app.texts()).toContain("设置");
  expect(app.texts()).toContain("当前版本：麋鹿 v0.1.0");
});
