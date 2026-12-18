import type { ComponentChildren } from "preact";
import { pickPath, call } from "../bridge";
import { t } from "../i18n";

export function Card({ title, children, class: cls }: { title?: string; children?: ComponentChildren; class?: string }) {
  return (
    <div class={"card" + (cls ? " " + cls : "")}>
      {title && <div class="card-title">{title}</div>}
      {children}
    </div>
  );
}

/** Labelled form row. */
export function Field({ label, children }: { label?: string; children: ComponentChildren }) {
  return (
    <label class="field">
      {label !== undefined && <span class="field-label">{label}</span>}
      {children}
    </label>
  );
}

export function Button({ children, onClick, kind, disabled, ...rest }: {
  children: ComponentChildren;
  onClick: () => void;
  kind?: "primary" | "danger";
  disabled?: boolean;
} & Record<string, unknown>) {
  return (
    <button class={"btn" + (kind ? " btn-" + kind : "")} onClick={onClick} disabled={disabled} {...rest}>
      {children}
    </button>
  );
}

/** Text input with a native folder/file picker button next to it. */
export function PathField({ value, onChange, kind, placeholder }: {
  value: string;
  onChange: (value: string) => void;
  kind: "file" | "folder" | "save";
  placeholder?: string;
}) {
  const pick = async () => {
    const path = await pickPath(kind);
    if (path) onChange(path);
  };
  return (
    <div class="path-field">
      <input
        type="text"
        value={value}
        placeholder={placeholder ?? (kind === "folder" ? t("Select folder") : t("Select file"))}
        onInput={(event) => onChange(event.currentTarget.value)}
      />
      <button class="btn" title={kind === "folder" ? t("Select folder") : t("Select file")} onClick={pick}>
        {kind === "folder" ? "📂" : "📄"}
      </button>
    </div>
  );
}

export function Checkbox({ checked, onChange, label }: { checked: boolean; onChange: (value: boolean) => void; label: string }) {
  return (
    <label class="check">
      <input
        type="checkbox"
        checked={checked}
        onChange={(event) => onChange(event.currentTarget.checked)}
      />
      <span>{label}</span>
    </label>
  );
}

export function Select({ value, onChange, options, disabled, ...rest }: {
  value: string;
  onChange: (value: string) => void;
  options: { value: string; label: string }[];
  disabled?: boolean;
} & Record<string, unknown>) {
  return (
    <select value={value} disabled={disabled} onChange={(event) => onChange(event.currentTarget.value)} {...rest}>
      {options.map((option) => (
        <option key={option.value} value={option.value}>
          {option.label}
        </option>
      ))}
    </select>
  );
}

/** Multi-line input. */
export function TextBox({ value, onChange, rows = 4, placeholder, mono }: {
  value: string;
  onChange: (value: string) => void;
  rows?: number;
  placeholder?: string;
  mono?: boolean;
}) {
  return (
    <textarea
      class={mono ? "mono" : ""}
      rows={rows}
      placeholder={placeholder}
      value={value}
      onInput={(event) => onChange(event.currentTarget.value)}
    />
  );
}

/** Read-only output with a copy button; the tools write their reports here. */
export function ResultBox({ text }: { text: string }) {
  const copy = async () => {
    try {
      await navigator.clipboard.writeText(text);
      toast(t("Copied to clipboard"));
    } catch {
      /* clipboard unavailable */
    }
  };
  return (
    <div class="result">
      <pre class={text ? "" : "empty"}>{text || t("Loading…")}</pre>
      {text && (
        <button class="btn result-copy" onClick={copy}>
          {t("Copy")}
        </button>
      )}
    </div>
  );
}

/** Run a command with error handling and an optional busy indicator. */
export async function runTool<T>(work: () => Promise<T>, onDone: (value: T) => void, setBusy?: (busy: boolean) => void): Promise<void> {
  setBusy?.(true);
  try {
    onDone(await work());
  } catch (error) {
    toast(String(error).replace(/^.*?: /, ""), "error");
  } finally {
    setBusy?.(false);
  }
}

/** Ask a yes/no question through the webview's own dialog. */
export function confirmBox(message: string): boolean {
  return window.confirm(message);
}

export function toast(text: string, kind: "info" | "error" = "info"): void {
  window.dispatchEvent(new CustomEvent("toolbox-toast", { detail: { text, kind } }));
}

/** Horizontal meter with a percentage label. */
export function Meter({ value, max }: { value: number; max: number }) {
  const ratio = max > 0 ? Math.min(1, Math.max(0, value / max)) : 0;
  return (
    <div class="meter" role="progressbar" aria-valuenow={Math.round(ratio * 100)} aria-valuemin={0} aria-valuemax={100}>
      <div class="meter-fill" style={{ width: `${ratio * 100}%` }} />
    </div>
  );
}

export function bytes(value: number): string {
  const units = ["B", "KB", "MB", "GB", "TB", "PB"];
  let size = value;
  let unit = 0;
  while (size >= 1024 && unit < units.length - 1) {
    size /= 1024;
    unit++;
  }
  return `${size >= 10 || unit === 0 ? Math.round(size) : size.toFixed(1)} ${units[unit]}`;
}

export function uptime(seconds: number): string {
  const days = Math.floor(seconds / 86400);
  const hours = Math.floor((seconds % 86400) / 3600);
  const minutes = Math.floor((seconds % 3600) / 60);
  const parts = [days && `${days}d`, hours && `${hours}h`, `${minutes}m`].filter(Boolean);
  return parts.join(" ");
}

// Keep the call import used (re-exported for tool views).
export { call };
