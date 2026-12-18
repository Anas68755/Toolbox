import { useEffect } from "preact/hooks";
import { CommandPalette } from "./components/CommandPalette";
import { Sidebar } from "./components/Sidebar";
import { Toasts } from "./components/Toasts";
import { TopBar } from "./components/TopBar";
import { CurrentTool } from "./tools";
import { init, setPalette } from "./actions";
import { isTauri } from "./bridge";
import { t } from "./i18n";
import { store, useStore } from "./store";

export function App() {
  const state = useStore((s) => s);
  const { ready, route, sidebarOpen } = state;

  useEffect(() => {
    init();
  }, []);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "k") {
        event.preventDefault();
        setPalette(!store.get().paletteOpen);
      } else if (event.key === "Escape") {
        setPalette(false);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  if (!ready) {
    return <div class="loading">{t("Loading…")}</div>;
  }

  return (
    <div class="app">
      {!isTauri && (
        <div class="preview-banner">
          {t("Browser preview")} — {t("Values are simulated")}
        </div>
      )}
      <div class="layout">
        <div class={"sidebar-wrap" + (sidebarOpen ? " open" : "")}>
          <Sidebar />
        </div>
        {sidebarOpen && <div class="scrim" onClick={() => store.set({ sidebarOpen: false })} />}
        <main class="main">
          <TopBar />
          <section class="content">
            <CurrentTool id={route} />
          </section>
        </main>
      </div>
      <CommandPalette />
      <Toasts />
    </div>
  );
}
