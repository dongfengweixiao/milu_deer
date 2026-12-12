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
