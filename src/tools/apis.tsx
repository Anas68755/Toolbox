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
import { ApiReportCard, NewsHint } from "./net";

const LANGS: Array<[string, string]> = [
  ["en", "English"], ["ar", "العربية"], ["zh", "中文"], ["hi", "हिन्दी"],
  ["es", "Español"], ["fr", "Français"], ["bn", "বাংলা"], ["pt", "Português"],
  ["ru", "Русский"], ["ur", "اردو"],
];

const LANG_OPTIONS = LANGS.map(([value, label]) => ({ value, label }));

/** Weather: OpenWeather key → Open-Meteo → wttr.in. */
export function Weather() {
  const [city, setCity] = useState("Istanbul");
  const [out, setOut] = useState("");
  const [busy, setBusy] = useState(false);
  const fetchWeather = (value: string = city) =>
    runTool(() => call<string>("weather_fetch", { city: value }), setOut, setBusy);
  useEffect(() => {
    fetchWeather();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  return (
    <ApiReportCard title={t("Weather")} icon="⛅" runLabel={`🔄 ${t("Run")}`} busy={busy} out={out} onRun={() => fetchWeather()}>
      <Field label="city">
        <input type="text" value={city} onInput={(e) => setCity(e.currentTarget.value)} />
      </Field>
    </ApiReportCard>
  );
}

/** Currency: er-api → Frankfurter, popular table. */
export function Currency() {
  const [amount, setAmount] = useState("100");
  const [from, setFrom] = useState("USD");
  const [to, setTo] = useState("TRY");
  const [out, setOut] = useState("");
  const [busy, setBusy] = useState(false);
  const convert = (a = amount, f = from, tt = to) =>
    runTool(() => call<string>("currency_fetch", { amount: Number(a) || 0, from: f, to: tt }), setOut, setBusy);
  useEffect(() => {
    convert();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  return (
    <ApiReportCard title={t("Currency")} icon="💱" runLabel={`💱 ${t("Convert")}`} busy={busy} out={out} onRun={() => convert()}>
      <div class="three-column">
        <Field label="amount">
          <input type="text" value={amount} onInput={(e) => setAmount(e.currentTarget.value)} />
        </Field>
        <Field label="from">
          <input type="text" value={from} onInput={(e) => setFrom(e.currentTarget.value)} />
        </Field>
        <Field label="to">
          <input type="text" value={to} onInput={(e) => setTo(e.currentTarget.value)} />
        </Field>
      </div>
    </ApiReportCard>
  );
}

/** Translate: MyMemory with alternatives. */
export function Translate() {
  const [src, setSrc] = useState("en");
  const [dst, setDst] = useState("ar");
  const [text, setText] = useState("Hello, how are you?");
  const [out, setOut] = useState("");
  const [busy, setBusy] = useState(false);
  const run = () =>
    runTool(() => call<string>("translate_fetch", { text, src, dst }), setOut, setBusy);
  return (
    <ApiReportCard title={t("Translate")} icon="🌍" runLabel={`🌍 ${t("Run")}`} busy={busy} out={out}
      onRun={run}>
      <div class="two-column">
        <Field label="from">
          <Select value={src} onChange={setSrc} options={LANG_OPTIONS} />
        </Field>
        <Field label="to">
          <Select value={dst} onChange={setDst} options={LANG_OPTIONS} />
        </Field>
      </div>
      <TextBox value={text} onChange={setText} rows={4} />
      <div class="row">
        <Button onClick={() => navigator.clipboard.writeText(out)}>{t("Copy")}</Button>
      </div>
    </ApiReportCard>
  );
}

/** GeoIP: ipinfo (token) or ipapi.co (no key). */
export function GeoIp() {
  const [ip, setIp] = useState("");
  const [out, setOut] = useState("");
  const [busy, setBusy] = useState(false);
  return (
    <ApiReportCard title={t("GeoIP")} icon="📍" runLabel={`📍 ${t("Run")}`} busy={busy} out={out}
      onRun={() => runTool(() => call<string>("geoip_fetch", { ip }), setOut, setBusy)}>
      <Field label="IP (blank = me)">
        <input type="text" value={ip} onInput={(e) => setIp(e.currentTarget.value)} />
      </Field>
    </ApiReportCard>
  );
}

/** GitHub: user or repo (contains “/”). */
export function GitHub() {
  const [query, setQuery] = useState("torvalds");
  const [out, setOut] = useState("");
  const [busy, setBusy] = useState(false);
  return (
    <ApiReportCard title="GitHub" icon="🐙" runLabel={`🐙 ${t("Run")}`} busy={busy} out={out}
      onRun={() => runTool(() => call<string>("github_fetch", { query }), setOut, setBusy)}>
      <Field label="user / repo">
        <input type="text" value={query} onInput={(e) => setQuery(e.currentTarget.value)} />
      </Field>
    </ApiReportCard>
  );
}

/** Crypto Prices: CoinGecko table. */
export function Crypto() {
  const [coins, setCoins] = useState("bitcoin,ethereum,solana,cardano");
  const [vs, setVs] = useState("usd");
  const [out, setOut] = useState("");
  const [busy, setBusy] = useState(false);
  return (
    <ApiReportCard title={t("Crypto Prices")} icon="₿" runLabel={`🔄 ${t("Run")}`} busy={busy} out={out}
      onRun={() => runTool(() => call<string>("crypto_fetch", { coins, vs }), setOut, setBusy)}>
      <div class="two-column">
        <Field label="coins">
          <input type="text" value={coins} onInput={(e) => setCoins(e.currentTarget.value)} />
        </Field>
        <Field label="vs">
          <input type="text" value={vs} onInput={(e) => setVs(e.currentTarget.value)} />
        </Field>
      </div>
    </ApiReportCard>
  );
}

/** News: NewsAPI with a key, Hacker News without. */
export function News() {
  const [topic, setTopic] = useState("technology");
  const [country, setCountry] = useState("us");
  const [out, setOut] = useState("");
  const [busy, setBusy] = useState(false);
  const run = () =>
    runTool(() => call<string>("news_fetch", { topic, country }), setOut, setBusy);
  return (
    <ApiReportCard title={t("News")} icon="📰" runLabel={`📰 ${t("Run")}`} busy={busy} out={out} onRun={run}>
      <div class="two-column">
        <Field label="query">
          <input type="text" value={topic} onInput={(e) => setTopic(e.currentTarget.value)} />
        </Field>
        <Field label="country">
          <input type="text" value={country} onInput={(e) => setCountry(e.currentTarget.value)} />
        </Field>
      </div>
      <NewsHint />
    </ApiReportCard>
  );
}

/** URL Shortener: is.gd. */
export function Shorten() {
  const [url, setUrl] = useState("https://example.com/very/long/path");
  const [out, setOut] = useState("");
  const [busy, setBusy] = useState(false);
  const shortLine = out.split("\n").find((l) => l.startsWith(" short :"))?.replace(" short :", "").trim() ?? "";
  return (
    <ApiReportCard title={t("URL Shortener")} icon="🔗" runLabel={`🔗 ${t("Run")}`} busy={busy} out={out}
      onRun={() => runTool(() => call<string>("shorten_fetch", { url }), setOut, setBusy)}>
      <Field label="long URL">
        <input type="text" value={url} onInput={(e) => setUrl(e.currentTarget.value)} />
      </Field>
      <div class="row">
        <Button onClick={() => navigator.clipboard.writeText(shortLine || out)} disabled={!shortLine}>
          {t("Copy")}
        </Button>
      </div>
    </ApiReportCard>
  );
}

/** Fun APIs: seven one-tap endpoints. */
export function Fun() {
  const [out, setOut] = useState("");
  const [busy, setBusy] = useState(false);
  const run = (kind: string) =>
    runTool(() => call<string>("fun_fetch", { kind }), setOut, setBusy);
  return (
    <Card title={`🎲 ${t("Fun APIs")}`}>
      <TextBox value={out} onChange={() => { /* read-only */ }} rows={9} mono />
      <div class="row wrap">
        <Button onClick={() => run("joke")} disabled={busy}>😄 Joke</Button>
        <Button onClick={() => run("advice")} disabled={busy}>💡 Advice</Button>
        <Button onClick={() => run("catfact")} disabled={busy}>🐱 Cat fact</Button>
        <Button onClick={() => run("activity")} disabled={busy}>🎯 Activity</Button>
        <Button onClick={() => run("trivia")} disabled={busy}>❓ Trivia</Button>
        <Button onClick={() => run("fact")} disabled={busy}>🧠 Fact</Button>
        <Button onClick={() => run("dog")} disabled={busy}>🐶 Dog pic</Button>
      </div>
    </Card>
  );
}

/** AI Assistant: OpenAI-compatible chat with in-memory history. */
export function Ai() {
  const [model, setModel] = useState("gpt-4o-mini");
  const [system, setSystem] = useState("");
  const [prompt, setPrompt] = useState("");
  const [out, setOut] = useState("");
  const [busy, setBusy] = useState(false);

  const ask = () =>
    runTool(() => call<string>("ai_ask", { model, system, prompt }), (result) => {
      setOut(result);
      setPrompt("");
    }, setBusy);
  const newChat = async () => {
    await call<void>("ai_new_chat");
    setOut(`✓ ${t("New chat")}`);
  };

  return (
    <div class="tool-page">
      <Card title={`🤖 ${t("AI Assistant")}`}>
        <div class="muted">
          {t("OpenAI-compatible endpoint; keys in Settings")} (OpenAI, Ollama, LM Studio, …)
        </div>
        <Field label="model">
          <input type="text" value={model} onInput={(e) => setModel(e.currentTarget.value)} />
        </Field>
        <Field label={t("system (optional)")}>
          <input type="text" value={system} onInput={(e) => setSystem(e.currentTarget.value)} />
        </Field>
        <TextBox value={prompt} onChange={setPrompt} rows={4} />
        <TextBox value={out} onChange={setOut} rows={10} mono />
        <div class="row">
          <Button onClick={ask} disabled={busy || !prompt.trim()}>🤖 {t("Run")}</Button>
          <Button onClick={newChat}>🧹 {t("New chat")}</Button>
          <Button onClick={() => navigator.clipboard.writeText(out)}>{t("Copy")}</Button>
        </div>
      </Card>
    </div>
  );
}

/** Dictionary: dictionaryapi.dev, up to two entries. */
export function Dictionary() {
  const [word, setWord] = useState("serendipity");
  const [out, setOut] = useState("");
  const [busy, setBusy] = useState(false);
  const run = () =>
    runTool(() => call<string>("dictionary_fetch", { word }), setOut, setBusy);
  useEffect(() => {
    run();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  return (
    <ApiReportCard title={t("Dictionary")} icon="📖" runLabel={`📖 ${t("Run")}`} busy={busy} out={out} onRun={run}>
      <Field label="word">
        <input type="text" value={word} onInput={(e) => setWord(e.currentTarget.value)} />
      </Field>
      <div class="row">
        <Button onClick={() => navigator.clipboard.writeText(out)}>{t("Copy")}</Button>
      </div>
    </ApiReportCard>
  );
}

/** Countries: restcountries.com, top three matches. */
export function Countries() {
  const [name, setName] = useState("Turkey");
  const [out, setOut] = useState("");
  const [busy, setBusy] = useState(false);
  return (
    <ApiReportCard title={t("Countries")} icon="🌐" runLabel={`🌐 ${t("Run")}`} busy={busy} out={out}
      onRun={() => runTool(() => call<string>("countries_fetch", { name }), setOut, setBusy)}>
      <Field label="country">
        <input type="text" value={name} onInput={(e) => setName(e.currentTarget.value)} />
      </Field>
    </ApiReportCard>
  );
}

/** Public Holidays: date.nager.at, ISO-2 codes. */
export function Holidays() {
  const [cc, setCc] = useState("TR");
  const [year, setYear] = useState(String(new Date().getFullYear()));
  const [out, setOut] = useState("");
  const [busy, setBusy] = useState(false);
  return (
    <ApiReportCard title={t("Public Holidays")} icon="🎉" runLabel={`🎉 ${t("Run")}`} busy={busy} out={out}
      onRun={() => runTool(() => call<string>("holidays_fetch", { cc, year }), setOut, setBusy)}>
      <div class="two-column">
        <Field label="country code">
          <input type="text" value={cc} onInput={(e) => setCc(e.currentTarget.value)} />
        </Field>
        <Field label="year">
          <input type="text" value={year} onInput={(e) => setYear(e.currentTarget.value)} />
        </Field>
      </div>
    </ApiReportCard>
  );
}

/** Wikipedia: REST page summary. */
export function Wiki() {
  const [topic, setTopic] = useState("Alan Turing");
  const [lang, setLang] = useState("en");
  const [out, setOut] = useState("");
  const [busy, setBusy] = useState(false);
  const run = () =>
    runTool(() => call<string>("wiki_fetch", { topic, lang }), setOut, setBusy);
  useEffect(() => {
    run();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  return (
    <ApiReportCard title={t("Wikipedia")} icon="📚" runLabel={`📚 ${t("Run")}`} busy={busy} out={out} onRun={run}>
      <div class="two-column">
        <Field label="topic">
          <input type="text" value={topic} onInput={(e) => setTopic(e.currentTarget.value)} />
        </Field>
        <Field label="language">
          <input type="text" value={lang} onInput={(e) => setLang(e.currentTarget.value)} />
        </Field>
      </div>
      <div class="row">
        <Button onClick={() => navigator.clipboard.writeText(out)}>{t("Copy")}</Button>
      </div>
    </ApiReportCard>
  );
}

/** Books: Open Library search. */
export function Books() {
  const [query, setQuery] = useState("the hobbit");
  const [out, setOut] = useState("");
  const [busy, setBusy] = useState(false);
  return (
    <ApiReportCard title={t("Books")} icon="📕" runLabel={`📕 ${t("Run")}`} busy={busy} out={out}
      onRun={() => runTool(() => call<string>("books_fetch", { query }), setOut, setBusy)}>
      <Field label="title / author">
        <input type="text" value={query} onInput={(e) => setQuery(e.currentTarget.value)} />
      </Field>
    </ApiReportCard>
  );
}

/** ISS Tracker: position + velocity + OSM map link. */
export function Iss() {
  const [out, setOut] = useState("");
  const [busy, setBusy] = useState(false);
  return (
    <ApiReportCard title={t("ISS Tracker")} icon="🛰" runLabel={`🔄 ${t("Run")}`} busy={busy} out={out}
      onRun={() => runTool(() => call<string>("iss_fetch"), setOut, setBusy)} />
  );
}
