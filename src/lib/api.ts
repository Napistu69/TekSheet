// One interface over two backends: the real Rust engine inside the desktop app (Tauri),
// and a small demo backend built from demo.json for the browser preview and screenshots.
import type { Action, DocInfo, ImportOptions, Preview, RecoveryEntry, Settings, Snapshot, TickResult, CellView, DrawStyle, SheetInfo, SheetLayout, Stats, Rect } from "./types";
import demo from "./demo.json";
import { DEFAULT_SETTINGS, normalizeSettings } from "./theme";
import { newerVersion } from "./format";

export const isDesktop = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export interface Api {
  desktop: boolean;
  apply<T = unknown>(action: Action): Promise<T>;
  docInfo(): Promise<DocInfo>;
  newBook(): Promise<DocInfo>;
  openPath(path: string): Promise<DocInfo>;
  importPreview(path: string, options: ImportOptions): Promise<Preview>;
  importCsv(path: string, options: ImportOptions): Promise<DocInfo>;
  saveTo(path: string, sheet: number): Promise<DocInfo>;
  tick(): Promise<TickResult>;
  keepMine(): Promise<void>;
  snapshots(): Promise<Snapshot[]>;
  snapshotOpen(file: string): Promise<DocInfo>;
  snapshotRestore(file: string, when: string): Promise<string>;
  recoveryList(): Promise<RecoveryEntry[]>;
  recover(id: string): Promise<DocInfo>;
  discardRecovery(id: string): Promise<void>;
  getSettings(): Promise<Settings>;
  setSettings(s: Settings): Promise<void>;
  appInfo(): Promise<{ name: string; version: string; repo: string }>;
  pickOpen(): Promise<string | null>;
  pickSave(suggested: string): Promise<string | null>;
  openUrl(url: string): Promise<void>;
  closeDoc(): Promise<void>;
  readClipboard(): Promise<string>;
  writeClipboard(text: string): Promise<void>;
}

export const VERSION = "0.1.0";
export const REPO = "Napistu69/TekSheet";
export const LINKS = { github: "https://github.com/Napistu69/TekSheet", overseer: "https://overseer.ae" };

async function tauriApi(): Promise<Api> {
  const { invoke } = await import("@tauri-apps/api/core");
  const dialog = await import("@tauri-apps/plugin-dialog");
  const opener = await import("@tauri-apps/plugin-opener");
  const filters = [{ name: "Spreadsheets", extensions: ["xlsx", "csv", "tsv", "txt"] }];
  return {
    desktop: true,
    apply: (action) => invoke("apply", { action }),
    docInfo: () => invoke("doc_info_cmd"),
    newBook: () => invoke("new_book"),
    openPath: (path) => invoke("open_path", { path }),
    importPreview: (path, options) => invoke("import_preview", { path, options }),
    importCsv: (path, options) => invoke("import_csv", { path, options }),
    saveTo: (path, sheet) => invoke("save_to", { path, sheet }),
    tick: () => invoke("tick"),
    keepMine: () => invoke("keep_mine"),
    snapshots: () => invoke("snapshots"),
    snapshotOpen: (file) => invoke("snapshot_open", { file }),
    snapshotRestore: (file, when) => invoke("snapshot_restore", { file, when }),
    recoveryList: () => invoke("recovery_list"),
    recover: (id) => invoke("recover", { id }),
    discardRecovery: (id) => invoke("discard_recovery", { id }),
    getSettings: async () => normalizeSettings(await invoke<Settings>("get_settings")),
    setSettings: (settings) => invoke("set_settings", { settings }),
    appInfo: () => invoke("app_info"),
    pickOpen: async () => { const p = await dialog.open({ multiple: false, directory: false, filters }); return typeof p === "string" ? p : null; },
    pickSave: async (suggested) => (await dialog.save({ defaultPath: suggested, filters: [{ name: "Excel workbook", extensions: ["xlsx"] }, { name: "CSV", extensions: ["csv"] }, { name: "Tab separated", extensions: ["tsv"] }] })) ?? null,
    openUrl: (url) => opener.openUrl(url),
    closeDoc: () => invoke("close_doc"),
    readClipboard: () => navigator.clipboard.readText(),
    writeClipboard: (t) => navigator.clipboard.writeText(t),
  };
}

