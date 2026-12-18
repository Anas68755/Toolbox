import { Card } from "../components/ui";
import { t, tf } from "../i18n";
import { useStore } from "../store";

/** Which confirmed step will port each tool. */
const STEPS = [
  {
    n: 2,
    title: "System & Files",
    tools: ["sysinfo", "procs", "network", "dns", "headers", "tz", "organizer", "dupes", "rename", "splitmerge", "checksum", "zip", "b64file", "csvjson"],
  },
  {
    n: 3,
    title: "Text, Security & Data",
    tools: ["counter", "transform", "diff", "encode", "jsontools", "regex", "urlan", "vault", "password", "hash", "uuidgen", "fake", "picker", "lorem"],
  },
  {
    n: 4,
    title: "Media, Calc & Time, Productivity",
    tools: ["color", "palette", "qr", "image", "calc", "units", "datetime", "timer", "pomodoro", "todo", "notes", "backup"],
  },
  {
    n: 5,
    title: "Port Scanner, HTTP Client & APIs",
    tools: ["ports", "httpclient", "weather", "currency", "translate", "geoip", "github", "crypto", "news", "shorten", "fun", "ai", "dictionary", "countries", "holidays", "wiki", "books", "iss"],
  },
  {
    n: 6,
    title: "PolyBuild & Local LLM",
    tools: ["polybuild", "llm"],
  },
];

export function Planned({ id }: { id: string }) {
  const tools = useStore((s) => s.tools);
  const tool = tools.find((item) => item.id === id);
  const step = STEPS.find((item) => item.tools.includes(id));
  if (!tool) return null;

  return (
    <div class="tool-page narrow">
      <div class="hero">
        <span class="hero-icon">{tool.icon}</span>
        <div>
          <h1>{t(tool.title)}</h1>
          <div class="muted">{t(tool.section)}</div>
        </div>
      </div>
      <Card>
        <p class="planned-title">{t("Not available yet")}</p>
        {step && <p>{tf("Step {n}: {title}", { n: step.n, title: step.title })}</p>}
        <div class="chips">
          {tool.keywords.split(" ").map((keyword) => (
            <span key={keyword} class="chip static">
              {keyword}
            </span>
          ))}
        </div>
      </Card>
    </div>
  );
}
