/**
 * Browser-only stand-in for the Rust commands (see bridge.ts). It keeps the
 * settings in localStorage and invents plausible system numbers, so the shell
 * can be tried with `npm run dev` before any Rust is installed.
 */
import data from "./i18n/translations.json";
import type { AppInfo, Settings, SystemSnapshot, ToolInfo } from "./types";

const KEY = "ultimate_toolbox_settings.browser-preview";

const DEFAULTS: Settings = {
  lang: "en",
  appearance: "Dark",
  font_size: "Normal",
  favorites: [],
  recent: [],
  collapsed: [],
  polybuild_path: "",
  api_keys: { openweather: "", newsapi: "", ipinfo: "", github: "", openai: "", openai_base: "https://api.openai.com/v1" },
  presets: {},
};

const LANGS = Object.keys(data.langNames);

function load(): Settings {
  try {
    const saved = JSON.parse(localStorage.getItem(KEY) ?? "null");
    return saved && typeof saved === "object" ? { ...DEFAULTS, ...saved } : { ...DEFAULTS };
  } catch {
    return { ...DEFAULTS };
  }
}

function save(settings: Settings): void {
  localStorage.setItem(KEY, JSON.stringify(settings));
}

function known(ids: string[]): string[] {
  const valid = new Set(data.tools.map((tool) => tool.id));
  return ids.filter((id, i) => valid.has(id) && ids.indexOf(id) === i);
}

function sanitize(settings: Settings): Settings {
  if (!LANGS.includes(settings.lang)) settings.lang = "en";
  if (settings.appearance !== "Light") settings.appearance = "Dark";
  if (!["Small", "Normal", "Large", "Extra large"].includes(settings.font_size)) settings.font_size = "Normal";
  settings.favorites = known(settings.favorites);
  settings.recent = known(settings.recent).slice(0, 8);
  settings.collapsed = settings.collapsed.filter(
    (name, i, all) => data.sections.includes(name) && all.indexOf(name) === i,
  );
  return settings;
}


// ─── Step 2 commands (simulated in the browser; real logic lives in Rust) ────

function gmtOffsetMinutes(tz: string, at: Date): number {
  try {
    const parts = new Intl.DateTimeFormat("en-US", { timeZone: tz, timeZoneName: "longOffset" })
      .formatToParts(at);
    const name = parts.find((part) => part.type === "timeZoneName")?.value ?? "GMT";
    const match = /GMT([+-])(\d{2}):(\d{2})/.exec(name);
    if (!match) return 0;
    const sign = match[1] === "-" ? -1 : 1;
    return sign * (Number(match[2]) * 60 + Number(match[3]));
  } catch {
    return 0;
  }
}

function fakeCpu(): number {
  return Math.round((12 + 10 * Math.sin(Date.now() / 5000)) * 10) / 10;
}

const FAKE_PROCS: Array<[string, string, number, number]> = [
  ["chrome", "user", 12.4, 900_000_000],
  ["explorer", "user", 1.2, 120_000_000],
  ["python", "user", 0.8, 64_000_000],
  ["systemd", "root", 0.2, 12_000_000],
  ["code", "user", 6.1, 512_000_000],
  ["tauri-app", "user", 2.3, 88_000_000],
];

const FAKE_SHA256 = "d162172a1468c6af9eef0cfbf5631a2b927e37434395440592fc80f9bdc70e49";
const FAKE_MD5 = "31166e547f078c80daea16b0e728bb96";

const BROWSER_FS_NOTE = "(browser preview: no real file system)\n";

async function mockStep2(command: string, args?: Record<string, unknown>): Promise<unknown> {
  switch (command) {
    case "system_report": {
      const wave = fakeCpu();
      return [
        "====================================================",
        " SYSTEM",
        "====================================================",
        " OS         : Browser preview",
        " Machine    : " + navigator.platform + "  |  simulated CPU",
        " Hostname   : preview",
        " Backend    : simulated (build the desktop app for the real report)",
        "",
        "====================================================",
        " CPU",
        "====================================================",
        " Cores      : 8 logical",
        " Usage      : " + wave.toFixed(1) + "%",
        "",
        "====================================================",
        " MEMORY",
        "====================================================",
        " RAM        : 3.4 GB / 8.0 GB (42.5%)",
        " Swap       : 0 B / 2.0 GB",
        "",
        "====================================================",
        " DISKS",
        "====================================================",
        " simulated    ext4     120.0 GB / 500.0 GB (24.0%)  → /",
        "",
        " Uptime     : 7h 42m",
      ].join("\n");
    }
    case "list_processes": {
      const filter = String(args?.filter ?? "").toLowerCase();
      const sortBy = String(args?.sortBy ?? "cpu");
      const rows = FAKE_PROCS.map(([name, user, cpu, mem], index) => ({
        pid: 1000 + index * 37,
        name,
        user,
        cpu: Math.round((cpu + fakeCpu() / 10) * 10) / 10,
        mem,
      })).filter((row) => !filter || row.name.includes(filter) || String(row.pid) === filter);
      if (sortBy === "cpu") rows.sort((a, b) => b.cpu - a.cpu);
      if (sortBy === "memory") rows.sort((a, b) => b.mem - a.mem);
      if (sortBy === "name") rows.sort((a, b) => a.name.localeCompare(b.name));
      if (sortBy === "pid") rows.sort((a, b) => a.pid - b.pid);
      return rows;
    }
    case "kill_process":
      return `terminated ${args?.pid} (simulated)`;
    case "network_info":
      return {
        hostname: "preview",
        local_ip: "192.168.1.42",
        interfaces: [{ name: "eth0", ips: ["192.168.1.42", "fe80::1"] }],
        sent: 1024 ** 3 * 12,
        recv: 1024 ** 3 * 47,
      };
    case "public_ip":
      return "203.0.113.7";
    case "ping":
      return [
        `PING ${args?.host} (simulated): 56 data bytes`,
        "64 bytes from 1.1.1.1: time=8.21 ms",
        "64 bytes from 1.1.1.1: time=8.05 ms",
        "",
        "--- ping statistics ---",
        "4 packets transmitted, 4 received, 0% packet loss",
      ].join("\n");
    case "dns_lookup":
      return [
        " IPv4      : 140.82.121.4",
        " IPv6      : 2607:8300:2000:bb00::1 (simulated)",
        " Canonical : github.com",
      ].join("\n");
    case "http_headers":
      return [
        " Status : 200 OK",
        " URL    : " + (args?.url ?? ""),
        "",
        " content-type : text/html; charset=UTF-8",
        " server       : simulated",
      ].join("\n");
    case "timezone_list":
      return [
        "UTC", "Europe/Istanbul", "Europe/London", "Africa/Cairo", "Asia/Dubai",
        "Asia/Riyadh", "Asia/Tokyo", "America/New_York", "America/Los_Angeles",
        "Australia/Sydney", "Asia/Tehran", "Europe/Paris", "Asia/Kolkata",
      ];
    case "tz_convert": {
      const from = String(args?.from ?? "UTC");
      const to = String(args?.to ?? "Europe/Istanbul");
      const when = String(args?.when ?? "");
      const naive = Date.parse(`${when.replace(" ", "T")}:00Z`);
      if (Number.isNaN(naive)) return "✗ bad datetime (YYYY-MM-DD HH:MM)";
      const at = new Date(naive);
      const fromOffset = gmtOffsetMinutes(from, at);
      const toOffset = gmtOffsetMinutes(to, at);
      const diff = (toOffset - fromOffset) / 60;
      const pad = (n: number) => String(n).padStart(2, "0");
      const show = (tz: string, offset: number) => {
        const local = new Date(naive - offset * 60_000);
        return `${tz.padEnd(26)} ${local.getUTCFullYear()}-${pad(local.getUTCMonth() + 1)}-${pad(
          local.getUTCDate(),
        )} ${pad(local.getUTCHours())}:${pad(local.getUTCMinutes())} (UTC${offset >= 0 ? "+" : "-"}${pad(
          Math.floor(Math.abs(offset) / 60),
        )}:${pad(Math.abs(offset) % 60)})`;
      };
      return [
        show(from, fromOffset),
        show(to, toOffset),
        ` Difference               ${diff >= 0 ? "+" : ""}${diff.toFixed(1)} h`,
        "",
        " World clock:",
      ].join("\n");
    }
    case "organize":
      return "PREVIEW — nothing moved\n0 file(s)\n\n" + BROWSER_FS_NOTE;
    case "removable_drives":
      return "no removable drives detected";
    case "find_dupes":
      return {
        scanned_groups: 12,
        duplicate_groups: [["/photos/a.jpg", "/backup/a.jpg", "/usb/a.jpg"]],
        wasted: 1024 ** 2 * 3,
      };
    case "delete_dupes":
      return { deleted: 2, freed: 1024 ** 2 * 3 };
    case "bulk_rename":
      return "PREVIEW — nothing renamed\n0 file(s)\n\n" + BROWSER_FS_NOTE;
    case "split_file":
      return "created 0 part(s)\n" + BROWSER_FS_NOTE;
    case "merge_parts":
      return "merged 0 parts\n" + BROWSER_FS_NOTE;
    case "checksum_report": {
      const expected = String(args?.expected ?? "").trim().toLowerCase();
      return [
        " size   : 1.2 MB",
        " md5      : " + FAKE_MD5,
        " sha256   : " + FAKE_SHA256,
        " (other digests need the real backend)",
        "",
        expected
          ? expected === FAKE_MD5 || expected === FAKE_SHA256
            ? " ✓ MATCH"
            : " ✗ MISMATCH"
          : "",
      ].join("\n");
    }
    case "zip_compress":
      return "0 files → archive.zip\n" + BROWSER_FS_NOTE;
    case "zip_extract":
      return "extracted 0 entries\n" + BROWSER_FS_NOTE;
    case "base64_encode_file":
      return "encoded → file.b64\n" + BROWSER_FS_NOTE;
    case "base64_decode_file":
      return "decoded → file\n" + BROWSER_FS_NOTE;
    case "csv_to_json":
      return "0 rows\n\n[]\n" + BROWSER_FS_NOTE;
    case "json_to_csv":
      return "0 rows\n" + BROWSER_FS_NOTE;
    default:
      return undefined;
  }
}


