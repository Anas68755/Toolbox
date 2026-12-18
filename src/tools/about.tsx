import { Card } from "../components/ui";
import { SECTIONS, t, tf } from "../i18n";
import { useStore } from "../store";

export function About() {
  const info = useStore((s) => s.info);
  const tools = useStore((s) => s.tools);

  return (
    <div class="tool-page narrow">
      <div class="hero">
        <span class="hero-icon">🧰</span>
        <div>
          <h1>Ultimate Toolbox Pro</h1>
          <div class="muted">
            {t("Version")} {info?.version ?? ""} · {info?.name ?? ""}
          </div>
        </div>
      </div>

      <Card>
        <p>{tf("About text 1", { n: tools.length })}</p>
        <ul class="plain-list">
          {SECTIONS.map((section) => (
            <li key={section}>{t(section)}</li>
          ))}
        </ul>
      </Card>

      <Card title={t("Privacy")}>
        <p>{t("About text 2")}</p>
        <p>{t("Keys are stored locally only.")}</p>
      </Card>

      <Card title={t("Backend")}>
        <p>{t("About text 3")}</p>
        <dl class="facts">
          <dt>{t("Version")}</dt>
          <dd>{info?.version ?? ""}</dd>
          <dt>{t("Data folder")}</dt>
          <dd class="path">{info?.data_dir ?? ""}</dd>
        </dl>
      </Card>
    </div>
  );
}
