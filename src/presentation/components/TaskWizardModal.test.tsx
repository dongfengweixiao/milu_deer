import { expect, open, test } from "nsh/test";

test("TaskWizardModal validates steps, configures filter rules, picks folders, and creates task", async () => {
  const app = await open("./__fixtures__/TaskWizardHarness.tsx", {
    platform: "windows",
    width: 960,
    height: 660,
    locale: "zh-CN",
  });

  // Step 1: Device selection -> Next
  expect(app.shows("id:task-wizard-modal")).toBe(true);
  await app.press("id:wizard-step1-next");
  expect(app.shows("id:wizard-step-rules")).toBe(true);

  // Step 2: Empty task name stays on Step 2
  await app.press("id:wizard-step2-next");
  expect(app.shows("id:wizard-step-rules")).toBe(true);

  // Enter name & switch mode to uploadOnly
  await app.type("id:wizard-task-name-input", "WorkBackup");
  expect(app.texts()).toContain("10 / 32");
  await app.press("id:wizard-mode-uploadOnly");
  expect(app.shows("id:wizard-open-mirror-checkbox")).toBe(true);
  await app.press("id:wizard-step2-next");
  expect(app.shows("id:wizard-step-paths")).toBe(true);

  // Step 3: Submit is disabled until both paths are selected
  expect(app.enabled("id:wizard-submit-btn")).toBe(false);

  // Pick local PC folder via mock gateway
  await app.press("id:wizard-pick-pc-path");
  expect(app.texts()).toContain("C:\\Sync\\WorkDocs");
  expect(app.enabled("id:wizard-submit-btn")).toBe(false);

  // Pick NAS folder via sub-modal
  await app.press("id:wizard-pick-nas-path");
  expect(app.shows("id:nas-folder-picker-modal")).toBe(true);
  await app.waitFor("WorkDocs");
  await app.press("WorkDocs");
  await app.press("id:nas-picker-confirm-btn");
  await app.waitFor("id:nas-folder-picker-modal", { state: "gone" });
  expect(app.enabled("id:wizard-submit-btn")).toBe(true);

  // Configure filter rules sub-modal: add extension tag + toggle dotfiles + check selective tab
  await app.press("id:wizard-open-filter-btn");
  expect(app.shows("id:filter-rules-modal")).toBe(true);
  await app.press("id:filter-toggle-dotfiles");
  await app.press("id:filter-toggle-ext");
  await app.type("id:filter-ext-input", "log,");
  await app.press("id:filter-tab-selective");
  expect(app.shows("id:filter-selective-panel")).toBe(true);
  await app.press("id:filter-modal-confirm-btn");
  await app.waitFor("id:filter-rules-modal", { state: "gone" });

  // Submit task and verify complete payload
  await app.press("id:wizard-submit-btn");
  await app.waitFor("id:task-wizard-modal", { state: "gone" });
  expect(app.accessibility("id:wizard-harness-telemetry")?.label).toBe(
    "created=WorkBackup|mode=uploadOnly|pc=C:\\Sync\\WorkDocs|nas=/vol1/1000/WorkDocs|dot=false|ext=lnk,pst,swp,log",
  );
});
