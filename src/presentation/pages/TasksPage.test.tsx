import { expect, open, test } from "nsh/test";
import { defaultFilterRule, type SyncTaskDto } from "../../adapters/syncGateway";
import { isSameTask, reconcileById } from "../state/reconcile";

function makeSampleTask(id: number, status = 4): SyncTaskDto {
  return {
    id,
    nasAccId: 1,
    name: `Task-${id}`,
    address: "192.168.10.10:5667",
    connType: "ip",
    mode: "twoWay",
    nasPath: `/vol1/1000/Task-${id}`,
    pcPath: `C:\\Sync\\Task-${id}`,
    status,
    openCloud: false,
    openMirror: false,
    filterRule: defaultFilterRule(),
    selectivePaths: [],
    totalItems: 0,
    syncedItems: 0,
    errorItems: 0,
    uploadSpeedBps: 0,
    downloadSpeedBps: 0,
    lastSyncAt: null,
    lastError: null,
    createdAt: 1000,
    updatedAt: 1000,
  };
}

test("reconcileById preserves array and item references for unchanged tasks", () => {
  const initial = [makeSampleTask(1, 4), makeSampleTask(2, 4), makeSampleTask(3, 4)];
  const identicalClone = initial.map((t) => JSON.parse(JSON.stringify(t)) as SyncTaskDto);

  const same = reconcileById(initial, identicalClone, isSameTask);
  expect(same).toBe(initial);

  const oneChanged = identicalClone.map((t) =>
    t.id === 2 ? { ...t, status: 2 } : t,
  );
  const partial = reconcileById(initial, oneChanged, isSameTask);
  expect(partial).not.toBe(initial);
  expect(partial[0]).toBe(initial[0]);
  expect(partial[1]).not.toBe(initial[1]);
  expect(partial[1].status).toBe(2);
  expect(partial[2]).toBe(initial[2]);
});

test("TasksPage preserves scroll position and performs granular updates on task refresh", async () => {
  const app = await open("./__fixtures__/TasksPageHarness.tsx", {
    platform: "windows",
    width: 960,
    height: 660,
    clock: {},
    host: {},
  });

  expect(app.shows("id:tasks-list-scroll")).toBe(true);
  expect(app.shows("id:task-card-1")).toBe(true);
  expect(app.shows("id:task-card-8")).toBe(true);

  const initialCard8 = app.layout("id:task-card-8");
  expect(initialCard8).not.toBeNull();

  // Scroll the task list down so the user is no longer at the top
  await app.scroll("id:tasks-list-scroll", 450);

  const scrolledCard8 = app.layout("id:task-card-8");
  expect(scrolledCard8).not.toBeNull();
  expect(scrolledCard8!.y).toBeLessThan(initialCard8!.y - 200);

  // 1) Background 2s poll with identical data: zero UI work and scroll offset unchanged
  const workBeforeNoop = app.workCounts();
  await app.clock!.runFor(2100);
  const workAfterNoop = app.workCounts();

  expect(app.layout("id:task-card-8")!.y).toBe(scrolledCard8!.y);
  expect(workAfterNoop.commits - workBeforeNoop.commits).toBe(0);
  expect(workAfterNoop.mountItems - workBeforeNoop.mountItems).toBe(0);
  expect(workAfterNoop.layouts - workBeforeNoop.layouts).toBe(0);

  // 2) Background 2s poll where ONLY task 8 changes status (4 -> 2 "正在同步"):
  //    scroll stays intact and only the 3 changed visual bindings on card 8 update
  //    (badge backgroundColor, badge glyph, status label — not all 10 cards).
  await app.host.send("setTaskStatus", { taskId: 8, status: 2 });
  const workBeforeStatusChange = app.workCounts();
  await app.clock!.runFor(2100);
  const workAfterStatusChange = app.workCounts();

  expect(app.texts()).toContain("正在同步");
  expect(app.layout("id:task-card-8")!.y).toBe(scrolledCard8!.y);
  expect(workAfterStatusChange.mountItems - workBeforeStatusChange.mountItems).toBeLessThanOrEqual(6);
  expect(workAfterStatusChange.textMeasures - workBeforeStatusChange.textMeasures).toBeLessThanOrEqual(4);

  // 3) User pauses task 8 directly while scrolled: scroll stays intact and only card 8 updates
  const workBeforePause = app.workCounts();
  await app.press("id:task-toggle-pause-8");
  const workAfterPause = app.workCounts();

  expect(app.texts()).toContain("已暂停");
  expect(app.layout("id:task-card-8")!.y).toBe(scrolledCard8!.y);
  expect(workAfterPause.mountItems - workBeforePause.mountItems).toBeLessThanOrEqual(6);

  // 4) Open task 8 popover menu and survive a background poll mutating another task (task 2)
  await app.press("id:task-more-btn-8");
  expect(app.shows("id:task-menu-8")).toBe(true);

  await app.host.send("setTaskStatus", { taskId: 2, status: 2 });
  await app.clock!.runFor(2100);

  expect(app.shows("id:task-menu-8")).toBe(true);
  expect(app.layout("id:task-card-8")!.y).toBe(scrolledCard8!.y);

  // Close menu before testing header/list structural mutations
  await app.press("id:task-more-btn-8");
  expect(app.shows("id:task-menu-8")).toBe(false);

  // 5) Updating device group header metadata only updates the header text, keeping cards & scroll intact
  await app.host.send("renameAccount", { accountId: 2, nasName: "BetaNAS-Renamed" });
  const workBeforeRename = app.workCounts();
  await app.clock!.runFor(2100);
  const workAfterRename = app.workCounts();

  expect(app.texts()).toContain("BetaNAS-Renamed");
  expect(app.layout("id:task-card-8")!.y).toBe(scrolledCard8!.y);
  expect(workAfterRename.mountItems - workBeforeRename.mountItems).toBeLessThanOrEqual(8);
  expect(workAfterRename.textMeasures - workBeforeRename.textMeasures).toBeLessThanOrEqual(2);

  // 6) Appending a new task via background poll keeps scroll position on existing cards
  await app.host.send("addTask", { id: 11, nasAccId: 2, name: "Beta-Task-11" });
  await app.clock!.runFor(2100);

  expect(app.shows("id:task-card-11")).toBe(true);
  expect(app.layout("id:task-card-8")!.y).toBe(scrolledCard8!.y);

  // 7) Removing a task below the scrolled card keeps scroll position intact
  await app.host.send("removeTask", { taskId: 11 });
  await app.clock!.runFor(2100);

  expect(app.shows("id:task-card-11")).toBe(false);
  expect(app.layout("id:task-card-8")!.y).toBe(scrolledCard8!.y);
});

