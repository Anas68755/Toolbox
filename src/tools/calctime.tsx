import { useEffect, useRef, useState } from "preact/hooks";
import { call } from "../bridge";
import {
  Button,
  Card,
  Field,
  Select,
  TextBox,
  runTool,
  toast,
} from "../components/ui";
import { t } from "../i18n";

/** Calculator: safe live evaluation, history, keypad — like the original. */
export function Calc() {
  const [expr, setExpr] = useState("");
  const [result, setResult] = useState("0");
  const [history, setHistory] = useState<string[]>([]);
  const [busy, setBusy] = useState(false);

  const compute = (value: string) => {
    const source = value.trim();
    if (!source) {
      setResult("0");
      return;
    }
    runTool(() => call<string>("calc_eval", { expr: source }), setResult, setBusy);
  };
  const push = () => {
    const source = expr.trim();
    if (!source) return;
    runTool(() => call<string>("calc_eval", { expr: source }), (value) => {
      setHistory((current) => [`${source} = ${value}`, ...current].slice(0, 100));
      setResult(value);
    }, setBusy);
  };
  const clear = () => {
    setExpr("");
    setResult("0");
  };

  return (
    <div class="tool-page">
      <Card title={`🧮 ${t("Calculator")}`}>
        <div class="muted">{t("Safe: parsed via ast — no eval")}</div>
        <input
          class="calc-input"
          type="text"
          value={expr}
          onInput={(e) => { setExpr(e.currentTarget.value); compute(e.currentTarget.value); }}
          onKeyDown={(e) => { if (e.key === "Enter") push(); }}
          aria-label="expression"
        />
        <div class="calc-result" data-testid="calc-result">{result}</div>
        <TextBox value={history.join("\n")} onChange={() => { /* read-only history */ }} rows={4} mono />
        <div class="op-grid calc-grid">
          {["7", "8", "9", "/", "(", ")", "4", "5", "6", "*", "sqrt(", "^",
            "1", "2", "3", "-", "pi", "e", "0", ".", "%", "+", "log(", "C"].map((key) => (
            <Button key={key} onClick={() => {
              if (key === "C") { clear(); return; }
              const next = expr + key;
              setExpr(next);
              compute(next);
            }}>{key}</Button>
          ))}
        </div>
        <div class="row">
          <Button onClick={push} disabled={busy}>= {t("Run")}</Button>
          <Button onClick={() => setHistory([])}>{t("Clear")}</Button>
        </div>
      </Card>
    </div>
  );
}

/** The original's unit tables, in insertion order. */
const UNIT_TABLES: Record<string, string[]> = {
  Length: ["mm", "cm", "m", "km", "inch", "ft", "yd", "mile", "nmi"],
  Weight: ["mg", "g", "kg", "ton", "oz", "lb", "stone"],
  Data: ["bit", "B", "KB", "MB", "GB", "TB", "PB"],
  Speed: ["m/s", "km/h", "mph", "knot", "ft/s"],
  Time: ["ms", "s", "min", "h", "day", "week", "year"],
  Area: ["mm²", "cm²", "m²", "km²", "ft²", "acre", "hectare"],
  Volume: ["ml", "l", "m³", "cup", "gal(US)", "pint"],
  Temperature: ["°C", "°F", "K"],
};

