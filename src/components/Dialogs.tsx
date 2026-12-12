import { useEffect, useMemo, useState } from "react";
import type { Api } from "../lib/api";
import { LINKS, VERSION, checkForUpdate } from "../lib/api";
import type { ColType, FindOptions, FoundCell, FunctionInfo, ImportOptions, Preview, RecoveryEntry, Rect, Settings, SheetInfo, Snapshot } from "../lib/types";
import { FONT_FAMILIES, MAX_FONT, MIN_FONT, THEMES, normalizeSettings, resolveTheme } from "../lib/theme";
import { a1, colName, parseA1, rectLabel } from "../lib/grid";
import { baseName, fmtBytes } from "../lib/format";
import { Modal } from "./Modal";
import { Icon } from "./Icon";

// ---------------- Settings ----------------
export function SettingsDialog({ settings, onSave, onClose }: { settings: Settings; onSave(s: Settings): void; onClose(): void }) {
  const [s, setS] = useState<Settings>(settings);
  const set = (patch: Partial<Settings>) => { const next = normalizeSettings({ ...s, ...patch }); setS(next); onSave(next); };
  const setCustom = (k: keyof Settings["custom"], v: string | null) => set({ custom: { ...s.custom, [k]: v } });
  const now = resolveTheme(s);
  const current = { text: now.text, accent: now.accent, background: now.bg2, button: now.button };
  return (
    <Modal title="Settings" onClose={onClose} wide>
      <section className="set-group">
        <h3>Look</h3>
        <div className="theme-cards">
          {Object.entries(THEMES).map(([k, t]) => (
            <button key={k} className={"theme-card" + (s.theme === k ? " on" : "")} aria-pressed={s.theme === k} onClick={() => set({ theme: k, custom: { text: null, accent: null, background: null, button: null } })}
              style={{ background: `linear-gradient(150deg, ${t.vars.bg1}, ${t.vars.bg2} 55%, ${t.vars.bg3})`, color: t.vars.text }}>
              <span className="tc-chip" style={{ background: t.vars.button, color: t.vars.buttonText }}>Aa</span>{t.label}
            </button>
          ))}
        </div>
        <div className="color-row">
          {(["text", "accent", "background", "button"] as const).map((k) => (
            <label key={k} className="pick">
              <span>{k === "text" ? "Text" : k === "accent" ? "Accent" : k === "background" ? "Background" : "Buttons"}</span>
              <input type="color" value={s.custom[k] ?? current[k]} onChange={(e) => setCustom(k, e.target.value)} aria-label={k + " colour"} />
              {s.custom[k] ? <button className="btn ghost small" onClick={() => setCustom(k, null)}>Reset</button> : <span className="muted small">theme</span>}
            </label>
          ))}
        </div>
        <div className="form-row">
          <label>Font
            <select value={s.fontFamily} onChange={(e) => set({ fontFamily: e.target.value })}>{FONT_FAMILIES.map((f) => <option key={f}>{f}</option>)}</select>
          </label>
          <label>Text size <b>{s.fontSize}px</b>
            <input type="range" min={MIN_FONT} max={MAX_FONT} value={s.fontSize} onChange={(e) => set({ fontSize: Number(e.target.value) })} />
          </label>
        </div>
      </section>
      <section className="set-group">
        <h3>Safety net</h3>
        <label className="check"><input type="checkbox" checked={s.backupOnFirstSave} onChange={(e) => set({ backupOnFirstSave: e.target.checked })} /> Keep a .bak copy of the original the first time I save a file</label>
        <label className="check"><input type="checkbox" checked={s.snapshotsEnabled} onChange={(e) => set({ snapshotsEnabled: e.target.checked })} /> Keep snapshots (history) of my files</label>
        <div className="form-row">
          <label className="inline">Snapshot every <input type="number" min={1} max={120} value={s.autosaveMinutes} onChange={(e) => set({ autosaveMinutes: Math.max(1, Number(e.target.value) || 5) })} /> minutes while I work</label>
          <label className="inline">Keep the last <input type="number" min={5} max={500} value={s.snapshotRetention} onChange={(e) => set({ snapshotRetention: Math.max(5, Number(e.target.value) || 50) })} /> snapshots per file</label>
        </div>
      </section>
      <section className="set-group">
        <h3>Updates</h3>
        <label className="check"><input type="checkbox" checked={s.updateCheck} onChange={(e) => set({ updateCheck: e.target.checked })} /> Check GitHub for a newer TekSheet when I start the app</label>
        <p className="hint">Off unless you switch it on. When on, TekSheet asks github.com for the latest release number of Napistu69/TekSheet and nothing else. No data about you or your files is ever sent.</p>
      </section>
    </Modal>
  );
}

