import { expect, test } from "nsh/test";
import type { Display } from "nsh/desktop";
import { computeTrayPopupPosition } from "./trayPlacement";

const WINDOWS_DISPLAY: Display = {
  id: "disp-win",
  bounds: { origin: { x: 0, y: 0 }, size: { width: 1920, height: 1080 } },
  visibleBounds: { origin: { x: 0, y: 0 }, size: { width: 1920, height: 1040 } },
  primary: true,
  name: "Primary",
  scaleFactor: 1,
  cutouts: [],
};

const MACOS_DISPLAY: Display = {
  id: "disp-mac",
  bounds: { origin: { x: 0, y: 0 }, size: { width: 1440, height: 900 } },
  visibleBounds: { origin: { x: 0, y: 28 }, size: { width: 1440, height: 872 } },
  primary: true,
  name: "Built-in",
  scaleFactor: 2,
  cutouts: [],
};

test("computeTrayPopupPosition places popup above Windows bottom taskbar and clamps within work area", () => {
  const pos = computeTrayPopupPosition(
    { origin: { x: 1860, y: 1048 }, size: { width: 24, height: 24 } },
    [WINDOWS_DISPLAY],
    { width: 320, height: 420 },
  );

  expect(pos).toEqual({ x: 1592, y: 612 });
});

test("computeTrayPopupPosition places popup below macOS top menu bar", () => {
  const pos = computeTrayPopupPosition(
    { origin: { x: 1180, y: 0 }, size: { width: 24, height: 24 } },
    [MACOS_DISPLAY],
    { width: 320, height: 420 },
  );

  expect(pos).toEqual({ x: 1032, y: 36 });
});

test("computeTrayPopupPosition falls back to bottom-right work area when icon bounds are null", () => {
  const pos = computeTrayPopupPosition(
    null,
    [WINDOWS_DISPLAY],
    { width: 320, height: 420 },
  );

  expect(pos).toEqual({ x: 1592, y: 612 });
});
