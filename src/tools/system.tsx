import { useEffect, useRef, useState } from "preact/hooks";
import { call } from "../bridge";
import {
  Button,
  Card,
  Field,
  ResultBox,
  Select,
  bytes,
  confirmBox,
  runTool,
  toast,
} from "../components/ui";
import { t } from "../i18n";
import type { NetworkInfo, ProcRow } from "../types";

/** System Information: the original's full text report. */
export function SysInfo() {
  const [report, setReport] = useState("");
  const [busy, setBusy] = useState(false);
  const load = () => runTool(() => call<string>("system_report"), setReport, setBusy);
  useEffect(() => {
    load();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  return (
    <div class="tool-page">
      <Card title={`🖥️ ${t("System Information")}`}>
        <ResultBox text={report} />
        <div class="row">
          <Button onClick={load} disabled={busy}>
            {t("Refresh")}
          </Button>
        </div>
      </Card>
    </div>
  );
}

/** Process Manager: filter, sort, terminate. */
export function Procs() {
  const [rows, setRows] = useState<ProcRow[]>([]);
  const [filter, setFilter] = useState("");
  const [sort, setSort] = useState("cpu");
  const [pid, setPid] = useState("");
  const [busy, setBusy] = useState(false);
  const query = useRef({ filter, sort });

  const load = () => {
    const current = { filter, sort };
    query.current = current;
    return runTool(
      () => call<ProcRow[]>("list_processes", { filter, sortBy: sort }),
      (value) => setRows(value),
      setBusy,
    );
  };
  useEffect(() => {
    load();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const shown = rows.slice(0, 300);
  const kill = () => {
    const target = Number(pid.trim());
    if (!Number.isInteger(target) || target <= 0) {
      toast("invalid PID", "error");
      return;
    }
    if (!confirmBox(`${t("Terminate process?")}  (PID ${target})`)) return;
    runTool(() => call<string>("kill_process", { pid: target }), (message) => {
      toast(message);
      setPid("");
      load();
    }, setBusy);
  };

  return (
    <div class="tool-page">
      <Card title={`🧩 ${t("Process Manager")}`}>
        <div class="row wrap">
          <input
            type="text"
            class="grow"
            placeholder="filter by name / pid"
            value={filter}
            onInput={(event) => setFilter(event.currentTarget.value)}
            onKeyDown={(event) => event.key === "Enter" && load()}
          />
          <Select
            value={sort}
            onChange={setSort}
            options={[
              { value: "cpu", label: "cpu" },
              { value: "memory", label: "memory" },
              { value: "name", label: "name" },
              { value: "pid", label: "pid" },
            ]}
          />
          <input
            type="text"
            class="pid"
            placeholder="PID"
            value={pid}
            onInput={(event) => setPid(event.currentTarget.value)}
          />
          <Button onClick={load} disabled={busy}>
            {t("Refresh")}
          </Button>
          <Button kind="danger" onClick={kill}>
            ⛔ Kill PID
          </Button>
        </div>
        <div class="table-wrap">
          <table class="table">
            <thead>
              <tr>
                <th>PID</th>
                <th>NAME</th>
                <th>USER</th>
                <th>CPU%</th>
                <th>MEM</th>
              </tr>
            </thead>
            <tbody>
              {shown.map((row) => (
                <tr key={row.pid}>
                  <td>{row.pid}</td>
                  <td>{row.name}</td>
                  <td>{row.user}</td>
                  <td>{row.cpu.toFixed(1)}</td>
                  <td>{bytes(row.mem)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
        <div class="muted">{rows.length} processes{rows.length > 300 ? " (first 300 shown)" : ""}</div>
      </Card>
    </div>
  );
}

/** Network Info: local facts, public IP, ping. */
export function Network() {
  const [info, setInfo] = useState<NetworkInfo | null>(null);
  const [publicIp, setPublicIp] = useState("");
  const [host, setHost] = useState("1.1.1.1");
  const [pingOut, setPingOut] = useState("");
  const [busy, setBusy] = useState(false);

  const load = () => runTool(() => call<NetworkInfo>("network_info"), setInfo, setBusy);
  const fetchPublic = () =>
    runTool(() => call<string>("public_ip"), setPublicIp, setBusy);
  const doPing = () => runTool(() => call<string>("ping", { host }), setPingOut, setBusy);

  useEffect(() => {
    load();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  return (
    <div class="tool-page">
      <Card title={`🌐 ${t("Network Info")}`}>
        <dl class="facts">
          <dt>Hostname</dt>
          <dd>{info?.hostname ?? "…"}</dd>
          <dt>Local IP</dt>
          <dd>{info?.local_ip ?? "…"}</dd>
          {publicIp && (
            <>
              <dt>Public IP</dt>
              <dd>{publicIp}</dd>
            </>
          )}
          <dt>Traffic</dt>
          <dd>
            ↑ {bytes(info?.sent ?? 0)} ↓ {bytes(info?.recv ?? 0)}
          </dd>
        </dl>
        <div class="iface-list">
          {info?.interfaces.map((iface) => (
            <div key={iface.name} class="iface">
              <span class="mono">{iface.name}</span>
              <span>{iface.ips.join(", ")}</span>
            </div>
          ))}
        </div>
        <div class="row">
          <Button onClick={load} disabled={busy}>
            {t("Refresh")}
          </Button>
          <Button onClick={fetchPublic} disabled={busy}>
            🌍 Public IP
          </Button>
        </div>
      </Card>
      <Card title="📶 Ping">
        <Field label="host">
          <input type="text" value={host} onInput={(event) => setHost(event.currentTarget.value)} />
        </Field>
        <ResultBox text={pingOut} />
        <div class="row">
          <Button onClick={doPing} disabled={busy}>
            📶 {t("Run")}
          </Button>
        </div>
      </Card>
    </div>
  );
}

/** DNS Lookup. */
export function Dns() {
  const [host, setHost] = useState("github.com");
  const [out, setOut] = useState("");
  const [busy, setBusy] = useState(false);
  const lookup = () => runTool(() => call<string>("dns_lookup", { host }), setOut, setBusy);
  return (
    <div class="tool-page">
      <Card title={`🔎 ${t("DNS Lookup")}`}>
        <Field label="domain / ip">
          <input type="text" value={host} onInput={(event) => setHost(event.currentTarget.value)} />
        </Field>
        <ResultBox text={out} />
        <div class="row">
          <Button onClick={lookup} disabled={busy}>
            🔎 {t("Run")}
          </Button>
        </div>
      </Card>
    </div>
  );
}

/** HTTP Headers. */
export function Headers() {
  const [url, setUrl] = useState("https://example.com");
  const [out, setOut] = useState("");
  const [busy, setBusy] = useState(false);
  const inspect = () => runTool(() => call<string>("http_headers", { url }), setOut, setBusy);
  return (
    <div class="tool-page">
      <Card title={`📨 ${t("HTTP Headers")}`}>
        <Field label="URL">
          <input type="text" value={url} onInput={(event) => setUrl(event.currentTarget.value)} />
        </Field>
        <ResultBox text={out} />
        <div class="row">
          <Button onClick={inspect} disabled={busy}>
            📨 {t("Run")}
          </Button>
        </div>
      </Card>
    </div>
  );
}

/** Time Zones: convert + world clock, like the original. */
export function Timezones() {
  const [zones, setZones] = useState<string[]>([]);
  const [from, setFrom] = useState("UTC");
  const [to, setTo] = useState("Europe/Istanbul");
  const [when, setWhen] = useState("");
  const [out, setOut] = useState("");

  useEffect(() => {
    call<string[]>("timezone_list").then(setZones).catch(() => setZones([]));
    const now = new Date();
    const pad = (n: number) => String(n).padStart(2, "0");
    setWhen(
      `${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(now.getDate())} ${pad(now.getHours())}:${pad(now.getMinutes())}`,
    );
  }, []);

  const convert = () =>
    runTool(() => call<string>("tz_convert", { from, to, when }), setOut);

  useEffect(() => {
    if (zones.length > 0 && !out) convert();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [zones.length]);

  const options = zones.map((zone) => ({ value: zone, label: zone }));
  return (
    <div class="tool-page">
      <Card title={`🕓 ${t("Time Zones")}`}>
        <div class="two-column">
          <Field label="from">
            <Select value={from} onChange={setFrom} options={options} />
          </Field>
          <Field label="to">
            <Select value={to} onChange={setTo} options={options} />
          </Field>
        </div>
        <Field label="datetime (YYYY-MM-DD HH:MM)">
          <input type="text" value={when} onInput={(event) => setWhen(event.currentTarget.value)} />
        </Field>
        <ResultBox text={out} />
        <div class="row">
          <Button onClick={convert}>{t("Convert")}</Button>
        </div>
      </Card>
    </div>
  );
}