// ---------------- About ----------------
export function AboutDialog({ api, functions, onClose }: { api: Api; functions: number; onClose(): void }) {
  const [update, setUpdate] = useState<string>("");
  const check = async () => {
    setUpdate("Checking…");
    try { const u = await checkForUpdate(VERSION); setUpdate(u ? `Version ${u.latest} is out.` : "You have the latest version."); }
    catch { setUpdate("Could not reach GitHub."); }
  };
  return (
    <Modal title="About" onClose={onClose}>
      <div className="about">
        <img src="/icon.png" alt="" className="about-icon" />
        <div className="brand brand-lg"><span className="tek">Tek</span><span className="sheet">Sheet</span></div>
        <p className="muted">Version {VERSION} · MIT licence</p>
        <p>A spreadsheet that works offline and keeps your files yours. Opens and saves Excel (.xlsx), CSV and TSV files. {functions} formula functions. No accounts, no tracking, no internet needed.</p>
        <p className="hint">Formula engine: IronCalc (MIT/Apache-2.0). App shell: Tauri (MIT/Apache-2.0). Full list in NOTICE.</p>
        <div className="row-btns center">
          <button className="btn" onClick={() => void api.openUrl(LINKS.github)}>GitHub</button>
          <button className="btn ghost" onClick={() => void api.openUrl(LINKS.overseer)}>overseer.ae</button>
          <button className="btn ghost" onClick={() => void check()}>Check for updates</button>
        </div>
        {update ? <p className="hint">{update}</p> : null}
        <p className="hint">Part of the TekTribe ecosystem. This is the Tek, for the Tribe.</p>
      </div>
    </Modal>
  );
}

