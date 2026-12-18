import { useEffect, useState } from "preact/hooks";
import { call, isTauri } from "../bridge";
import { openTool, toast } from "../actions";
import { Button, Card, TextBox } from "../components/ui";
import { t } from "../i18n";
import type { PluginManifest, PluginBlock } from "../types";

/** Expand {Key} placeholders against the current field values. */
async function expand(text: string, fields: Record<string, string>): Promise<string> {
  if (!text.includes("{")) return text;
  try {
    return await call<string>("plugin_expand", { text, fields });
  } catch {
    return text;
  }
}

function FieldValue({ value }: { value: string }) {
  return <div class="mono-box">{value}</div>;
}

/** One declarative block; recursive for cards. */
function BlockView(props: {
  block: PluginBlock;
  fields: Record<string, string>;
  onField: (label: string, value: string) => void;
  refresh: number;
}) {
  const { block, fields, onField, refresh } = props;
  switch (block.type) {
    case "card":
      return (
        <Card title={block.title}>
          {block.blocks.map((child, i) => (
            <BlockView key={i} block={child} fields={fields} onField={onField} refresh={refresh} />
          ))}
        </Card>
      );
    case "field":
      return (
        <div class="field">
          <label>{block.label}</label>
          <input
            type="text"
            placeholder={block.placeholder}
            value={fields[block.label] ?? ""}
            onInput={(e) => onField(block.label, e.currentTarget.value)}
          />
        </div>
      );
    case "buttons":
      return (
        <div class="row wrap">
          {block.buttons.map((button) => (
            <Button
              key={button.label}
              onClick={async () => {
                const [kind, ...rest] = button.action.split(":");
                const raw = rest.join(":");
                const message = await expand(raw, fields);
                if (kind === "toast") toast(message, "info");
                else if (kind === "copy") {
                  try {
                    await navigator.clipboard.writeText(message);
                    toast(t("Copied"));
                  } catch {
                    toast(message, "info");
                  }
                } else if (kind === "open") {
                  openTool(raw);
                }
              }}
            >
              {button.label}
            </Button>
          ))}
        </div>
      );
    case "text":
      return <TextBlock value={block.value} fields={fields} refresh={refresh} />;
    default:
      return null;
  }
}

/** Expand a text value whenever fields change or the parent requests it. */
function TextBlock(props: { value: string; fields: Record<string, string>; refresh: number }) {
  const [expanded, setExpanded] = useState("");
  useEffect(() => {
    expand(props.value, props.fields).then(setExpanded);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [props.value, props.refresh, JSON.stringify(props.fields)]);
  if (!expanded) return null;
  return <FieldValue value={expanded} />;
}

/** The page a plugin tool renders: manifest content with live expansion. */
export function PluginView({ tid }: { tid: string }) {
  const [manifest, setManifest] = useState<PluginManifest | null>(null);
  const [missing, setMissing] = useState(false);
  const [fields, setFields] = useState<Record<string, string>>({});
  const [refresh, setRefresh] = useState(0);

  useEffect(() => {
    call<{ manifests: PluginManifest[]; errors: [string, string][] }>("plugins_list")
      .then((scan) => {
        const found = scan.manifests.find((m) => m.tid === tid) ?? null;
        setManifest(found);
        setMissing(!found);
      })
      .catch(() => setMissing(true));
  }, [tid]);

  if (missing) {
    return (
      <div class="tool-page">
        <Card title={`⚠ ${t("Plugin crashed")}`}>
          <div class="muted err">{`Plugin error: ${tid} — check plugins/ on disk`}</div>
        </Card>
      </div>
    );
  }
  if (!manifest) {
    return <div class="loading">{t("Loading…")}</div>;
  }
  return (
    <div class="tool-page">
      <Card title={`${manifest.icon} ${t(manifest.title)}`}>
        <div class="muted">
          {manifest.version ? `v${manifest.version} · ` : ""}
          Section: {manifest.section}
        </div>
        {manifest.content.map((block, i) => (
          <BlockView
            key={i}
            block={block}
            fields={fields}
            onField={(label, value) => {
              setFields((prev) => ({ ...prev, [label]: value }));
              setRefresh((n) => n + 1);
            }}
            refresh={refresh}
          />
        ))}
      </Card>
    </div>
  );
}

/** Read-only helper for tests/storybook — not used in the app shell. */
export function PluginTextPreview({ value }: { value: string }) {
  return <TextBox value={value} onChange={() => { /* read-only */ }} />;
}

export const __pluginViewTestFlags = { isTauri };
