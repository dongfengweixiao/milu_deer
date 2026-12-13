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

  // Toggling 开机时自动启动 back off -> false
  await app.press("id:settings-switch-auto-start");
  expect(app.accessibility("id:settings-switch-auto-start")?.checked).toBe("false");
});