// ---------------- CSV import preview ----------------
const ENCODINGS = ["auto", "UTF-8", "UTF-16LE", "UTF-16BE", "windows-1252", "ISO-8859-1", "ISO-8859-2", "windows-1251", "Shift_JIS", "GBK", "Big5", "EUC-KR"];
const DELIMS: [string, string][] = [["auto", "Detect"], [",", "Comma ,"], [";", "Semicolon ;"], ["\t", "Tab"], ["|", "Pipe |"]];
export function ImportDialog({ api, path, onDone, onClose }: { api: Api; path: string; onDone(): void; onClose(): void }) {
  const [opts, setOpts] = useState<ImportOptions>({ encoding: "auto", delimiter: "auto" });
  const [pv, setPv] = useState<Preview | null>(null);
  const [err, setErr] = useState("");
  useEffect(() => {
    let alive = true;
    api.importPreview(path, opts).then((p) => { if (alive) { setPv(p); setErr(""); } }).catch((e) => setErr(String(e)));
    return () => { alive = false; };
  }, [api, path, opts.encoding, opts.delimiter]); // eslint-disable-line react-hooks/exhaustive-deps
  const types = opts.types ?? pv?.types ?? [];
  const header = opts.header ?? pv?.header ?? false;
  const go = async () => {
    try { await api.importCsv(path, { ...opts, header, types }); onDone(); } catch (e) { setErr(String(e)); }
  };
  return (
    <Modal title={`Import ${baseName(path)}`} onClose={onClose} wide>
      <div className="form-row">
        <label>Text encoding
          <select value={opts.encoding} onChange={(e) => setOpts({ ...opts, encoding: e.target.value })}>{ENCODINGS.map((x) => <option key={x} value={x}>{x === "auto" ? `Detect${pv ? " (" + pv.encoding + ")" : ""}` : x}</option>)}</select>
        </label>
        <label>Separator
          <select value={opts.delimiter} onChange={(e) => setOpts({ ...opts, delimiter: e.target.value })}>{DELIMS.map(([v, l]) => <option key={v} value={v}>{l}</option>)}</select>
        </label>
        <label className="check"><input type="checkbox" checked={header} onChange={(e) => setOpts({ ...opts, header: e.target.checked })} /> First row is headings</label>
      </div>
      {pv?.guessed_encoding ? <p className="hint">The encoding was a best guess. If letters look wrong, pick another one above.</p> : null}
      {err ? <p className="warn-text">{err}</p> : null}
      {pv ? (
        <div className="preview-wrap">
          <table className="preview">
            <thead>
              <tr>{types.map((t, i) => (
                <th key={i}>
                  <div className="muted small">{colName(i + 1)}</div>
                  <select aria-label={`Type of column ${colName(i + 1)}`} value={t} onChange={(e) => { const next = [...types]; next[i] = e.target.value as ColType; setOpts({ ...opts, types: next }); }}>
                    {(["General", "Text", "Number", "Date"] as ColType[]).map((x) => <option key={x}>{x}</option>)}
                  </select>
                </th>
              ))}</tr>
            </thead>
            <tbody>{pv.rows.slice(0, 30).map((r, i) => <tr key={i} className={i === 0 && header ? "hdr" : ""}>{r.map((c, j) => <td key={j}>{c}</td>)}</tr>)}</tbody>
          </table>
        </div>
      ) : <p className="muted">Reading…</p>}
      <p className="hint">{pv ? `${pv.total_rows.toLocaleString()} rows. ` : ""}“Text” keeps things like ZIP codes, phone numbers and long IDs exactly as written (no lost zeros).</p>
      <div className="row-btns"><button className="btn" disabled={!pv} onClick={() => void go()}>Import</button><button className="btn ghost" onClick={onClose}>Cancel</button></div>
    </Modal>
  );
}

// ---------------- Find & Replace ----------------
export function FindDialog({ api, sheet, replace, onGo, onChanged, onClose }: { api: Api; sheet: number; replace: boolean; onGo(f: FoundCell): void; onChanged(): void; onClose(): void }) {
  const [o, setO] = useState<FindOptions>({ query: "", replacement: "", caseSensitive: false, wholeCell: false, regex: false, inFormulas: false, sheet });
  const [found, setFound] = useState<FoundCell[]>([]);
  const [at, setAt] = useState(0);
  const [msg, setMsg] = useState("");
  const [showReplace, setShowReplace] = useState(replace);
  useEffect(() => {
    const t = setTimeout(() => {
      if (!o.query) { setFound([]); setMsg(""); return; }
      api.apply<FoundCell[]>({ op: "find", options: o }).then((f) => { setFound(f); setAt(0); setMsg(f.length ? "" : "No matches"); }).catch((e) => setMsg(String(e)));
    }, 150);
    return () => clearTimeout(t);
  }, [api, o]);
  const next = (d: number) => { if (!found.length) return; const i = (at + d + found.length) % found.length; setAt(i); onGo(found[i]); };
  const all = async () => {
    try { const r = await api.apply<{ count: number }>({ op: "replaceAll", options: o }); setMsg(`Replaced ${r.count} cell${r.count === 1 ? "" : "s"}. Ctrl+Z undoes it.`); onChanged(); setFound([]); }
    catch (e) { setMsg(String(e)); }
  };
  return (
    <Modal title={showReplace ? "Find & Replace" : "Find"} onClose={onClose} className="find-modal">
      <div className="form-col">
        <input autoFocus placeholder="Find" aria-label="Find" value={o.query} onChange={(e) => setO({ ...o, query: e.target.value })} onKeyDown={(e) => { if (e.key === "Enter") next(e.shiftKey ? -1 : 1); }} />
        {showReplace ? <input placeholder="Replace with" aria-label="Replace with" value={o.replacement} onChange={(e) => setO({ ...o, replacement: e.target.value })} /> : null}
        <div className="checks">
          <label className="check"><input type="checkbox" checked={o.caseSensitive} onChange={(e) => setO({ ...o, caseSensitive: e.target.checked })} /> Match case</label>
          <label className="check"><input type="checkbox" checked={o.wholeCell} onChange={(e) => setO({ ...o, wholeCell: e.target.checked })} /> Whole cell</label>
          <label className="check"><input type="checkbox" checked={o.regex} onChange={(e) => setO({ ...o, regex: e.target.checked })} /> Pattern (regex)</label>
          <label className="check"><input type="checkbox" checked={o.inFormulas} onChange={(e) => setO({ ...o, inFormulas: e.target.checked })} /> Look in formulas</label>
          <label className="check"><input type="checkbox" checked={o.sheet === null} onChange={(e) => setO({ ...o, sheet: e.target.checked ? null : sheet })} /> All sheets</label>
        </div>
        <div className="row-btns">
          <button className="btn ghost small" disabled={!found.length} onClick={() => next(-1)}>Previous</button>
          <button className="btn small" disabled={!found.length} onClick={() => next(1)}>Next</button>
          {showReplace ? <button className="btn small" disabled={!o.query} onClick={() => void all()}>Replace all</button> : <button className="btn ghost small" onClick={() => setShowReplace(true)}>Replace…</button>}
          <span className="muted small">{found.length ? `${at + 1} of ${found.length}` : msg}</span>
        </div>
        {found.length ? (
          <ul className="found">{found.slice(0, 200).map((f, i) => (
            <li key={i}><button className={i === at ? "on" : ""} onClick={() => { setAt(i); onGo(f); }}><b>{a1(f.row, f.col)}</b><span className="ellipsis">{f.text}</span></button></li>
          ))}</ul>
        ) : null}
        {msg && found.length ? <p className="hint">{msg}</p> : null}
      </div>
    </Modal>
  );
}

