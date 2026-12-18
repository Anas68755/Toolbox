export interface ToolInfo {
  id: string;
  /** English title; also the translation key. */
  title: string;
  section: string;
  icon: string;
  keywords: string;
}

export type FontSize = "Small" | "Normal" | "Large" | "Extra large";

export interface Settings {
  lang: string;
  appearance: "Dark" | "Light";
  font_size: FontSize;
  favorites: string[];
  /** Most recently used tool first. */
  recent: string[];
  /** Sections collapsed in the sidebar. */
  collapsed: string[];
  polybuild_path: string;
  api_keys: Record<string, string>;
  presets: Record<string, unknown>;
  /** Keys written by other versions of the app that this build keeps but does not interpret. */
  [key: string]: unknown;
}

export interface SystemSnapshot {
  cpu_usage: number;
  cores: number;
  cpu_name: string;
  mem_used: number;
  mem_total: number;
  swap_used: number;
  swap_total: number;
  uptime_secs: number;
  os_name: string;
  os_version: string;
  kernel: string;
  arch: string;
  /** Capacity and free space of the disk holding the data folder, in bytes. */
  data_total: number;
  data_free: number;
}

export interface AppInfo {
  name: string;
  version: string;
  data_dir: string;
  portable: boolean;
}

export interface ProcRow {
  pid: number;
  name: string;
  user: string;
  cpu: number;
  mem: number;
}

export interface InterfaceInfo {
  name: string;
  ips: string[];
}

export interface NetworkInfo {
  hostname: string;
  local_ip: string;
  interfaces: InterfaceInfo[];
  sent: number;
  recv: number;
}

export interface DupeScan {
  scanned_groups: number;
  duplicate_groups: string[][];
  wasted: number;
}

export interface VaultEntry {
  t: string;
  u: string;
  p: string;
  url: string;
  n: string;
}

// ─── Plugin system (step 7) ──────────────────────────────────────────────────

export interface PluginButton {
  label: string;
  /** toast:<msg> · copy:<msg> · open:<tid> */
  action: string;
}

export type PluginBlock =
  | { type: "card"; title: string; blocks: PluginBlock[] }
  | { type: "field"; label: string; placeholder: string }
  | { type: "buttons"; buttons: PluginButton[] }
  | { type: "text"; value: string };

export interface PluginManifest {
  tid: string;
  title: string;
  section: string;
  icon: string;
  keywords: string;
  version: string;
  content: PluginBlock[];
}
