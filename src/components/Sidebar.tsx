import { useMemo } from "preact/hooks";
import { openTool, toggleFavorite, toggleSection } from "../actions";
import { SECTIONS, t } from "../i18n";
import { useStore } from "../store";
import type { ToolInfo } from "../types";

function ToolRow({ tool }: { tool: ToolInfo }) {
  const route = useStore((s) => s.route);
  const favorite = useStore((s) => s.settings.favorites.includes(tool.id));
  return (
    <div class={"tool" + (route === tool.id ? " active" : "")}>
      <button class="tool-open" onClick={() => openTool(tool.id)} title={t(tool.title)}>
        <span class="tool-icon">{tool.icon}</span>
        <span class="tool-title">{t(tool.title)}</span>
      </button>
      <button
        class={"tool-star" + (favorite ? " on" : "")}
        title={t("Favorites")}
        aria-label={t("Favorites")}
        aria-pressed={favorite}
        onClick={() => toggleFavorite(tool.id)}
      >
        {favorite ? "★" : "☆"}
      </button>
    </div>
  );
}

function ToolGroup({ title, tools }: { title: string; tools: ToolInfo[] }) {
  if (tools.length === 0) return null;
  return (
    <div class="group">
      <div class="group-title">{title}</div>
      {tools.map((tool) => (
        <ToolRow key={tool.id} tool={tool} />
      ))}
    </div>
  );
}

export function Sidebar() {
  const settings = useStore((s) => s.settings);
  const tools = useStore((s) => s.tools);
  const byId = useMemo(() => new Map(tools.map((tool) => [tool.id, tool])), [tools]);
  const pick = (ids: string[]) =>
    ids.map((id) => byId.get(id)).filter((tool): tool is ToolInfo => Boolean(tool));

  return (
    <nav class="sidebar">
      <div class="brand">
        <span class="brand-icon">🧰</span>
        <span>Ultimate Toolbox</span>
      </div>
      <div class="sidebar-scroll">
        <ToolGroup title={t("Favorites")} tools={pick(settings.favorites)} />
        <ToolGroup title={t("Recent")} tools={pick(settings.recent)} />
        {[
          ...SECTIONS,
          // Plugin tools may declare new sections — they appear at the end,
          // exactly like the original's `SECTIONS.append(t.section)`.
          ...new Set(
            tools.map((tool) => tool.section).filter((sec) => !SECTIONS.includes(sec)),
          ),
        ].map((section) => {
          const collapsed = settings.collapsed.includes(section);
          return (
            <div class="group" key={section}>
              <button
                class="group-title section-title"
                aria-expanded={!collapsed}
                onClick={() => toggleSection(section)}
              >
                <span class="chevron">{collapsed ? "▸" : "▾"}</span>
                <span class="section-name">{t(section)}</span>
                <span class="count">{tools.filter((tool) => tool.section === section).length}</span>
              </button>
              {!collapsed && <ToolGroup title="" tools={tools.filter((tool) => tool.section === section)} />}
            </div>
          );
        })}
      </div>
    </nav>
  );
}
