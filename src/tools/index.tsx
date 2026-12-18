import type { JSX } from "preact";
import { About } from "./about";
import { Dashboard } from "./dashboard";
import { Base64File, Checksum, CsvJson, Dupes, Organizer, Rename, SplitMerge, Zip } from "./files";
import { Calc, Datetime, Pomodoro, Timer, Units } from "./calctime";
import { FakeData, Lorem, Picker } from "./data";
import { HttpClient, Ports } from "./net";
import { Llm, PolyBuild } from "./developer";
import {
  Ai, Books, Countries, Crypto, Currency, Dictionary, Fun, GeoIp, GitHub,
  Holidays, Iss, News, Shorten, Translate, Weather, Wiki,
} from "./apis";
import { Color, ImageTool, Palette, Qr } from "./media";
import { PasswordGen, TextHash, UuidGen, Vault } from "./security";
import { BackupTool, Notes, Todo } from "./productivity";
import { SettingsTool } from "./settings";
import { Counter, Diff, Encode, JsonTools, RegexTester, Transform, UrlAnalyzer } from "./text";
import { Dns, Headers, Network, Procs, SysInfo, Timezones } from "./system";
import { PluginView } from "./plugins";

/** Ported tools. Tools missing here show the "not available yet" page. */
const VIEWS: Record<string, () => JSX.Element> = {
  // shell
  dashboard: Dashboard,
  settings: SettingsTool,
  about: About,
  // system (step 2)
  sysinfo: SysInfo,
  procs: Procs,
  network: Network,
  dns: Dns,
  headers: Headers,
  tz: Timezones,
  // files (step 2)
  organizer: Organizer,
  dupes: Dupes,
  rename: Rename,
  splitmerge: SplitMerge,
  checksum: Checksum,
  zip: Zip,
  b64file: Base64File,
  csvjson: CsvJson,
  // text (step 3)
  counter: Counter,
  transform: Transform,
  diff: Diff,
  encode: Encode,
  jsontools: JsonTools,
  regex: RegexTester,
  urlan: UrlAnalyzer,
  // security (step 3)
  vault: Vault,
  password: PasswordGen,
  hash: TextHash,
  uuidgen: UuidGen,
  // data (step 3)
  fake: FakeData,
  picker: Picker,
  lorem: Lorem,
  // media (step 4)
  color: Color,
  palette: Palette,
  qr: Qr,
  image: ImageTool,
  // calc & time (step 4)
  calc: Calc,
  units: Units,
  datetime: Datetime,
  timer: Timer,
  pomodoro: Pomodoro,
  // productivity (step 4)
  todo: Todo,
  notes: Notes,
  backup: BackupTool,
  // network (step 5)
  ports: Ports,
  httpclient: HttpClient,
  // developer (step 6)
  polybuild: PolyBuild,
  llm: Llm,
  // APIs (step 5)
  weather: Weather,
  currency: Currency,
  translate: Translate,
  geoip: GeoIp,
  github: GitHub,
  crypto: Crypto,
  news: News,
  shorten: Shorten,
  fun: Fun,
  ai: Ai,
  dictionary: Dictionary,
  countries: Countries,
  holidays: Holidays,
  wiki: Wiki,
  books: Books,
  iss: Iss,
};

export function CurrentTool({ id }: { id: string }) {
  // Plugin tools are not in VIEWS — their tids resolve to PluginView, which
  // loads the manifest and renders the declarative content.
  if (!(id in VIEWS)) {
    return <PluginView key={`plugin:${id}`} tid={id} />;
  }
  const View = VIEWS[id];
  return <View key={id} />;
}
