import { useEffect, useState } from "preact/hooks";
import { call } from "../bridge";
import {
  Button,
  Card,
  Checkbox,
  Field,
  ResultBox,
  Select,
  TextBox,
  runTool,
} from "../components/ui";
import { t } from "../i18n";

/** Text Counter: live statistics, like the original's KeyRelease hook. */
export function Counter() {
  const [text, setText] = useState("");
  const [report, setReport] = useState("");
  const run = (value?: string) => {
    const source = value ?? text;
    runTool(() => call<string>("count_text", { text: source }), setReport);
  };
  useEffect(() => {
    run("");
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  return (
    <div class="tool-page">
      <Card title={`🔢 ${t("Text Counter")}`}>
        <TextBox value={text} onChange={(v) => { setText(v); run(v); }} rows={6} />
        <ResultBox text={report} />
        <div class="row">
          <Button onClick={() => run()}>{t("Run")}</Button>
          <Button onClick={() => { setText(""); run(""); }}>{t("Clear")}</Button>
        </div>
      </Card>
    </div>
  );
}

/** Text Transform: the twelve one-click operations. */
export function Transform() {
  const [text, setText] = useState("");
  const [out, setOut] = useState("");
  const apply = (op: string) =>
    runTool(() => call<string>("transform_text", { op, text }), setOut);
  return (
    <div class="tool-page">
      <Card title={`🔤 ${t("Text Transform")}`}>
        <TextBox value={text} onChange={setText} rows={5} />
        <TextBox value={out} onChange={setOut} rows={5} />
        <div class="op-grid">
          {["UPPER", "lower", "Title", "Reverse", "Sort", "Unique", "Trim", "No blanks",
            "snake_case", "kebab-case", "camelCase", "Slugify"].map((op) => (
            <Button key={op} onClick={() => apply(op)}>{op}</Button>
          ))}
        </div>
      </Card>
    </div>
  );
}

/** Text Diff: similarity + unified diff with A/B headers. */
export function Diff() {
  const [a, setA] = useState("");
  const [b, setB] = useState("");
  const [out, setOut] = useState("");
  const compare = () => runTool(() => call<string>("diff_texts", { a, b }), setOut);
  return (
    <div class="tool-page">
      <Card title={`📑 ${t("Text Diff")}`}>
        <div class="two-column">
          <Field label="A"><TextBox value={a} onChange={setA} rows={6} mono /></Field>
          <Field label="B"><TextBox value={b} onChange={setB} rows={6} mono /></Field>
        </div>
        <ResultBox text={out} />
        <div class="row">
          <Button onClick={compare}>⇄ {t("Run")}</Button>
        </div>
      </Card>
    </div>
  );
}

/** Encode / Decode in seven formats. */
export function Encode() {
  const [format, setFormat] = useState("Base64");
  const [text, setText] = useState("");
  const [out, setOut] = useState("");
  const enc = () => runTool(() => call<string>("encode_text", { format, text }), setOut);
  const dec = () => runTool(() => call<string>("decode_text", { format, text }), setOut);
  return (
    <div class="tool-page">
      <Card title={`🧬 ${t("Encode / Decode")}`}>
        <Field label="format">
          <Select
            value={format}
            onChange={setFormat}
            options={["Base64", "URL", "HTML", "Hex", "Binary", "Morse", "ROT13"].map((f) => ({ value: f, label: f }))}
          />
        </Field>
        <TextBox value={text} onChange={setText} rows={4} />
        <TextBox value={out} onChange={setOut} rows={4} />
        <div class="row">
          <Button onClick={enc}>→ Encode</Button>
          <Button onClick={dec}>← Decode</Button>
        </div>
      </Card>
    </div>
  );
}

/** JSON Tools: format / minify / sort keys / validate. */
export function JsonTools() {
  const [text, setText] = useState('{"hello": "world", "n": [1, 2, 3]}');
  const [out, setOut] = useState("");
  const act = (action: string) => runTool(() => call<string>("json_action", { action, text }), setOut);
  return (
    <div class="tool-page">
      <Card title={`{} ${t("JSON Tools")}`}>
        <TextBox value={text} onChange={setText} rows={6} mono />
        <TextBox value={out} onChange={setOut} rows={6} mono />
        <div class="row">
          <Button onClick={() => act("format")}>Format</Button>
          <Button onClick={() => act("minify")}>Minify</Button>
          <Button onClick={() => act("sort")}>Sort keys</Button>
          <Button onClick={() => act("validate")}>Validate</Button>
        </div>
      </Card>
    </div>
  );
}

/** Regex Tester: matches with groups, plus replace-with-count. */
export function RegexTester() {
  const [pattern, setPattern] = useState("\\b\\w+@\\w+\\.\\w+\\b");
  const [flags, setFlags] = useState({ i: false, m: false, s: false });
  const [text, setText] = useState("contact: omar@test.com, lina@demo.org");
  const [replacement, setReplacement] = useState("");
  const [out, setOut] = useState("");

  const flagString = Object.entries(flags).filter(([, on]) => on).map(([f]) => f).join("");
  const test = (value?: string) => {
    const source = value ?? text;
    runTool(() => call<string>("regex_test", { pattern, flags: flagString, text: source }), setOut);
  };
  const replace = () =>
    runTool(() => call<string>("regex_replace", { pattern, flags: flagString, replacement, text }), setOut);

  useEffect(() => {
    test();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  return (
    <div class="tool-page">
      <Card title={`🪄 ${t("Regex Tester")}`}>
        <Field label="pattern">
          <input type="text" value={pattern} onInput={(e) => setPattern(e.currentTarget.value)} />
        </Field>
        <div class="row wrap">
          {(["i", "m", "s"] as const).map((flag) => (
            <Checkbox
              key={flag}
              checked={flags[flag]}
              onChange={(on) => setFlags({ ...flags, [flag]: on })}
              label={{ i: "ignorecase", m: "multiline", s: "dotall" }[flag]}
            />
          ))}
        </div>
        <TextBox value={text} onChange={(v) => { setText(v); test(v); }} rows={4} mono />
        <Field label="replace with">
          <input type="text" value={replacement} onInput={(e) => setReplacement(e.currentTarget.value)} />
        </Field>
        <TextBox value={out} onChange={setOut} rows={6} mono />
        <div class="row">
          <Button onClick={() => test()}>{t("Run")}</Button>
          <Button onClick={replace}>⇄ {t("Replace")}</Button>
        </div>
      </Card>
    </div>
  );
}

/** URL Analyzer. */
export function UrlAnalyzer() {
  const [url, setUrl] = useState("https://user:pw@example.com:8443/a/b?x=1&y=2#top");
  const [out, setOut] = useState("");
  const analyze = (value?: string) =>
    runTool(() => call<string>("analyze_url", { url: value ?? url }), setOut);
  useEffect(() => {
    analyze();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  return (
    <div class="tool-page">
      <Card title={`🔗 ${t("URL Analyzer")}`}>
        <Field label="URL">
          <input type="text" value={url} onInput={(e) => setUrl(e.currentTarget.value)} />
        </Field>
        <ResultBox text={out} />
        <div class="row">
          <Button onClick={() => analyze()}>{t("Run")}</Button>
        </div>
      </Card>
    </div>
  );
}
