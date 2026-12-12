import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { makeApi, checkForUpdate, VERSION, type Api } from "./lib/api";
import type { DocInfo, DrawStyle, FoundCell, InputResult, Rect, RecoveryEntry, Settings, SheetInfo, SheetLayout, Stats } from "./lib/types";
import { applyTheme, DEFAULT_SETTINGS, fontStack, resolveTheme, THEMES } from "./lib/theme";
import { a1, isSingle, MAX_COL, MAX_ROW, parseA1, rectLabel, selRect, single, extendTo, type Sel } from "./lib/grid";
import { gridKey, walkInside } from "./lib/keys";
import { baseName } from "./lib/format";
import functionsJson from "./lib/functions.json";
import type { FunctionInfo } from "./lib/types";
import { TitleBar } from "./components/TitleBar";
import { Toolbar } from "./components/Toolbar";
import { Grid, type GridHandle } from "./components/Grid";
import { FormulaInput, type FormulaInputHandle } from "./components/FormulaInput";
import { SheetTabs } from "./components/SheetTabs";
import { StatusBar } from "./components/StatusBar";
import { Banner } from "./components/Modal";
import { AboutDialog, CfDialog, CommandPalette, FilterDialog, FindDialog, ImportDialog, MessageDialog, RecoveryDialog, SettingsDialog, SnapshotDrawer, ValidationDialog, type Command } from "./components/Dialogs";
import { Icon } from "./components/Icon";

const CATALOG = functionsJson as FunctionInfo[];

type ModalState =
  | { kind: "settings" } | { kind: "about" } | { kind: "import"; path: string } | { kind: "find"; replace: boolean } | { kind: "palette" }
  | { kind: "validation" } | { kind: "cf" } | { kind: "filter"; col: number } | { kind: "recovery"; entries: RecoveryEntry[] }
  | { kind: "message"; title: string; message: string; buttons: { label: string; primary?: boolean; run(): void }[] };
interface Edit { text: string; cursor: number; where: "cell" | "bar"; point: { start: number; len: number; row: number; col: number } | null }
interface ValidationView { range: Rect; rule: { type: string; values?: string[]; source?: string | null }; input_title: string; input_message: string }
interface FilterState { range: Rect; columns: Record<number, unknown> }