// ---------------- Command palette ----------------
export interface Command { id: string; label: string; keys?: string; run(): void }
export function CommandPalette({ commands, functions, onGoto, onInsertFn, onClose }: { commands: Command[]; functions: FunctionInfo[]; onGoto(row: number, col: number): void; onInsertFn(name: string): void; onClose(): void }) {
  const [q, setQ] = useState("");
  const [i, setI] = useState(0);
  const items = useMemo(() => {
    const s = q.trim().toLowerCase();
    const out: { label: string; hint: string; run(): void }[] = [];
    const ref = parseA1(q);
    if (ref) out.push({ label: `Go to ${q.toUpperCase()}`, hint: "Jump", run: () => onGoto(ref.row, ref.col) });
    for (const c of commands) if (!s || c.label.toLowerCase().includes(s)) out.push({ label: c.label, hint: c.keys ?? "", run: c.run });
    if (s.length >= 2) for (const f of functions.filter((f) => f.name.toLowerCase().startsWith(s)).slice(0, 6)) out.push({ label: `Insert =${f.name}()`, hint: f.category, run: () => onInsertFn(f.name) });
    return out.slice(0, 40);
  }, [q, commands, functions, onGoto, onInsertFn]);
  const go = (k: number) => { const it = items[k]; if (it) { onClose(); it.run(); } };
  return (
    <Modal title="Command palette" onClose={onClose} className="palette">
      <input autoFocus placeholder="Type a command, a cell like B12, or a function name" aria-label="Command" value={q}
        onChange={(e) => { setQ(e.target.value); setI(0); }}
        onKeyDown={(e) => { if (e.key === "ArrowDown") { e.preventDefault(); setI((x) => Math.min(items.length - 1, x + 1)); } if (e.key === "ArrowUp") { e.preventDefault(); setI((x) => Math.max(0, x - 1)); } if (e.key === "Enter") go(i); }} />
      <ul className="pal-list" role="listbox">
        {items.map((it, k) => (
          <li key={it.label} role="option" aria-selected={k === i}><button className={k === i ? "on" : ""} onMouseEnter={() => setI(k)} onClick={() => go(k)}><span>{it.label}</span><kbd>{it.hint}</kbd></button></li>
        ))}
      </ul>
    </Modal>
  );
}