// ─── Step 3 commands (simulated in the browser; real logic lives in Rust) ────

const MORSE_TABLE: Record<string, string> = {
  A: ".-", B: "-...", C: "-.-.", D: "-..", E: ".", F: "..-.", G: "--.", H: "....",
  I: "..", J: ".---", K: "-.-", L: ".-..", M: "--", N: "-.", O: "---", P: ".--.",
  Q: "--.-", R: ".-.", S: "...", T: "-", U: "..-", V: "...-", W: ".--", X: "-..-",
  Y: "-.--", Z: "--..", "0": "-----", "1": ".----", "2": "..---", "3": "...--",
  "4": "....-", "5": ".....", "6": "-....", "7": "--...", "8": "---..", "9": "----.",
  ".": ".-.-.-", ",": "--..--", "?": "..--..", "!": "-.-.--", "/": "-..-.",
  "-": "-....-", "(": "-.--.", ")": "-.--.-", " ": "/",
};

const FAKE_FIRST = ["Omar", "Lina", "Yusuf", "Sara", "Adam", "Nour", "Ali", "Maya",
  "Karim", "Huda", "Tariq", "Rana", "Zaid", "Layla", "Sami", "Dina"];
const FAKE_LAST = ["Haddad", "Nasser", "Khalil", "Aziz", "Farouk", "Mansour", "Saleh",
  "Rahman", "Barakat", "Younes", "Darwish", "Qasim", "Shakir"];
const FAKE_DOMAINS = ["example.com", "mail.test", "demo.org", "sample.net"];
const FAKE_CITIES = ["Istanbul", "Cairo", "Amman", "Dubai", "Tunis", "Rabat",
  "Beirut", "Doha", "Riyadh", "Kuwait City"];
const LOREM_WORDS = ("lorem ipsum dolor sit amet consectetur adipiscing elit sed do "
  + "eiusmod tempor incididunt ut labore et dolore magna aliqua enim ad minim veniam "
  + "quis nostrud exercitation ullamco laboris nisi aliquip ex ea commodo consequat "
  + "duis aute irure in reprehenderit voluptate velit esse cillum eu fugiat nulla pariatur").split(" ");

const pick = <T,>(items: T[]): T => items[Math.floor(Math.random() * items.length)];
const intBetween = (min: number, max: number): number => min + Math.floor(Math.random() * (max - min + 1));

const firstInt = (text: string, fallback: number): number => {
  const match = /\d+/.exec(text ?? "");
  return match ? Number(match[0]) : fallback;
};

function fakePerson(): Record<string, string> {
  const first = pick(FAKE_FIRST);
  const last = pick(FAKE_LAST);
  return {
    name: `${first} ${last}`,
    email: `${first.toLowerCase()}.${last.toLowerCase()}${intBetween(1, 99)}@${pick(FAKE_DOMAINS)}`,
    phone: `+90 5${intBetween(10, 59)} ${intBetween(100, 999)} ${intBetween(1000, 9999)}`,
    city: pick(FAKE_CITIES),
    uuid: crypto.randomUUID(),
    birth: new Date(Date.UTC(1970, 0, 1) + intBetween(0, 16000) * 86400000).toISOString().slice(0, 10),
  };
}

// The browser-preview vault: plain objects in memory (the real app encrypts).
const mockVault: { name: string; password: string; entries: Array<Record<string, string>> } = {
  name: "", password: "", entries: [],
};
const mockVaultNames = new Set<string>(["demo-vault"]);

function titleCase(text: string): string {
  return text.replace(/\p{L}+/gu, (word) => word[0].toUpperCase() + word.slice(1).toLowerCase());
}

