import { useEffect, useRef, useState } from "preact/hooks";
import { openTool, setPalette } from "../actions";
import { t, tf } from "../i18n";
import { useStore } from "../store";
import type { ToolInfo } from "../types";

/** Tools shown when the palette opens with an empty query. */
const SUGGESTED = ["calc", "password", "counter", "qr", "todo", "notes", "llm", "weather"];

export function CommandPalette() {
  const open = useStore((s) => s.paletteOpen);
  const tools = useStore((s) => s.tools);
  const lang = useStore((s) => s.settings.lang);
  const [query, setQuery] = useState("");
  const [index, setIndex] = useState(0);
  const input = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (open) {
      setQuery("");
      setIndex(0);
      input.current?.focus();
    }
  }, [open, lang]);

  if (!open) return null;

  const needle = query.trim().toLowerCase();
  const matches = (tool: ToolInfo) =>
    [tool.title, t(tool.title), tool.section, t(tool.section), tool.id, tool.keywords]
      .some((text) => text.toLowerCase().includes(needle));
  const results: ToolInfo[] = needle
    ? tools.filter(matches)
    : tools.filter((tool) => SUGGESTED.includes(tool.id));
  const current = Math.min(index, Math.max(0, results.length - 1));

  const onKeyDown = (event: KeyboardEvent) => {
    if (event.key === "ArrowDown") {
      event.preventDefault();
      setIndex((current + 1) % Math.max(1, results.length));
    } else if (event.key === "ArrowUp") {
      event.preventDefault();
      setIndex((current - 1 + results.length) % Math.max(1, results.length));
    } else if (event.key === "Enter" && results[current]) {
      openTool(results[current].id);
    }
  };

  return (
    <div class="palette-backdrop" onClick={() => setPalette(false)}>
      <div class="palette" onClick={(event) => event.stopPropagation()}>
        <input
          ref={input}
          class="palette-input"
          placeholder={t("Search tools…")}
          value={query}
          onInput={(event) => {
            setQuery(event.currentTarget.value);
            setIndex(0);
          }}
          onKeyDown={onKeyDown}
        />
        <ul class="palette-list" role="listbox">
          {results.map((tool, i) => (
            <li
              key={tool.id}
              class={"palette-item" + (i === current ? " selected" : "")}
              role="option"
              aria-selected={i === current}
              onClick={() => openTool(tool.id)}
              onMouseEnter={() => setIndex(i)}
            >
              <span class="tool-icon">{tool.icon}</span>
              <span class="palette-item-title">{t(tool.title)}</span>
              <span class="palette-item-section">{t(tool.section)}</span>
            </li>
          ))}
        </ul>
        <div class="palette-hint">{tf("{n} tools found", { n: results.length })}</div>
      </div>
    </div>
  );
}
