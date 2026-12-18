import { useEffect, useState } from "preact/hooks";
import { call } from "../bridge";
import {
  Button,
  Card,
  Field,
  Select,
  TextBox,
  runTool,
} from "../components/ui";
import { t } from "../i18n";

/** Fake Data: names, emails, phones, cities — Table/JSON/CSV/SQL. */
export function FakeData() {
  const [count, setCount] = useState("20");
  const [format, setFormat] = useState("Table");
  const [out, setOut] = useState("");
  const [busy, setBusy] = useState(false);
  const gen = () =>
    runTool(() => call<string>("fake_output", { count, format }), setOut, setBusy);
  useEffect(() => {
    gen();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  return (
    <div class="tool-page">
      <Card title={`🧪 ${t("Fake Data")}`}>
        <div class="two-column">
          <Field label="count">
            <input type="text" value={count} onInput={(e) => setCount(e.currentTarget.value)} />
          </Field>
          <Field label="format">
            <Select
              value={format}
              onChange={setFormat}
              options={["Table", "JSON", "CSV", "SQL INSERT"].map((f) => ({ value: f, label: f }))}
            />
          </Field>
        </div>
        <TextBox value={out} onChange={setOut} rows={10} mono />
        <div class="row">
          <Button onClick={gen} disabled={busy}>🎲 {t("Generate")}</Button>
        </div>
      </Card>
    </div>
  );
}

/** Random Picker: pick, shuffle, dice, coin. */
export function Picker() {
  const [items, setItems] = useState("Alice\nBob\nCarol\nDave");
  const [count, setCount] = useState("1");
  const [out, setOut] = useState("");
  const [busy, setBusy] = useState(false);
  const list = items.split("\n");

  const pick = () =>
    runTool(() => call<string>("pick_items", { items: list, count }), setOut, setBusy);
  const shuffle = () =>
    runTool(() => call<string>("shuffle_items", { items: list }), setOut, setBusy);
  const dice = () => runTool(() => call<number>("dice"), (n) => setOut(`🎲 ${n}`), setBusy);
  const coin = () => runTool(() => call<string>("coin"), setOut, setBusy);

  return (
    <div class="tool-page">
      <Card title={`🎯 ${t("Random Picker")}`}>
        <div class="muted">{t("One item per line")}</div>
        <TextBox value={items} onChange={setItems} rows={6} />
        <Field label="pick">
          <input type="text" value={count} onInput={(e) => setCount(e.currentTarget.value)} />
        </Field>
        <TextBox value={out} onChange={setOut} rows={5} mono />
        <div class="row wrap">
          <Button onClick={pick} disabled={busy}>🎯 Pick</Button>
          <Button onClick={shuffle} disabled={busy}>🔀 Shuffle</Button>
          <Button onClick={dice} disabled={busy}>🎲 Dice</Button>
          <Button onClick={coin} disabled={busy}>🪙 Coin</Button>
        </div>
      </Card>
    </div>
  );
}

/** Lorem Ipsum: words / sentences / paragraphs. */
export function Lorem() {
  const [unit, setUnit] = useState("Paragraphs");
  const [count, setCount] = useState("3");
  const [out, setOut] = useState("");
  const [busy, setBusy] = useState(false);
  const gen = () => runTool(() => call<string>("lorem", { unit, count }), setOut, setBusy);
  useEffect(() => {
    gen();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  return (
    <div class="tool-page">
      <Card title={`📄 ${t("Lorem Ipsum")}`}>
        <div class="two-column">
          <Field label="unit">
            <Select
              value={unit}
              onChange={setUnit}
              options={["Paragraphs", "Sentences", "Words"].map((u) => ({ value: u, label: u }))}
            />
          </Field>
          <Field label="count">
            <input type="text" value={count} onInput={(e) => setCount(e.currentTarget.value)} />
          </Field>
        </div>
        <TextBox value={out} onChange={setOut} rows={10} />
        <div class="row">
          <Button onClick={gen} disabled={busy}>{t("Generate")}</Button>
        </div>
      </Card>
    </div>
  );
}
