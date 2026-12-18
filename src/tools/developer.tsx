import { useEffect, useRef, useState } from "preact/hooks";
import { call } from "../bridge";
import {
  Button,
  Card,
  Field,
  Select,
  TextBox,
} from "../components/ui";
import { t } from "../i18n";

const TARGETS = ["host", "windows", "linux", "macos", "android"];

type PolybuildLangs = {
  langs: string[];
  backends: Record<string, string[]>;
};

/** PolyBuild: detect, assemble the polybuild.py command line, stream the build. */
export function PolyBuild() {
  const [script, setScript] = useState("");
  const [langs, setLangs] = useState<PolybuildLangs>({ langs: ["auto"], backends: { auto: ["auto"] } });
  const [project, setProject] = useState("");
  const [lang, setLang] = useState("auto");
  const [backend, setBackend] = useState("auto");
  const [target, setTarget] = useState("host");
  const [output, setOutput] = useState("");
  const [onefile, setOnefile] = useState(true);
  const [console_, setConsole] = useState(false);
  const [clean, setClean] = useState(false);
  const [hidden, setHidden] = useState("");
  const [adddata, setAdddata] = useState("");
  const [extra, setExtra] = useState("");
  const [log, setLog] = useState("");
  const [history, setHistory] = useState("");
  const [busy, setBusy] = useState(false);
  const logRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    call<string | null>("polybuild_script").then((s) => setScript(s ?? ""));
    call<PolybuildLangs>("polybuild_langs").then(setLangs);
    call<string>("polybuild_history").then(setHistory);
  }, []);

  useEffect(() => {
    if (!busy) return;
    const timer = setInterval(async () => {
      const { text, running } = await call<{ text: string; running: boolean }>("polybuild_poll");
      if (text) {
        setLog((prev) => prev + text);
        if (logRef.current) logRef.current.scrollTop = logRef.current.scrollHeight;
      }
      if (!running) {
        setBusy(false);
        clearInterval(timer);
        call<string>("polybuild_history").then(setHistory);
      }
    }, 350);
    return () => clearInterval(timer);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [busy]);

  const detect = () => {
    if (!project.trim()) return;
    call<string>("polybuild_detect", { path: project }).then((det) => {
      setLang(det);
      const list = langs.backends[det] ?? ["auto"];
      setBackend(list[0]);
    });
  };

  const build = () => {
    setLog("");
    setBusy(true);
    call<void>("polybuild_start", {
      project, lang, backend, target, output,
      onefile, console: console_, clean,
      hidden, adddata, extra,
    }).catch((err) => {
      setBusy(false);
      setLog((prev) => prev + `✗ ${err}\n`);
    });
  };

  return (
    <div class="tool-page">
      <Card title="🏗️ PolyBuild">
        <div class={script ? "muted ok" : "muted err"}>
          {script ? `✓ detected: ${script}` : "✗ polybuild.py not found — set it in Settings"}
        </div>
        <Field label="project">
          <input data-testid="pb-project" type="text" value={project} onInput={(e) => setProject(e.currentTarget.value)} />
        </Field>
        <div class="three-column">
          <Field label="language">
            <Select data-testid="pb-lang" value={lang} onChange={(v) => {
              setLang(v);
              const list = langs.backends[v] ?? ["auto"];
              setBackend(list[0]);
            }} options={langs.langs.map((l) => ({ value: l, label: l }))} />
          </Field>
          <Field label="backend">
            <Select value={backend} onChange={setBackend}
              options={(langs.backends[lang] ?? ["auto"]).map((b) => ({ value: b, label: b }))} />
          </Field>
          <Field label="target OS">
            <Select value={target} onChange={setTarget} options={TARGETS.map((t2) => ({ value: t2, label: t2 }))} />
          </Field>
        </div>
        <Field label="output">
          <input type="text" value={output} onInput={(e) => setOutput(e.currentTarget.value)} />
        </Field>
        <div class="row wrap">
          <label class="check"><input type="checkbox" checked={onefile} onChange={(e) => setOnefile(e.currentTarget.checked)} /> onefile</label>
          <label class="check"><input type="checkbox" checked={console_} onChange={(e) => setConsole(e.currentTarget.checked)} /> console</label>
          <label class="check"><input type="checkbox" checked={clean} onChange={(e) => setClean(e.currentTarget.checked)} /> clean</label>
          <Button data-testid="pb-detect" onClick={detect}>🔍 {t("Detect")}</Button>
        </div>
        <div class="three-column">
          <Field label="hidden-imports">
            <input type="text" value={hidden} onInput={(e) => setHidden(e.currentTarget.value)} />
          </Field>
          <Field label="add-data">
            <input type="text" value={adddata} onInput={(e) => setAdddata(e.currentTarget.value)} />
          </Field>
          <Field label="extra args">
            <input type="text" value={extra} onInput={(e) => setExtra(e.currentTarget.value)} />
          </Field>
        </div>
        <div class="row">
          <Button data-testid="pb-build" onClick={build} disabled={busy || !script || !project.trim()}>🏗️ {t("Build")}</Button>
          <Button onClick={() => call<void>("polybuild_stop")} disabled={!busy}>⏹ {t("Stop")}</Button>
        </div>
      </Card>
      <Card title="📜 Build output">
        <div class="mono-box" data-testid="pb-log" ref={logRef}>{log}</div>
      </Card>
      <Card title="🕘 Build History (last 100)">
        <TextBox value={history} onChange={() => { /* read-only */ }} rows={7} mono />
        <div class="row">
          <Button onClick={() => call<string>("polybuild_history").then(setHistory)}>{t("Refresh")}</Button>
          <Button onClick={() => call<string>("polybuild_history_clear").then(setHistory)}>🗑 {t("Clear")}</Button>
        </div>
      </Card>
    </div>
  );
}