// ---------- Demo backend (browser preview only) ----------
type DemoCell = { v: string; k: number; style: DrawStyle; bar?: [number, string]; content: string };
const key = (s: number, r: number, c: number) => s + ":" + r + ":" + c;

export function demoApi(): Api {
  const d = demo as unknown as { sheets: SheetInfo[]; layout: SheetLayout; viewport: { cells: CellView[]; styles: DrawStyle[] }; contents: [number, number, string][]; validations: unknown[] };
  const plain = d.viewport.styles[0];
  const cells = new Map<string, DemoCell>();
  const contents = new Map(d.contents.map(([r, c, t]) => [r + ":" + c, t]));
  for (const c of d.viewport.cells) cells.set(key(0, c.r, c.c), { v: c.v, k: c.k, style: d.viewport.styles[c.s], bar: c.bar, content: contents.get(c.r + ":" + c.c) ?? c.v });
  let sheets: SheetInfo[] = structuredClone(d.sheets);
  const layouts = new Map<number, SheetLayout>([[0, structuredClone(d.layout)]]);
  const history: Map<string, DemoCell>[] = [];
  const future: Map<string, DemoCell>[] = [];
  let settings = normalizeSettings(DEFAULT_SETTINGS);
  let dirty = false;
  const info = (): DocInfo => ({ path: "C:\\Users\\Weaver\\Documents\\sample-harvest.xlsx", name: "sample-harvest.xlsx", dirty, report: { found: [], banner: "", save_as_copy: false, macro_enabled: false }, copyName: null, lock: null, conflicts: [], canUndo: history.length > 0, canRedo: future.length > 0 });
  const layout = (s: number): SheetLayout => layouts.get(s) ?? { sheet: s, default_col_width: 90, default_row_height: 25, cols: [], rows: [], hidden_rows: [], hidden_cols: [] };
  const snapshot = () => { history.push(new Map(cells)); future.length = 0; dirty = true; };
  const inRect = (r: Rect, s: number, row: number, col: number) => s === r.sheet && row >= Math.min(r.row, r.row2) && row <= Math.max(r.row, r.row2) && col >= Math.min(r.col, r.col2) && col <= Math.max(r.col, r.col2);
  const entries = (r: Rect) => [...cells.entries()].map(([k, v]) => { const [s, row, col] = k.split(":").map(Number); return { s, row, col, v }; }).filter((e) => inRect(r, e.s, e.row, e.col));
  const display = (text: string): { v: string; k: number } => {
    const t = text.trim();
    if (t === "") return { v: "", k: 0 };
    if (!Number.isNaN(Number(t))) return { v: String(Number(t)), k: 1 };
    if (/^(true|false)$/i.test(t)) return { v: t.toUpperCase(), k: 3 };
    return { v: t, k: 2 };
  };
  const apply = async (a: Action): Promise<unknown> => {
    const sheet = Number(a.sheet ?? (a.rect as Rect | undefined)?.sheet ?? 0);
    switch (a.op) {
      case "sheets": return sheets;
      case "layout": return layout(sheet);
      case "viewport": {
        const r = a.rect as Rect;
        const styles: DrawStyle[] = [plain];
        const out: CellView[] = [];
        for (const e of entries(r)) {
          let s = styles.indexOf(e.v.style);
          if (s < 0) { styles.push(e.v.style); s = styles.length - 1; }
          out.push({ r: e.row, c: e.col, v: e.v.v, k: e.v.k, s, ...(e.v.bar ? { bar: e.v.bar } : {}) });
        }
        return { sheet: r.sheet, cells: out, styles, merges: [] };
      }
      case "content": { const c = cells.get(key(sheet, Number(a.row), Number(a.col))); return { content: c?.content ?? "", style: c?.style ?? plain }; }
      case "stats": {
        const nums = entries(a.rect as Rect).filter((e) => e.v.k === 1).map((e) => Number(String(e.v.content).replace(/[^0-9.-]/g, "")));
        const count = entries(a.rect as Rect).filter((e) => e.v.k !== 0).length;
        const sum = nums.reduce((x, y) => x + y, 0);
        return { sum, average: nums.length ? sum / nums.length : null, count, count_numbers: nums.length, min: nums.length ? Math.min(...nums) : null, max: nums.length ? Math.max(...nums) : null } satisfies Stats;
      }
      case "setInput": {
        snapshot();
        const k = key(sheet, Number(a.row), Number(a.col));
        const text = String(a.text);
        const old = cells.get(k);
        if (text === "") cells.delete(k);
        else cells.set(k, { ...display(text.startsWith("=") ? text : text), style: old?.style ?? plain, content: text });
        return { ok: true, circular: [] };
      }
      case "clear": snapshot(); for (const e of entries(a.rect as Rect)) cells.delete(key(e.s, e.row, e.col)); return { ok: true };
      case "undo": { const h = history.pop(); if (h) { future.push(new Map(cells)); cells.clear(); h.forEach((v, k) => cells.set(k, v)); } return { ok: true }; }
      case "redo": { const f = future.pop(); if (f) { history.push(new Map(cells)); cells.clear(); f.forEach((v, k) => cells.set(k, v)); } return { ok: true }; }
      case "copy": {
        const r = a.rect as Rect;
        const lines: string[] = [];
        for (let row = r.row; row <= r.row2; row++) { const l: string[] = []; for (let col = r.col; col <= r.col2; col++) l.push(cells.get(key(r.sheet, row, col))?.v ?? ""); lines.push(l.join("\t")); }
        return { text: lines.join("\n") };
      }
      case "style": {
        snapshot();
        const path = String(a.path), value = String(a.value);
        for (const e of entries(a.rect as Rect)) {
          const st = { ...e.v.style };
          if (path === "font.b") st.b = value === "true";
          if (path === "font.i") st.i = value === "true";
          if (path === "font.u") st.u = value === "true";
          if (path === "fill.fg_color") st.fill = value;
          if (path === "font.color") st.color = value;
          if (path === "alignment.horizontal") st.h = value;
          cells.set(key(e.s, e.row, e.col), { ...e.v, style: st });
        }
        return { ok: true };
      }
      case "colWidth": { const l = layout(sheet); for (let c = Number(a.col); c <= Number(a.col2); c++) { l.cols = l.cols.filter(([i]) => i !== c); l.cols.push([c, Number(a.width)]); } layouts.set(sheet, l); return { ok: true }; }
      case "rowHeight": { const l = layout(sheet); for (let r = Number(a.row); r <= Number(a.row2); r++) { l.rows = l.rows.filter(([i]) => i !== r); l.rows.push([r, Number(a.height)]); } layouts.set(sheet, l); return { ok: true }; }
      case "addSheet": { const n = sheets.length; sheets.push({ index: n, id: n + 1, name: "Sheet" + (n + 1), hidden: false, color: "", frozen_rows: 0, frozen_cols: 0, max_row: 1, max_col: 1 }); return { ok: true }; }
      case "renameSheet": sheets[sheet] = { ...sheets[sheet], name: String(a.name) }; return { ok: true };
      case "sheetColor": sheets[sheet] = { ...sheets[sheet], color: String(a.color) }; return { ok: true };
      case "sheetHidden": sheets[sheet] = { ...sheets[sheet], hidden: Boolean(a.hidden) }; return { ok: true };
      case "deleteSheet": sheets = sheets.filter((s) => s.index !== sheet).map((s, i) => ({ ...s, index: i })); return { ok: true };
      case "freeze": sheets[sheet] = { ...sheets[sheet], frozen_rows: Number(a.rows), frozen_cols: Number(a.cols) }; return { ok: true };
      case "find": {
        const o = a.options as { query: string; caseSensitive: boolean };
        const q = o.caseSensitive ? o.query : o.query.toLowerCase();
        if (!q) return [];
        return [...cells.entries()].map(([k, v]) => { const [s, row, col] = k.split(":").map(Number); return { sheet: s, row, col, text: v.v }; })
          .filter((f) => (o.caseSensitive ? f.text : f.text.toLowerCase()).includes(q));
      }
      case "validationAt": { const on = Number(a.col) === 2 && Number(a.row) >= 2 && Number(a.row) <= 11 && sheet === 0; return { validation: on ? d.validations[0] : null, list: on ? ["North", "East", "South", "Herb"] : [] }; }
      case "detectHeader": return { header: true };
      case "listCf": return [{ range: "D2:D11", cf_rule: { type: "DataBar" }, priority: 1 }, { range: "F2:F11", cf_rule: { type: "CellIs", operator: "GreaterThan", formula: "400" }, priority: 2 }];
      case "jump": {
        const dr = Number(a.dr), dc = Number(a.dc);
        let row = Number(a.row), col = Number(a.col);
        const filled = (r: number, c: number) => cells.has(key(sheet, r, c));
        if (filled(row, col) && filled(row + dr, col + dc)) { while (filled(row + dr, col + dc)) { row += dr; col += dc; } }
        else { let n = 0; do { row += dr; col += dc; n++; } while (row > 1 && col > 1 && row < 200 && col < 60 && !filled(row, col) && n < 400); }
        return { row: Math.max(1, row), col: Math.max(1, col) };
      }
      case "distinct": return [...new Set(entries({ ...(a.rect as Rect), col: Number(a.col), col2: Number(a.col) }).map((e) => e.v.v))].sort();
      case "circular": return [];
      case "definedNames": return [];
      default: snapshot(); return { ok: true };
    }
  };
  return {
    desktop: false,
    apply: apply as Api["apply"],
    docInfo: async () => info(),
    newBook: async () => info(),
    openPath: async () => info(),
    importPreview: async () => ({ encoding: "UTF-8", had_bom: false, guessed_encoding: false, delimiter: ",", header: true, types: ["Text", "Number"], rows: [["Crop", "Yield"], ["Beans", "42"]], total_rows: 2 }),
    importCsv: async () => info(),
    saveTo: async () => { dirty = false; return info(); },
    tick: async () => ({ changedOnDisk: false, journaled: false, snapshot: false }),
    keepMine: async () => {},
    snapshots: async () => [
      { file: "sample-harvest.xlsx", when: "2026-12-11 21:40:12", reason: "save", bytes: 18_422 },
      { file: "sample-harvest.xlsx", when: "2026-12-11 21:15:03", reason: "auto", bytes: 18_210 },
    ],
    snapshotOpen: async () => info(),
    snapshotRestore: async () => "sample-harvest (restored 2026-12-11 2140).xlsx",
    recoveryList: async () => [],
    recover: async () => info(),
    discardRecovery: async () => {},
    getSettings: async () => settings,
    setSettings: async (s) => { settings = normalizeSettings(s); },
    appInfo: async () => ({ name: "TekSheet", version: VERSION, repo: REPO }),
    pickOpen: async () => null,
    pickSave: async () => null,
    openUrl: async (url) => { window.open(url, "_blank", "noopener"); },
    closeDoc: async () => {},
    readClipboard: async () => { try { return await navigator.clipboard.readText(); } catch { return ""; } },
    writeClipboard: async (t) => { try { await navigator.clipboard.writeText(t); } catch { /* preview only */ } },
  };
}

export async function makeApi(): Promise<Api> {
  return isDesktop ? tauriApi() : demoApi();
}

/** Optional update check. Only ever called when the user switched it on in Settings. */
export async function checkForUpdate(current: string): Promise<{ latest: string; url: string } | null> {
  const res = await fetch(`https://api.github.com/repos/${REPO}/releases/latest`, { headers: { Accept: "application/vnd.github+json" } });
  if (!res.ok) return null;
  const j = (await res.json()) as { tag_name?: string; html_url?: string };
  if (!j.tag_name) return null;
  return newerVersion(j.tag_name, current) ? { latest: j.tag_name.replace(/^v/, ""), url: j.html_url ?? LINKS.github + "/releases" } : null;
}
