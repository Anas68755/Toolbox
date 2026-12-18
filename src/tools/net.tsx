import { useEffect, useState } from "preact/hooks";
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

/** Port Scanner: host + range, threaded TCP probe, Stop button. */
export function Ports() {
  const [host, setHost] = useState("127.0.0.1");
  const [range, setRange] = useState("1-1024");
  const [out, setOut] = useState("");
  const [busy, setBusy] = useState(false);

  const scan = () =>
    runTool(() => call<string>("ports_scan", { host, range }), setOut, setBusy);
  const stop = () => call<void>("ports_stop");

  useEffect(() => {
    scan();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  return (
    <div class="tool-page">
      <Card title={`📡 ${t("Port Scanner")}`}>
        <div class="two-column">
          <Field label="host">
            <input type="text" value={host} onInput={(e) => setHost(e.currentTarget.value)} />
          </Field>
          <Field label="ports">
            <input type="text" value={range} onInput={(e) => setRange(e.currentTarget.value)} />
          </Field>
        </div>
        <TextBox value={out} onChange={setOut} rows={12} mono />
        <div class="row">
          <Button onClick={scan} disabled={busy}>▶ {t("Start")}</Button>
          <Button onClick={stop}>⏹ {t("Stop")}</Button>
        </div>
      </Card>
    </div>
  );
}

const HTTP_METHODS = ["GET", "POST", "PUT", "DELETE", "HEAD"];

/** HTTP Client: method + URL + headers + body → status, headers, JSON body. */
export function HttpClient() {
  const [method, setMethod] = useState("GET");
  const [url, setUrl] = useState("https://api.github.com");
  const [headers, setHeaders] = useState("");
  const [body, setBody] = useState("");
  const [out, setOut] = useState("");
  const [busy, setBusy] = useState(false);

  const send = () =>
    runTool(() => call<string>("http_send", { method, url, headers, body }), setOut, setBusy);

  return (
    <div class="tool-page">
      <Card title={`🛰️ ${t("HTTP Client")}`}>
        <div class="two-column">
          <Field label="method">
            <Select value={method} onChange={setMethod} options={HTTP_METHODS.map((m) => ({ value: m, label: m }))} />
          </Field>
          <Field label="URL">
            <input type="text" value={url} onInput={(e) => setUrl(e.currentTarget.value)} />
          </Field>
        </div>
        <Field label={t("headers (Key: value per line)")}>
          <input type="text" value={headers} onInput={(e) => setHeaders(e.currentTarget.value)} />
        </Field>
        <div class="muted">body (JSON / raw)</div>
        <TextBox value={body} onChange={setBody} rows={4} mono />
        <TextBox value={out} onChange={setOut} rows={12} mono />
        <div class="row">
          <Button onClick={send} disabled={busy || !url.trim()}>▶ {t("Run")}</Button>
          <Button onClick={() => navigator.clipboard.writeText(out)}>{t("Copy")}</Button>
        </div>
      </Card>
    </div>
  );
}

/** Shared output card for the API tools: a run button plus a report box. */
export function ApiReportCard(props: {
  title: string;
  runLabel: string;
  icon: string;
  busy: boolean;
  out: string;
  onRun: () => void;
  children?: preact.ComponentChildren;
  status?: string;
}) {
  return (
    <Card title={`${props.icon} ${props.title}`}>
      {props.children}
      <TextBox value={props.out} onChange={() => { /* read-only report */ }} rows={12} mono />
      {props.status && <div class="muted">{props.status}</div>}
      <div class="row">
        <Button onClick={props.onRun} disabled={props.busy}>{props.runLabel}</Button>
      </div>
    </Card>
  );
}

/** Hacker News reader used by the News view's fallback notice. */
export function NewsHint() {
  return (
    <div class="muted">
      {t("For country/topic headlines add a NewsAPI key in Settings.")}
      {" "}
      <button class="btn btn-ghost" onClick={() => toast("⚙ Settings → API Keys")}>
        {t("Settings")}
      </button>
    </div>
  );
}
