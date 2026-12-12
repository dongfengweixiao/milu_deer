import type { Bounds, Point, Size } from "nsh";
import type { Display } from "nsh/desktop";

const EDGE_MARGIN = 8;

function clamp(value: number, min: number, max: number): number {
  if (max < min) return min;
  return Math.max(min, Math.min(max, value));
}

function findDisplayForPoint(
  point: Point,
  screenList: readonly Display[],
): Display | null {
  for (const display of screenList) {
    const { origin, size } = display.bounds;
    if (
      point.x >= origin.x &&
      point.x <= origin.x + size.width &&
      point.y >= origin.y &&
      point.y <= origin.y + size.height
    ) {
      return display;
    }
  }
  return screenList.find((d) => d.primary) ?? screenList[0] ?? null;
}

/**
 * Computes screen coordinates for the tray popup window beside the clicked tray icon,
 * automatically placing it above a bottom taskbar (Windows) or below a top menu bar (macOS)
 * while clamping cleanly inside the display's visible work area.
 */
export function computeTrayPopupPosition(
  iconBounds: Bounds | null,
  screenList: readonly Display[],
  popupSize: Size,
): Point | "center" {
  if (!iconBounds) {
    const primary = screenList.find((d) => d.primary) ?? screenList[0];
    if (!primary) return "center";
    const work = primary.visibleBounds;
    return {
      x: Math.round(work.origin.x + work.size.width - popupSize.width - EDGE_MARGIN),
      y: Math.round(work.origin.y + work.size.height - popupSize.height - EDGE_MARGIN),
    };
  }

  const iconCenter: Point = {
    x: iconBounds.origin.x + iconBounds.size.width / 2,
    y: iconBounds.origin.y + iconBounds.size.height / 2,
  };

  const display = findDisplayForPoint(iconCenter, screenList);
  if (!display) {
    return {
      x: Math.round(iconCenter.x - popupSize.width / 2),
      y: Math.round(Math.max(EDGE_MARGIN, iconBounds.origin.y - popupSize.height - EDGE_MARGIN)),
    };
  }

  const work = display.visibleBounds;
  const minX = work.origin.x + EDGE_MARGIN;
  const maxX = work.origin.x + work.size.width - popupSize.width - EDGE_MARGIN;
  const x = clamp(iconCenter.x - popupSize.width / 2, minX, maxX);

  const workMidY = work.origin.y + work.size.height / 2;
  const minY = work.origin.y + EDGE_MARGIN;
  const maxY = work.origin.y + work.size.height - popupSize.height - EDGE_MARGIN;

  const preferredY =
    iconCenter.y >= workMidY
      ? iconBounds.origin.y - popupSize.height - EDGE_MARGIN
      : iconBounds.origin.y + iconBounds.size.height + EDGE_MARGIN;
  const y = clamp(preferredY, minY, maxY);

  return {
    x: Math.round(x),
    y: Math.round(y),
  };
}
