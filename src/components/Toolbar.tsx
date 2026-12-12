import { useEffect, useRef, useState } from "react";
import type { DrawStyle } from "../lib/types";
import { baseName } from "../lib/format";
import { Icon } from "./Icon";

export const NUMBER_FORMATS: { label: string; fmt: string }[] = [
  { label: "General", fmt: "general" },
  { label: "Number", fmt: "#,##0.00" },
  { label: "Currency", fmt: "$#,##0.00" },
  { label: "Percent", fmt: "0.00%" },
  { label: "Date", fmt: "yyyy-mm-dd" },
  { label: "Date & time", fmt: "yyyy-mm-dd hh:mm" },
  { label: "Time", fmt: "hh:mm:ss" },
  { label: "Scientific", fmt: "0.00E+00" },
  { label: "Text", fmt: "@" },
];
const SWATCHES = ["", "#D9A441", "#E5573B", "#5C2615", "#3A1E14", "#00AA00", "#005500", "#00FF7F", "#2F6FB5", "#7A4FB5", "#FFFFFF", "#F2F2F2", "#7F7F7F", "#000000", "#FFF2CC", "#FCE4D6", "#E2EFDA", "#DDEBF7"];

export interface ToolbarProps {
  style: DrawStyle | null; canUndo: boolean; canRedo: boolean; recent: string[]; hasFilter: boolean; frozen: boolean;
  run(cmd: string, arg?: string): void;
}

function Menu({ label, icon, children, title }: { label?: string; icon: string; title: string; children: (close: () => void) => React.ReactNode }) {
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    const off = (e: MouseEvent) => { if (!ref.current?.contains(e.target as Node)) setOpen(false); };
    window.addEventListener("mousedown", off);
    return () => window.removeEventListener("mousedown", off);
  }, [open]);
  return (
    <div className="menu" ref={ref}>
      <button className={"tool" + (label ? " wide" : "")} title={title} aria-label={title} aria-expanded={open} onClick={() => setOpen((o) => !o)}>
        <Icon name={icon} />{label ? <span>{label}</span> : null}<Icon name="down" />
      </button>
      {open ? <div className="menu-pop glass" role="menu">{children(() => setOpen(false))}</div> : null}
    </div>
  );
}

function Swatches({ onPick }: { onPick(c: string): void }) {
  return (
    <div className="swatches">
      {SWATCHES.map((c) => (
        <button key={c || "none"} className="swatch" title={c || "No colour"} aria-label={c || "No colour"} style={{ background: c || "transparent" }} onClick={() => onPick(c)}>{c ? "" : "∅"}</button>
      ))}
      <label className="swatch custom" title="Pick any colour">+<input type="color" onChange={(e) => onPick(e.target.value.toUpperCase())} /></label>
    </div>
  );
}

