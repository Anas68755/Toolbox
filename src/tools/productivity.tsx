import { useEffect, useRef, useState } from "preact/hooks";
import { call } from "../bridge";
import {
  Button,
  Card,
  PathField,
  Select,
  TextBox,
  confirmBox,
  runTool,
  toast,
} from "../components/ui";
import { t } from "../i18n";

interface Task {
  text: string;
  done: boolean;
  priority: string;
  created: string;
}

const PRIORITIES = ["low", "normal", "high"];

const PRIORITY_CLASS: Record<string, string> = {
  high: "prio-high",
  normal: "prio-normal",
  low: "prio-low",
};

/** Todo List: tasks with priority, done toggle and clear-done. */
export function Todo() {
  const [tasks, setTasks] = useState<Task[]>([]);
  const [text, setText] = useState("");
  const [priority, setPriority] = useState("normal");
  const [busy, setBusy] = useState(false);

  const refresh = () => call<Task[]>("todo_list").then(setTasks);
  useEffect(() => {
    refresh();
  }, []);

  const add = () => {
    if (!text.trim()) return;
    runTool(() => call<Task[]>("todo_add", { text, priority }), (list) => {
      setTasks(list);
      setText("");
    }, setBusy);
  };
  const toggle = (index: number) =>
    runTool(() => call<Task[]>("todo_toggle", { index }), setTasks, setBusy);
  const remove = (index: number) =>
    runTool(() => call<Task[]>("todo_remove", { index }), setTasks, setBusy);
  const clearDone = () =>
    runTool(() => call<Task[]>("todo_clear_done"), setTasks, setBusy);

  const done = tasks.filter((task) => task.done).length;

  return (
    <div class="tool-page">
      <Card title={`✅ ${t("Todo List")}`}>
        <div class="row">
          <input
            class="grow"
            type="text"
            placeholder="new task…"
            value={text}
            onInput={(e) => setText(e.currentTarget.value)}
            onKeyDown={(e) => { if (e.key === "Enter") add(); }}
          />
          <Select value={priority} onChange={setPriority} options={PRIORITIES.map((p) => ({ value: p, label: p }))} />
          <Button onClick={add} disabled={busy}>➕ {t("Add")}</Button>
        </div>
        <div class="todo-list" data-testid="todo-list">
          {tasks.map((task) => {
            const index = tasks.indexOf(task);
            return (
              <div class={`todo-row ${task.done ? "todo-done" : ""}`} key={index}>
                <input
                  type="checkbox"
                  checked={task.done}
                  onChange={() => toggle(index)}
                  aria-label={`done: ${task.text}`}
                />
                <span class={`todo-text ${PRIORITY_CLASS[task.priority] ?? ""}`}>
                  {task.done ? "✔ " : ""}{task.text}
                </span>
                <span class="muted todo-date">{task.created.slice(0, 10)}</span>
                <button class="btn btn-ghost" title="✕" onClick={() => remove(index)}>✕</button>
              </div>
            );
          })}
          {tasks.length === 0 && <div class="muted">(0)</div>}
        </div>
        <div class="row">
          <Button onClick={clearDone} disabled={busy}>🧹 Clear done</Button>
          <span class="muted">{done}/{tasks.length} {t("Done").toLowerCase()}</span>
        </div>
      </Card>
    </div>
  );
}

/** Notes: one autosaved scratchpad file. */
export function Notes() {
  const [text, setText] = useState("");
  const [status, setStatus] = useState("💾 " + t("autosave every 30s"));
  const [busy, setBusy] = useState(false);
  const [path, setPath] = useState("");
  const dirty = useRef(false);

  useEffect(() => {
    call<string>("notes_get").then((content) => {
      setText(content);
      dirty.current = false;
    });
    // Autosave every 30 seconds like the original.
    const timer = window.setInterval(() => {
      if (dirty.current) {
        save();
      }
    }, 30_000);
    return () => window.clearInterval(timer);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const save = (value?: string) =>
    runTool(() => call<string>("notes_save", { text: value ?? text }), setStatus, setBusy);

  const load = () => {
    const source = path.trim();
    if (!source) return;
    runTool(async () => {
      const content = await call<string>("read_text_file", { path: source });
      return content;
    }, (content) => {
      setText(content);
      dirty.current = false;
    }, setBusy);
  };

  return (
    <div class="tool-page">
      <Card title={`📝 ${t("Notes")}`}>
        <TextBox value={text} onChange={(value) => { setText(value); dirty.current = true; }} rows={14} />
        <div class="muted">{status}</div>
        <PathField value={path} onChange={setPath} kind="file" placeholder="load from… (optional)" />
        <div class="row">
          <Button onClick={() => save()} disabled={busy}>💾 {t("Save")}</Button>
          <Button onClick={load} disabled={busy || !path}>📂 {t("Load")}</Button>
        </div>
      </Card>
    </div>
  );
}

interface BackupFileInfo {
  name: string;
  exists: boolean;
  size: number;
}

/** Backup: export/import the bundle + the local files card. */
export function BackupTool() {
  const [out, setOut] = useState("");
  const [files, setFiles] = useState<BackupFileInfo[]>([]);
  const [path, setPath] = useState("");
  const [busy, setBusy] = useState(false);

  const refresh = () => call<BackupFileInfo[]>("backup_files").then(setFiles);
  useEffect(() => {
    refresh();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const exportBackup = () =>
    runTool(() => call<string>("backup_export"), (report) => {
      setOut(report);
      refresh();
    }, setBusy);
  const importBackup = () => {
    const source = path.trim();
    if (!source) {
      toast("✗ choose a backup file first", "error");
      return;
    }
    if (!confirmBox(t("Restart the app to apply everything.") + ` (${source})`)) return;
    runTool(() => call<string>("backup_import", { path: source }), (report) => {
      setOut(report);
      refresh();
    }, setBusy);
  };

  return (
    <div class="tool-page">
      <Card title={`💾 ${t("Backup")}`}>
        <PathField value={path} onChange={setPath} kind="file" placeholder="backup file to import…" />
        <TextBox value={out} onChange={setOut} rows={4} mono />
        <div class="row">
          <Button onClick={exportBackup} disabled={busy}>📤 {t("Export")}</Button>
          <Button onClick={importBackup} disabled={busy || !path.trim()}>📥 {t("Import")}</Button>
        </div>
      </Card>
      <Card title={`📁 ${t("Local files")}`}>
        <div class="muted mono" data-testid="backup-files">
          {files.map((file) => (
            <div key={file.name}>
              {" "}{file.exists ? "✓" : "·"}  {file.name.padEnd(34)} {file.exists ? `${(file.size / 1024).toFixed(1)} KB` : "-"}
            </div>
          ))}
          {files.length === 0 && "—"}
        </div>
      </Card>
    </div>
  );
}