// ---------------- Snapshot history ----------------
export function SnapshotDrawer({ api, onOpened, onClose, onMessage }: { api: Api; onOpened(): void; onClose(): void; onMessage(m: string): void }) {
  const [list, setList] = useState<Snapshot[] | null>(null);
  useEffect(() => { api.snapshots().then(setList).catch(() => setList([])); }, [api]);
  return (
    <aside className="drawer glass" aria-label="Snapshot history">
      <div className="modal-head"><h2>History</h2><button className="icon-btn ghost" aria-label="Close" onClick={onClose}><Icon name="close" /></button></div>
      <p className="hint pad">TekSheet keeps a snapshot each time you save, and every few minutes while you work. Restoring never touches your file: it makes a copy next to it.</p>
      <ul className="snap-list">
        {list === null ? <li className="muted pad">Loading…</li> : list.length === 0 ? <li className="muted pad">No snapshots yet. Save the file once to start its history.</li> : list.map((s) => (
          <li key={s.file + s.when} className="snap">
            <div><b>{s.when}</b><div className="muted small">{s.reason === "save" ? "Saved" : s.reason === "auto" ? "While working" : "Restore"} · {fmtBytes(s.bytes)}</div></div>
            <div className="row-btns">
              <button className="btn ghost small" onClick={() => void api.snapshotOpen(s.file).then(onOpened).catch((e) => onMessage(String(e)))}>Look</button>
              <button className="btn small" onClick={() => void api.snapshotRestore(s.file, s.when).then((p) => onMessage(`Restored as ${baseName(p)}`)).catch((e) => onMessage(String(e)))}>Restore as copy</button>
            </div>
          </li>
        ))}
      </ul>
    </aside>
  );
}

// ---------------- Recovery after a crash ----------------
export function RecoveryDialog({ api, entries, onRecovered, onClose }: { api: Api; entries: RecoveryEntry[]; onRecovered(): void; onClose(): void }) {
  const [left, setLeft] = useState(entries);
  return (
    <Modal title="Unsaved work found" onClose={onClose}>
      <p>TekSheet closed before these were saved. You can bring them back.</p>
      <ul className="snap-list">{left.map((e) => (
        <li key={e.id} className="snap">
          <div><b>{e.meta.doc ? baseName(e.meta.doc) : "Untitled workbook"}</b><div className="muted small">{e.meta.when}</div></div>
          <div className="row-btns">
            <button className="btn small" onClick={() => void api.recover(e.id).then(() => { onRecovered(); onClose(); })}>Recover</button>
            <button className="btn ghost small" onClick={() => void api.discardRecovery(e.id).then(() => setLeft((l) => l.filter((x) => x.id !== e.id)))}>Discard</button>
          </div>
        </li>
      ))}</ul>
      {left.length === 0 ? <p className="muted">Nothing left to recover.</p> : null}
    </Modal>
  );
}