export function Toolbar({ style, canUndo, canRedo, recent, hasFilter, frozen, run }: ToolbarProps) {
  const fmt = NUMBER_FORMATS.find((f) => f.fmt === (style?.num_fmt || "general"))?.fmt ?? "custom";
  const T = ({ cmd, icon, title, on, disabled, arg }: { cmd: string; icon: string; title: string; on?: boolean; disabled?: boolean; arg?: string }) => (
    <button className={"tool" + (on ? " on" : "")} title={title} aria-label={title} aria-pressed={on} disabled={disabled} onClick={() => run(cmd, arg)}><Icon name={icon} /></button>
  );
  return (
    <div className="toolbar glass" role="toolbar" aria-label="Formatting">
      <Menu icon="file" label="File" title="File">
        {(close) => (
          <div className="menu-list">
            {[["new", "New workbook", "Ctrl+N"], ["open", "Open…", "Ctrl+O"], ["save", "Save", "Ctrl+S"], ["saveAs", "Save as…", "Ctrl+Shift+S"], ["history", "Snapshot history…", ""], ["recovery", "Recover unsaved work…", ""]].map(([c, l, k]) => (
              <button key={c} role="menuitem" onClick={() => { close(); run(c); }}><span>{l}</span><kbd>{k}</kbd></button>
            ))}
            <div className="menu-head">Recent files</div>
            {recent.length ? recent.map((r) => (
              <button key={r} role="menuitem" title={r} onClick={() => { close(); run("openRecent", r); }}><Icon name="recent" /><span className="ellipsis">{baseName(r)}</span></button>
            )) : <div className="muted small pad">Nothing yet</div>}
          </div>
        )}
      </Menu>
      <span className="tsep" />
      <T cmd="undo" icon="undo" title="Undo (Ctrl+Z)" disabled={!canUndo} />
      <T cmd="redo" icon="redo" title="Redo (Ctrl+Y)" disabled={!canRedo} />
      <span className="tsep" />
      <select className="tool-select" aria-label="Number format" value={fmt} onChange={(e) => run("numFmt", e.target.value)}>
        {NUMBER_FORMATS.map((f) => <option key={f.fmt} value={f.fmt}>{f.label}</option>)}
        {fmt === "custom" ? <option value="custom">{style?.num_fmt}</option> : null}
      </select>
      <T cmd="numFmt" arg="$#,##0.00" icon="money" title="Currency" />
      <T cmd="numFmt" arg="0%" icon="percent" title="Percent" />
      <span className="tsep" />
      <T cmd="bold" icon="bold" title="Bold (Ctrl+B)" on={style?.b} />
      <T cmd="italic" icon="italic" title="Italic (Ctrl+I)" on={style?.i} />
      <T cmd="underline" icon="underline" title="Underline (Ctrl+U)" on={style?.u} />
      <T cmd="strike" icon="strike" title="Strikethrough" on={style?.strike} />
      <Menu icon="text" title="Text colour">{(close) => <Swatches onPick={(c) => { close(); run("textColor", c); }} />}</Menu>
      <Menu icon="fill" title="Fill colour">{(close) => <Swatches onPick={(c) => { close(); run("fillColor", c); }} />}</Menu>
      <span className="tsep" />
      <T cmd="align" arg="left" icon="left" title="Align left" on={style?.h === "left"} />
      <T cmd="align" arg="center" icon="center" title="Center" on={style?.h === "center"} />
      <T cmd="align" arg="right" icon="right" title="Align right" on={style?.h === "right"} />
      <T cmd="wrap" icon="wrap" title="Wrap text" on={style?.wrap} />
      <Menu icon="border" title="Borders">
        {(close) => (
          <div className="menu-list">
            {[["All", "All borders"], ["Outer", "Outside borders"], ["Inner", "Inside borders"], ["Top", "Top"], ["Bottom", "Bottom"], ["Left", "Left"], ["Right", "Right"], ["thick", "Thick outside"], ["None", "No borders"]].map(([k, l]) => (
              <button key={k} role="menuitem" onClick={() => { close(); run("border", k); }}>{l}</button>
            ))}
          </div>
        )}
      </Menu>
      <T cmd="merge" icon="merge" title="Merge cells (again to unmerge)" />
      <T cmd="freeze" icon="freeze" title={frozen ? "Unfreeze panes" : "Freeze panes above and left of the selected cell"} on={frozen} />
      <span className="tsep" />
      <T cmd="sort" arg="asc" icon="sortAsc" title="Sort A → Z" />
      <T cmd="sort" arg="desc" icon="sortDesc" title="Sort Z → A" />
      <T cmd="filter" icon="filter" title="Filter" on={hasFilter} />
      <T cmd="validation" icon="check" title="Data validation" />
      <T cmd="cf" icon="cf" title="Conditional formatting" />
      <span className="tsep" />
      <T cmd="find" icon="search" title="Find & Replace (Ctrl+F / Ctrl+H)" />
      <T cmd="palette" icon="palette" title="Command palette (Ctrl+K)" />
      <T cmd="history" icon="history" title="Snapshot history" />
    </div>
  );
}
