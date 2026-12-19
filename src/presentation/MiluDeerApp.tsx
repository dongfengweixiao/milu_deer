import {
  cleanup,
  effect,
  signal,
  type Bounds,
  type Point,
} from "nsh";
import {
  Application,
  displays,
  isAvailable as isDesktopAvailable,
  Tray,
  Window,
  type WindowRef,
} from "nsh/desktop";
import type { SyncGateway } from "../adapters/syncGateway";
import { ASSETS } from "./assets";
import { TrayPopupWindow } from "./components/TrayPopupWindow";
import {
  resolveEffectiveLocale,
  syncLongbridgeTranslator,
  t,
} from "./i18n";
import { HomePage } from "./pages/HomePage";
import { createSyncStore } from "./state/createSyncStore";
import { computeTrayPopupPosition } from "./state/trayPlacement";

const TRAY_POPUP_SHADOW_PAD = 10;
const TRAY_POPUP_SIZE = {
  width: 320 + TRAY_POPUP_SHADOW_PAD * 2,
  height: 420 + TRAY_POPUP_SHADOW_PAD * 2,
} as const;
const TRAY_BLUR_TOGGLE_DEBOUNCE_MS = 250;

export interface MiluDeerAppProps {
  gateway: SyncGateway;
}

export function MiluDeerApp(props: MiluDeerAppProps) {
  const store = createSyncStore(props.gateway);
  cleanup(() => store.dispose());

  effect(() => {
    const effective = resolveEffectiveLocale(store.settings().language);
    queueMicrotask(() => syncLongbridgeTranslator(effective));
  });

  const trayPopupOpen = signal<boolean>(false);
  const trayPopupPosition = signal<Point | "center">("center");
  let mainWindowRef: WindowRef | null = null;
  let lastPopupBlurAt = 0;

  const openMainWindow = () => {
    trayPopupOpen.set(false);
    const win = mainWindowRef ?? Window.get("main");
    if (win) {
      win.show();
      win.restore();
      win.focus();
    }
  };

  const openSettingsPage = () => {
    store.setActiveTab("setting");
    openMainWindow();
  };

  const hideMainWindow = () => {
    const win = mainWindowRef ?? Window.get("main");
    if (win) {
      win.hide();
    }
  };

  const toggleTrayPopup = (bounds: Bounds | null) => {
    if (trayPopupOpen()) {
      trayPopupOpen.set(false);
      return;
    }
    if (Date.now() - lastPopupBlurAt < TRAY_BLUR_TOGGLE_DEBOUNCE_MS) {
      return;
    }
    void store.refreshBootstrap();
    trayPopupPosition.set(
      computeTrayPopupPosition(bounds, displays(), TRAY_POPUP_SIZE),
    );
    trayPopupOpen.set(true);
  };

  const quitApp = () => {
    trayPopupOpen.set(false);
    if (isDesktopAvailable) {
      Tray.set(null);
    }
    Application.quit();
  };

  if (isDesktopAvailable) {
    Application.setQuitMode("explicit");
    const stopReopen = Application.on("reopen", openMainWindow);

    effect(() => {
      Tray.set({
        icon: ASSETS.app.trayIcon,
        tooltip: t("app.name"),
        onClick: (event) => toggleTrayPopup(event.bounds),
        menu: [
          {
            label: t("tray.openApp"),
            onSelect: openMainWindow,
          },
          {
            label: t("tray.settings"),
            onSelect: openSettingsPage,
          },
          {
            label: t("tray.quit"),
            onSelect: quitApp,
          },
        ],
      });
    });

    cleanup(() => {
      stopReopen();
      Tray.set(null);
    });
  }

  return (
    <>
      <Window
        id="main"
        title={t("app.name")}
        defaultSize={{ width: 960, height: 660 }}
        closeOnPress={false}
        onClosePress={hideMainWindow}
        ref={(node) => {
          mainWindowRef = node;
        }}
      >
        {() => <HomePage store={store} />}
      </Window>

      <Window
        id="tray-popup"
        kind="popup"
        title={t("app.name")}
        open={trayPopupOpen()}
        defaultSize={TRAY_POPUP_SIZE}
        defaultPosition={trayPopupPosition()}
        frame="none"
        transparent={true}
        backdrop="none"
        shadow={false}
        resizable={false}
        minimizable={false}
        maximizable={false}
        taskbar={false}
        level="floating"
        closeOnEscape={true}
        closeOnBlur={true}
        onOpenChange={(event) => {
          if (!event.open) {
            if (event.reason === "blur") {
              lastPopupBlurAt = Date.now();
            }
            trayPopupOpen.set(false);
          }
        }}
        ref={(node) => {
          const pos = trayPopupPosition();
          if (typeof pos === "object") {
            node.setBounds({ origin: pos });
          }
        }}
      >
        {() => (
          <TrayPopupWindow
            store={store}
            onOpenSettings={openSettingsPage}
            onOpenApp={openMainWindow}
            onQuit={quitApp}
            onClosePopup={() => trayPopupOpen.set(false)}
          />
        )}
      </Window>
    </>
  );
}