// ---------------- Data validation ----------------
type RuleType = "list" | "whole" | "decimal" | "date" | "textLength" | "custom";
const OPS: [string, string][] = [["between", "between"], ["notBetween", "not between"], ["equal", "equal to"], ["notEqual", "not equal to"], ["greaterThan", "greater than"], ["lessThan", "less than"], ["greaterThanOrEqual", "at least"], ["lessThanOrEqual", "at most"]];
export function ValidationDialog({ api, rect, onDone, onClose }: { api: Api; rect: Rect; onDone(m: string): void; onClose(): void }) {
  const [type, setType] = useState<RuleType>("list");
  const [values, setValues] = useState("Yes, No");
  const [op, setOp] = useState("between");
  const [a, setA] = useState("");
  const [b, setB] = useState("");
  const [formula, setFormula] = useState("");
  const [msg, setMsg] = useState({ title: "", message: "" });
  const [style, setStyle] = useState("stop");
  const [err, setErr] = useState("");
  const save = async () => {
    const rule = type === "list" ? { type, values: values.startsWith("=") ? [] : values.split(",").map((x) => x.trim()).filter(Boolean), source: values.startsWith("=") ? values.slice(1) : null }
      : type === "custom" ? { type, formula } : { type, op, a, b: b || null };
    const validation = { range: rect, rule, allow_blank: true, input_title: msg.title, input_message: msg.message, error_title: "", error_message: "", error_style: style };
    try { await api.apply({ op: "setValidation", validation }); onDone(`Validation added to ${rectLabel(rect)}`); onClose(); } catch (e) { setErr(String(e)); }
  };
  const remove = async () => { await api.apply({ op: "removeValidation", sheet: rect.sheet, rect }); onDone("Validation removed"); onClose(); };
  return (
    <Modal title={`Data validation · ${rectLabel(rect)}`} onClose={onClose}>
      <div className="form-col">
        <label>Allow
          <select value={type} onChange={(e) => setType(e.target.value as RuleType)}>
            <option value="list">A list of choices</option><option value="whole">Whole numbers</option><option value="decimal">Numbers</option>
            <option value="date">Dates</option><option value="textLength">Text of a certain length</option><option value="custom">A formula that must be TRUE</option>
          </select>
        </label>
        {type === "list" ? <label>Choices (comma separated, or a range like =$H$2:$H$9)<input value={values} onChange={(e) => setValues(e.target.value)} /></label>
          : type === "custom" ? <label>Formula<input value={formula} placeholder="=A2>0" onChange={(e) => setFormula(e.target.value)} /></label>
          : <div className="form-row">
              <select aria-label="Condition" value={op} onChange={(e) => setOp(e.target.value)}>{OPS.map(([v, l]) => <option key={v} value={v}>{l}</option>)}</select>
              <input aria-label="Value" value={a} placeholder={type === "date" ? "2026-01-01" : "0"} onChange={(e) => setA(e.target.value)} />
              {op === "between" || op === "notBetween" ? <input aria-label="Second value" value={b} placeholder={type === "date" ? "2026-12-31" : "100"} onChange={(e) => setB(e.target.value)} /> : null}
            </div>}
        <label>Tip shown when the cell is picked (optional)<input value={msg.message} onChange={(e) => setMsg({ ...msg, message: e.target.value })} /></label>
        <label>When someone types something else
          <select value={style} onChange={(e) => setStyle(e.target.value)}><option value="stop">Stop them</option><option value="warning">Warn, but let them</option><option value="information">Just tell them</option></select>
        </label>
        {err ? <p className="warn-text">{err}</p> : null}
        <div className="row-btns"><button className="btn" onClick={() => void save()}>Apply</button><button className="btn ghost" onClick={() => void remove()}>Remove validation</button></div>
      </div>
    </Modal>
  );
}

