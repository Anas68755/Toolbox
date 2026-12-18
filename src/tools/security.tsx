import { useEffect, useRef, useState } from "preact/hooks";
import { call } from "../bridge";
import {
  Button,
  Card,
  Checkbox,
  Field,
  ResultBox,
  Select,
  TextBox,
  confirmBox,
  runTool,
  toast,
} from "../components/ui";
import { t } from "../i18n";
import type { VaultEntry } from "../types";

// ─── Vault ───────────────────────────────────────────────────────────────────

interface VaultFile {
  entries: VaultEntry[];
}

const EMPTY_ENTRY: VaultEntry = { t: "", u: "", p: "", url: "", n: "" };

/** Copy a secret and clear the clipboard again after 30 seconds. */
async function copySecret(text: string): Promise<void> {
  try {
    await navigator.clipboard.writeText(text);
    toast("📋 " + t("copied (clears in 30s)"));
    window.setTimeout(async () => {
      try {
        const current = await navigator.clipboard.readText();
        if (current === text) await navigator.clipboard.writeText("");
      } catch {
        /* clipboard unreadable — nothing to wipe */
      }
    }, 30_000);
  } catch {
    /* clipboard unavailable */
  }
}

/** The encrypted vault: unlock, create, edit entries, change password. */
export function Vault() {
  const [names, setNames] = useState<string[]>([]);
  const [name, setName] = useState("");
  const [master, setMaster] = useState("");
  const [showMaster, setShowMaster] = useState(false);
  const [newName, setNewName] = useState("");
  const [unlocked, setUnlocked] = useState(false);
  const [entries, setEntries] = useState<VaultEntry[]>([]);
  const [search, setSearch] = useState("");
  const [form, setForm] = useState<VaultEntry>(EMPTY_ENTRY);
  const [editIndex, setEditIndex] = useState<number | null>(null);
  const [revealed, setRevealed] = useState<number | null>(null);
  const [newPw1, setNewPw1] = useState("");
  const [newPw2, setNewPw2] = useState("");
  const [busy, setBusy] = useState(false);
  const lastTouch = useRef(Date.now());

  const refreshNames = () =>
    call<string[]>("vault_list").then((list) => {
      setNames(list);
      setName((current) => current || list[0] || "");
    });

  useEffect(() => {
    refreshNames();
    // Idle auto-lock after five minutes without interaction, like the
    // original's touch timer.
    const touch = () => { lastTouch.current = Date.now(); };
    window.addEventListener("keydown", touch);
    window.addEventListener("click", touch);
    const timer = window.setInterval(() => {
      if (unlocked && Date.now() - lastTouch.current > 5 * 60_000) {
        call("vault_lock").then(() => {
          setUnlocked(false);
          setEntries([]);
          toast("🔒 " + t("Vault auto-locked (idle)"), "error");
        });
      }
    }, 30_000);
    return () => {
      window.removeEventListener("keydown", touch);
      window.removeEventListener("click", touch);
      window.clearInterval(timer);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [unlocked]);

  const unlock = () =>
    runTool(async () => {
      const file = await call<VaultFile>("vault_unlock", { name, password: master });
      setEntries(file.entries);
      setUnlocked(true);
      lastTouch.current = Date.now();
      return "";
    }, () => setMaster(""), setBusy);

  const create = () =>
    runTool(async () => {
      const file = await call<VaultFile>("vault_new", { name: newName, password: master });
      setEntries(file.entries);
      setUnlocked(true);
      setNewName("");
      await refreshNames();
      toast("✓ " + t("Vault created"));
      return "";
    }, () => setMaster(""), setBusy);

  const lock = () =>
    runTool(() => call("vault_lock"), () => {
      setUnlocked(false);
      setEntries([]);
      setMaster("");
      refreshNames();
    }, setBusy);

  const saveForm = () => {
    if (!form.t.trim()) {
      toast("✗ title required", "error");
      return;
    }
    const work = editIndex === null
      ? call<VaultFile>("vault_add_entry", { entry: form })
      : call<VaultFile>("vault_update_entry", { index: editIndex, entry: form });
    runTool(() => work, (file) => {
      setEntries(file.entries);
      setForm(EMPTY_ENTRY);
      setEditIndex(null);
      toast("✓ " + t("Save entry"));
    }, setBusy);
  };

  const editEntry = (index: number) => {
    setForm(entries[index]);
    setEditIndex(index);
  };

  const deleteEntry = (index: number) => {
    if (!confirmBox(`${t("Delete entry")}: ${entries[index].t || "—"}?`)) return;
    runTool(() => call<VaultFile>("vault_delete_entry", { index }), (file) => {
      setEntries(file.entries);
      toast("🗑 " + t("Delete entry"));
    }, setBusy);
  };

  const changePassword = () => {
    if (newPw1 !== newPw2) {
      toast("✗ " + t("Master passwords do not match"), "error");
      return;
    }
    runTool(() => call("vault_change_password", { newPassword: newPw1 }), () => {
      setNewPw1("");
      setNewPw2("");
      toast("✓ " + t("Change password"));
    }, setBusy);
  };

  const deleteVault = () => {
    if (!confirmBox(`${t("Delete vault")}: ${name}?`)) return;
    runTool(() => call<string[]>("vault_delete"), (list) => {
      setNames(list);
      setUnlocked(false);
      setEntries([]);
      setMaster("");
      setName(list[0] || "");
      toast("🗑 " + t("Vault deleted"));
    }, setBusy);
  };

  const visible = entries.filter((entry) => {
    if (!search.trim()) return true;
    const haystack = JSON.stringify(entry).toLowerCase();
    return haystack.includes(search.trim().toLowerCase());
  });

  return (
    <div class="tool-page">
      <Card title={`🔐 ${t("Vault")}`}>
        <div class="muted">{t("Encrypted vault — master password + PBKDF2")}</div>
        <Field label={t("Vault file")}>
          <Select
            value={name}
            onChange={setName}
            options={(names.length ? names : ["—"]).map((n) => ({ value: n, label: n }))}
          />
        </Field>
        <Field label={t("Master password")}>
          <input
            {...({ type: showMaster ? "text" : "password" } as unknown as Record<string, never>)}
            value={master}
            placeholder={t("Master password")}
            onInput={(e) => setMaster(e.currentTarget.value)}
          />
        </Field>
        <div class="row">
          <Button onClick={unlock} disabled={busy || !name || name === "—"}>🔓 {t("Unlock")}</Button>
          <Button onClick={() => setShowMaster(!showMaster)}>👁</Button>
        </div>
        <Field label={t("Vault name")}>
          <input
            type="text"
            value={newName}
            placeholder="my-secrets-2026"
            onInput={(e) => setNewName(e.currentTarget.value)}
          />
        </Field>
        <div class="row">
          <Button onClick={create} disabled={busy}>➕ {t("New vault")}</Button>
        </div>
        {unlocked && (
          <>
            <div class="row">
              <Button onClick={lock} disabled={busy}>🔒 {t("Lock")}</Button>
              <Button kind="danger" onClick={deleteVault} disabled={busy}>🗑 {t("Delete vault")}</Button>
            </div>
            <div class="two-column">
              <Field label={t("New password")}>
                <input type="password" value={newPw1} onInput={(e) => setNewPw1(e.currentTarget.value)} />
              </Field>
              <Field label={t("Confirm password")}>
                <input type="password" value={newPw2} onInput={(e) => setNewPw2(e.currentTarget.value)} />
              </Field>
            </div>
            <div class="row">
              <Button onClick={changePassword} disabled={busy}>🗝 {t("Change password")}</Button>
            </div>
          </>
        )}
      </Card>

      <Card title={`🗝️ ${t("Entries")}${unlocked ? ` (${entries.length})` : ""}`}>
        {!unlocked ? (
          <div class="muted">🔒 {t("Unlock")} / ➕ {t("New vault")}</div>
        ) : (
          <>
            <Field label={t("Search…")}>
              <input type="text" value={search} onInput={(e) => setSearch(e.currentTarget.value)} />
            </Field>
            <div class="entry-list">
              {visible.map((entry) => {
                const index = entries.indexOf(entry);
                return (
                  <div class="entry-row" key={index}>
                    <b>{entry.t || "—"}</b>
                    {entry.u && <span class="muted">{entry.u}</span>}
                    <span class="mono entry-pass">
                      {revealed === index ? entry.p || "—" : "••••••••"}
                    </span>
                    <button class="btn" title={t("Show")} onClick={() => setRevealed(revealed === index ? null : index)}>👁</button>
                    <button class="btn" title="password" onClick={() => copySecret(entry.p || "")}>🗝</button>
                    <button class="btn" title="username" onClick={() => copySecret(entry.u || "")}>📋</button>
                    <button class="btn" title={t("Edit")} onClick={() => editEntry(index)}>✏️</button>
                    <button class="btn btn-danger" title={t("Delete entry")} onClick={() => deleteEntry(index)}>🗑</button>
                  </div>
                );
              })}
              {visible.length === 0 && <div class="muted">(0)</div>}
            </div>
            <div class="two-column">
              <Field label="title">
                <input type="text" value={form.t} onInput={(e) => setForm({ ...form, t: e.currentTarget.value })} />
              </Field>
              <Field label="username">
                <input type="text" value={form.u} onInput={(e) => setForm({ ...form, u: e.currentTarget.value })} />
              </Field>
              <Field label="password">
                <input type="text" value={form.p} onInput={(e) => setForm({ ...form, p: e.currentTarget.value })} />
              </Field>
              <Field label="url">
                <input type="text" value={form.url} onInput={(e) => setForm({ ...form, url: e.currentTarget.value })} />
              </Field>
            </div>
            <Field label="notes">
              <input type="text" value={form.n} onInput={(e) => setForm({ ...form, n: e.currentTarget.value })} />
            </Field>
            <div class="row">
              <Button onClick={saveForm} disabled={busy}>💾 {editIndex === null ? t("Add entry") : t("Save entry")}</Button>
              {editIndex !== null && (
                <Button onClick={() => { setEditIndex(null); setForm(EMPTY_ENTRY); }}>{t("Clear")}</Button>
              )}
            </div>
          </>
        )}
      </Card>
    </div>
  );
}

// ─── Password Generator ──────────────────────────────────────────────────────

interface PasswordReport {
  passwords: string[];
  bits: number;
  level: string;
  pool: number;
}

export function PasswordGen() {
  const [length, setLength] = useState(20);
  const [opts, setOpts] = useState({ lower: true, upper: true, digits: true, symbols: true, noAmbiguous: false });
  const [report, setReport] = useState<PasswordReport | null>(null);
  const [out, setOut] = useState("");
  const [busy, setBusy] = useState(false);

  const gen = () =>
    runTool(
      () =>
        call<PasswordReport>("generate_passwords", {
          length,
          lower: opts.lower,
          upper: opts.upper,
          digits: opts.digits,
          symbols: opts.symbols,
          noAmbiguous: opts.noAmbiguous,
        }),
      (value) => {
        setReport(value);
        setOut(value.passwords.join("\n"));
      },
      setBusy,
    );

  useEffect(() => {
    gen();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const color = report
    ? report.bits < 60 ? "err" : report.bits < 80 ? "warn" : "ok"
    : "ok";

  return (
    <div class="tool-page">
      <Card title={`🔑 ${t("Password Generator")}`}>
        <Field label={`length: ${length}`}>
          <input
            type="range"
            min={6}
            max={64}
            value={length}
            onInput={(e) => setLength(Number(e.currentTarget.value))}
          />
        </Field>
        <div class="row wrap">
          <Checkbox checked={opts.lower} onChange={(v) => setOpts({ ...opts, lower: v })} label="a-z" />
          <Checkbox checked={opts.upper} onChange={(v) => setOpts({ ...opts, upper: v })} label="A-Z" />
          <Checkbox checked={opts.digits} onChange={(v) => setOpts({ ...opts, digits: v })} label="0-9" />
          <Checkbox checked={opts.symbols} onChange={(v) => setOpts({ ...opts, symbols: v })} label="!@#" />
          <Checkbox checked={opts.noAmbiguous} onChange={(v) => setOpts({ ...opts, noAmbiguous: v })} label="no ambiguous" />
        </div>
        <TextBox value={out} onChange={setOut} rows={5} mono />
        <div class="meter" role="progressbar" aria-valuenow={Math.round(((report?.bits ?? 0) / 128) * 100)}>
          <div class={`meter-fill meter-${color}`} style={{ width: `${Math.min(100, ((report?.bits ?? 0) / 128) * 100)}%` }} />
        </div>
        <div class="muted">
          {report && `entropy ≈ ${report.bits} bits  ·  ${report.level}  ·  pool ${report.pool} chars`}
        </div>
        <div class="row">
          <Button onClick={gen} disabled={busy}>🎲 {t("Generate")}</Button>
          <Button onClick={() => navigator.clipboard.writeText(out.split("\n")[0] || "")}>{t("Copy")}</Button>
        </div>
      </Card>
    </div>
  );
}

// ─── Text Hash ───────────────────────────────────────────────────────────────

export function TextHash() {
  const [text, setText] = useState("hello");
  const [report, setReport] = useState("");
  const run = (value?: string) =>
    runTool(() => call<string>("hash_text", { text: value ?? text }), setReport);
  useEffect(() => {
    run();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  return (
    <div class="tool-page">
      <Card title={`#️⃣ ${t("Text Hash")}`}>
        <TextBox value={text} onChange={(v) => { setText(v); run(v); }} rows={3} mono />
        <ResultBox text={report} />
        <div class="row">
          <Button onClick={() => run()}>{t("Run")}</Button>
        </div>
      </Card>
    </div>
  );
}

// ─── UUID Generator ──────────────────────────────────────────────────────────

export function UuidGen() {
  const [kind, setKind] = useState("uuid4 (random)");
  const [name, setName] = useState("example.com");
  const [count, setCount] = useState("10");
  const [out, setOut] = useState("");
  const [busy, setBusy] = useState(false);
  const gen = () =>
    runTool(() => call<string[]>("generate_uuids", { kind, name, count: Number(count) || 10 }),
      (list) => setOut(list.join("\n")), setBusy);
  useEffect(() => {
    gen();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  return (
    <div class="tool-page">
      <Card title={`🆔 ${t("UUID Generator")}`}>
        <Field label="version">
          <Select
            value={kind}
            onChange={setKind}
            options={["uuid4 (random)", "uuid1 (time)", "uuid5 (name)", "ULID-like"].map((k) => ({ value: k, label: k }))}
          />
        </Field>
        <Field label="name (v5)">
          <input type="text" value={name} onInput={(e) => setName(e.currentTarget.value)} />
        </Field>
        <Field label="count">
          <input type="text" value={count} onInput={(e) => setCount(e.currentTarget.value)} />
        </Field>
        <TextBox value={out} onChange={setOut} rows={7} mono />
        <div class="row">
          <Button onClick={gen} disabled={busy}>🎲 {t("Generate")}</Button>
        </div>
      </Card>
    </div>
  );
}
