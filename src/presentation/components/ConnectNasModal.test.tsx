import { expect, open, test } from "nsh/test";

test("ConnectNasModal handles disabled states, probe errors, LAN discovery, and native login", async () => {
  const app = await open("./__fixtures__/ConnectNasHarness.tsx", {
    platform: "windows",
    width: 960,
    height: 660,
    locale: "zh-CN",
  });

  expect(app.shows("id:connect-server-card")).toBe(true);
  // Connect button is disabled when address input is empty
  expect(app.enabled("id:btn-next-to-login")).toBe(false);

  // Unreachable host shows inline error Alert
  await app.type("id:input-nas-address", "unreachable.local");
  expect(app.enabled("id:btn-next-to-login")).toBe(true);
  await app.press("id:btn-next-to-login");
  expect(app.shows("id:connect-error-banner")).toBe(true);

  // Host without fnOS sync app shows dedicated error
  await app.clear("id:input-nas-address");
  await app.type("id:input-nas-address", "nosync.local");
  await app.press("id:btn-next-to-login");
  expect(app.shows("id:connect-error-banner")).toBe(true);

  // LAN discovery lists LivingRoomNAS and transitions straight to login view
  await app.press("id:btn-open-discover-modal");
  expect(app.shows("id:discover-lan-modal")).toBe(true);
  await app.waitFor("LivingRoomNAS");
  await app.press("连接 NAS 设备");
  expect(app.shows("id:native-login-card")).toBe(true);

  // Submit button disabled until both username and password are entered
  expect(app.enabled("id:btn-submit-connect")).toBe(false);
  await app.type("id:input-nas-username", "admin");
  expect(app.enabled("id:btn-submit-connect")).toBe(false);

  // Wrong password displays error Alert
  await app.type("id:input-nas-password", "wrong");
  expect(app.enabled("id:btn-submit-connect")).toBe(true);
  await app.press("id:btn-submit-connect");
  expect(app.shows("id:login-error-banner")).toBe(true);

  // Toggle password visibility + enter valid password -> closes modal
  await app.press("id:btn-toggle-password");
  await app.clear("id:input-nas-password");
  await app.type("id:input-nas-password", "secret123");
  await app.press("id:btn-submit-connect");
  await app.waitFor("id:connect-nas-modal", { state: "gone" });
  expect(app.accessibility("id:connect-harness-telemetry")?.label).toBe(
    "connected=true,open=false",
  );
});
