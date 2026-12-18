import { useEffect, useState } from "preact/hooks";
import { openTool, systemSnapshot } from "../actions";
import { bytes, Card, Meter, uptime } from "../components/ui";
import { SECTIONS, t, tf } from "../i18n";
import { useStore } from "../store";
import type { SystemSnapshot, ToolInfo } from "../types";

function Stat({ label, value, detail, used, total }: { label: string; value: string; detail: string; used: number; total: number }) {
  return (
    <Card>
      <div class="stat-label">{label}</div>
      <div class="stat-value">{value}</div>
      <Meter value={used} max={total} />
      <div class="stat-detail">{detail}</div>
    </Card>
  );
}

function Launcher({ title, tools }: { title: string; tools: ToolInfo[] }) {
  if (tools.length === 0) return null;
  return (
    <Card title={title}>
      <div class="chips">
        {tools.map((tool) => (
          <button key={tool.id} class="chip" onClick={() => openTool(tool.id)}>
            <span class="tool-icon">{tool.icon}</span>
            {t(tool.title)}
          </button>
        ))}
      </div>
    </Card>
  );
}

export function Dashboard() {
  const settings = useStore((s) => s.settings);
  const tools = useStore((s) => s.tools);
  const [snap, setSnap] = useState<SystemSnapshot | null>(null);
  const [error, setError] = useState("");

  useEffect(() => {
    let alive = true;
    const tick = async () => {
      try {
        const value = await systemSnapshot();
        if (alive) {
          setSnap(value);
          setError("");
        }
      } catch (err) {
        if (alive) setError(String(err));
      }
    };
    tick();
    const timer = window.setInterval(tick, 2000);
    return () => {
      alive = false;
      window.clearInterval(timer);
    };
  }, []);

  const byId = new Map(tools.map((tool) => [tool.id, tool]));
  const pick = (ids: string[]) => ids.map((id) => byId.get(id)).filter((tool): tool is ToolInfo => Boolean(tool));
  const ported = ["dashboard", "settings", "about"];

  return (
    <div class="tool-page">
      {error && <div class="alert">{error}</div>}
      <div class="stat-grid">
        {snap && (
          <>
            <Stat
              label={t("CPU")}
              value={`${snap.cpu_usage.toFixed(0)} %`}
              detail={`${snap.cores} × ${snap.cpu_name}`}
              used={snap.cpu_usage}
              total={100}
            />
            <Stat
              label={t("Memory")}
              value={`${bytes(snap.mem_used)} / ${bytes(snap.mem_total)}`}
              detail={`${((snap.mem_used / Math.max(1, snap.mem_total)) * 100).toFixed(0)} %`}
              used={snap.mem_used}
              total={snap.mem_total}
            />
            {snap.swap_total > 0 && (
              <Stat
                label={t("Swap")}
                value={`${bytes(snap.swap_used)} / ${bytes(snap.swap_total)}`}
                detail={`${((snap.swap_used / snap.swap_total) * 100).toFixed(0)} %`}
                used={snap.swap_used}
                total={snap.swap_total}
              />
            )}
            <Stat
              label={t("Disk")}
              value={`${bytes(snap.data_free)} / ${bytes(snap.data_total)}`}
              detail={`${((snap.data_free / Math.max(1, snap.data_total)) * 100).toFixed(0)} %`}
              used={snap.data_total - snap.data_free}
              total={snap.data_total}
            />
          </>
        )}
      </div>

      <div class="two-column">
        <Card title={t("System")}>
          {snap ? (
            <dl class="facts">
              <dt>{t("Operating system")}</dt>
              <dd>{[snap.os_name, snap.os_version].filter(Boolean).join(" — ")}</dd>
              <dt>{t("Kernel")}</dt>
              <dd>{snap.kernel || "—"}</dd>
              <dt>{t("Architecture")}</dt>
              <dd>{snap.arch}</dd>
              <dt>{t("Uptime")}</dt>
              <dd>{uptime(snap.uptime_secs)}</dd>
            </dl>
          ) : (
            t("Loading…")
          )}
        </Card>
        <Card title={t("Dashboard")}>
          <dl class="facts">
            <dt>{t("Language")}</dt>
            <dd>{settings.lang}</dd>
            <dt>{t("Favorites")}</dt>
            <dd>{settings.favorites.length}</dd>
            <dt>{t("Recent")}</dt>
            <dd>{settings.recent.length}</dd>
          </dl>
        </Card>
      </div>

      <Launcher title={t("Favorites")} tools={pick(settings.favorites)} />
      <Launcher title={t("Recent")} tools={pick(settings.recent)} />

      <Card title={t("General")}>
        <div class="section-counts">
          {SECTIONS.map((section) => (
            <div key={section} class="section-count">
              <span>{t(section)}</span>
              <span class="count">{tools.filter((tool) => tool.section === section).length}</span>
            </div>
          ))}
        </div>
        <div class="muted">
          {tf("{n} tools found", { n: tools.length })} · {ported.length} / {tools.length} in this build
        </div>
      </Card>
    </div>
  );
}
