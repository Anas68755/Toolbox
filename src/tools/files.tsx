import { useEffect, useState } from "preact/hooks";
import { call } from "../bridge";
import {
  Button,
  Card,
  Checkbox,
  Field,
  PathField,
  ResultBox,
  Select,
  bytes,
  confirmBox,
  runTool,
  toast,
} from "../components/ui";
import { t } from "../i18n";
import type { DupeScan } from "../types";

/** File Organizer: sort a folder by category, with dry run and USB drives. */
export function Organizer() {
  const [folder, setFolder] = useState("");
  const [dry, setDry] = useState(true);
  const [out, setOut] = useState("");
  const [drives, setDrives] = useState("");
  const [busy, setBusy] = useState(false);

  const loadDrives = () => runTool(() => call<string>("removable_drives"), setDrives, setBusy);
  useEffect(() => {
    loadDrives();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const run = () =>
    runTool(
      () => call<string>("organize", { folder, dryRun: dry }),
      setOut,
      setBusy,
    );

  return (
    <div class="tool-page">
      <Card title={`🗂️ ${t("File Organizer")}`}>
        <Field label="folder">
          <PathField value={folder} onChange={setFolder} kind="folder" />
        </Field>
        <Checkbox checked={dry} onChange={setDry} label="Dry run (preview only)" />
        <ResultBox text={out} />
        <div class="row">
          <Button onClick={run} disabled={busy || !folder.trim()}>
            ▶ {t("Run")}
          </Button>
        </div>
      </Card>
      <Card title="🔌 USB / Removable drives">
        <ResultBox text={drives} />
        <div class="row">
          <Button onClick={loadDrives} disabled={busy}>
            {t("Refresh")}
          </Button>
        </div>
      </Card>
    </div>
  );
}

/** Duplicate Finder: 3-stage scan, keep-first delete. */
export function Dupes() {
  const [folder, setFolder] = useState("");
  const [scan, setScan] = useState<DupeScan | null>(null);
  const [busy, setBusy] = useState(false);

  const find = () =>
    runTool(() => call<DupeScan>("find_dupes", { folder }), setScan, setBusy);
  const remove = () => {
    const groups = scan?.duplicate_groups ?? [];
    const victims = groups.reduce((sum, group) => sum + group.length - 1, 0);
    if (groups.length === 0) {
      toast("run the scan first", "error");
      return;
    }
    if (!confirmBox(`${t("Delete duplicates?")}\n${victims} file(s) · ${bytes(scan?.wasted ?? 0)}`)) {
      return;
    }
    runTool(
      () => call<{ deleted: number; freed: number }>("delete_dupes", { groups }),
      (result) => {
        toast(`deleted ${result.deleted} file(s)`);
        find();
      },
      setBusy,
    );
  };

  let text = "";
  if (scan) {
    const lines = [
      `scanned groups: ${scan.scanned_groups}  ·  duplicate groups: ${scan.duplicate_groups.length}`,
      `reclaimable: ${bytes(scan.wasted)}`,
      "",
      "ℹ the FIRST path in each group is the one kept by “Delete”",
      "",
    ];
    for (const group of scan.duplicate_groups.slice(0, 200)) {
      lines.push(`■ ${group[0].split("/").pop()}  (${group.length} copies)`);
      for (const path of group) lines.push(`    ${path}`);
      lines.push("");
    }
    text = lines.join("\n");
  }

  return (
    <div class="tool-page">
      <Card title={`👯 ${t("Duplicate Finder")}`}>
        <div class="muted">🧬 3 stages: size → 8KB prefix → full hash</div>
        <Field label="folder">
          <PathField value={folder} onChange={setFolder} kind="folder" />
        </Field>
        <ResultBox text={text} />
        <div class="row">
          <Button onClick={find} disabled={busy || !folder.trim()}>
            🔍 {t("Run")}
          </Button>
          <Button kind="danger" onClick={remove} disabled={busy}>
            🗑 {t("Delete")}
          </Button>
        </div>
      </Card>
    </div>
  );
}

/** Bulk Rename: replace / case / prefix / suffix with a preview. */
export function Rename() {
  const [folder, setFolder] = useState("");
  const [find, setFind] = useState("");
  const [replace, setReplace] = useState("");
  const [prefix, setPrefix] = useState("");
  const [suffix, setSuffix] = useState("");
  const [mode, setMode] = useState("keep");
  const [regex, setRegex] = useState(false);
  const [dry, setDry] = useState(true);
  const [out, setOut] = useState("");
  const [busy, setBusy] = useState(false);

  const run = () =>
    runTool(
      () =>
        call<string>("bulk_rename", {
          folder,
          find,
          replace,
          prefix,
          suffix,
          case: mode,
          useRegex: regex,
          dryRun: dry,
        }),
      setOut,
      setBusy,
    );

  return (
    <div class="tool-page">
      <Card title={`✏️ ${t("Bulk Rename")}`}>
        <Field label="folder">
          <PathField value={folder} onChange={setFolder} kind="folder" />
        </Field>
        <div class="two-column">
          <Field label="find">
            <input type="text" value={find} onInput={(event) => setFind(event.currentTarget.value)} />
          </Field>
          <Field label="replace">
            <input type="text" value={replace} onInput={(event) => setReplace(event.currentTarget.value)} />
          </Field>
          <Field label="prefix">
            <input type="text" value={prefix} onInput={(event) => setPrefix(event.currentTarget.value)} />
          </Field>
          <Field label="suffix">
            <input type="text" value={suffix} onInput={(event) => setSuffix(event.currentTarget.value)} />
          </Field>
        </div>
        <Field label="case">
          <Select
            value={mode}
            onChange={setMode}
            options={[
              { value: "keep", label: "keep" },
              { value: "lower", label: "lower" },
              { value: "UPPER", label: "UPPER" },
              { value: "Title", label: "Title" },
            ]}
          />
        </Field>
        <Checkbox checked={regex} onChange={setRegex} label="find is regex" />
        <Checkbox checked={dry} onChange={setDry} label="Dry run (preview only)" />
        <ResultBox text={out} />
        <div class="row">
          <Button onClick={run} disabled={busy || !folder.trim()}>
            ▶ {t("Run")}
          </Button>
        </div>
      </Card>
    </div>
  );
}

/** Split & Merge. */
export function SplitMerge() {
  const [src, setSrc] = useState("");
  const [chunk, setChunk] = useState("10");
  const [splitOut, setSplitOut] = useState("");
  const [first, setFirst] = useState("");
  const [mergeOut, setMergeOut] = useState("");
  const [busy, setBusy] = useState(false);

  const split = () =>
    runTool(
      () => call<string>("split_file", { path: src, chunkMb: Number(chunk) || 0 }),
      setSplitOut,
      setBusy,
    );
  const merge = () =>
    runTool(() => call<string>("merge_parts", { firstPart: first }), setMergeOut, setBusy);

  return (
    <div class="tool-page">
      <Card title="✂️ Split">
        <Field label="file">
          <PathField value={src} onChange={setSrc} kind="file" />
        </Field>
        <Field label="chunk (MB)">
          <input type="text" value={chunk} onInput={(event) => setChunk(event.currentTarget.value)} />
        </Field>
        <ResultBox text={splitOut} />
        <div class="row">
          <Button onClick={split} disabled={busy || !src.trim()}>
            ✂️ Split
          </Button>
        </div>
      </Card>
      <Card title="🧷 Merge">
        <Field label=".part001">
          <PathField value={first} onChange={setFirst} kind="file" />
        </Field>
        <ResultBox text={mergeOut} />
        <div class="row">
          <Button onClick={merge} disabled={busy || !first.trim()}>
            🧷 Merge
          </Button>
        </div>
      </Card>
    </div>
  );
}

/** Checksum: six digests + expected match. */
export function Checksum() {
  const [path, setPath] = useState("");
  const [expected, setExpected] = useState("");
  const [out, setOut] = useState("");
  const [busy, setBusy] = useState(false);

  const run = () =>
    runTool(
      () => call<string>("checksum_report", { path, expected }),
      setOut,
      setBusy,
    );

  return (
    <div class="tool-page">
      <Card title={`🔐 ${t("Checksum")}`}>
        <Field label="file">
          <PathField value={path} onChange={setPath} kind="file" />
        </Field>
        <Field label="expected (md5 / sha256 / …)">
          <input
            type="text"
            value={expected}
            onInput={(event) => setExpected(event.currentTarget.value)}
          />
        </Field>
        <ResultBox text={out} />
        <div class="row">
          <Button onClick={run} disabled={busy || !path.trim()}>
            🔐 {t("Run")}
          </Button>
        </div>
      </Card>
    </div>
  );
}

/** ZIP Tools: compress a folder, extract an archive. */
export function Zip() {
  const [folder, setFolder] = useState("");
  const [zipOut, setZipOut] = useState("");
  const [archive, setArchive] = useState("");
  const [target, setTarget] = useState("");
  const [extractOut, setExtractOut] = useState("");
  const [busy, setBusy] = useState(false);

  const compress = () =>
    runTool(() => call<string>("zip_compress", { folder }), setZipOut, setBusy);
  const extract = () =>
    runTool(
      () => call<string>("zip_extract", { archive, target }),
      setExtractOut,
      setBusy,
    );

  return (
    <div class="tool-page">
      <Card title="🗜️ Compress">
        <Field label="folder">
          <PathField value={folder} onChange={setFolder} kind="folder" />
        </Field>
        <ResultBox text={zipOut} />
        <div class="row">
          <Button onClick={compress} disabled={busy || !folder.trim()}>
            🗜️ {t("Run")}
          </Button>
        </div>
      </Card>
      <Card title="📤 Extract">
        <Field label="zip">
          <PathField value={archive} onChange={setArchive} kind="file" />
        </Field>
        <Field label="to (empty = next to the archive)">
          <PathField value={target} onChange={setTarget} kind="folder" />
        </Field>
        <ResultBox text={extractOut} />
        <div class="row">
          <Button onClick={extract} disabled={busy || !archive.trim()}>
            📤 {t("Run")}
          </Button>
        </div>
      </Card>
    </div>
  );
}

/** Base64 File. */
export function Base64File() {
  const [path, setPath] = useState("");
  const [out, setOut] = useState("");
  const [busy, setBusy] = useState(false);

  const encode = () =>
    runTool(() => call<string>("base64_encode_file", { path }), setOut, setBusy);
  const decode = () =>
    runTool(() => call<string>("base64_decode_file", { path }), setOut, setBusy);

  return (
    <div class="tool-page">
      <Card title={`📦 ${t("Base64 File")}`}>
        <Field label="file">
          <PathField value={path} onChange={setPath} kind="file" />
        </Field>
        <ResultBox text={out} />
        <div class="row">
          <Button onClick={encode} disabled={busy || !path.trim()}>
            → Base64
          </Button>
          <Button onClick={decode} disabled={busy || !path.trim()}>
            ← Binary
          </Button>
        </div>
      </Card>
    </div>
  );
}

/** CSV ⇄ JSON. */
export function CsvJson() {
  const [path, setPath] = useState("");
  const [out, setOut] = useState("");
  const [busy, setBusy] = useState(false);

  const toJson = () => runTool(() => call<string>("csv_to_json", { path }), setOut, setBusy);
  const toCsv = () => runTool(() => call<string>("json_to_csv", { path }), setOut, setBusy);

  return (
    <div class="tool-page">
      <Card title={`🔁 ${t("CSV ⇄ JSON")}`}>
        <Field label="file">
          <PathField value={path} onChange={setPath} kind="file" />
        </Field>
        <ResultBox text={out} />
        <div class="row">
          <Button onClick={toJson} disabled={busy || !path.trim()}>
            CSV → JSON
          </Button>
          <Button onClick={toCsv} disabled={busy || !path.trim()}>
            JSON → CSV
          </Button>
        </div>
      </Card>
    </div>
  );
}
