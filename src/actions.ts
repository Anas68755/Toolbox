import { call } from "./bridge";
import { setLanguage, t } from "./i18n";
import { store, type Toast } from "./store";
import type { AppInfo, Settings, SystemSnapshot, ToolInfo } from "./types";

/** Font scale of each size option, relative to the base size. */
export const FONT_SCALES: Record<Settings["font_size"], number> = {
  Small: 1,
  Normal: 1.15,
  Large: 1.3,
  "Extra large": 1.5,
};

/** Apply the appearance settings to the document root. */
export function applyAppearance(settings: Settings): void {
  const root = document.documentElement;
  root.dataset.theme = settings.appearance === "Light" ? "light" : "dark";
  root.style.setProperty("--font-scale", String(FONT_SCALES[settings.font_size] ?? 1.15));
  setLanguage(settings.lang);
}

/** Load settings, the tool list and app info once at start-up. */
export async function init(): Promise<void> {
  try {
    const [settings, tools, info] = await Promise.all([
      call<Settings>("get_settings"),
      call<ToolInfo[]>("list_tools"),
      call<AppInfo>("app_info"),
    ]);
    applyAppearance(settings);
    store.set({ settings, tools, info, ready: true });
  } catch (error) {
    toast(String(error), "error");
    store.set({ ready: true });
  }
}

let toastId = 0;
export function toast(text: string, kind: Toast["kind"] = "info"): void {
  const id = ++toastId;
  store.set((s) => ({ toasts: [...s.toasts, { id, text, kind }] }));
  window.setTimeout(() => {
    store.set((s) => ({ toasts: s.toasts.filter((item) => item.id !== id) }));
  }, 3500);
}

/** Show a tool and record it as recently used. */
export async function openTool(id: string): Promise<void> {
  store.set({ route: id, paletteOpen: false, sidebarOpen: false });
  try {
    const settings = await call<Settings>("open_tool", { toolId: id });
    store.set({ settings });
  } catch (error) {
    toast(String(error), "error");
  }
}

export async function toggleFavorite(id: string): Promise<void> {
  try {
    const settings = await call<Settings>("toggle_favorite", { toolId: id });
    store.set({ settings });
  } catch (error) {
    toast(String(error), "error");
  }
}

/** Change one or more settings; the backend validates and saves them. */
export async function patchSettings(patch: Record<string, unknown>): Promise<void> {
  try {
    const settings = await call<Settings>("update_settings", { patch });
    applyAppearance(settings);
    store.set({ settings });
  } catch (error) {
    toast(String(error), "error");
  }
}

export function toggleSection(section: string): void {
  const { collapsed } = store.get().settings;
  patchSettings({
    collapsed: collapsed.includes(section)
      ? collapsed.filter((s) => s !== section)
      : [...collapsed, section],
  });
}

export function setPalette(open: boolean): void {
  store.set({ paletteOpen: open });
}

export function setSidebar(open: boolean): void {
  store.set({ sidebarOpen: open });
}

export async function systemSnapshot(): Promise<SystemSnapshot> {
  return call<SystemSnapshot>("system_snapshot");
}

export function translate(key: string): string {
  return t(key);
}