async function mockStep3(command: string, args?: Record<string, unknown>): Promise<unknown> {
  switch (command) {
    case "count_text": {
      const text = String(args?.text ?? "");
      const words = text.split(/\s+/).filter(Boolean);
      const sentences = text.split(/[.!?؟]+/).filter((s) => s.trim());
      const paragraphs = text.split("\n\n").filter((s) => s.trim());
      const freq = new Map<string, number>();
      for (const word of words) {
        const key = word.toLowerCase().replace(/[^\w\u0600-\u06FF]/g, "");
        if (key.length > 3) freq.set(key, (freq.get(key) ?? 0) + 1);
      }
      const top = [...freq.entries()].sort((a, b) => b[1] - a[1]).slice(0, 5)
        .map(([k, v]) => `${k}(${v})`).join(", ") || "-";
      const lines = text ? text.split("\n").length : 0;
      return [
        ` characters      : ${text.length}`,
        ` without spaces  : ${text.replace(/[ \n]/g, "").length}`,
        ` words           : ${words.length}`,
        ` unique words    : ${new Set(words.map((w) => w.toLowerCase())).size}`,
        ` lines           : ${lines}`,
        ` sentences       : ${sentences.length}`,
        ` paragraphs      : ${paragraphs.length}`,
        ` reading time    : ${Math.max(1, Math.round(words.length / 200))} min`,
        ` speaking time   : ${Math.max(1, Math.round(words.length / 130))} min`,
        ` top words       : ${top}`,
      ].join("\n");
    }
    case "transform_text": {
      const text = String(args?.text ?? "");
      switch (args?.op) {
        case "UPPER": return text.toUpperCase();
        case "lower": return text.toLowerCase();
        case "Title": return titleCase(text);
        case "Reverse": return [...text].reverse().join("");
        case "Sort": return text.split("\n").sort().join("\n");
        case "Unique": return [...new Set(text.split("\n"))].join("\n");
        case "Trim": return text.split("\n").map((l) => l.trim()).join("\n");
        case "No blanks": return text.split("\n").filter((l) => l.trim()).join("\n");
        case "snake_case": return text.trim().replace(/[\s-]+/g, "_").toLowerCase();
        case "kebab-case": return text.trim().replace(/[\s_]+/g, "-").toLowerCase();
        case "camelCase": return text.trim().replace(/[\s_-]+(\w)/g, (_, c) => c.toUpperCase());
        case "Slugify": return text.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-+|-+$/g, "");
        default: throw new Error(`unknown transform: ${args?.op}`);
      }
    }
    case "diff_texts": {
      const a = String(args?.a ?? "").split("\n");
      const b = String(args?.b ?? "").split("\n");
      const setB = new Set(b);
      const matched = a.filter((line) => setB.has(line)).join("\n").length;
      const ratio = (2 * matched) / Math.max(1, a.join("\n").length + b.join("\n").length);
      return `similarity: ${(ratio * 100).toFixed(1)}%\n${"-".repeat(40)}\n(simulated diff)`;
    }
    case "encode_text": {
      const text = String(args?.text ?? "");
      switch (args?.format) {
        case "Base64": return btoa(String.fromCharCode(...new TextEncoder().encode(text)));
        case "URL": return encodeURIComponent(text).replace(/[!'()*]/g, (c) => "%" + c.charCodeAt(0).toString(16).toUpperCase());
        case "HTML": return text.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
          .replace(/"/g, "&quot;").replace(/'/g, "&#x27;");
        case "Hex": return [...new TextEncoder().encode(text)].map((b) => b.toString(16).padStart(2, "0")).join("");
        case "Binary": return [...new TextEncoder().encode(text)].map((b) => b.toString(2).padStart(8, "0")).join(" ");
        case "Morse": return [...text.toUpperCase()].map((c) => MORSE_TABLE[c] ?? "?").join(" ");
        case "ROT13": return text.replace(/[a-z]/gi, (c) => {
          const base = c <= "Z" ? 65 : 97;
          return String.fromCharCode(((c.charCodeAt(0) - base + 13) % 26) + base);
        });
        default: throw new Error(`unknown format: ${args?.format}`);
      }
    }
    case "decode_text": {
      const text = String(args?.text ?? "");
      try {
        switch (args?.format) {
          case "Base64": return new TextDecoder().decode(Uint8Array.from(atob(text), (c) => c.charCodeAt(0)));
          case "URL": return decodeURIComponent(text);
          case "HTML": {
            const doc = new DOMParser().parseFromString(text, "text/html");
            return doc.documentElement.textContent ?? text;
          }
          case "Hex": return new TextDecoder().decode(
            Uint8Array.from(text.replace(/\s/g, "").match(/.{2}/g)?.map((h) => parseInt(h, 16)) ?? []));
          case "Binary": return new TextDecoder().decode(
            Uint8Array.from(text.split(/\s+/).filter(Boolean).map((bits) => parseInt(bits, 2))));
          case "Morse": return text.split(/\s+/).map((token) =>
            Object.entries(MORSE_TABLE).find(([, code]) => code === token)?.[0] ?? "?").join("");
          case "ROT13": return mockStep3("encode_text", { format: "ROT13", text });
          default: throw new Error(`unknown format: ${args?.format}`);
        }
      } catch (error) {
        return `✗ ${error}`;
      }
    }
    case "json_action": {
      const text = String(args?.text ?? "{}");
      try {
        const data = JSON.parse(text);
        if (args?.action === "format") return JSON.stringify(data, null, 2);
        if (args?.action === "minify") return JSON.stringify(data);
        if (args?.action === "sort") return JSON.stringify(sortDeep(data), null, 2);
        const countNodes = (value: unknown): number => typeof value === "object" && value !== null
          ? 1 + Object.values(value as object).reduce((sum: number, v) => sum + countNodes(v), 0)
          : 1;
        let head = `✓ valid JSON\ntype   : ${Array.isArray(data) ? "list" : data === null ? "NoneType" : typeof data === "object" ? "dict" : typeof data}`;
        head += `\nnodes  : ${countNodes(data)}`;
        if (data && typeof data === "object" && !Array.isArray(data)) {
          head += `\ntop keys: ${Object.keys(data).join(", ").slice(0, 300)}`;
        }
        return head;
      } catch (error) {
        return `✗ invalid JSON\n${error}`;
      }
    }
    case "regex_test": {
      try {
        const flags = String(args?.flags ?? "");
        const rx = new RegExp(String(args?.pattern ?? ""), flags);
        const text = String(args?.text ?? "");
        const matches = [...text.matchAll(new RegExp(rx.source, flags.includes("g") ? flags : flags + "g"))];
        const lines = [`✓ ${matches.length} match(es)`, "-".repeat(40)];
        for (const [index, match] of matches.slice(0, 100).entries()) {
          lines.push(`${String(index + 1).padStart(3)}. [${match.index}:${match.index + match[0].length}]  '${match[0]}'`);
          if (match.length > 1) {
            lines.push(`      groups: (${match.slice(1).map((g) => (g === undefined ? "None" : `'${g}'`)).join(", ")})`);
          }
        }
        return lines.join("\n");
      } catch (error) {
        return `✗ invalid pattern: ${error}`;
      }
    }
    case "regex_replace": {
      try {
        const flags = String(args?.flags ?? "");
        const rx = new RegExp(String(args?.pattern ?? ""), (flags.includes("g") ? flags : flags + "g").replace(/\$\d/g, ""));
        const text = String(args?.text ?? "");
        const replaced = text.replace(rx, () => String(args?.replacement ?? ""));
        const count = text.match(rx)?.length ?? 0;
        return `✓ ${count} replacement(ies)\n${"-".repeat(40)}\n${replaced}`;
      } catch (error) {
        return `✗ invalid pattern: ${error}`;
      }
    }
    case "analyze_url": {
      try {
        const url = new URL(String(args?.url ?? ""));
        const lines = [
          ` scheme   : ${url.protocol.replace(":", "")}`,
          ` host     : ${url.hostname}`,
          ` port     : ${url.port || "(default)"}`,
          ` user     : ${url.username || "-"}`,
          ` path     : ${url.pathname}`,
          ` fragment : ${url.hash ? url.hash.slice(1) : "-"}`,
          "",
          " query parameters:",
        ];
        let any = false;
        for (const [key, value] of url.searchParams) {
          if (!value) continue;
          any = true;
          lines.push(`   ${key.padEnd(16)} = ${value}`);
        }
        if (!any) lines.push("   (none)");
        lines.push("", ` decoded path : ${decodeURIComponent(url.pathname)}`);
        return lines.join("\n");
      } catch (error) {
        return `✗ ${error}`;
      }
    }
    case "generate_passwords": {
      const length = Math.min(128, Math.max(1, Number(args?.length ?? 20)));
      let pool = "";
      if (args?.lower) pool += "abcdefghijklmnopqrstuvwxyz";
      if (args?.upper) pool += "ABCDEFGHIJKLMNOPQRSTUVWXYZ";
      if (args?.digits) pool += "0123456789";
      if (args?.symbols) pool += "!@#$%^&*()-_=+[]{};:,.?/";
      if (args?.noAmbiguous) pool = pool.replace(/[l1IO0o|`'"]/g, "");
      if (!pool) throw new Error("select at least one set");
      const passwords = Array.from({ length: 8 }, () =>
        Array.from({ length }, () => pick([...pool])).join(""));
      const classes = /[a-z]/.test(passwords[0]) ? 26 : 0;
      const upper = /[A-Z]/.test(passwords[0]) ? 26 : 0;
      const digits = /\d/.test(passwords[0]) ? 10 : 0;
      const symbols = /[!"#$%&'()*+,\-./:;<=>?@[\\\]^_`{|}~]/.test(passwords[0]) ? 32 : 0;
      const poolSize = classes + upper + digits + symbols;
      const bits = poolSize ? Math.round(length * Math.log2(poolSize) * 10) / 10 : 0;
      const level = bits < 40 ? "very weak" : bits < 60 ? "weak" : bits < 80 ? "good" : bits < 110 ? "strong" : "excellent";
      return { passwords, bits, level, pool: pool.length };
    }
    case "hash_text": {
      const text = String(args?.text ?? "").replace(/\n+$/, "");
      return [
        " md5     : " + (text === "hello" ? "5d41402abc4b2a76b9719d911017c592" : "(needs the desktop app)"),
        " sha1    : " + (text === "hello" ? "aaf4c61ddcc5e8a2dabede0f3b482cd9aea9434d" : "(needs the desktop app)"),
        " sha256  : " + (text === "hello" ? "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824" : "(needs the desktop app)"),
        ` crc-ish : ${(text.length * 2654435761 % 0xFFFFFFFF).toString(16).padStart(8, "0")}`,
      ].join("\n");
    }
    case "generate_uuids": {
      const kind = String(args?.kind ?? "");
      const count = Math.min(500, Math.max(1, Number(args?.count ?? 10)));
      if (kind.startsWith("uuid4")) return Array.from({ length: count }, () => crypto.randomUUID());
      if (kind.startsWith("uuid5")) {
        return Array.from({ length: count }, () => crypto.randomUUID().replace(/^./, "5"));
      }
      if (kind.startsWith("uuid1")) {
        return Array.from({ length: count }, () => crypto.randomUUID().replace(/^./, "1"));
      }
      const ts = Date.now().toString(16).padStart(12, "0").toUpperCase();
      return Array.from({ length: count }, () =>
        (ts + crypto.randomUUID().replace(/-/g, "").slice(0, 14)).toUpperCase().slice(0, 26));
    }
    case "vault_list":
      return [...mockVaultNames].sort();
    case "vault_new": {
      const name = String(args?.name ?? "").trim().slice(0, 40);
      if (!name) throw new Error("Invalid vault name");
      if (String(args?.password ?? "").length < 4) throw new Error("Password too short (min 4)");
      if (mockVaultNames.has(name)) throw new Error("Vault name exists");
      mockVaultNames.add(name);
      mockVault.name = name;
      mockVault.password = String(args?.password ?? "");
      mockVault.entries = [];
      return { entries: [] };
    }
    case "vault_unlock": {
      const name = String(args?.name ?? "");
      if (!mockVaultNames.has(name)) throw new Error(`Vault file: ${name}`);
      if (mockVault.name === name && mockVault.password !== String(args?.password ?? "")) {
        throw new Error("wrong master password");
      }
      mockVault.name = name;
      mockVault.password = String(args?.password ?? "");
      return { entries: mockVault.entries };
    }
    case "vault_lock":
      mockVault.name = "";
      mockVault.password = "";
      mockVault.entries = [];
      return null;
    case "vault_add_entry":
      mockVault.entries.push({ ...(args?.entry as object) });
      return { entries: mockVault.entries };
    case "vault_update_entry": {
      mockVault.entries[Number(args?.index)] = { ...(args?.entry as object) };
      return { entries: mockVault.entries };
    }
    case "vault_delete_entry":
      mockVault.entries.splice(Number(args?.index), 1);
      return { entries: mockVault.entries };
    case "vault_change_password":
      mockVault.password = String(args?.newPassword ?? "");
      return null;
    case "vault_delete": {
      mockVaultNames.delete(mockVault.name);
      mockVault.name = "";
      mockVault.entries = [];
      return [...mockVaultNames].sort();
    }
    case "fake_output": {
      const count = Math.min(1000, Math.max(1, firstInt(String(args?.count ?? "20"), 20)));
      const people = Array.from({ length: count }, fakePerson);
      if (args?.format === "JSON") return JSON.stringify(people, null, 2);
      if (args?.format === "CSV") {
        return ["name,email,phone,city,uuid,birth",
          ...people.map((p) => `${p.name},${p.email},${p.phone},${p.city},${p.uuid},${p.birth}`)].join("\n");
      }
      if (args?.format === "SQL INSERT") {
        return people.map((p) => `INSERT INTO users (name, email, phone, city, uuid, birth) VALUES ('${p.name}', '${p.email}', '${p.phone}', '${p.city}', '${p.uuid}', '${p.birth}');`).join("\n");
      }
      return [
        "NAME".padEnd(22) + "EMAIL".padEnd(36) + "PHONE".padEnd(20) + "CITY",
        "-".repeat(96),
        ...people.map((p) => p.name.padEnd(22) + p.email.padEnd(36) + p.phone.padEnd(20) + p.city),
      ].join("\n");
    }
    case "pick_items": {
      const pool = (args?.items as string[] ?? []).map((i) => i.trim()).filter(Boolean);
      const k = Math.min(pool.length, Math.max(1, firstInt(String(args?.count ?? "1"), 1)));
      const chosen = [...pool].sort(() => Math.random() - 0.5).slice(0, k);
      return chosen.map((item) => `🎯 ${item}`).join("\n");
    }
    case "shuffle_items": {
      const pool = (args?.items as string[] ?? []).map((i) => i.trim()).filter(Boolean);
      return pool.map((item) => ({ item, r: Math.random() }))
        .sort((a, b) => a.r - b.r)
        .map((entry, index) => `${index + 1}. ${entry.item}`)
        .join("\n");
    }
    case "dice":
      return intBetween(1, 6);
    case "coin":
      return Math.random() < 0.5 ? "🪙 Heads" : "🪙 Tails";
    case "lorem": {
      const count = Math.min(200, Math.max(1, firstInt(String(args?.count ?? "3"), 3)));
      const sentence = () => {
        const words = Array.from({ length: intBetween(6, 16) }, () => pick(LOREM_WORDS));
        const text = words.join(" ");
        return text[0].toUpperCase() + text.slice(1) + ".";
      };
      if (args?.unit === "Words") {
        const text = Array.from({ length: count }, () => pick(LOREM_WORDS)).join(" ");
        return text[0].toUpperCase() + text.slice(1) + ".";
      }
      if (args?.unit === "Sentences") return Array.from({ length: count }, sentence).join(" ");
      return Array.from({ length: count }, () =>
        Array.from({ length: intBetween(3, 6) }, sentence).join(" ")).join("\n\n");
    }
    default:
      return undefined;
  }
}

function sortDeep(value: unknown): unknown {
  if (Array.isArray(value)) return value.map(sortDeep);
  if (value && typeof value === "object") {
    return Object.fromEntries(Object.entries(value as object)
      .sort(([a], [b]) => a.localeCompare(b))
      .map(([key, child]) => [key, sortDeep(child)]));
  }
  return value;
}


// ─── Step 4 commands (simulated in the browser; real logic lives in Rust) ────

function hexToRgb(hex: string): [number, number, number] {
  let h = hex.trim().replace(/^#/, "");
  if (h.length === 3) h = [...h].map((c) => c + c).join("");
  if (h.length !== 6) throw new Error("bad hex");
  return [0, 2, 4].map((i) => parseInt(h.slice(i, i + 2), 16)) as [number, number, number];
}

function rgbToHex(r: number, g: number, b: number): string {
  const cl = (v: number) => Math.max(0, Math.min(255, Math.round(v)));
  return "#" + [cl(r), cl(g), cl(b)].map((v) => v.toString(16).padStart(2, "0").toUpperCase()).join("");
}

function rgbToHsl(r: number, g: number, b: number): [number, number, number] {
  const [r_, g_, b_] = [r / 255, g / 255, b / 255];
  const mx = Math.max(r_, g_, b_);
  const mn = Math.min(r_, g_, b_);
  const l = (mx + mn) / 2;
  const round1 = (v: number) => Math.round(v * 10) / 10;
  if (mx === mn) return [0, 0, round1(l * 100)];
  const d = mx - mn;
  const s = l > 0.5 ? d / (2 - mx - mn) : d / (mx + mn);
  const h = mx === r_ ? (((g_ - b_) / d) % 6 + 6) % 6 : mx === g_ ? (b_ - r_) / d + 2 : (r_ - g_) / d + 4;
  return [round1(h * 60), round1(s * 100), round1(l * 100)];
}

function hslToRgb(h: number, s: number, l: number): [number, number, number] {
  h = ((h % 360) + 360) % 360;
  s = Math.max(0, Math.min(100, s)) / 100;
  l = Math.max(0, Math.min(100, l)) / 100;
  const c = (1 - Math.abs(2 * l - 1)) * s;
  const x = c * (1 - Math.abs(((h / 60) % 2) - 1));
  const m = l - c / 2;
  const seg = Math.floor(h / 60);
  const [r, g, b] = [[c, x, 0], [x, c, 0], [0, c, x], [0, x, c], [x, 0, c], [c, 0, x]][seg % 6] ?? [0, 0, 0];
  return [(r + m) * 255, (g + m) * 255, (b + m) * 255].map((v) => Math.round(v)) as [number, number, number];
}

function colorInfo(r: number, g: number, b: number) {
  const hex = rgbToHex(r, g, b);
  const [h, s, l] = rgbToHsl(r, g, b);
  const lum = (0.299 * r + 0.587 * g + 0.114 * b) / 255;
  return {
    hex,
    rgb: `${r}, ${g}, ${b}`,
    hsl: `${h}, ${s}%, ${l}%`,
    info: `rgba(${r},${g},${b},1)   \u00b7   luminance ${lum.toFixed(2)}   \u00b7   contrast-safe text: ${lum > 0.55 ? "black" : "white"}   \u00b7   CMYK-ish ${100 - Math.trunc(r / 2.55)},${100 - Math.trunc(g / 2.55)},${100 - Math.trunc(b / 2.55)}`,
  };
}

const UNIT_TABLES_MOCK: Record<string, Array<[string, number]>> = {
  Length: [["mm", 0.001], ["cm", 0.01], ["m", 1], ["km", 1000], ["inch", 0.0254], ["ft", 0.3048], ["yd", 0.9144], ["mile", 1609.344], ["nmi", 1852]],
  Weight: [["mg", 1e-6], ["g", 0.001], ["kg", 1], ["ton", 1000], ["oz", 0.028349523125], ["lb", 0.45359237], ["stone", 6.35029318]],
  Data: [["bit", 0.125], ["B", 1], ["KB", 1024], ["MB", 1048576], ["GB", 1073741824], ["TB", 1.099511627776e12], ["PB", 1.125899906842624e15]],
  Speed: [["m/s", 1], ["km/h", 1 / 3.6], ["mph", 0.44704], ["knot", 1852 / 3600], ["ft/s", 0.3048]],
  Time: [["ms", 0.001], ["s", 1], ["min", 60], ["h", 3600], ["day", 86400], ["week", 604800], ["year", 31557600]],
  Area: [["mm\u00b2", 1e-6], ["cm\u00b2", 1e-4], ["m\u00b2", 1], ["km\u00b2", 1e6], ["ft\u00b2", 0.09290304], ["acre", 4046.8564224], ["hectare", 10000]],
  Volume: [["ml", 0.001], ["l", 1], ["m\u00b3", 1000], ["cup", 0.2365882365], ["gal(US)", 3.785411784], ["pint", 0.473176473]],
};

function convertTemp(v: number, src: string, dst: string): number {
  const c = src === "\u00b0C" ? v : src === "\u00b0F" ? ((v - 32) * 5) / 9 : v - 273.15;
  return dst === "\u00b0C" ? c : dst === "\u00b0F" ? (c * 9) / 5 + 32 : c + 273.15;
}

const fmtG = (v: number, significant = 8): string => {
  if (v === 0) return "0";
  if (!Number.isFinite(v)) return v > 0 ? "inf" : "-inf";
  const exp = Math.floor(Math.log10(Math.abs(v)));
  if (exp < -4 || exp >= significant) {
    const [m, e] = v.toExponential(significant - 1).split("e");
    const expN = Number(e);
    return `${Number(m)}e${expN < 0 ? "-" : "+"}${String(Math.abs(expN)).padStart(2, "0")}`;
  }
  const fixed = Number(v.toPrecision(significant)).toString();
  return fixed;
};

// Compact safe evaluator mirroring the Rust one (no eval, no new Function).
function safeEval(expr: string): number {
  const source = expr.replace(/\^/g, "**").replace(/\u00d7/g, "*").replace(/\u00f7/g, "/").trim();
  if (!source || source.length > 500) throw new Error(source.length > 500 ? "expression too long" : "empty expression");
  const tokens: string[] = source.match(/(\d+\.?\d*(?:[eE][+-]?\d+)?|\.\d+|[A-Za-z_]+|\*\*|\/\/|[-+*/%(),])/g) ?? [];
  if (tokens.join("").replace(/\s/g, "") !== source.replace(/\s/g, "")) throw new Error("unsupported expression");
  let pos = 0;
  const peek = () => tokens[pos];
  const FUNC: Record<string, (...args: number[]) => number> = {
    sqrt: Math.sqrt, abs: Math.abs, round: (v, d = 0) => Number(v.toFixed(d)),
    sin: Math.sin, cos: Math.cos, tan: Math.tan, asin: Math.asin, acos: Math.acos, atan: Math.atan,
    log: (v, b) => (b === undefined ? Math.log(v) : Math.log(v) / Math.log(b)),
    log10: Math.log10, log2: Math.log2, exp: Math.exp, floor: Math.floor, ceil: Math.ceil,
    pow: (a, b) => Math.pow(a, b), degrees: (v) => (v * 180) / Math.PI, radians: (v) => (v * Math.PI) / 180,
    min: (...a) => Math.min(...a), max: (...a) => Math.max(...a), hypot: (...a) => Math.hypot(...a),
    factorial: (n) => { if (!Number.isInteger(n) || n < 0 || n > 3000) throw new Error("factorial: argument out of range (0..3000)"); if (n > 170) return Infinity; let out = 1; for (let k = 2; k <= n; k++) out *= k; return out; },
  };
  const NAME: Record<string, number> = { pi: Math.PI, e: Math.E, tau: Math.PI * 2, inf: Infinity };
  function add(): number {
    let left = mul();
    while (peek() === "+" || peek() === "-") {
      const op = tokens[pos++];
      const right = mul();
      left = op === "+" ? left + right : left - right;
    }
    return left;
  }
  function mul(): number {
    let left = unary();
    for (;;) {
      if (peek() === "*") { pos++; left *= unary(); }
      else if (peek() === "/") { pos++; const r = unary(); if (r === 0) throw new Error("division by zero"); left /= r; }
      else if (peek() === "//") { pos++; const r = unary(); if (r === 0) throw new Error("division by zero"); left = Math.floor(left / r); }
      else if (peek() === "%") { pos++; const r = unary(); if (r === 0) throw new Error("division by zero"); left = ((left % r) + r) % r; }
      else return left;
    }
  }
  function unary(): number {
    if (peek() === "+") { pos++; return unary(); }
    if (peek() === "-") { pos++; return -unary(); }
    return powExpr();
  }
  function powExpr(): number {
    const base = primary();
    if (peek() === "**") {
      pos++;
      const exp = unary();
      if (Math.abs(exp) > 1000 || Math.abs(base) > 1e12) throw new Error("exponent too large");
      return Math.pow(base, exp);
    }
    return base;
  }
  function primary(): number {
    const token = tokens[pos++];
    if (token === undefined) throw new Error("unsupported expression");
    if (/^[\d.]/.test(token)) return Number(token);
    if (token === "(") {
      const value = add();
      if (tokens[pos++] !== ")") throw new Error("missing closing parenthesis");
      return value;
    }
    if (peek() === "(") {
      pos++;
      const args: number[] = [];
      if (peek() !== ")") {
        for (;;) {
          args.push(add());
          if (tokens[pos++] === ")") break;
        }
      } else pos++;
      const fn = FUNC[token];
      if (!fn) throw new Error(`function not allowed: ${token}`);
      return fn(...args);
    }
    if (token in NAME) return NAME[token];
    throw new Error(`unknown name: ${token}`);
  }
  const value = add();
  if (pos !== tokens.length || Number.isNaN(value)) throw new Error("unsupported expression");
  return value;
}

const fmtThousand = (n: number): string =>
  n.toLocaleString("en-US", { maximumFractionDigits: 10 });

const WEEKDAYS_MOCK = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];

const mockTodo: Array<{ text: string; done: boolean; priority: string; created: string }> = [];
const mockNotes = { text: "" };
const mockBackupFiles = new Map<string, number>([
  ["ultimate_toolbox_settings.json", 2_400],
  ["ultimate_toolbox_tasks.json", 180],
  ["ultimate_toolbox_notes.txt", 320],
]);

async function mockStep4(command: string, args?: Record<string, unknown>): Promise<unknown> {
  switch (command) {
    case "color_convert": {
      const value = String(args?.value ?? "");
      if (args?.format === "hex") {
        const [r, g, b] = hexToRgb(value);
        return colorInfo(r, g, b);
      }
      if (args?.format === "rgb") {
        const parts = (value.match(/\d+/g) ?? []).slice(0, 3).map(Number);
        if (parts.length !== 3) throw new Error("bad rgb");
        return colorInfo(parts[0], parts[1], parts[2]);
      }
      const parts = (value.match(/[\d.]+/g) ?? []).slice(0, 3).map(Number);
      if (parts.length !== 3) throw new Error("bad hsl");
      const [r, g, b] = hslToRgb(parts[0], parts[1], parts[2]);
      return colorInfo(r, g, b);
    }
    case "palette_generate": {
      const [r, g, b] = hexToRgb(String(args?.base ?? ""));
      const [h, s, l] = rgbToHsl(r, g, b);
      const specs: Array<[number, number, number]> = [];
      const scheme = String(args?.scheme ?? "");
      if (scheme === "Complementary") specs.push([h, s, l], [h + 180, s, l], [h, s * 0.6, l * 1.2], [h + 180, s * 0.6, l * 0.8]);
      else if (scheme === "Analogous") specs.push([h - 60, s, l], [h - 30, s, l], [h, s, l], [h + 30, s, l], [h + 60, s, l]);
      else if (scheme === "Triadic") specs.push([h, s, l], [h + 120, s, l], [h + 240, s, l]);
      else if (scheme === "Tetradic") specs.push([h, s, l], [h + 90, s, l], [h + 180, s, l], [h + 270, s, l]);
      else if (scheme === "Monochromatic") [20, 35, 50, 65, 80].forEach((x) => specs.push([h, s, x]));
      else if (scheme === "Shades") [10, 25, 40, 55, 70, 85].forEach((x) => specs.push([h, s, x]));
      else throw new Error(`unknown scheme: ${scheme}`);
      return specs.map(([hh, ss, ll]) => {
        const [rr, gg, bb] = hslToRgb(hh, Math.max(0, Math.min(100, ss)), Math.max(0, Math.min(100, ll)));
        return rgbToHex(rr, gg, bb);
      });
    }
    case "qr_generate": {
      // A deterministic placeholder pattern for the browser preview only.
      const text = String(args?.text ?? "").trim() || " ";
      const box = Math.min(20, Math.max(1, Number(args?.boxSize ?? 8)));
      const modules = 25;
      const size = (modules + 4) * box;
      let seed = 0;
      for (const ch of text) seed = (seed * 31 + ch.charCodeAt(0)) >>> 0;
      const cells: boolean[] = [];
      for (let i = 0; i < modules * modules; i++) {
        seed = (seed * 1103515245 + 12345) >>> 0;
        cells.push((seed >>> 16) % 2 === 0);
      }
      // Finder squares so it looks like a QR.
      for (let my = 0; my < 7; my++) {
        for (let mx = 0; mx < 7; mx++) {
          for (const [oy, ox] of [[0, 0], [0, modules - 7], [modules - 7, 0]]) {
            const edge = my === 0 || my === 6 || mx === 0 || mx === 6;
            const center = my >= 2 && my <= 4 && mx >= 2 && mx <= 4;
            cells[(oy + my) * modules + ox + mx] = edge || center;
          }
        }
      }
      const canvas = document.createElement("canvas");
      canvas.width = size;
      canvas.height = size;
      const ctx = canvas.getContext("2d");
      if (!ctx) throw new Error("no canvas");
      ctx.fillStyle = "#ffffff";
      ctx.fillRect(0, 0, size, size);
      ctx.fillStyle = "#000000";
      for (let y = 0; y < modules; y++) {
        for (let x = 0; x < modules; x++) {
          if (cells[y * modules + x]) {
            ctx.fillRect((x + 2) * box, (y + 2) * box, box, box);
          }
        }
      }
      const png = canvas.toDataURL("image/png").split(",")[1];
      return { base64_png: png, width: size, height: size };
    }
    case "save_qr_png": {
      const stamp = new Date().toISOString().replace(/[-:T]/g, "").slice(0, 15);
      return `/data/exports/qr_${stamp}.png`;
    }
    case "image_process": {
      const path = String(args?.path ?? "");
      if (!path.trim()) throw new Error("not a file: ");
      const op = String(args?.op ?? "");
      return `✓ ${op}\n source : ${path}\n output : ${path.replace(/\.(\w+)$/, "")}_${op.split(" ")[0].toLowerCase()}.${String(args?.format ?? "PNG").toLowerCase().replace("jpeg", "jpg")}\n size   : (desktop only — the real app processes the image)`;
    }
    case "calc_eval":
      return fmtThousand(safeEval(String(args?.expr ?? "")));
    case "units_convert": {
      const category = String(args?.category ?? "");
      const value = Number(args?.value ?? 0);
      const from = String(args?.from ?? "");
      const to = String(args?.to ?? "");
      if (category === "Temperature") {
        const res = convertTemp(value, from, to);
        const lines = [` ${value} ${from}  =  ${res.toFixed(4)} ${to}`, ""];
        for (const unit of ["\u00b0C", "\u00b0F", "K"]) {
          lines.push(`   ${convertTemp(value, from, unit).toFixed(4).padStart(12)} ${unit}`);
        }
        return lines.join("\n");
      }
      const table = UNIT_TABLES_MOCK[category];
      if (!table) throw new Error(`unknown category: ${category}`);
      const fromFactor = table.find(([u]) => u === from)?.[1];
      const toFactor = table.find(([u]) => u === to)?.[1];
      if (fromFactor === undefined || toFactor === undefined) throw new Error("unknown unit");
      const base = value * fromFactor;
      const lines = [` ${value} ${from}  =  ${fmtG(base / toFactor)} ${to}`, ""];
      for (const [unit, factor] of table) {
        lines.push(`   ${fmtG(base / factor).padStart(18)} ${unit}`);
      }
      return lines.join("\n");
    }
    case "date_diff": {
      const parse = (v: string) => {
        const match = /(\d{4})-(\d{2})-(\d{2})/.exec(String(v ?? ""));
        if (!match) throw new Error(`invalid date: ${v}`);
        const d = new Date(Date.UTC(Number(match[1]), Number(match[2]) - 1, Number(match[3])));
        if (Number.isNaN(d.getTime())) throw new Error(`invalid date: ${v}`);
        return d;
      };
      let a = parse(String(args?.d1 ?? ""));
      let b = parse(String(args?.d2 ?? ""));
      if (a > b) [a, b] = [b, a];
      const msDay = 86_400_000;
      const days = Math.round((b.getTime() - a.getTime()) / msDay);
      let years = b.getUTCFullYear() - a.getUTCFullYear();
      if (b.getUTCMonth() * 100 + b.getUTCDate() < a.getUTCMonth() * 100 + a.getUTCDate()) years--;
      let months = (b.getUTCFullYear() - a.getUTCFullYear()) * 12 + b.getUTCMonth() - a.getUTCMonth();
      if (b.getUTCDate() < a.getUTCDate()) months--;
      const today = new Date();
      const birthday = new Date(today.getFullYear(), a.getUTCMonth(), a.getUTCDate());
      if (birthday < today) birthday.setFullYear(today.getFullYear() + 1);
      const nbDays = Math.round((birthday.getTime() - today.getTime()) / msDay);
      const weekday = (d: Date) => WEEKDAYS_MOCK[(d.getUTCDay() + 6) % 7];
      const isoWeek = (() => {
        const target = new Date(b);
        target.setUTCDate(target.getUTCDate() + 4 - (target.getUTCDay() || 7));
        const yearStart = new Date(Date.UTC(target.getUTCFullYear(), 0, 1));
        return Math.ceil(((target.getTime() - yearStart.getTime()) / msDay + 1) / 7);
      })();
      return [
        ` days     : ${fmtThousand(days)}`,
        ` weeks    : ${fmtThousand(Math.floor(days / 7))} (${days % 7} days)`,
        ` months   : ${fmtThousand(months)}`,
        ` years    : ${years}`,
        ` hours    : ${fmtThousand(days * 24)}`,
        ` minutes  : ${fmtThousand(days * 1440)}`,
        "",
        ` age today       : ${years} years`,
        ` next birthday   : ${nbDays} days (from today)`,
        ` weekday of d1   : ${weekday(a)}`,
        ` weekday of d2   : ${weekday(b)}`,
        ` ISO week d2     : ${isoWeek}`,
      ].join("\n");
    }
    case "timestamp_convert": {
      let v = Number(args?.value ?? 0);
      if (v > 1e11) v /= 1000;
      const date = new Date(v * 1000);
      const local = date.toLocaleString("sv-SE", { year: "numeric", month: "2-digit", day: "2-digit", hour: "2-digit", minute: "2-digit", second: "2-digit" }).replace(" ", "T");
      const utc = date.toISOString().slice(0, 19);
      const ago = Math.abs(Math.floor(Date.now() / 1000 - v));
      const human = `${Math.floor(ago / 86400)}d ${Math.floor((ago % 86400) / 3600)}h ${Math.floor((ago % 3600) / 60)}m ${ago % 60}s`;
      return [
        ` local : ${local.replace("T", " ")}`,
        ` UTC   : ${utc}`,
        ` ISO   : ${local}`,
        ` RFC   : ${date.toUTCString().replace("GMT", "")}`,
        ` ago   : ${human}`,
      ].join("\n");
    }
    case "todo_list":
      return mockTodo;
    case "todo_add": {
      const text = String(args?.text ?? "").trim();
      const priority = String(args?.priority ?? "normal");
      if (!text) throw new Error("empty task");
      if (!["low", "normal", "high"].includes(priority)) throw new Error(`unknown priority: ${priority}`);
      mockTodo.push({ text, done: false, priority, created: new Date().toISOString().slice(0, 19) });
      return mockTodo;
    }
    case "todo_toggle": {
      const task = mockTodo[Number(args?.index)];
      if (!task) throw new Error("no such task");
      task.done = !task.done;
      return mockTodo;
    }
    case "todo_remove": {
      const index = Number(args?.index);
      if (index >= mockTodo.length) throw new Error("no such task");
      mockTodo.splice(index, 1);
      return mockTodo;
    }
    case "todo_clear_done":
      return mockTodo.filter((task) => !task.done).map((task, _i, all) => {
        mockTodo.length = 0;
        mockTodo.push(...all);
        return task;
      });
    case "notes_get":
      return mockNotes.text;
    case "notes_save": {
      mockNotes.text = String(args?.text ?? "").replace(/\n+$/, "");
      mockBackupFiles.set("ultimate_toolbox_notes.txt", mockNotes.text.length || 1);
      return `✓ Save ${new Date().toTimeString().slice(0, 8)}`;
    }
    case "read_text_file": {
      const path = String(args?.path ?? "");
      if (path.includes("notes")) return mockNotes.text;
      throw new Error(`not a file: ${path}`);
    }
    case "backup_export": {
      const stamp = new Date().toISOString().replace(/[-:T]/g, "").slice(0, 15);
      const name = `toolbox_backup_${stamp}.json`;
      mockBackupFiles.set(name, 1_800);
      return `✓ exported → /data/backups/${name}\n1.8 KB\nAPI keys are not included in backups.`;
    }
    case "backup_import": {
      const path = String(args?.path ?? "");
      if (!path.trim() || !path.includes(".json")) throw new Error("bad backup file");
      return `✓ imported from ${path}\nRestart the app to apply everything.`;
    }
    case "backup_files":
      return [...mockBackupFiles.entries()].map(([name, size]) => ({
        name,
        exists: true,
        size,
      }));
    default:
      return undefined;
  }
}


// ─── Step 5 commands (simulated; the desktop build does real network calls) ──

const FX_RATES_MOCK: Record<string, number> = {
  USD: 1.0, EUR: 0.92, GBP: 0.79, TRY: 34.5, SAR: 3.75, AED: 3.67, EGP: 48.0, JPY: 149.3, CNY: 7.24,
};

const LANGS_PAIRS: Array<[string, string]> = [
  ["en", "English"], ["ar", "العربية"], ["zh", "中文"], ["hi", "हिन्दी"],
  ["es", "Español"], ["fr", "Français"], ["bn", "বাংলা"], ["pt", "Português"],
  ["ru", "Русский"], ["ur", "اردو"],
];
const LANG_NAMES_MOCK: Record<string, string> = Object.fromEntries(LANGS_PAIRS);

const STEP5_COMMANDS = new Set([
  "ports_scan", "ports_stop", "http_send", "weather_fetch", "currency_fetch",
  "translate_fetch", "geoip_fetch", "github_fetch", "crypto_fetch", "news_fetch",
  "shorten_fetch", "fun_fetch", "ai_ask", "ai_new_chat", "dictionary_fetch",
  "countries_fetch", "holidays_fetch", "wiki_fetch", "books_fetch", "iss_fetch",
]);

let step5Seed = 12345;
const step5Rand = () => {
  step5Seed = (step5Seed * 1103515245 + 12345) >>> 0;
  return step5Seed;
};

async function mockStep5(command: string, args?: Record<string, unknown>): Promise<unknown> {
  if (!STEP5_COMMANDS.has(command)) return undefined;
  const note = "\n\n(simulated in the browser preview — the desktop build calls the live API)";
  await new Promise((resolve) => setTimeout(resolve, 120));
  switch (command) {
    case "ports_scan": {
      const host = String(args?.host ?? "").trim();
      if (!host) throw new Error("host required");
      const range = String(args?.range ?? "").trim();
      const [loRaw, hiRaw] = range.split("-");
      const lo = Math.max(1, Math.min(65535, Number(loRaw) || 0));
      const hi = Math.max(1, Math.min(65535, Number(hiRaw) || lo));
      if (lo > hi) throw new Error("invalid range");
      const total = hi - lo + 1;
      if (total > 20000) throw new Error("range too wide (max 20000 ports)");
      const common: Record<number, string> = { 22: "ssh", 80: "http", 443: "https", 3306: "mysql", 5432: "postgres", 8080: "http-alt" };
      const found: string[] = [];
      for (let port = lo; port <= hi; port++) {
        if (step5Rand() % 97 === 0) {
          found.push(`  ${String(port).padStart(6)}  OPEN   ${common[port] ?? ""}`);
        }
      }
      return (found.length ? found.join("\n") : "no open ports found") + `\n\n✓ scanned ${total} ports in parallel` + note;
    }
    case "ports_stop":
      return null;
    case "http_send": {
      const url = String(args?.url ?? "").trim();
      if (!url) throw new Error("URL required");
      if (!/^https?:\/\//.test(url)) throw new Error("only http:// and https:// URLs are allowed");
      return `HTTP 200\nContent-Type: application/json\nServer: gunicorn\n\n{\n  "simulated": true,\n  "url": "${url}"\n}` + note;
    }
    case "weather_fetch": {
      const city = String(args?.city ?? "Istanbul");
      return [
        ` 📍 ${city}, Türkiye  (Open-Meteo — no API key needed)`,
        " 🌡  12.5°C  (feels 10.9°C)",
        " 📝 Overcast",
        " 💧 humidity 71%   ·  press 1013.2 hPa",
        " 💨 18.4 km/h",
        "",
        " forecast:",
        "   2026-12-15   9.1°…14.3°C   Overcast",
        "   2026-12-16   8.2°…13.0°C   Light rain",
        "",
        " 💡 Add OpenWeather key in Settings for more details." + note,
      ].join("\n");
    }
    case "currency_fetch": {
      const amount = Number(args?.amount ?? 0);
      const from = String(args?.from ?? "USD").toUpperCase();
      const to = String(args?.to ?? "TRY").toUpperCase();
      const rate = FX_RATES_MOCK[to];
      if (rate === undefined) throw new Error(`unknown currency: ${to}`);
      const lines = [
        ` ${amount.toLocaleString("en-US", { minimumFractionDigits: 2 })} ${from}  =  ${(amount * rate).toLocaleString("en-US", { minimumFractionDigits: 2 })} ${to}`,
        ` rate: 1 ${from} = ${rate} ${to}`,
        " updated: Fri, 01 Jan 2026 00:00:00 +0000",
        "",
        " popular:",
      ];
      for (const [cur, r] of Object.entries(FX_RATES_MOCK)) {
        lines.push(`   ${amount.toFixed(2)} ${from} → ${(amount * r).toFixed(2).padStart(14)} ${cur}`);
      }
      return lines.join("\n") + note;
    }
    case "translate_fetch": {
      const text = String(args?.text ?? "").trim();
      if (!text) throw new Error("empty text");
      const dst = String(args?.dst ?? "ar");
      const word = text.split(/\s+/)[0];
      return `${LANG_NAMES_MOCK[dst] ?? dst}: «${word}» (simulated translation)\n\n— alternatives —\n· alt one\n· alt two\n· alt three` + note;
    }
    case "geoip_fetch": {
      const ip = String(args?.ip ?? "").trim() || "203.0.113.7";
      return [
        ` ip            : ${ip}`,
        " city          : Istanbul",
        " region        : Istanbul",
        " country       : TR",
        " country_name  : Türkiye",
        " org           : TTNet",
        " timezone      : Europe/Istanbul",
        " postal        : 34000" + note,
      ].join("\n");
    }
    case "github_fetch": {
      const q = String(args?.query ?? "").trim();
      if (!q) throw new Error("user / repo required");
      if (q.includes("/")) {
        return [
          ` 📦 ${q}`,
          " A simulated repository description.",
          " ⭐ 1,234   🍴 56   👁 1,234   🐛 7",
          " language : Rust",
          " license  : MIT",
          " created  : 2024-01-01   updated: 2026-01-01",
          " size     : 1.2 MB",
          ` url      : https://github.com/${q}` + note,
        ].join("\n");
      }
      return [
        ` 👤 ${q}  (@${q})`,
        " A simulated developer bio.",
        " 📍 -   🏢 -",
        " repos 12   followers 9,876   following 42",
        " joined 2020-01-01",
        "",
        " recent repos:",
        "   ⭐123    tooling                        Rust          2026-01-01" + note,
      ].join("\n");
    }
    case "crypto_fetch": {
      const rows = [
        ["bitcoin", 95000.1234, 1.2, 1880000000000],
        ["ethereum", 3300.0, -2.5, 400000000000],
        ["solana", 140.55, 5.1, 66000000000],
        ["cardano", 0.45, -0.8, 16000000000],
      ];
      const lines = [
        "COIN                      PRICE      24H                MCAP",
        "-".repeat(60),
        ...rows.map(([name, price, ch, cap]) =>
          `${String(name).padEnd(16)}${Number(price).toLocaleString("en-US", { minimumFractionDigits: 4 }).padStart(16)}${Number(ch).toFixed(2).padStart(9)}%${Number(cap).toLocaleString("en-US").padStart(18)}`),
        "",
        " source: CoinGecko (no key required)" + note,
      ];
      return lines.join("\n");
    }
    case "news_fetch": {
      const topic = String(args?.topic ?? "technology");
      return [
        " Hacker News — top stories (3)   (no API key needed)",
        "",
        ` ■ A simulated ${topic} story`,
        "   ▲900  ·  alice  ·  2026-12-15 09:00",
        "   https://news.ycombinator.com/item?id=1",
        "",
        ` ■ Another ${topic} story`,
        "   ▲100  ·  bob  ·  2026-12-15 08:30",
        "   https://news.ycombinator.com/item?id=2",
        "",
        " 💡 For country/topic headlines add a NewsAPI key in Settings." + note,
      ].join("\n");
    }
    case "shorten_fetch": {
      let u = String(args?.url ?? "").trim();
      if (!u) throw new Error("URL required");
      if (!u.startsWith("http")) u = "https://" + u;
      if (!/^https?:\/\//.test(u)) throw new Error("only http:// and https:// URLs are allowed");
      return ` short : https://is.gd/abc123\n long  : ${u}` + note;
    }
    case "fun_fetch": {
      const kind = String(args?.kind ?? "joke");
      switch (kind) {
        case "joke":
          return " 😄 Why do programmers prefer dark mode?\n\n    → Because light attracts bugs." + note;
        case "advice":
          return " 💡 Simulated advice: measure twice, cut once." + note;
        case "catfact":
          return " 🐱 A simulated cat fact: cats sleep 70% of their lives." + note;
        case "activity":
          return " 🎯 Simulated activity: learn something new\n    type: education  ·  participants: 1" + note;
        case "trivia": {
          const opts = ["4", "5", "6", "7"].map((v) => ({ v, k: step5Rand() }));
          opts.sort((a, b) => (a.k % 7) - (b.k % 7));
          return [
            " ❓ What is 2+2?",
            "    (General Knowledge · easy)",
            "",
            ...opts.map((o, i) => `   ${"ABCD"[i]}) ${o.v}`),
            "",
            " ✔ answer: 4" + note,
          ].join("\n");
        }
        case "fact":
          return " 🧠 A simulated useless fact: banan flugor…" + note;
        case "dog":
          return " 🐶 https://images.dog.ceo/simulated.jpg" + note;
        default:
          throw new Error(`unknown kind: ${kind}`);
      }
    }
    case "ai_ask": {
      const key = "present (mock)";
      if (!key) throw new Error("no key");
      const prompt = String(args?.prompt ?? "").trim();
      if (!prompt) throw new Error("empty prompt");
      return `Simulated answer to: «${prompt}»\n\n${"─".repeat(30)}\n[1 turn(s) in memory]` + note;
    }
    case "ai_new_chat":
      return null;
    case "dictionary_fetch": {
      const word = String(args?.word ?? "").trim();
      if (!word) throw new Error("empty word");
      return [
        ` 📖 ${word}   /sɪˈmjuːleɪtɪd/`,
        "",
        "  ▸ noun",
        "    1. A simulated definition for the browser preview.",
        '       "An example sentence."',
        "    ≈ fake, mock, preview",
        "",
        "  ▸ adjective",
        "    1. Produced for demonstration purposes." + note,
      ].join("\n");
    }
    case "countries_fetch": {
      const name = String(args?.name ?? "").trim();
      if (!name) throw new Error("empty country");
      return [
        " 🇹🇷 Turkey  —  Republic of Türkiye",
        "   capital    : Ankara",
        "   region     : Asia / Western Asia",
        "   population : 85,000,000",
        "   area       : 783,562 km²",
        "   languages  : Turkish",
        "   currencies : Turkish lira (TRY)",
        "   timezones  : UTC+03:00" + note,
      ].join("\n");
    }
    case "holidays_fetch": {
      const cc = String(args?.cc ?? "TR").toUpperCase();
      const year = String(args?.year ?? new Date().getFullYear());
      if (!/^[A-Z]{2}$/.test(cc)) throw new Error("bad country code");
      return [
        ` 🎉 ${cc} ${year}`,
        "",
        `  ${year}-01-01   New Year's Day                       Yılbaşı`,
        `  ${year}-04-23   National Sovereignty and Children's Day   Ulusal Egemenlik ve Çocuk Bayramı` + note,
      ].join("\n");
    }
    case "wiki_fetch": {
      const topic = String(args?.topic ?? "");
      if (!topic.trim()) throw new Error("empty topic");
      return [
        ` 📚 ${topic}`,
        " simulated summary subject",
        "",
        `This is a simulated Wikipedia summary for «${topic}» — the desktop build fetches the live REST page summary.`,
        "",
        ` https://en.wikipedia.org/wiki/${encodeURIComponent(topic.replace(/ /g, "_"))}` + note,
      ].join("\n");
    }
    case "books_fetch": {
      const q = String(args?.query ?? "").trim();
      if (!q) throw new Error("empty query");
      return [
        " 43,812 results (Open Library)",
        "",
        ` ■ A simulated book about «${q}»  (2001)`,
        "   A. Author  ·  12 editions",
        "   https://openlibrary.org/works/OL000001W" + note,
      ].join("\n");
    }
    case "iss_fetch": {
      return [
        " 🛰 International Space Station",
        "",
        "   latitude   : 41.2000°",
        "   longitude  : 29.1000°",
        "   altitude   : 420.5 km",
        "   velocity   : 27,580 km/h",
        "   visibility : daylight",
        "   time       : 2026-12-15 12:00:00",
        "",
        "   map: https://www.openstreetmap.org/?mlat=41.2000&mlon=29.1000#map=4/41.20/29.10" + note,
      ].join("\n");
    }
    default:
      return undefined;
  }
}


// ─── Step 6 commands (simulated) ─────────────────────────────────────────────

const STEP6_COMMANDS = new Set([
  "polybuild_script", "polybuild_langs", "polybuild_detect", "polybuild_start",
  "polybuild_poll", "polybuild_stop", "polybuild_history", "polybuild_history_clear",
  "llm_gguf_info", "llm_ready", "llm_send", "llm_poll", "llm_stop", "llm_new_chat",
  "llm_agent_step",
]);

let pbLines: string[] = [];
let pbDone = true;
let llmText = "";
let llmDone = true;

async function mockStep6(command: string, args?: Record<string, unknown>): Promise<unknown> {
  if (!STEP6_COMMANDS.has(command)) return undefined;
  const note = "\n(simulated in the browser preview — the desktop build runs the real engine)";
  await new Promise((resolve) => setTimeout(resolve, 100));
  switch (command) {
    case "polybuild_script":
      return "/usr/local/share/polybuild.py";
    case "polybuild_langs":
      return {
        langs: ["auto", "python", "java", "javascript", "typescript", "c", "cpp",
          "csharp", "go", "rust", "kotlin", "dart", "ruby", "php"],
        backends: {
          python: ["pyinstaller", "nuitka", "cx_freeze"], java: ["jpackage", "gradle", "maven"],
          javascript: ["pkg", "nexe", "electron-builder"], typescript: ["pkg", "electron-builder"],
          c: ["gcc", "clang"], cpp: ["g++", "clang++", "cmake"], csharp: ["dotnet"],
          go: ["go"], rust: ["cargo"], kotlin: ["gradle"], dart: ["flutter", "dart"],
          ruby: ["ocra"], php: ["box"], auto: ["auto"],
        },
      };
    case "polybuild_detect": {
      const path = String(args?.path ?? "").trim().toLowerCase();
      if (path.endsWith(".rs") || path.includes("cargo.toml")) return "rust";
      if (path.endsWith(".py") || path.includes("pyproject.toml")) return "python";
      if (path.endsWith(".ts") || path.includes("tsconfig.json")) return "typescript";
      if (path.endsWith(".js") || path.includes("package.json")) return "javascript";
      if (path.endsWith(".go")) return "go";
      return "auto";
    }
    case "polybuild_start": {
      const project = String(args?.project ?? "");
      if (!project.trim()) throw new Error("select a project folder/file");
      pbLines = [`$ python polybuild.py ${project} --lang ${args?.lang}`, "",
        "info: resolving backend", "warning: cache is stale",
        "ERROR: compiler missing (simulated)", "Build completed successfully",
        "⏱ 1.2 s  ·  exit 0"];
      pbDone = false;
      setTimeout(() => { pbDone = true; }, 700);
      return null;
    }
    case "polybuild_poll": {
      const text = pbLines.join("\n");
      pbLines = [];
      return { text, running: !pbDone };
    }
    case "polybuild_stop":
      pbDone = true;
      return null;
    case "polybuild_history":
      return "no builds yet";
    case "polybuild_history_clear":
      return "no builds yet";
    case "llm_gguf_info": {
      const size = 4_800_000_000;
      return {
        name: "SimulatedModel", arch: "llama", quant: "Q4_K_M", ctx: 32768,
        layers: 32, embed: 4096, vocab: 32000, size_label: "8B",
        file_size: size, experts: 0, experts_used: 0, kv_width: 512,
        tensor_bytes: size, expert_bytes: 0, moe: false,
        resident: Math.round(size * 1.12) + 2 * 32 * 32768 * 512 * 2,
        full: Math.round(size * 1.12) + 2 * 32 * 32768 * 512 * 2,
        tok_lo: 8.3, tok_hi: 20.0,
      };
    }
    case "llm_ready":
      return "ready";
    case "llm_send": {
      const prompt = String(args?.prompt ?? "");
      if (!prompt.trim()) throw new Error("empty prompt");
      llmText = "";
      llmDone = false;
      const words = `Simulated answer to «${prompt}»: GGUF headers are read without loading the model, and chat streams over the llama.cpp HTTP API.`.split(" ");
      let i = 0;
      const timer = setInterval(() => {
        if (i < words.length) {
          llmText += words[i] + " ";
          i++;
        } else {
          llmText += `\n✓ ${words.length} tokens`;
          llmDone = true;
          clearInterval(timer);
        }
      }, 120);
      return null;
    }
    case "llm_poll": {
      const text = llmText;
      llmText = "";
      return { text, done: llmDone };
    }
    case "llm_stop":
      llmDone = true;
      return null;
    case "llm_new_chat":
      return null;
    case "llm_agent_step": {
      const task = String(args?.task ?? "");
      if (!task.trim() && args?.task !== "(continue)") throw new Error("empty task");
      return {
        text: `<tool_call>{"name": "web_search", "arguments": {"query": "${task}"}}</tool_call>`,
        tool: "web_search",
        result: "1. simulated result\n   https://example.com\n   snippet" + note,
      };
    }
    default:
      return undefined;
  }
}


// ─── Step 7 commands (simulated) ─────────────────────────────────────────────

const PLUGIN_FACTS: Record<string, string> = {
  OS: "browser-preview", Arch: "wasm", Family: "unix", CPUs: "8",
  RAM: "16.0 GB", Host: "localhost", User: "preview", CPU: "Preview CPU",
};

function mockExpand(text: string, fields: Record<string, string>): string {
  let out = text;
  for (const [key, value] of Object.entries({ ...fields, ...PLUGIN_FACTS })) {
    out = out.split(`{${key}}`).join(value);
  }
  return out;
}

const PLUGIN_MANIFESTS = [
  {
    tid: "hello_world", title: "Hello Plugin", section: "Plugins", icon: "👋",
    keywords: "hello demo greeting sample", version: "1.0",
    content: [
      { type: "card", title: "Hello from the plugin system", blocks: [
        { type: "field", label: "Your name", placeholder: "…" },
        { type: "buttons", buttons: [
          { label: "Greet", action: "toast:Hello, {Your name}! 👋" },
          { label: "Copy greeting", action: "copy:Hello, {Your name}! 👋" },
          { label: "Open Calculator", action: "open:calc" },
        ] },
        { type: "text", value: "Write your name, then press Greet — a plugin is just a manifest 🙂" },
      ] },
    ],
  },
  {
    tid: "system_benchmark", title: "System Benchmark", section: "Plugins", icon: "⚡",
    keywords: "benchmark cpu memory speed sample", version: "1.0",
    content: [
      { type: "card", title: "Machine report", blocks: [
        { type: "buttons", buttons: [
          { label: "Copy report", action: "copy:{OS} · {CPUs} cores · {RAM} RAM" },
        ] },
        { type: "text", value: "OS: {OS}\nArch: {Arch}\nCPUs: {CPUs}\nMemory: {RAM}\nHostname: {Host}" },
      ] },
    ],
  },
];

function mockStep7(command: string, args?: Record<string, unknown>): unknown {
  switch (command) {
    case "plugins_list":
      return { manifests: PLUGIN_MANIFESTS, errors: [] };
    case "plugin_expand": {
      const text = String(args?.text ?? "");
      const fields = (args?.fields ?? {}) as Record<string, string>;
      return mockExpand(text, fields);
    }
    default:
      return undefined;
  }
}

export async function mockInvoke<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  const settings = load();
  switch (command) {
    case "list_tools": {
      // Built-ins plus the two simulated plugin tools (step 7).
      const plugins = PLUGIN_MANIFESTS.map((m) => ({
        id: m.tid, title: m.title, section: m.section, icon: m.icon,
        keywords: `${m.keywords} ${m.title}`, plugin: true,
      }));
      return [...(data.tools as ToolInfo[]), ...plugins] as T;
    }
    case "get_settings":
      return settings as T;
    case "update_settings": {
      const patch = (args?.patch ?? {}) as Partial<Settings>;
      for (const [key, value] of Object.entries(patch)) {
        if (value === undefined) continue;
        (settings as Record<string, unknown>)[key] = value;
      }
      save(sanitize(settings));
      return settings as T;
    }
    case "toggle_favorite": {
      const id = String(args?.toolId);
      settings.favorites = settings.favorites.includes(id)
        ? settings.favorites.filter((f) => f !== id)
        : [...settings.favorites, id];
      save(settings);
      return settings as T;
    }
    case "open_tool": {
      const id = String(args?.toolId);
      settings.recent = [id, ...settings.recent.filter((r) => r !== id)].slice(0, 8);
      save(settings);
      return settings as T;
    }
    case "system_snapshot": {
      const wave = Math.sin(Date.now() / 4000);
      const memTotal = 8 * 1024 ** 3;
      return {
        cpu_usage: Math.round((18 + 12 * wave) * 10) / 10,
        cores: 8,
        cpu_name: "Simulated CPU (browser preview)",
        mem_used: Math.round(memTotal * (0.41 + 0.03 * wave)),
        mem_total: memTotal,
        swap_used: 0,
        swap_total: 2 * 1024 ** 3,
        uptime_secs: 3600 * 7 + 42 * 60,
        os_name: "Browser preview",
        os_version: "",
        kernel: "",
        arch: navigator.platform,
        data_total: 500 * 1024 ** 3,
        data_free: 320 * 1024 ** 3,
      } as SystemSnapshot as T;
    }
    case "app_info":
      return {
        name: "Ultimate Toolbox",
        version: "1.0.0",
        data_dir: "(browser preview: localStorage)",
        portable: false,
      } as AppInfo as T;
    default: {
      const simulated = await mockStep2(command, args);
      if (simulated !== undefined) return simulated as T;
      const step3 = await mockStep3(command, args);
      if (step3 !== undefined) return step3 as T;
      const step4 = await mockStep4(command, args);
      if (step4 !== undefined) return step4 as T;
      const step5 = await mockStep5(command, args);
      if (step5 !== undefined) return step5 as T;
      const step6 = await mockStep6(command, args);
      if (step6 !== undefined) return step6 as T;
      const step7 = mockStep7(command, args);
      if (step7 !== undefined) return step7 as T;
      throw new Error(`Unknown command: ${command}`);
    }
  }
}
