import { useState } from "preact/hooks";
import { patchSettings, toast } from "../actions";
import { Button, Card, Field } from "../components/ui";
import { LANG_CODES, LANG_NAMES, t } from "../i18n";
import { useStore } from "../store";
import type { FontSize } from "../types";

const FONT_SIZES: FontSize[] = ["Small", "Normal", "Large", "Extra large"];

export function SettingsTool() {
  const settings = useStore((s) => s.settings);
  const info = useStore((s) => s.info);
  const [confirmReset, setConfirmReset] = useState(false);

  const reset = async () => {
    await patchSettings({ appearance: "Dark", font_size: "Normal", favorites: [], recent: [], collapsed: [] });
    setConfirmReset(false);
    toast(t("Done"));
  };

  return (
    <div class="tool-page narrow">
      <Card>
        <Field label={t("Language")}>
          <select value={settings.lang} onChange={(event) => patchSettings({ lang: event.currentTarget.value })}>
            {LANG_CODES.map((code) => (
              <option key={code} value={code}>
                {LANG_NAMES[code]}
              </option>
            ))}
          </select>
        </Field>

        <Field label={t("Theme")}>
          <div class="segmented">
            {(["Dark", "Light"] as const).map((mode) => (
              <button
                key={mode}
                class={"segment" + (settings.appearance === mode ? " on" : "")}
                aria-pressed={settings.appearance === mode}
                onClick={() => patchSettings({ appearance: mode })}
              >
                {t(mode)}
              </button>
            ))}
          </div>
        </Field>

        <Field label={t("Font size")}>
          <select
            value={settings.font_size}
            onChange={(event) => patchSettings({ font_size: event.currentTarget.value })}
          >
            {FONT_SIZES.map((size) => (
              <option key={size} value={size}>
                {t(size)}
              </option>
            ))}
          </select>
        </Field>
      </Card>

      <Card title={t("Data folder")}>
        <div class="path">{info?.data_dir ?? t("Loading…")}</div>
        {info?.portable && <div class="badge">{t("Portable mode")}</div>}
        <div class="muted">{t("Keys are stored locally only.")}</div>
      </Card>

      <Card>
        <div class="row">
          {confirmReset ? (
            <>
              <Button kind="danger" onClick={reset}>
                {t("Confirm reset")}
              </Button>
              <Button onClick={() => setConfirmReset(false)}>{t("Cancel")}</Button>
            </>
          ) : (
            <Button onClick={() => setConfirmReset(true)}>{t("Reset")}</Button>
          )}
        </div>
      </Card>
    </div>
  );
}
