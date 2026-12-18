import { patchSettings, setPalette, setSidebar } from "../actions";
import { LANG_CODES, LANG_NAMES, modKey, t } from "../i18n";
import { store, useStore } from "../store";

export function TopBar() {
  const route = useStore((s) => s.route);
  const tools = useStore((s) => s.tools);
  const settings = useStore((s) => s.settings);
  const tool = tools.find((item) => item.id === route);
  const dark = settings.appearance === "Dark";

  return (
    <header class="topbar">
      <button class="icon-btn menu-btn" aria-label="Menu" onClick={() => setSidebar(!store.get().sidebarOpen)}>
        ☰
      </button>
      <div class="topbar-title">
        {tool && (
          <>
            <span class="tool-icon">{tool.icon}</span>
            <span>{t(tool.title)}</span>
          </>
        )}
      </div>
      <button class="search-btn" onClick={() => setPalette(true)}>
        <span>{t("Search tools…")}</span>
        <kbd>{modKey()}+K</kbd>
      </button>
      <select
        class="lang-select"
        aria-label={t("Language")}
        value={settings.lang}
        onChange={(event) => patchSettings({ lang: event.currentTarget.value })}
      >
        {LANG_CODES.map((code) => (
          <option key={code} value={code}>
            {LANG_NAMES[code]}
          </option>
        ))}
      </select>
      <button
        class="icon-btn"
        title={t("Theme")}
        aria-label={t("Theme")}
        onClick={() => patchSettings({ appearance: dark ? "Light" : "Dark" })}
      >
        {dark ? "☀" : "☾"}
      </button>
    </header>
  );
}
