import { useEffect, useState } from "preact/hooks";
import { call } from "../bridge";
import {
  Button,
  Card,
  Field,
  PathField,
  Select,
  TextBox,
  runTool,
  toast,
} from "../components/ui";
import { t } from "../i18n";

interface ColorInfo {
  hex: string;
  rgb: string;
  hsl: string;
  info: string;
}

/** Color Converter: three live fields, a swatch and the info line. */
export function Color() {
  const [hex, setHex] = useState("#E01B24");
  const [rgb, setRgb] = useState("224, 27, 36");
  const [hsl, setHsl] = useState("");
  const [swatch, setSwatch] = useState("#E01B24");
  const [info, setInfo] = useState("");
  const [busy, setBusy] = useState(false);

  const apply = (info: ColorInfo, skip: "hex" | "rgb" | "hsl") => {
    if (skip !== "hex") setHex(info.hex);
    if (skip !== "rgb") setRgb(info.rgb);
    if (skip !== "hsl") setHsl(info.hsl);
    setSwatch(info.hex);
    setInfo(info.info);
  };

  const fromHex = (value: string) => {
    setHex(value);
    runTool(() => call<ColorInfo>("color_convert", { format: "hex", value }),
      (info) => apply(info, "hex"), setBusy);
  };
  const fromRgb = (value: string) => {
    setRgb(value);
    runTool(() => call<ColorInfo>("color_convert", { format: "rgb", value }),
      (info) => apply(info, "rgb"), setBusy);
  };
  const fromHsl = (value: string) => {
    setHsl(value);
    runTool(() => call<ColorInfo>("color_convert", { format: "hsl", value }),
      (info) => apply(info, "hsl"), setBusy);
  };

  useEffect(() => {
    fromHex("#E01B24");
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  return (
    <div class="tool-page">
      <Card title={`🎨 ${t("Color Converter")}`}>
        <Field label="HEX">
          <input type="text" value={hex} onInput={(e) => fromHex(e.currentTarget.value)} />
        </Field>
        <Field label="RGB">
          <input type="text" value={rgb} onInput={(e) => fromRgb(e.currentTarget.value)} />
        </Field>
        <Field label="HSL">
          <input type="text" value={hsl} onInput={(e) => fromHsl(e.currentTarget.value)} />
        </Field>
        <div class="swatch" style={{ background: swatch }} data-testid="swatch" />
        <div class="muted">{info}</div>
        <div class="row">
          <Button onClick={() => navigator.clipboard.writeText(hex)} disabled={busy}>{t("Copy")}</Button>
        </div>
      </Card>
    </div>
  );
}

const PALETTE_SCHEMES = ["Complementary", "Analogous", "Triadic", "Tetradic", "Monochromatic", "Shades"];

/** Color Palette: harmony colors, click to copy. */
export function Palette() {
  const [base, setBase] = useState("#E01B24");
  const [scheme, setScheme] = useState("Complementary");
  const [colors, setColors] = useState<string[]>([]);
  const [codes, setCodes] = useState("");
  const [busy, setBusy] = useState(false);

  const gen = (baseValue?: string) => {
    const source = baseValue ?? base;
    runTool(() => call<string[]>("palette_generate", { base: source, scheme }),
      (list) => {
        setColors(list);
        setCodes(list.join("   ") + "   (" + t("Click a color to copy") + ")");
      }, setBusy);
  };
  const random = () => {
    const value = "#" + Array.from({ length: 3 }, () =>
      Math.floor(Math.random() * 256).toString(16).padStart(2, "0")).join("").toUpperCase();
    setBase(value);
    gen(value);
  };

  useEffect(() => {
    gen();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  return (
    <div class="tool-page">
      <Card title={`🖌️ ${t("Color Palette")}`}>
        <Field label="base HEX">
          <input type="text" value={base} onInput={(e) => setBase(e.currentTarget.value)} />
        </Field>
        <Field label="scheme">
          <Select value={scheme} onChange={(v) => { setScheme(v); }} options={PALETTE_SCHEMES.map((s) => ({ value: s, label: s }))} />
        </Field>
        <div class="palette-row">
          {colors.map((color) => (
            <button
              key={color}
              class="palette-cell"
              style={{ background: color }}
              title={color}
              onClick={() => navigator.clipboard.writeText(color)}
            />
          ))}
        </div>
        <div class="muted">{codes}</div>
        <div class="row">
          <Button onClick={() => gen()} disabled={busy}>{t("Generate")}</Button>
          <Button onClick={random} disabled={busy}>🎲 Random</Button>
        </div>
      </Card>
    </div>
  );
}

interface QrImage {
  base64_png: string;
  width: number;
  height: number;
}

/** QR Code: generate, preview, save to the exports folder. */
export function Qr() {
  const [data, setData] = useState("https://example.com");
  const [boxSize, setBoxSize] = useState("8");
  const [image, setImage] = useState<QrImage | null>(null);
  const [status, setStatus] = useState("");
  const [busy, setBusy] = useState(false);

  const gen = () =>
    runTool(() => call<QrImage>("qr_generate", { text: data, boxSize: Number(boxSize) }),
      (img) => {
        setImage(img);
        setStatus(`${img.width}×${img.height} px`);
      }, setBusy);

  useEffect(() => {
    gen();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const save = async () => {
    if (!image) return;
    try {
      const path = await call<string>("save_qr_png", { base64Png: image.base64_png });
      toast(`✓ ${t("Done")}: ${path.split("/").pop() || path}`);
    } catch (error) {
      toast(`✗ ${error}`, "error");
    }
  };

  return (
    <div class="tool-page">
      <Card title={`🔳 ${t("QR Code")}`}>
        <Field label={t("text / URL")}>
          <input type="text" value={data} onInput={(e) => setData(e.currentTarget.value)} />
        </Field>
        <Field label="box size">
          <Select
            value={boxSize}
            onChange={setBoxSize}
            options={["4", "6", "8", "10", "12"].map((s) => ({ value: s, label: s }))}
          />
        </Field>
        <div class="qr-holder">
          {image && <img src={`data:image/png;base64,${image.base64_png}`} alt="QR code" width={Math.min(360, image.width)} height={Math.min(360, image.height)} />}
        </div>
        <div class="muted">{status}</div>
        <div class="row">
          <Button onClick={gen} disabled={busy}>{t("Generate")}</Button>
          <Button onClick={save} disabled={busy || !image}>💾 {t("Save")}</Button>
        </div>
      </Card>
    </div>
  );
}

const IMAGE_OPS = ["Resize", "Rotate 90", "Rotate 180", "Grayscale", "Flip horizontal",
  "Flip vertical", "Convert format", "Thumbnail 256", "Auto contrast"];

/** Image Tools: file picker + the nine operations. */
export function ImageTool() {
  const [path, setPath] = useState("");
  const [op, setOp] = useState("Resize");
  const [width, setWidth] = useState("800");
  const [height, setHeight] = useState("0 (auto)");
  const [format, setFormat] = useState("PNG");
  const [out, setOut] = useState("");
  const [busy, setBusy] = useState(false);

  const run = () =>
    runTool(() => call<string>("image_process", { path, op, width, height, format }), setOut, setBusy);

  return (
    <div class="tool-page">
      <Card title={`🖼️ ${t("Image Tools")}`}>
        <PathField value={path} onChange={setPath} kind="file" placeholder="image path…" />
        <Field label="operation">
          <Select value={op} onChange={setOp} options={IMAGE_OPS.map((o) => ({ value: o, label: o }))} />
        </Field>
        <div class="two-column">
          <Field label="width">
            <input type="text" value={width} onInput={(e) => setWidth(e.currentTarget.value)} />
          </Field>
          <Field label="height">
            <input type="text" value={height} onInput={(e) => setHeight(e.currentTarget.value)} />
          </Field>
        </div>
        <Field label="format">
          <Select value={format} onChange={setFormat} options={["PNG", "JPEG", "WEBP", "BMP"].map((f) => ({ value: f, label: f }))} />
        </Field>
        <TextBox value={out} onChange={setOut} rows={5} mono />
        <div class="row">
          <Button onClick={run} disabled={busy || !path}>▶ {t("Run")}</Button>
        </div>
      </Card>
    </div>
  );
}