// ---------------- Conditional formatting ----------------
type CfKind = "scale3" | "scale2" | "bar" | "gt" | "lt" | "between" | "eq" | "text" | "dup" | "blank";
export function cfLabel(item: { range?: string; cf_rule?: Record<string, unknown> }): string {
  const r = item.cf_rule ?? {};
  const t = String(r.type ?? Object.keys(r)[0] ?? "Rule");
  const names: Record<string, string> = { ColorScale: "Colour scale", DataBar: "Data bar", CellIs: "Highlight cells", Text: "Text contains", DuplicateValues: "Duplicates", UniqueValues: "Unique values", Blanks: "Blank cells", Formula: "Formula", Top10: "Top / bottom", AboveAverage: "Above / below average", IconSet: "Icon set" };
  const op = r.operator ? ` ${String(r.operator).replace(/([A-Z])/g, " $1").trim().toLowerCase()} ${r.formula ?? r.value ?? ""}` : "";
  return (names[t] ?? t) + op;
}
export function CfDialog({ api, rect, sheet, onDone, onClose }: { api: Api; rect: Rect; sheet: SheetInfo; onDone(m: string): void; onClose(): void }) {
  const [kind, setKind] = useState<CfKind>("scale3");
  const [v1, setV1] = useState("");
  const [v2, setV2] = useState("");
  const [fill, setFill] = useState("#5C2615");
  const [bar, setBar] = useState("#D9A441");
  const [list, setList] = useState<{ range?: string; cf_rule?: Record<string, unknown> }[]>([]);
  const [err, setErr] = useState("");
  const load = () => api.apply<typeof list>({ op: "listCf", sheet: sheet.index }).then((l) => setList(Array.isArray(l) ? l : [])).catch(() => setList([]));
  useEffect(() => { void load(); }, []); // eslint-disable-line react-hooks/exhaustive-deps
  const range = rectLabel(rect);
  const fmt = { font: { b: true }, fill: { color: fill }, border: null, num_fmt: null, alignment: null };
  const rule = (): unknown => {
    switch (kind) {
      case "scale3": return { type: "ColorScale", thresholds: [{ cfvo: "Min", color: "#F8696B" }, { cfvo: { Percentile: 50 }, color: "#FFEB84" }, { cfvo: "Max", color: "#63BE7B" }] };
      case "scale2": return { type: "ColorScale", thresholds: [{ cfvo: "Min", color: "#3A1E14" }, { cfvo: "Max", color: "#D9A441" }] };
      case "bar": return { type: "DataBar", min: null, max: null, positive_color: bar, negative_color: "#E5573B", is_gradient: false, show_value: true };
      case "gt": return { type: "CellIs", operator: "GreaterThan", formula: v1, formula2: null, format: fmt, stop_if_true: false };
      case "lt": return { type: "CellIs", operator: "LessThan", formula: v1, formula2: null, format: fmt, stop_if_true: false };
      case "eq": return { type: "CellIs", operator: "Equal", formula: v1, formula2: null, format: fmt, stop_if_true: false };
      case "between": return { type: "CellIs", operator: "Between", formula: v1, formula2: v2, format: fmt, stop_if_true: false };
      case "text": return { type: "Text", operator: "Contains", value: v1, format: fmt, stop_if_true: false };
      case "dup": return { type: "DuplicateValues", format: fmt, stop_if_true: false };
      case "blank": return { type: "Blanks", format: fmt, stop_if_true: false };
    }
  };
  const add = async () => {
    try { await api.apply({ op: "addCf", sheet: sheet.index, range: range.replace(/\$/g, ""), rule: rule() }); onDone(`Rule added to ${range}`); void load(); } catch (e) { setErr(String(e)); }
  };
  const needs1 = ["gt", "lt", "eq", "between", "text"].includes(kind);
  return (
    <Modal title={`Conditional formatting · ${range}`} onClose={onClose}>
      <div className="form-col">
        <label>Rule
          <select value={kind} onChange={(e) => setKind(e.target.value as CfKind)}>
            <option value="scale3">Colour scale: red · yellow · green</option><option value="scale2">Colour scale: dark · gold</option><option value="bar">Data bars</option>
            <option value="gt">Highlight values greater than…</option><option value="lt">Highlight values less than…</option><option value="between">Highlight values between…</option>
            <option value="eq">Highlight values equal to…</option><option value="text">Highlight text that contains…</option><option value="dup">Highlight duplicates</option><option value="blank">Highlight blank cells</option>
          </select>
        </label>
        {needs1 ? <div className="form-row"><input aria-label="Value" value={v1} onChange={(e) => setV1(e.target.value)} placeholder="Value" />{kind === "between" ? <input aria-label="Second value" value={v2} onChange={(e) => setV2(e.target.value)} placeholder="and" /> : null}</div> : null}
        {kind === "bar" ? <label className="pick">Bar colour <input type="color" value={bar} onChange={(e) => setBar(e.target.value.toUpperCase())} /></label> : null}
        {!kind.startsWith("scale") && kind !== "bar" ? <label className="pick">Highlight colour <input type="color" value={fill} onChange={(e) => setFill(e.target.value.toUpperCase())} /></label> : null}
        {err ? <p className="warn-text">{err}</p> : null}
        <div className="row-btns"><button className="btn" onClick={() => void add()}>Add rule</button></div>
        <h3>Rules on this sheet</h3>
        {list.length ? <ul className="snap-list">{list.map((it, i) => (
          <li key={i} className="snap"><div><b>{it.range}</b><div className="muted small">{cfLabel(it)}</div></div>
            <button className="btn ghost small" onClick={() => void api.apply({ op: "deleteCf", sheet: sheet.index, index: i }).then(() => { onDone("Rule removed"); void load(); })}>Remove</button></li>
        ))}</ul> : <p className="muted">None yet.</p>}
      </div>
    </Modal>
  );
}