/** Unit Converter: category, from/to, live full table. */
export function Units() {
  const [category, setCategory] = useState("Length");
  const [value, setValue] = useState("1");
  const [from, setFrom] = useState("m");
  const [to, setTo] = useState("km");
  const [out, setOut] = useState("");
  const [busy, setBusy] = useState(false);
  const units = UNIT_TABLES[category] ?? [];

  const convert = (
    cat: string = category,
    val: string = value,
    frm: string = from,
    dst: string = to,
  ) => {
    const parsed = Number(val.replace(/[^\d.eE+-]/g, "")) || 0;
    runTool(() => call<string>("units_convert", { category: cat, value: parsed, from: frm, to: dst }),
      setOut, setBusy);
  };

  const pickCategory = (next: string) => {
    setCategory(next);
    const names = UNIT_TABLES[next] ?? [];
    setFrom(names[0] ?? "");
    setTo(names[1] ?? names[0] ?? "");
    convert(next, value, names[0] ?? "", names[1] ?? names[0] ?? "");
  };

  useEffect(() => {
    convert();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  return (
    <div class="tool-page">
      <Card title={`📏 ${t("Unit Converter")}`}>
        <Field label="category">
          <Select value={category} onChange={pickCategory}
            options={Object.keys(UNIT_TABLES).map((c) => ({ value: c, label: c }))} />
        </Field>
        <Field label="value">
          <input type="text" value={value} onInput={(e) => { setValue(e.currentTarget.value); convert(category, e.currentTarget.value); }} />
        </Field>
        <div class="two-column">
          <Field label="from">
            <Select value={from} onChange={(v) => { setFrom(v); convert(category, value, v, to); }} disabled={busy}
              options={units.map((u) => ({ value: u, label: u }))} />
          </Field>
          <Field label="to">
            <Select value={to} onChange={(v) => { setTo(v); convert(category, value, from, v); }} disabled={busy}
              options={units.map((u) => ({ value: u, label: u }))} />
          </Field>
        </div>
        <TextBox value={out} onChange={() => { /* read-only table */ }} rows={10} mono />
      </Card>
    </div>
  );
}

/** Date & Time: difference/age report + timestamp conversion. */
export function Datetime() {
  const today = new Date().toISOString().slice(0, 10);
  const [d1, setD1] = useState("1990-01-01");
  const [d2, setD2] = useState(today);
  const [out, setOut] = useState("");
  const [tsIn, setTsIn] = useState(String(Math.floor(Date.now() / 1000)));
  const [tsOut, setTsOut] = useState("");
  const [busy, setBusy] = useState(false);

  const diff = (a: string = d1, b: string = d2) =>
    runTool(() => call<string>("date_diff", { d1: a, d2: b }), setOut, setBusy);
  const convTs = (value: string = tsIn) =>
    runTool(() => call<string>("timestamp_convert", { value: Number(value) || 0 }), setTsOut, setBusy);
  const now = () => {
    const value = String(Math.floor(Date.now() / 1000));
    setTsIn(value);
    convTs(value);
  };

  useEffect(() => {
    diff();
    convTs();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  return (
    <div class="tool-page">
      <Card title={`📅 ${t("Date difference / Age")}`}>
        <div class="two-column">
          <Field label="date 1">
            <input type="text" value={d1} onInput={(e) => setD1(e.currentTarget.value)} />
          </Field>
          <Field label="date 2">
            <input type="text" value={d2} onInput={(e) => setD2(e.currentTarget.value)} />
          </Field>
        </div>
        <TextBox value={out} onChange={() => { /* read-only report */ }} rows={9} mono />
        <div class="row">
          <Button onClick={() => diff()} disabled={busy}>⇄ {t("Run")}</Button>
        </div>
      </Card>
      <Card title={`⏲️ ${t("Timestamp ⇄ Date")}`}>
        <Field label="timestamp">
          <input type="text" value={tsIn} onInput={(e) => setTsIn(e.currentTarget.value)} />
        </Field>
        <TextBox value={tsOut} onChange={() => { /* read-only report */ }} rows={5} mono />
        <div class="row">
          <Button onClick={() => convTs()} disabled={busy}>{t("Convert")}</Button>
          <Button onClick={now} disabled={busy}>⏱ now</Button>
        </div>
      </Card>
    </div>
  );
}

/** Stopwatch + countdown, in the browser (like the original's timers). */
export function Timer() {
  const [display, setDisplay] = useState("00:00:00.0");
  const [laps, setLaps] = useState<string[]>([]);
  const runState = useRef({ t0: 0, acc: 0, run: false });
  const [cdDisplay, setCdDisplay] = useState("05:00");
  const [minutes, setMinutes] = useState("5");
  const cdState = useRef({ end: 0, run: false });

  const fmt = (seconds: number): string => {
    const total = Math.max(0, Math.floor(seconds));
    const h = Math.floor(total / 3600);
    const m = Math.floor((total % 3600) / 60);
    const s = total % 60;
    const pad = (n: number) => String(n).padStart(2, "0");
    return `${pad(h)}:${pad(m)}:${pad(s)}.${Math.floor((seconds * 10) % 10)}`;
  };
  const fmtCd = (seconds: number): string => {
    const total = Math.max(0, Math.round(seconds));
    const h = Math.floor(total / 3600);
    const m = Math.floor((total % 3600) / 60);
    const s = total % 60;
    const pad = (n: number) => String(n).padStart(2, "0");
    return h ? `${h}:${pad(m)}:${pad(s)}` : `${pad(m)}:${pad(s)}`;
  };

  useEffect(() => {
    const timer = window.setInterval(() => {
      const sw = runState.current;
      if (sw.run) {
        setDisplay(fmt(sw.acc + (Date.now() / 1000 - sw.t0)));
      }
      const cd = cdState.current;
      if (cd.run) {
        const left = cd.end - Date.now() / 1000;
        if (left <= 0) {
          cd.run = false;
          setCdDisplay("00:00");
          toast("⏰ " + t("Time is up!"));
        } else {
          setCdDisplay(fmtCd(left));
        }
      }
    }, 100);
    return () => window.clearInterval(timer);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const toggle = () => {
    const sw = runState.current;
    if (sw.run) {
      sw.acc += Date.now() / 1000 - sw.t0;
      sw.run = false;
    } else {
      sw.t0 = Date.now() / 1000;
      sw.run = true;
    }
    setDisplay(fmt(sw.acc + (sw.run ? Date.now() / 1000 - sw.t0 : 0)));
  };
  const reset = () => {
    runState.current = { t0: 0, acc: 0, run: false };
    setDisplay("00:00:00.0");
  };
  const lap = () => setLaps((current) => [display, ...current]);
  const startCd = () => {
    const mins = Number(minutes) || 0;
    cdState.current = { end: Date.now() / 1000 + mins * 60, run: true };
  };
  const stopCd = () => { cdState.current.run = false; };

  return (
    <div class="tool-page">
      <Card title={`⏱️ ${t("Stopwatch")}`}>
        <div class="big-display" data-testid="stopwatch">{display}</div>
        <TextBox value={laps.join("\n")} onChange={() => { /* read-only laps */ }} rows={4} mono />
        <div class="row">
          <Button onClick={toggle}>▶/⏸</Button>
          <Button onClick={lap}>⏺ Lap</Button>
          <Button onClick={reset}>⟲ {t("Reset")}</Button>
        </div>
      </Card>
      <Card title={`⏳ ${t("Countdown")}`}>
        <Field label="minutes">
          <input type="text" value={minutes} onInput={(e) => setMinutes(e.currentTarget.value)} />
        </Field>
        <div class="big-display" data-testid="countdown">{cdDisplay}</div>
        <div class="row">
          <Button onClick={startCd}>▶ {t("Start")}</Button>
          <Button onClick={stopCd}>⏹ {t("Stop")}</Button>
        </div>
      </Card>
    </div>
  );
}

/** Pomodoro: focus/break phases with a progress bar and cycle count. */
export function Pomodoro() {
  const [work, setWork] = useState("25");
  const [rest, setRest] = useState("5");
  const [phase, setPhase] = useState("READY");
  const [display, setDisplay] = useState("25:00");
  const [progress, setProgress] = useState(0);
  const [cycles, setCycles] = useState(0);
  const state = useRef({ run: false, isWork: true, end: 0, total: 1, cycles: 0 });

  const fmtCd = (seconds: number): string => {
    const total = Math.max(0, Math.round(seconds));
    const m = Math.floor(total / 60);
    const s = total % 60;
    return `${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
  };
  const startPhase = (ref: { run: boolean; isWork: boolean; end: number; total: number; cycles: number }) => {
    const mins = Number(ref.isWork ? work : rest) || 25;
    ref.total = mins * 60;
    ref.end = Date.now() / 1000 + ref.total;
    ref.run = true;
    setPhase(ref.isWork ? "FOCUS" : "BREAK");
    setDisplay(fmtCd(ref.total));
  };

  useEffect(() => {
    const timer = window.setInterval(() => {
      const st = state.current;
      if (st.run) {
        const left = st.end - Date.now() / 1000;
        if (left <= 0) {
          toast("🍅 " + (st.isWork ? t("Break time!") : t("Back to work!")));
          if (st.isWork) {
            st.cycles += 1;
            setCycles(st.cycles);
          }
          st.isWork = !st.isWork;
          startPhase(st);
        } else {
          setDisplay(fmtCd(left));
          setProgress(1 - left / st.total);
        }
      }
    }, 250);
    return () => window.clearInterval(timer);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [work, rest]);

  const start = () => startPhase(state.current);
  const stop = () => {
    state.current.run = false;
    setPhase("READY");
    setDisplay(fmtCd((Number(work) || 25) * 60));
    setProgress(0);
  };

  return (
    <div class="tool-page">
      <Card title={`🍅 ${t("Pomodoro")}`}>
        <div class="two-column">
          <Field label={t("work (min)")}>
            <input type="text" value={work} onInput={(e) => setWork(e.currentTarget.value)} />
          </Field>
          <Field label={t("break (min)")}>
            <input type="text" value={rest} onInput={(e) => setRest(e.currentTarget.value)} />
          </Field>
        </div>
        <div class={`pomodoro-phase phase-${phase.toLowerCase()}`} data-testid="pomodoro-phase">{phase}</div>
        <div class="big-display" data-testid="pomodoro-display">{display}</div>
        <div class="meter" role="progressbar" aria-valuenow={Math.round(progress * 100)}>
          <div class="meter-fill meter-ok" style={{ width: `${progress * 100}%` }} />
        </div>
        <div class="muted" data-testid="pomodoro-cycles">completed pomodoros: {cycles}</div>
        <div class="row">
          <Button onClick={start}>▶ {t("Start")}</Button>
          <Button onClick={stop}>⏹ {t("Stop")}</Button>
        </div>
      </Card>
    </div>
  );
}
