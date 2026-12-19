import { expect, open, test } from "nsh/test";

test("LogsPage supports search, status/task filters, export, and AlertDialog clear confirmation", async () => {
  const app = await open("./__fixtures__/LogsPageHarness.tsx", {
    platform: "windows",
    width: 960,
    height: 660,
    locale: "zh-CN",
  });

  expect(app.shows("id:logs-page")).toBe(true);
  expect(app.texts()).toContain("report.pdf");
  expect(app.texts()).toContain("broken.raw");

  // Search filter narrows results and clear button restores them
  await app.type("id:input-search-logs", "report");
  expect(app.texts()).toContain("report.pdf");
  expect(app.texts()).not.toContain("broken.raw");

  await app.press("id:btn-clear-log-search");
  expect(app.texts()).toContain("broken.raw");

  // Status ToggleGroup filters to failed-only, then back to all
  await app.press("失败");
  expect(app.texts()).toContain("broken.raw");
  expect(app.texts()).not.toContain("report.pdf");

  await app.press("全部状态");
  expect(app.texts()).toContain("report.pdf");
  expect(app.texts()).toContain("broken.raw");

  // Task Select filters by task name via accessibilityLabel
  await app.press("id:logs-task-filter-select");
  await app.press("Photos");
  expect(app.texts()).toContain("broken.raw");
  expect(app.texts()).not.toContain("report.pdf");

  await app.press("id:logs-task-filter-select");
  await app.press("全部任务");
  expect(app.texts()).toContain("report.pdf");

  // Export logs
  await app.press("id:btn-export-logs");
  expect(app.accessibility("id:logs-harness-telemetry")?.label).toBe(
    "export=1,clear=0",
  );

  // Clear logs opens AlertDialog; Escape cancels without clearing
  await app.press("id:btn-clear-logs");
  expect(app.shows("id:btn-confirm-clear-logs")).toBe(true);
  await app.keyboard.press("escape");
  await app.waitFor("id:btn-confirm-clear-logs", { state: "gone" });
  expect(app.accessibility("id:logs-harness-telemetry")?.label).toBe(
    "export=1,clear=0",
  );

  // Confirming clears all logs and renders empty state
  await app.press("id:btn-clear-logs");
  await app.press("id:btn-confirm-clear-logs");
  await app.waitFor("id:logs-empty-state");
  expect(app.accessibility("id:logs-harness-telemetry")?.label).toBe(
    "export=1,clear=1",
  );
});