// ---------------- Filter ----------------
export function FilterDialog({ api, range, col, current, onApply, onClear, onClose }: { api: Api; range: Rect; col: number; current: unknown; onApply(colFilter: unknown): void; onClear(): void; onClose(): void }) {
  const [values, setValues] = useState<string[] | null>(null);
  const [picked, setPicked] = useState<Set<string>>(new Set());
  const [mode, setMode] = useState<"values" | "condition">("values");
  const [op, setOp] = useState("contains");
  const [val, setVal] = useState("");
  const [q, setQ] = useState("");
  useEffect(() => {
    api.apply<string[]>({ op: "distinct", rect: { ...range, row: range.row + 1 }, col }).then((v) => {
      setValues(v);
      const cur = current as { type?: string; values?: string[] } | undefined;
      setPicked(new Set(cur?.type === "values" && cur.values ? cur.values : v));
    }).catch(() => setValues([]));
  }, [api, range, col, current]);
  const shown = (values ?? []).filter((v) => v.toLowerCase().includes(q.toLowerCase()));
  return (
    <Modal title={`Filter column ${colName(col)}`} onClose={onClose}>
      <div className="seg"><button className={mode === "values" ? "on" : ""} onClick={() => setMode("values")}>Pick values</button><button className={mode === "condition" ? "on" : ""} onClick={() => setMode("condition")}>Condition</button></div>
      {mode === "values" ? (
        <div className="form-col">
          <input placeholder="Search values" aria-label="Search values" value={q} onChange={(e) => setQ(e.target.value)} />
          <div className="row-btns"><button className="btn ghost small" onClick={() => setPicked(new Set(values ?? []))}>All</button><button className="btn ghost small" onClick={() => setPicked(new Set())}>None</button></div>
          <div className="value-list">{values === null ? <span className="muted">Loading…</span> : shown.map((v) => (
            <label key={v} className="check"><input type="checkbox" checked={picked.has(v)} onChange={(e) => { const n = new Set(picked); if (e.target.checked) n.add(v); else n.delete(v); setPicked(n); }} /> {v === "" ? <i className="muted">(blank)</i> : v}</label>
          ))}</div>
        </div>
      ) : (
        <div className="form-row">
          <select aria-label="Condition" value={op} onChange={(e) => setOp(e.target.value)}>
            {[["contains", "contains"], ["notContains", "does not contain"], ["eq", "equals"], ["ne", "does not equal"], ["begins", "begins with"], ["ends", "ends with"], ["gt", "greater than"], ["ge", "at least"], ["lt", "less than"], ["le", "at most"]].map(([v, l]) => <option key={v} value={v}>{l}</option>)}
          </select>
          <input aria-label="Value" value={val} onChange={(e) => setVal(e.target.value)} />
        </div>
      )}
      <div className="row-btns">
        <button className="btn" onClick={() => { onApply(mode === "values" ? { type: "values", values: [...picked] } : { type: "condition", op, value: val }); onClose(); }}>Apply</button>
        <button className="btn ghost" onClick={() => { onClear(); onClose(); }}>Turn filter off</button>
      </div>
    </Modal>
  );
}

// ---------------- Simple message / question ----------------
export function MessageDialog({ title, message, buttons, onClose }: { title: string; message: string; buttons: { label: string; primary?: boolean; run(): void }[]; onClose(): void }) {
  return (
    <Modal title={title} onClose={onClose}>
      <p className="pre-wrap">{message}</p>
      <div className="row-btns">{buttons.map((b) => <button key={b.label} className={"btn" + (b.primary ? "" : " ghost")} onClick={() => { onClose(); b.run(); }}>{b.label}</button>)}</div>
    </Modal>
  );
}