export default function App() {
  const [api, setApi] = useState<Api | null>(null);
  const [settings, setSettings] = useState<Settings>(DEFAULT_SETTINGS);
  const [info, setInfo] = useState<DocInfo | null>(null);
  const [sheets, setSheets] = useState<SheetInfo[]>([]);
  const [active, setActive] = useState(0);
  const [layout, setLayout] = useState<SheetLayout | null>(null);
  const [rev, setRev] = useState(0);
  const [sel, setSelRaw] = useState<Sel>(single(1, 1));
  const [edit, setEdit] = useState<Edit | null>(null);
  const [content, setContent] = useState("");
  const [cellStyle, setCellStyle] = useState<DrawStyle | null>(null);
  const [stats, setStats] = useState<Stats | null>(null);
  const [validation, setValidation] = useState<ValidationView | null>(null);
  const [modal, setModal] = useState<ModalState | null>(null);
  const [drawer, setDrawer] = useState(false);
  const [copyRect, setCopyRect] = useState<Rect | null>(null);
  const [msg, setMsg] = useState("");
  const [bannerOff, setBannerOff] = useState(false);
  const [extChanged, setExtChanged] = useState(false);
  const [filters, setFilters] = useState<Record<number, FilterState>>({});
  const [ctx, setCtx] = useState<{ x: number; y: number } | null>(null);
  const [update, setUpdate] = useState<{ latest: string; url: string } | null>(null);
  const [listOpen, setListOpen] = useState(false);
  const [listValues, setListValues] = useState<string[]>([]);
  const grid = useRef<GridHandle>(null);
  const bar = useRef<FormulaInputHandle>(null);
  const cellEd = useRef<FormulaInputHandle>(null);

  const theme = useMemo(() => resolveTheme(settings), [settings]);
  useEffect(() => { applyTheme(settings); }, [settings]);
  const sheet = sheets[active];
  const say = (m: string) => setMsg(m);
  const fail = (e: unknown) => setMsg(String(e));
  const setSel = (s: Sel) => { setSelRaw(s); setListOpen(false); };

  // ---------- loading ----------
  const refresh = useCallback(async (a: Api = api!, keepSheet = true) => {
    const [sh, di] = await Promise.all([a.apply<SheetInfo[]>({ op: "sheets" }), a.docInfo()]);
    setSheets(sh);
    setInfo(di);
    const idx = keepSheet ? Math.min(active, sh.length - 1) : Math.max(0, sh.findIndex((s) => !s.hidden));
    if (!keepSheet) setActive(idx);
    setLayout(await a.apply<SheetLayout>({ op: "layout", sheet: idx }));
    setRev((r) => r + 1);
  }, [api, active]);

  useEffect(() => {
    void (async () => {
      const a = await makeApi();
      setApi(a);
      let s = await a.getSettings();
      if (!a.desktop) {
        // Browser preview only: ?theme=jungle&font=18&dialog=settings (used for screenshots).
        const q = new URLSearchParams(window.location.search);
        s = { ...s, theme: q.get("theme") ?? s.theme, fontSize: Number(q.get("font")) || s.fontSize };
        await a.setSettings(s);
        s = await a.getSettings();
        const d = q.get("dialog");
        if (d === "settings" || d === "about" || d === "palette") setModal({ kind: d });
        if (d === "find") setModal({ kind: "find", replace: true });
      }
      setSettings(s);
      await refresh(a, false);
      if (a.desktop) {
        const rec = await a.recoveryList().catch(() => []);
        if (rec.length) setModal({ kind: "recovery", entries: rec });
      }
      if (s.updateCheck) checkForUpdate(VERSION).then(setUpdate).catch(() => {});
    })().catch(fail);
  }, []); // eslint-disable-line react-hooks/exhaustive-deps

  useEffect(() => { if (api) void api.apply<SheetLayout>({ op: "layout", sheet: active }).then(setLayout); }, [api, active]);

  // Active cell: its content, style and any validation rule.
  useEffect(() => {
    if (!api || !sheet) return;
    const { row, col } = sel;
    void Promise.all([
      api.apply<{ content: string; style: DrawStyle }>({ op: "content", sheet: active, row, col }),
      api.apply<{ validation: ValidationView | null; list: string[] }>({ op: "validationAt", sheet: active, row, col }),
    ]).then(([c, v]) => {
      setContent(c.content);
      setCellStyle(c.style);
      setValidation(v.validation);
      setListValues(v.validation?.rule.type === "list" ? v.list : []);
    }).catch(() => {});
  }, [api, active, sel.row, sel.col, rev, sheet]);

  // Status bar numbers for the selection (debounced, capped to the used area).
  useEffect(() => {
    if (!api || !sheet) return;
    const t = setTimeout(() => {
      const r = selRect(sel, active);
      const capped = { ...r, row2: Math.min(r.row2, Math.max(sheet.max_row, r.row)), col2: Math.min(r.col2, Math.max(sheet.max_col, r.col)) };
      void api.apply<Stats>({ op: "stats", rect: capped }).then(setStats).catch(() => setStats(null));
    }, 80);
    return () => clearTimeout(t);
  }, [api, active, sel, rev, sheet]);

  // Heartbeat: keeps the lock fresh, saves crash-recovery data, and notices outside changes.
  useEffect(() => {
    if (!api?.desktop) return;
    const id = setInterval(() => { void api.tick().then((t) => { if (t.changedOnDisk) setExtChanged(true); }).catch(() => {}); }, 5000);
    return () => clearInterval(id);
  }, [api]);

  // ---------- editing ----------
  const startEdit = (keep: boolean, text?: string, where: "cell" | "bar" = "cell") => {
    const t = keep ? content : (text ?? "");
    setEdit({ text: t, cursor: t.length, where, point: null });
  };
  const cancelEdit = () => { setEdit(null); requestAnimationFrame(() => grid.current?.focus()); };
  const commit = async (dr: number, dc: number, force = false, textOverride?: string) => {
    if (!api || (!edit && textOverride === undefined)) return;
    const text = textOverride ?? edit!.text;
    try {
      const res = await api.apply<InputResult>({ op: "setInput", sheet: active, row: sel.row, col: sel.col, text, force });
      if (!res.ok) {
        const title = res.title || "That value is not allowed here";
        const message = res.message || "It does not match the rule set for this cell.";
        if (res.style === "warning") setModal({ kind: "message", title, message: message + "\n\nKeep it anyway?", buttons: [{ label: "Keep it", primary: true, run: () => void commit(dr, dc, true, text) }, { label: "Edit", run: () => {} }] });
        else if (res.style === "information") setModal({ kind: "message", title, message, buttons: [{ label: "OK", primary: true, run: () => void commit(dr, dc, true, text) }] });
        else setModal({ kind: "message", title, message, buttons: [{ label: "Try again", primary: true, run: () => {} }, { label: "Cancel", run: () => cancelEdit() }] });
        return;
      }
      setEdit(null);
      if (res.circular?.length) say(`Circular reference: ${res.circular.slice(0, 4).join(", ")} depend on each other.`);
      else setMsg("");
      if (dr || dc) setSel(walkInside(sel, dr, dc));
      await refresh();
      requestAnimationFrame(() => grid.current?.focus());
    } catch (e) { fail(e); }
  };
  const pointMode = !!edit && edit.text.startsWith("=") && (edit.point !== null || "=(,;+-*/^&<>:".includes(edit.text.slice(0, edit.cursor).trimEnd().slice(-1)));
  const onPointRef = (row: number, col: number, extend: boolean) => {
    if (!edit) return;
    const p = edit.point;
    let ref: string, start: number, len: number;
    if (extend && p) { ref = a1(Math.min(p.row, row), Math.min(p.col, col)) + (p.row === row && p.col === col ? "" : ":" + a1(Math.max(p.row, row), Math.max(p.col, col))); start = p.start; len = p.len; }
    else { ref = a1(row, col); start = p ? p.start : edit.cursor; len = p ? p.len : 0; }
    const text = edit.text.slice(0, start) + ref + edit.text.slice(start + len);
    const cursor = start + ref.length;
    setEdit({ ...edit, text, cursor, point: { start, len: ref.length, row: extend && p ? p.row : row, col: extend && p ? p.col : col } });
    requestAnimationFrame(() => (edit.where === "bar" ? bar : cellEd).current?.focus(cursor));
  };

  // ---------- commands ----------
  const rect = () => selRect(sel, active);
  const usedRect = (): Rect => ({ sheet: active, row: 1, col: 1, row2: Math.max(1, sheet?.max_row ?? 1), col2: Math.max(1, sheet?.max_col ?? 1) });
  const act = async (a: Parameters<Api["apply"]>[0], done?: string) => {
    if (!api) return;
    try { await api.apply(a); if (done) say(done); await refresh(); } catch (e) { fail(e); }
  };
  const style = (path: string, value: string) => act({ op: "style", rect: rect(), path, value });

  const openFile = async (path?: string) => {
    if (!api) return;
    const p = path ?? (await api.pickOpen());
    if (!p) return;
    if (/\.(csv|tsv|txt)$/i.test(p)) { setModal({ kind: "import", path: p }); return; }
    try {
      const di = await api.openPath(p);
      afterOpen(di);
    } catch (e) { fail(e); }
  };
  const afterOpen = (di: DocInfo) => {
    setInfo(di); setBannerOff(false); setExtChanged(false); setFilters({}); setCopyRect(null); setSel(single(1, 1)); setEdit(null);
    void refresh(api!, false);
    void api!.getSettings().then(setSettings);
    if (di.lock?.status === "heldByOther") say("Someone else seems to have this file open. Save as a copy to be safe.");
    else say(`Opened ${di.name}`);
  };
  const save = async (as = false) => {
    if (!api || !info) return;
    if (!api.desktop) { say("Saving works in the desktop app. This is the browser preview."); return; }
    let path = info.path;
    if (info.report.save_as_copy && !as) path = info.copyName;
    if (!path || as) path = await api.pickSave(info.copyName ?? info.path ?? info.name);
    if (!path) return;
    try {
      const di = await api.saveTo(path, active);
      setInfo(di);
      void api.getSettings().then(setSettings);
      say(`Saved ${baseName(path)}`);
    } catch (e) { fail(e); }
  };
  const confirmDiscard = (then: () => void) => {
    if (!info?.dirty) { then(); return; }
    setModal({ kind: "message", title: "Save changes?", message: `${info.name} has changes that are not saved yet.`, buttons: [
      { label: "Save", primary: true, run: () => void save().then(then) }, { label: "Don't save", run: then }, { label: "Cancel", run: () => {} },
    ] });
  };
  const newBook = () => confirmDiscard(() => void api?.newBook().then(afterOpen).catch(fail));
  const closeApp = () => confirmDiscard(() => {
    void (async () => {
      await api?.closeDoc().catch(() => {});
      if (api?.desktop) { const { getCurrentWindow } = await import("@tauri-apps/api/window"); await getCurrentWindow().destroy(); }
    })();
  });

  const copy = async (cut: boolean) => {
    if (!api) return;
    const r = rect();
    const capped = { ...r, row2: Math.min(r.row2, Math.max(sheet.max_row, r.row)), col2: Math.min(r.col2, Math.max(sheet.max_col, r.col)) };
    try { const tsv = (await api.apply<{ text: string }>({ op: "copy", rect: capped, cut })).text; await api.writeClipboard(tsv); setCopyRect(capped); say(cut ? "Cut. Paste to move it." : "Copied"); } catch (e) { fail(e); }
  };
  const paste = async () => {
    if (!api) return;
    const text = await api.readClipboard().catch(() => "");
    if (!text) { say("The clipboard is empty"); return; }
    await act({ op: "paste", rect: rect(), text });
    setCopyRect(null);
  };
  const jump = async (dr: number, dc: number, extend: boolean) => {
    if (!api) return;
    const from = extend ? { row: sel.er, col: sel.ec } : { row: sel.row, col: sel.col };
    const to = await api.apply<{ row: number; col: number }>({ op: "jump", sheet: active, ...from, dr, dc });
    setSel(extend ? extendTo(sel, to.row, to.col) : single(to.row, to.col));
  };
  const sort = (asc: boolean) => {
    if (!api) return;
    const r = isSingle(sel) ? usedRect() : rect();
    void (async () => {
      const header = await api.apply<{ header: boolean }>({ op: "detectHeader", rect: r }).then((x) => x.header).catch(() => false);
      await act({ op: "sort", rect: r, keys: [{ col: sel.col, ascending: asc }], header }, `Sorted ${rectLabel(r)} by column ${a1(1, sel.col).replace(/\d+/, "")} (${asc ? "A → Z" : "Z → A"})`);
    })();
  };
  const filterCmd = () => {
    if (!api) return;
    if (!filters[active]) {
      const r = isSingle(sel) ? usedRect() : rect();
      setFilters({ ...filters, [active]: { range: r, columns: {} } });
    }
    setModal({ kind: "filter", col: sel.col });
  };
  const applyFilter = async (col: number, f: unknown) => {
    const cur = filters[active] ?? { range: usedRect(), columns: {} };
    const next = { ...cur, columns: { ...cur.columns, [col]: f } };
    setFilters({ ...filters, [active]: next });
    await act({ op: "filter", filter: next }, "Filter applied. Hidden rows stay in the file.");
    if (api) setLayout(await api.apply<SheetLayout>({ op: "layout", sheet: active }));
  };
  const clearFilter = async () => {
    const f = { ...filters }; delete f[active]; setFilters(f);
    await act({ op: "clearFilter", sheet: active }, "Filter off");
    if (api) setLayout(await api.apply<SheetLayout>({ op: "layout", sheet: active }));
  };
  const relayout = async (a: Parameters<Api["apply"]>[0]) => { await act(a); if (api) setLayout(await api.apply<SheetLayout>({ op: "layout", sheet: active })); };
  const goTo = (f: { sheet: number; row: number; col: number }) => { if (f.sheet !== active) setActive(f.sheet); setSel(single(f.row, f.col)); };

  const run = (cmd: string, arg?: string) => {
    switch (cmd) {
      case "new": return newBook();
      case "open": return confirmDiscard(() => void openFile());
      case "openRecent": return confirmDiscard(() => void openFile(arg));
      case "save": return void save();
      case "saveAs": return void save(true);
      case "history": return setDrawer((d) => !d);
      case "recovery": return void api?.recoveryList().then((entries) => entries.length ? setModal({ kind: "recovery", entries }) : say("No unsaved work waiting to be recovered."));
      case "undo": return void act({ op: "undo" });
      case "redo": return void act({ op: "redo" });
      case "bold": return void style("font.b", String(!cellStyle?.b));
      case "italic": return void style("font.i", String(!cellStyle?.i));
      case "underline": return void style("font.u", String(!cellStyle?.u));
      case "strike": return void style("font.strike", String(!cellStyle?.strike));
      case "textColor": return void style("font.color", arg ?? "");
      case "fillColor": return void style("fill.fg_color", arg ?? "");
      case "align": return void style("alignment.horizontal", cellStyle?.h === arg ? "general" : arg!);
      case "wrap": return void style("alignment.wrap_text", String(!cellStyle?.wrap));
      case "numFmt": return void style("num_fmt", arg === "custom" ? cellStyle?.num_fmt ?? "general" : arg!);
      case "border": return void act(arg === "thick" ? { op: "border", rect: rect(), kind: "Outer", style: "thick", color: "#808080" } : { op: "border", rect: rect(), kind: arg!, style: "thin", color: "#808080" });
      case "merge": return void act(isSingle(sel) ? { op: "unmerge", rect: rect() } : { op: "merge", rect: rect() });
      case "freeze": {
        if (!sheet) return;
        if (sheet.frozen_rows || sheet.frozen_cols) return void act({ op: "freeze", sheet: active, rows: 0, cols: 0 }, "Panes unfrozen");
        const rows = sel.row > 1 || sel.col > 1 ? sel.row - 1 : 1, cols = sel.col - 1;
        return void act({ op: "freeze", sheet: active, rows, cols }, `Frozen ${rows} row(s) and ${cols} column(s)`);
      }
      case "sort": return sort(arg !== "desc");
      case "filter": return filterCmd();
      case "validation": return setModal({ kind: "validation" });
      case "cf": return setModal({ kind: "cf" });
      case "find": return setModal({ kind: "find", replace: false });
      case "replace": return setModal({ kind: "find", replace: true });
      case "palette": return setModal({ kind: "palette" });
      case "settings": return setModal({ kind: "settings" });
      case "about": return setModal({ kind: "about" });
      case "copy": return void copy(false);
      case "cut": return void copy(true);
      case "paste": return void paste();
      case "clear": return void act({ op: "clear", rect: rect() });
      case "insertRow": return void relayout({ op: "insertRows", sheet: active, row: sel.r1, count: Math.min(sel.r2 - sel.r1 + 1, 1000) });
      case "insertCol": return void relayout({ op: "insertCols", sheet: active, col: sel.c1, count: Math.min(sel.c2 - sel.c1 + 1, 100) });
      case "deleteRow": return void relayout({ op: "deleteRows", sheet: active, row: sel.r1, count: Math.min(sel.r2 - sel.r1 + 1, Math.max(1, sheet.max_row)) });
      case "deleteCol": return void relayout({ op: "deleteCols", sheet: active, col: sel.c1, count: Math.min(sel.c2 - sel.c1 + 1, Math.max(1, sheet.max_col)) });
      case "addSheet": return void act({ op: "addSheet" }).then(() => setActive(sheets.length));
      case "theme": { const s = { ...settings, theme: arg!, custom: { text: null, accent: null, background: null, button: null } }; setSettings(s); return void api?.setSettings(s); }
    }
  };

  const onGridKey = (e: React.KeyboardEvent) => {
    if (edit) return;
    if (e.key === "Escape") { setCopyRect(null); return; }
    if (e.altKey && e.key === "ArrowDown" && validation?.rule.type === "list") { e.preventDefault(); setListOpen(true); return; }
    const cmd = gridKey(e, sel, grid.current?.pageRows() ?? 20);
    if (!cmd) return;
    e.preventDefault();
    switch (cmd.kind) {
      case "move": return setSel(cmd.sel);
      case "jump": return void jump(cmd.dr, cmd.dc, cmd.extend);
      case "edit": return startEdit(cmd.keep, cmd.text);
      case "selectAll": return setSel({ row: sel.row, col: sel.col, r1: 1, c1: 1, r2: MAX_ROW, c2: MAX_COL, er: MAX_ROW, ec: MAX_COL });
      default: return run(cmd.kind);
    }
  };
  // Shortcuts that work anywhere (outside the grid too).
  useEffect(() => {
    const h = (e: KeyboardEvent) => {
      if (e.defaultPrevented || !(e.ctrlKey || e.metaKey)) return;
      const k = e.key.toLowerCase();
      const map: Record<string, string> = { s: e.shiftKey ? "saveAs" : "save", o: "open", n: "new", k: "palette", f: "find", h: "replace" };
      if (map[k]) { e.preventDefault(); run(map[k]); }
    };
    window.addEventListener("keydown", h);
    return () => window.removeEventListener("keydown", h);
  });

  const commands: Command[] = useMemo(() => [
    ["save", "Save", "Ctrl+S"], ["saveAs", "Save as…", "Ctrl+Shift+S"], ["open", "Open…", "Ctrl+O"], ["new", "New workbook", "Ctrl+N"],
    ["undo", "Undo", "Ctrl+Z"], ["redo", "Redo", "Ctrl+Y"], ["find", "Find", "Ctrl+F"], ["replace", "Find & Replace", "Ctrl+H"],
    ["bold", "Bold", "Ctrl+B"], ["italic", "Italic", "Ctrl+I"], ["underline", "Underline", "Ctrl+U"], ["wrap", "Wrap text", ""],
    ["merge", "Merge / unmerge cells", ""], ["freeze", "Freeze / unfreeze panes", ""], ["sort:asc", "Sort A → Z", ""], ["sort:desc", "Sort Z → A", ""],
    ["filter", "Filter", ""], ["validation", "Data validation…", ""], ["cf", "Conditional formatting…", ""], ["insertRow", "Insert row above", ""],
    ["insertCol", "Insert column left", ""], ["deleteRow", "Delete row", ""], ["deleteCol", "Delete column", ""], ["addSheet", "New sheet", ""],
    ["history", "Snapshot history", ""], ["recovery", "Recover unsaved work", ""], ["settings", "Settings", ""], ["about", "About TekSheet", ""],
    ...Object.entries(THEMES).map(([k, t]) => [`theme:${k}`, `Theme: ${t.label}`, ""]),
  ].map(([id, label, keys]) => ({ id, label, keys, run: () => { const [c, a] = id.split(":"); run(c, a); } })), [run]); // eslint-disable-line react-hooks/exhaustive-deps

  if (!api || !info || !sheet || !layout) return <div className="app loading"><div className="brand brand-md"><span className="tek">Tek</span><span className="sheet">Sheet</span></div></div>;

  const fileName = info.name;
  const banner = info.report.banner && !bannerOff;
  const nameBox = isSingle(sel) ? a1(sel.row, sel.col) : rectLabel(rect());
  const shownText = edit ? edit.text : content;
  const mode = edit ? (pointMode ? "Point" : "Edit") : "Ready";
  const saved = info.dirty ? "Not saved yet" : info.path ? "All changes saved" : "New workbook";

  return (
    <div className="app" style={{ fontFamily: fontStack(settings.fontFamily) }}>
      <TitleBar fileName={fileName} dirty={info.dirty} onSettings={() => run("settings")} onAbout={() => run("about")} onClose={closeApp} />
      <div className="shell">
        <Toolbar style={cellStyle} canUndo={info.canUndo} canRedo={info.canRedo} recent={settings.recent} hasFilter={!!filters[active]} frozen={!!(sheet.frozen_rows || sheet.frozen_cols)} run={run} />
        {update ? <Banner tone="info" onDismiss={() => setUpdate(null)} actions={<button className="btn small" onClick={() => void api.openUrl(update.url)}>Get it</button>}>TekSheet {update.latest} is out. You have {VERSION}.</Banner> : null}
        {banner ? (
          <Banner tone="warn" onDismiss={() => setBannerOff(true)} actions={info.copyName ? <button className="btn small" onClick={() => void save()}>Save as a copy</button> : null}>
            <b>Heads up:</b> {info.report.banner}
          </Banner>
        ) : null}
        {info.lock?.status === "heldByOther" ? <Banner tone="warn">This file is open somewhere else too. To avoid overwriting each other, save your changes as a copy.</Banner> : null}
        {info.conflicts.length ? <Banner tone="info">Found {info.conflicts.length} sync-conflict cop{info.conflicts.length === 1 ? "y" : "ies"} next to this file: {info.conflicts.map(baseName).join(", ")}</Banner> : null}
        {extChanged ? (
          <Banner tone="warn" actions={<>
            <button className="btn small" onClick={() => confirmDiscard(() => { setExtChanged(false); void openFile(info.path!); })}>Reload from disk</button>
            <button className="btn ghost small" onClick={() => void api.keepMine().then(() => setExtChanged(false))}>Keep mine</button>
          </>}>This file was changed by another program since you opened it.</Banner>
        ) : null}
        <div className="formula-bar glass">
          <input className="name-box" aria-label="Cell address" value={nameBox} onChange={() => {}} onFocus={(e) => e.target.select()}
            onKeyDown={(e) => { if (e.key === "Enter") { const p = parseA1(e.currentTarget.value); if (p) { setSel(single(p.row, p.col)); grid.current?.focus(); } } }}
            onInput={(e) => { (e.currentTarget as HTMLInputElement).dataset.typed = "1"; }} readOnly={false} />
          <span className="fx-label" aria-hidden="true">fx</span>
          <FormulaInput ref={bar} className="bar-input" value={shownText} catalog={CATALOG} ariaLabel="Formula bar"
            onFocus={() => { if (!edit) startEdit(true, undefined, "bar"); else if (edit.where !== "bar") setEdit({ ...edit, where: "bar" }); }}
            onChange={(text, cursor) => setEdit((e) => ({ text, cursor, where: "bar", point: null, ...(e ? { where: e.where } : {}) }))}
            onCursor={(cursor) => setEdit((e) => (e ? { ...e, cursor } : e))}
            onCommit={(dr, dc) => void commit(dr, dc)} onCancel={cancelEdit} />
        </div>
        <div className="sheet-area glass">
          <Grid
            ref={grid} api={api} sheet={sheet} layout={layout} revision={rev} sel={sel} theme={theme} font={fontStack(settings.fontFamily)} fontSize={settings.fontSize}
            copyRect={copyRect} editing={!!edit} pointMode={pointMode}
            onSel={(s) => { if (edit && !pointMode) void commit(0, 0).then(() => setSel(s)); else if (!edit) setSel(s); }}
            onEdit={() => startEdit(true)} onPointRef={onPointRef}
            onFill={(source, to) => void act({ op: "fill", source, to }).then(() => setSel({ ...sel, r1: to.row, c1: to.col, r2: to.row2, c2: to.col2, er: to.row2, ec: to.col2 }))}
            onResizeCol={(col, width) => { if (width > 0) void relayout({ op: "colWidth", sheet: active, col: Math.min(col, sel.c1 <= col && col <= sel.c2 ? sel.c1 : col), col2: sel.c1 <= col && col <= sel.c2 && sel.r1 === 1 && sel.r2 === MAX_ROW ? sel.c2 : col, width }); }}
            onResizeRow={(row, height) => void relayout({ op: "rowHeight", sheet: active, row, row2: row, height })}
            onContext={(x, y) => setCtx({ x, y })}
            onKey={onGridKey}
            overlay={(box) => edit && edit.where === "cell" ? (
              <div className="cell-editor" style={{ left: box.x, top: box.y, minWidth: Math.max(box.w, 80), minHeight: box.h }}>
                <FormulaInput ref={cellEd} autoFocus multiline value={edit.text} catalog={CATALOG} ariaLabel={`Editing ${nameBox}`}
                  onChange={(text, cursor) => setEdit({ ...edit, text, cursor, point: null })}
                  onCursor={(cursor) => setEdit((e) => (e ? { ...e, cursor } : e))}
                  onCommit={(dr, dc) => void commit(dr, dc)} onCancel={cancelEdit} />
              </div>
            ) : !edit && listValues.length ? (
              <>
                <button className="list-btn" style={{ left: box.x + box.w + 2, top: box.y + box.h / 2 - 10 }} aria-label="Show choices" title="Choices (Alt+Down)" onMouseDown={(e) => { e.preventDefault(); e.stopPropagation(); setListOpen((o) => !o); }}><Icon name="down" /></button>
                {listOpen ? <ul className="list-pop glass" role="listbox" style={{ left: box.x, top: box.y + box.h + 2, minWidth: Math.max(box.w, 120) }}>
                  {listValues.map((v) => <li key={v}><button onMouseDown={(e) => { e.preventDefault(); e.stopPropagation(); setListOpen(false); void commit(0, 0, false, v); }}>{v}</button></li>)}
                </ul> : null}
              </>
            ) : null}
          />
        </div>
        <SheetTabs sheets={sheets} active={active}
          onSelect={(i) => { setActive(i); setSel(single(1, 1)); }}
          onAdd={() => run("addSheet")}
          onRename={(i, name) => void act({ op: "renameSheet", sheet: i, name })}
          onDelete={(i) => setModal({ kind: "message", title: "Delete sheet?", message: `Delete “${sheets[i].name}”? You can undo this with Ctrl+Z.`, buttons: [{ label: "Delete", primary: true, run: () => void act({ op: "deleteSheet", sheet: i }).then(() => setActive(Math.max(0, i - 1))) }, { label: "Cancel", run: () => {} }] })}
          onDuplicate={(i) => void act({ op: "duplicateSheet", sheet: i })}
          onMove={(i, to) => void act({ op: "moveSheet", sheet: i, to }).then(() => setActive(to))}
          onColor={(i, color) => void act({ op: "sheetColor", sheet: i, color })}
          onHide={(i, hidden) => void act({ op: "sheetHidden", sheet: i, hidden }).then(() => { if (hidden && i === active) setActive(sheets.findIndex((s) => !s.hidden && s.index !== i)); })}
        />
        <StatusBar stats={stats} mode={mode} message={msg || (validation?.input_message ? `${validation.input_title ? validation.input_title + ": " : ""}${validation.input_message}` : "")} saved={saved} />
      </div>

      {drawer ? <SnapshotDrawer api={api} onClose={() => setDrawer(false)} onMessage={say} onOpened={() => { setDrawer(false); void refresh(api, false); say("Showing a snapshot. Save as… to keep it."); }} /> : null}
      {ctx ? (
        <div className="backdrop clear" onMouseDown={() => setCtx(null)} onContextMenu={(e) => { e.preventDefault(); setCtx(null); }}>
          <div className="menu-pop glass ctx" style={{ left: Math.min(ctx.x, window.innerWidth - 240), top: Math.min(ctx.y, window.innerHeight - 420) }} onMouseDown={(e) => e.stopPropagation()}>
            <div className="menu-list">
              {[["cut", "Cut", "Ctrl+X"], ["copy", "Copy", "Ctrl+C"], ["paste", "Paste", "Ctrl+V"], ["-"], ["insertRow", "Insert row above"], ["insertCol", "Insert column left"], ["deleteRow", "Delete row"], ["deleteCol", "Delete column"], ["clear", "Clear contents", "Del"], ["-"], ["sort:asc", "Sort A → Z"], ["sort:desc", "Sort Z → A"], ["filter", "Filter…"], ["validation", "Data validation…"], ["cf", "Conditional formatting…"], ["-"], ["merge", "Merge / unmerge"], ["freeze", "Freeze / unfreeze panes"]].map(([c, l, k], i) =>
                c === "-" ? <hr key={i} /> : <button key={c} role="menuitem" onClick={() => { setCtx(null); const [cmd, a] = c.split(":"); run(cmd, a); }}><span>{l}</span><kbd>{k ?? ""}</kbd></button>)}
            </div>
          </div>
        </div>
      ) : null}

      {modal?.kind === "settings" ? <SettingsDialog settings={settings} onClose={() => setModal(null)} onSave={(s) => { setSettings(s); void api.setSettings(s); }} /> : null}
      {modal?.kind === "about" ? <AboutDialog api={api} functions={CATALOG.length} onClose={() => setModal(null)} /> : null}
      {modal?.kind === "import" ? <ImportDialog api={api} path={modal.path} onClose={() => setModal(null)} onDone={() => { setModal(null); void api.docInfo().then(afterOpen); }} /> : null}
      {modal?.kind === "find" ? <FindDialog api={api} sheet={active} replace={modal.replace} onClose={() => { setModal(null); grid.current?.focus(); }} onGo={(f: FoundCell) => goTo(f)} onChanged={() => void refresh()} /> : null}
      {modal?.kind === "palette" ? <CommandPalette commands={commands} functions={CATALOG} onClose={() => setModal(null)} onGoto={(row, col) => setSel(single(row, col))} onInsertFn={(n) => setEdit({ text: `=${n}(`, cursor: n.length + 2, where: "cell", point: null })} /> : null}
      {modal?.kind === "validation" ? <ValidationDialog api={api} rect={isSingle(sel) ? rect() : { ...rect(), row2: Math.min(rect().row2, Math.max(sheet.max_row, rect().row)) }} onClose={() => setModal(null)} onDone={(m) => { say(m); void refresh(); }} /> : null}
      {modal?.kind === "cf" ? <CfDialog api={api} sheet={sheet} rect={{ ...rect(), row2: Math.min(rect().row2, Math.max(sheet.max_row, rect().row)), col2: Math.min(rect().col2, Math.max(sheet.max_col, rect().col)) }} onClose={() => setModal(null)} onDone={(m) => { say(m); void refresh(); }} /> : null}
      {modal?.kind === "filter" ? <FilterDialog api={api} range={(filters[active] ?? { range: usedRect() }).range} col={modal.col} current={filters[active]?.columns[modal.col]} onClose={() => setModal(null)} onApply={(f) => void applyFilter(modal.col, f)} onClear={() => void clearFilter()} /> : null}
      {modal?.kind === "recovery" ? <RecoveryDialog api={api} entries={modal.entries} onClose={() => setModal(null)} onRecovered={() => void api.docInfo().then(afterOpen)} /> : null}
      {modal?.kind === "message" ? <MessageDialog title={modal.title} message={modal.message} buttons={modal.buttons} onClose={() => setModal(null)} /> : null}
    </div>
  );
}
