import { useEffect, useState } from "preact/hooks";
import type { AppInfo, Settings, ToolInfo } from "./types";

export interface Toast {
  id: number;
  text: string;
  kind: "info" | "error";
}

export interface State {
  /** Settings and tools loaded from the backend. */
  ready: boolean;
  settings: Settings;
  tools: ToolInfo[];
  info: AppInfo | null;
  /** Id of the tool shown in the content area. */
  route: string;
  paletteOpen: boolean;
  /** Sidebar shown as an overlay (narrow windows). */
  sidebarOpen: boolean;
  toasts: Toast[];
}

export const DEFAULT_SETTINGS: Settings = {
  lang: "en",
  appearance: "Dark",
  font_size: "Normal",
  favorites: [],
  recent: [],
  collapsed: [],
  polybuild_path: "",
  api_keys: {},
  presets: {},
};

let state: State = {
  ready: false,
  settings: DEFAULT_SETTINGS,
  tools: [],
  info: null,
  route: "dashboard",
  paletteOpen: false,
  sidebarOpen: false,
  toasts: [],
};

const listeners = new Set<() => void>();

export const store = {
  get: (): State => state,
  set(patch: Partial<State> | ((s: State) => Partial<State>)): void {
    const change = typeof patch === "function" ? patch(state) : patch;
    state = { ...state, ...change };
    listeners.forEach((notify) => notify());
  },
  subscribe(listener: () => void): () => void {
    listeners.add(listener);
    return () => {
      listeners.delete(listener);
    };
  },
};

/** Read a part of the state and re-render when the state changes. */
export function useStore<T>(selector: (s: State) => T): T {
  const [value, setValue] = useState<T>(() => selector(state));
  useEffect(() => store.subscribe(() => setValue(selector(state))), []);
  return value;
}