test("Task dropdown renders in Overlay above sibling cards and supports locked re-login on account error", async () => {
  const app = await open("./__fixtures__/TasksPageHarness.tsx", {
    platform: "windows",
    width: 960,
    height: 660,
    clock: {},
    host: {},
  });

  // 1) Open dropdown on task 1 (directly above task 2):
  //    bottom menu item ("删除") extends over task 2's vertical band, yet must NOT be covered or clipped.
  await app.press("id:task-more-btn-1");
  expect(app.shows("id:task-menu-1")).toBe(true);
  // Healthy account must NOT display "重新登录"
  expect(app.shows("id:task-relogin-btn-1")).toBe(false);

  const deleteBtnLayout = app.layout("id:task-delete-btn-1");
  expect(deleteBtnLayout).not.toBeNull();
  expect(deleteBtnLayout!.clipped).toBe(false);

  // Pressing the bottom-most item must succeed (proves task-card-2 does NOT cover the dropdown)
  await app.press("id:task-delete-btn-1");
  expect(app.shows("id:task-confirm-delete-btn-1")).toBe(true);

  // Pressing Escape closes the overlay cleanly
  await app.keyboard.press("escape");
  expect(app.shows("id:task-menu-1")).toBe(false);

  // 2) Simulate account error (status = 9, "账号异常") on task 2
  await app.host.send("setTaskStatus", { taskId: 2, status: 9 });
  await app.clock!.runFor(2100);
  expect(app.texts()).toContain("账号异常");

  await app.press("id:task-more-btn-2");
  expect(app.shows("id:task-menu-2")).toBe(true);
  expect(app.shows("id:task-relogin-btn-2")).toBe(true);
  expect(app.texts()).toContain("重新登录");

  // 3) Click "重新登录" -> opens login modal directly in locked re-login mode
  await app.press("id:task-relogin-btn-2");
  expect(app.shows("id:task-menu-2")).toBe(false);
  expect(app.shows("id:connect-nas-modal")).toBe(true);
  expect(app.shows("id:native-login-card")).toBe(true);
  expect(app.texts()).toContain("重新登录授权");

  // Back & switch-server buttons are hidden; username is locked; password is editable
  expect(app.shows("id:btn-login-back")).toBe(false);
  expect(app.shows("id:btn-change-server")).toBe(false);
  expect(app.value("id:input-nas-username")).toBe("admin");
  expect(app.enabled("id:input-nas-username")).toBe(false);
  expect(app.enabled("id:input-nas-password")).toBe(true);

  // Enter new password and submit -> modal closes and task 2 recovers from AccountError
  await app.type("id:input-nas-password", "new-pass-2026");
  await app.press("id:btn-submit-connect");

  expect(app.shows("id:connect-nas-modal")).toBe(false);
  expect(app.texts()).not.toContain("账号异常");
});
