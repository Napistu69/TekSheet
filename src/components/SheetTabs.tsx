import { useEffect, useRef, useState } from "react";
import type { SheetInfo } from "../lib/types";
import { Icon } from "./Icon";

const TAB_COLOURS = ["", "#E5573B", "#D9A441", "#00AA00", "#00FF7F", "#2F6FB5", "#7A4FB5", "#C0392B", "#7F7F7F"];

interface Props {
  sheets: SheetInfo[]; active: number;
  onSelect(i: number): void; onAdd(): void; onRename(i: number, name: string): void; onDelete(i: number): void;
  onDuplicate(i: number): void; onMove(i: number, to: number): void; onColor(i: number, c: string): void; onHide(i: number, hidden: boolean): void;
}

export function SheetTabs(p: Props) {
  const [renaming, setRenaming] = useState<number | null>(null);
  const [name, setName] = useState("");
  const [menu, setMenu] = useState<{ i: number; x: number; y: number } | null>(null);
  const [dragFrom, setDragFrom] = useState<number | null>(null);
  const menuRef = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!menu) return;
    const off = (e: MouseEvent) => { if (!menuRef.current?.contains(e.target as Node)) setMenu(null); };
    window.addEventListener("mousedown", off);
    return () => window.removeEventListener("mousedown", off);
  }, [menu]);
  const visible = p.sheets.filter((s) => !s.hidden);
  const hidden = p.sheets.filter((s) => s.hidden);
  const commit = () => { if (renaming !== null && name.trim()) p.onRename(renaming, name.trim()); setRenaming(null); };

  return (
    <div className="tabs" role="tablist" aria-label="Sheets">
      <button className="tool" title="Add sheet" aria-label="Add sheet" onClick={p.onAdd}><Icon name="plus" /></button>
      <div className="tab-strip">
        {visible.map((s) => (
          <div
            key={s.id}
            role="tab"
            aria-selected={s.index === p.active}
            tabIndex={0}
            className={"tab" + (s.index === p.active ? " on" : "")}
            style={s.color ? ({ "--tab": s.color } as React.CSSProperties) : undefined}
            draggable={renaming === null}
            onDragStart={() => setDragFrom(s.index)}
            onDragOver={(e) => e.preventDefault()}
            onDrop={() => { if (dragFrom !== null && dragFrom !== s.index) p.onMove(dragFrom, s.index); setDragFrom(null); }}
            onClick={() => p.onSelect(s.index)}
            onKeyDown={(e) => { if (e.key === "Enter") p.onSelect(s.index); if (e.key === "F2") { setRenaming(s.index); setName(s.name); } }}
            onDoubleClick={() => { setRenaming(s.index); setName(s.name); }}
            onContextMenu={(e) => { e.preventDefault(); setMenu({ i: s.index, x: e.clientX, y: e.clientY }); }}
          >
            {renaming === s.index ? (
              <input autoFocus className="tab-input" value={name} aria-label="Sheet name" onChange={(e) => setName(e.target.value)} onBlur={commit}
                onKeyDown={(e) => { if (e.key === "Enter") commit(); if (e.key === "Escape") setRenaming(null); e.stopPropagation(); }} />
            ) : <span className="ellipsis">{s.name}</span>}
          </div>
        ))}
      </div>
      {menu ? (
        <div ref={menuRef} className="menu-pop glass tab-menu" role="menu" style={{ left: menu.x, bottom: window.innerHeight - menu.y + 6 }}>
          <div className="menu-list">
            <button role="menuitem" onClick={() => { const s = p.sheets[menu.i]; setRenaming(menu.i); setName(s.name); setMenu(null); }}>Rename</button>
            <button role="menuitem" onClick={() => { p.onDuplicate(menu.i); setMenu(null); }}>Duplicate</button>
            <button role="menuitem" disabled={menu.i === 0} onClick={() => { p.onMove(menu.i, menu.i - 1); setMenu(null); }}>Move left</button>
            <button role="menuitem" disabled={menu.i >= p.sheets.length - 1} onClick={() => { p.onMove(menu.i, menu.i + 1); setMenu(null); }}>Move right</button>
            <button role="menuitem" disabled={visible.length <= 1} onClick={() => { p.onHide(menu.i, true); setMenu(null); }}>Hide</button>
            {hidden.map((h) => <button key={h.id} role="menuitem" onClick={() => { p.onHide(h.index, false); setMenu(null); }}>Unhide “{h.name}”</button>)}
            <button role="menuitem" className="danger" disabled={visible.length <= 1} onClick={() => { p.onDelete(menu.i); setMenu(null); }}>Delete…</button>
            <div className="menu-head">Tab colour</div>
            <div className="swatches">
              {TAB_COLOURS.map((c) => <button key={c || "none"} className="swatch" aria-label={c || "No colour"} title={c || "No colour"} style={{ background: c || "transparent" }} onClick={() => { p.onColor(menu.i, c); setMenu(null); }}>{c ? "" : "∅"}</button>)}
            </div>
          </div>
        </div>
      ) : null}
    </div>
  );
}
