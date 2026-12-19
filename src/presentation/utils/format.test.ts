import { expect, test } from "nsh/test";
import { formatBytes } from "./format";

test("formatBytes formats zero, invalid, and scaled binary byte units accurately", () => {
  expect(formatBytes(0)).toBe("0 B");
  expect(formatBytes(-10)).toBe("0 B");
  expect(formatBytes(Number.NaN)).toBe("0 B");
  expect(formatBytes(512)).toBe("512 B");
  expect(formatBytes(1024)).toBe("1.0 KB");
  expect(formatBytes(1536)).toBe("1.5 KB");
  expect(formatBytes(1024 * 1024 * 2.5)).toBe("2.5 MB");
  expect(formatBytes(1024 * 1024 * 250)).toBe("250 MB");
  expect(formatBytes(1024 ** 3 * 3)).toBe("3.0 GB");
});