type GgufInfo = {
  name: string; arch: string; quant: string; ctx: number; layers: number;
  embed: number; vocab: number; size_label: string; file_size: number;
  experts: number; experts_used: number; kv_width: number;
  tensor_bytes: number; expert_bytes: number;
  moe: boolean; resident: number; full: number;
  tok_lo: number; tok_hi: number;
};

const human = (n: number): string => {
  if (n >= 1 << 30) return `${(n / (1 << 30)).toFixed(1)} GB`;
  if (n >= 1 << 20) return `${(n / (1 << 20)).toFixed(1)} MB`;
  if (n >= 1 << 10) return `${(n / (1 << 10)).toFixed(1)} KB`;
  return `${n} B`;
};

/** Local LLM: engine, model info from the GGUF header, chat, agent. */
export function Llm() {
  const [view, setView] = useState<"chat" | "model" | "config" | "agent">("chat");
  const [backend, setBackend] = useState("server");
  const [url, setUrl] = useState("http://127.0.0.1:8765");
  const [model, setModel] = useState("");
  const [serverBin, setServerBin] = useState("");
  const [ready, setReady] = useState("");
  // model info
  const [info, setInfo] = useState<GgufInfo | null>(null);
  const [lowram, setLowram] = useState(false);
  const [kv, setKv] = useState("Auto");
  // params
  const [ctx, setCtx] = useState("4096");
  const [gpu, setGpu] = useState("0");
  const [threads, setThreads] = useState("4");
  const [temp, setTemp] = useState("0.7");
  const [topP, setTopP] = useState("0.9");
  const [maxtok, setMaxtok] = useState("512");
  const [rp, setRp] = useState("1.1");
  const [think, setThink] = useState(false);
  const [system, setSystem] = useState("");
  // chat
  const [chatOut, setChatOut] = useState("");
  const [prompt, setPrompt] = useState("");
  const [chatBusy, setChatBusy] = useState(false);
  const chatRef = useRef<HTMLDivElement>(null);
  // agent
  const [task, setTask] = useState("");
  const [agentOut, setAgentOut] = useState("");
  const [allowWeb, setAllowWeb] = useState(true);
  const [allowFiles, setAllowFiles] = useState(true);
  const [allowRun, setAllowRun] = useState(false);
  const [agentBusy, setAgentBusy] = useState(false);

  const paramsJson = () => JSON.stringify({
    backend, url, model, ctx: Number(ctx) || 4096, gpu: Number(gpu) || 0,
    threads: Number(threads) || 4, port: 8765, lowram, kv,
    temp: Number(temp) || 0.7, top_p: Number(topP) || 0.9,
    maxtok: Number(maxtok) || 512, rp: Number(rp) || 1.1,
    think, system, server_bin: serverBin || undefined,
  });

  const loadModelInfo = () => {
    if (!model.trim()) return;
    call<GgufInfo>("llm_gguf_info", { path: model, lowram, kv }).then(setInfo);
  };

  const checkReady = () => {
    call<string>("llm_ready", { url }).then((r) => setReady(r === "ready" ? "✓ ready" : `… ${r}`))
      .catch((e) => setReady(`✗ ${e}`));
  };

  useEffect(() => {
    if (!chatBusy) return;
    const timer = setInterval(async () => {
      const { text, done } = await call<{ text: string; done: boolean }>("llm_poll");
      if (text) {
        setChatOut((prev) => prev + text);
        if (chatRef.current) chatRef.current.scrollTop = chatRef.current.scrollHeight;
      }
      if (done) {
        setChatBusy(false);
        clearInterval(timer);
      }
    }, 300);
    return () => clearInterval(timer);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [chatBusy]);

  const send = () => {
    if (!prompt.trim()) return;
    setChatBusy(true);
    setPrompt("");
    call<void>("llm_send", { prompt, params: paramsJson() })
      .catch((e) => {
        setChatBusy(false);
        setChatOut((prev) => prev + `✗ ${e}\n`);
      });
  };

  const agentStep = () => {
    if (!task.trim() && !agentOut) return;
    setAgentBusy(true);
    const theTask = task.trim() || "(continue)";
    call<{ text: string; tool: string; result: string }>("llm_agent_step", {
      task: theTask, allowWeb, allowFiles, allowRun, params: paramsJson(),
    }).then(({ text, tool, result }) => {
      setAgentOut((prev) => prev
        + `🦙 ${text}\n`
        + (tool ? `\n🔧 ${tool}\n${result}\n\n` : "\n✓ final answer\n"));
      setTask("");
    }).catch((e) => setAgentOut((prev) => prev + `✗ ${e}\n`))
      .finally(() => setAgentBusy(false));
  };

  const engineSection = (
    <>
      <div class="two-column">
        <Field label="Backend">
          <Select value={backend} onChange={setBackend} options={[
            { value: "local", label: "In-process (not ported)" },
            { value: "server", label: "llama.cpp Server (running)" },
            { value: "auto", label: "llama.cpp Server (auto-start)" },
          ]} />
        </Field>
        <Field label="Server URL">
          <input type="text" value={url} onInput={(e) => setUrl(e.currentTarget.value)} />
        </Field>
      </div>
      <div class="two-column">
        <Field label="llama-server executable">
          <input type="text" value={serverBin} onInput={(e) => setServerBin(e.currentTarget.value)} />
        </Field>
        <Field label="GGUF model path">
          <input data-testid="llm-model" type="text" value={model} onInput={(e) => setModel(e.currentTarget.value)} />
        </Field>
      </div>
      <div class="row">
        <Button onClick={checkReady}>🩺 {t("Check")}</Button>
        {ready && <span class="muted">{ready}</span>}
      </div>
    </>
  );

  const modelSection = (
    <>
      <div class="row">
        <Button data-testid="llm-model-info" onClick={loadModelInfo} disabled={!model.trim()}>🧩 {t("Model info")}</Button>
        <label class="check"><input type="checkbox" checked={lowram} onChange={(e) => setLowram(e.currentTarget.checked)} /> Low RAM</label>
        <Select value={kv} onChange={setKv} options={["Auto", "f16", "q8_0", "q4_0"].map((k) => ({ value: k, label: k }))} />
      </div>
      {info && (
        <div class="mono-box">
          {`• ${model.split("/").pop()}  —  ${human(info.file_size)}\n`
            + (info.name ? `• Model: ${info.name}${info.size_label ? `  (${info.size_label})` : ""}\n` : "")
            + (info.arch ? `• Architecture: ${info.arch}`
              + (info.layers ? ` · ${info.layers} Layers` : "")
              + (info.embed ? ` · d=${info.embed}` : "") + "\n" : "")
            + (info.quant ? `• Quantization: ${info.quant}\n` : "")
            + (info.ctx ? `• Context length: ${info.ctx.toLocaleString()}\n` : "")
            + (info.vocab ? `• Vocabulary: ${info.vocab.toLocaleString()}\n` : "")
            + (info.moe ? `• MoE: ${info.experts} experts · ${info.experts_used || "?"} active/token\n` : "")
            + `• Estimated RAM: ≈ ${human(lowram && info.moe ? info.resident : info.full)} (+ctx)`
            + (info.moe && !lowram ? `\n  ↳ 🪶 Low RAM (<8 GB) → ≈ ${human(info.resident)}` : "")}
        </div>
      )}
    </>
  );

  const configSection = (
    <div class="three-column">
      <Field label="ctx"><input type="text" value={ctx} onInput={(e) => setCtx(e.currentTarget.value)} /></Field>
      <Field label="gpu layers"><input type="text" value={gpu} onInput={(e) => setGpu(e.currentTarget.value)} /></Field>
      <Field label="threads"><input type="text" value={threads} onInput={(e) => setThreads(e.currentTarget.value)} /></Field>
      <Field label="temperature"><input type="text" value={temp} onInput={(e) => setTemp(e.currentTarget.value)} /></Field>
      <Field label="top_p"><input type="text" value={topP} onInput={(e) => setTopP(e.currentTarget.value)} /></Field>
      <Field label="max tokens"><input type="text" value={maxtok} onInput={(e) => setMaxtok(e.currentTarget.value)} /></Field>
      <Field label="repeat penalty"><input type="text" value={rp} onInput={(e) => setRp(e.currentTarget.value)} /></Field>
      <label class="check"><input type="checkbox" checked={think} onChange={(e) => setThink(e.currentTarget.checked)} /> show thinking</label>
      <Field label="system (optional)">
        <input type="text" value={system} onInput={(e) => setSystem(e.currentTarget.value)} />
      </Field>
    </div>
  );

  const chatSection = (
    <>
      <div class="mono-box chat-out" data-testid="llm-chat-out" ref={chatRef}>{chatOut}</div>
      <TextBox value={prompt} onChange={setPrompt} rows={3} />
      <div class="row">
        <Button data-testid="llm-send" onClick={send} disabled={chatBusy || !prompt.trim()}>💬 {t("Send")}</Button>
        <Button onClick={() => call<void>("llm_stop")} disabled={!chatBusy}>⏹ {t("Stop")}</Button>
        <Button onClick={() => { call<void>("llm_new_chat"); setChatOut(""); }}>🧹 {t("New chat")}</Button>
      </div>
    </>
  );

  const agentSection = (
    <>
      <div class="row wrap">
        <label class="check"><input type="checkbox" checked={allowWeb} onChange={(e) => setAllowWeb(e.currentTarget.checked)} /> web</label>
        <label class="check"><input type="checkbox" checked={allowFiles} onChange={(e) => setAllowFiles(e.currentTarget.checked)} /> files</label>
        <label class="check"><input type="checkbox" checked={allowRun} onChange={(e) => setAllowRun(e.currentTarget.checked)} /> commands</label>
      </div>
      <TextBox value={task} onChange={setTask} rows={3} />
      <div class="mono-box chat-out" data-testid="llm-agent-out">{agentOut}</div>
      <div class="row">
        <Button data-testid="llm-step" onClick={agentStep} disabled={agentBusy}>🛡 {t("Step")}</Button>
      </div>
    </>
  );

  const views: Record<typeof view, preact.ComponentChildren> = {
    chat: chatSection,
    model: modelSection,
    config: configSection,
    agent: agentSection,
  };

  return (
    <div class="tool-page">
      <Card title={`🦙 ${t("Local LLM")}`}>
        <div class="muted">{t("Run GGUF models locally — 100% offline")}</div>
        <div class="row wrap seg">
          {(["chat", "model", "config", "agent"] as const).map((v) => (
            <Button key={v} data-testid={`llm-tab-${v}`} onClick={() => setView(v)} disabled={v === view}>
              {v === "chat" ? "💬 Chat" : v === "model" ? "🧩 Model" : v === "config" ? "⚙️ Config" : "🛡 Agent"}
            </Button>
          ))}
        </div>
        {engineSection}
        {views[view]}
      </Card>
    </div>
  );
}
