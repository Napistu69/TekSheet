// The sheet itself: a canvas that draws only what is on screen, sharp at any display scaling.
import { useCallback, useEffect, useImperativeHandle, useLayoutEffect, useMemo, useRef, useState, forwardRef } from "react";
import type { Api } from "../lib/api";
import type { CellView, DrawStyle, Merge, Rect, SheetInfo, SheetLayout, Viewport } from "../lib/types";
import { Axis, MAX_COL, MAX_ROW, colName, extendTo, fillTarget, single, type Sel } from "../lib/grid";
import { contrastRatio, readableOn, type ThemeVars } from "../lib/theme";

type Cached = CellView & { st: DrawStyle };
export interface GridHandle { cellBox(row: number, col: number): { x: number; y: number; w: number; h: number } | null; pageRows(): number; focus(): void }

interface Props {
  api: Api; sheet: SheetInfo; layout: SheetLayout; revision: number; sel: Sel; theme: ThemeVars; font: string; fontSize: number;
  copyRect: Rect | null; editing: boolean; pointMode: boolean;
  onSel(s: Sel): void; onEdit(): void; onPointRef(row: number, col: number, extend: boolean): void;
  onFill(source: Rect, to: Rect): void; onResizeCol(col: number, width: number): void; onResizeRow(row: number, height: number): void;
  onContext(x: number, y: number): void; onKey(e: React.KeyboardEvent): void;
  /** Drawn over the active cell (the cell editor or a dropdown button). Gets the cell's box in grid pixels. */
  overlay?(box: { x: number; y: number; w: number; h: number }): React.ReactNode;
}

const ck = (r: number, c: number) => r * 16_385 + c;
const HANDLE = 7;

type Drag =
  | { kind: "select"; } | { kind: "rows"; from: number } | { kind: "cols"; from: number }
  | { kind: "resizeCol"; col: number; start: number; size: number; now: number }
  | { kind: "resizeRow"; row: number; start: number; size: number; now: number }
  | { kind: "fill"; source: Rect; to: Rect | null } | { kind: "point" };

export const Grid = forwardRef<GridHandle, Props>(function Grid(p, ref) {
  const wrap = useRef<HTMLDivElement>(null);
  const scroller = useRef<HTMLDivElement>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const [size, setSize] = useState({ w: 800, h: 500 });
  const [scroll, setScroll] = useState({ x: 0, y: 0 });
  const [extent, setExtent] = useState({ rows: 200, cols: 40 });
  const cache = useRef(new Map<number, Cached>());
  const merges = useRef<Merge[]>([]);
  const [paintTick, setPaintTick] = useState(0);
  const drag = useRef<Drag | null>(null);
  const [dragView, setDragView] = useState<Drag | null>(null);
  const reqId = useRef(0);

  const rows = useMemo(() => Axis.fromLayout(p.layout, true), [p.layout]);
  const cols = useMemo(() => Axis.fromLayout(p.layout, false), [p.layout]);
  const fr = p.sheet.frozen_rows, fc = p.sheet.frozen_cols;
  const hdrH = Math.round(p.fontSize * 1.75);
  const hdrW = Math.max(46, Math.round(p.fontSize * 0.62 * String(Math.max(extent.rows, 1000)).length + 22));
  const frozenH = fr > 0 ? rows.pos(fr + 1) : 0;
  const frozenW = fc > 0 ? cols.pos(fc + 1) : 0;

  // Screen position of a row/column start (frozen ones do not scroll).
  const rowY = useCallback((r: number) => hdrH + rows.pos(r) - (r <= fr ? 0 : scroll.y), [hdrH, rows, fr, scroll.y]);
  const colX = useCallback((c: number) => hdrW + cols.pos(c) - (c <= fc ? 0 : scroll.x), [hdrW, cols, fc, scroll.x]);
  const rowAt = useCallback((y: number) => (y - hdrH < frozenH ? rows.indexAt(y - hdrH) : rows.indexAt(y - hdrH + scroll.y)), [hdrH, frozenH, rows, scroll.y]);
  const colAt = useCallback((x: number) => (x - hdrW < frozenW ? cols.indexAt(x - hdrW) : cols.indexAt(x - hdrW + scroll.x)), [hdrW, frozenW, cols, scroll.x]);

  const visible = useMemo(() => {
    const r0 = rows.indexAt(frozenH + scroll.y), r1 = rows.indexAt(scroll.y + size.h - hdrH) + 1;
    const c0 = cols.indexAt(frozenW + scroll.x), c1 = cols.indexAt(scroll.x + size.w - hdrW) + 1;
    return { r0: Math.max(fr + 1, r0), r1: Math.min(MAX_ROW, r1), c0: Math.max(fc + 1, c0), c1: Math.min(MAX_COL, c1) };
  }, [rows, cols, scroll, size, hdrH, hdrW, frozenH, frozenW, fr, fc]);

  const boxOf = (row: number, col: number) => {
    const m = merges.current.find((g) => row >= g.row && row <= g.row2 && col >= g.col && col <= g.col2);
    const r0 = m ? m.row : row, c0 = m ? m.col : col, r2 = m ? m.row2 : row, c2 = m ? m.col2 : col;
    const x = colX(c0), y = rowY(r0);
    return { x, y, w: colX(c2) + cols.size(c2) - x, h: rowY(r2) + rows.size(r2) - y };
  };
  useImperativeHandle(ref, () => ({
    cellBox: boxOf,
    pageRows: () => Math.max(1, Math.floor((size.h - hdrH - frozenH) / rows.def) - 1),
    focus: () => scroller.current?.focus(),
  }), [colX, rowY, cols, rows, size.h, hdrH, frozenH]);

  // Keep the canvas the size of the visible area.
  useLayoutEffect(() => {
    const el = scroller.current!;
    const ro = new ResizeObserver(() => setSize({ w: el.clientWidth, h: el.clientHeight }));
    ro.observe(el);
    setSize({ w: el.clientWidth, h: el.clientHeight });
    return () => ro.disconnect();
  }, []);

  // Grow the scrollable area as the user scrolls, so huge sheets stay quick.
  useEffect(() => {
    setExtent((e) => ({
      rows: Math.min(MAX_ROW, Math.max(e.rows, p.sheet.max_row + 60, visible.r1 + 120)),
      cols: Math.min(MAX_COL, Math.max(e.cols, p.sheet.max_col + 12, visible.c1 + 20)),
    }));
  }, [visible.r1, visible.c1, p.sheet.max_row, p.sheet.max_col]);

  // Fetch the cells on screen from the engine (main area plus any frozen strips).
  useEffect(() => {
    const id = ++reqId.current;
    const s = p.sheet.index;
    const blocks: Rect[] = [{ sheet: s, row: visible.r0, col: visible.c0, row2: visible.r1, col2: visible.c1 }];
    if (fr > 0) blocks.push({ sheet: s, row: 1, col: visible.c0, row2: fr, col2: visible.c1 });
    if (fc > 0) blocks.push({ sheet: s, row: visible.r0, col: 1, row2: visible.r1, col2: fc });
    if (fr > 0 && fc > 0) blocks.push({ sheet: s, row: 1, col: 1, row2: fr, col2: fc });
    void Promise.all(blocks.map((rect) => p.api.apply<Viewport>({ op: "viewport", rect }))).then((vps) => {
      if (id !== reqId.current) return;
      const m = new Map<number, Cached>();
      const mg: Merge[] = [];
      for (const vp of vps) {
        for (const c of vp.cells) m.set(ck(c.r, c.c), { ...c, st: vp.styles[c.s] });
        for (const g of vp.merges) if (!mg.some((x) => x.row === g.row && x.col === g.col)) mg.push(g);
      }
      cache.current = m;
      merges.current = mg;
      setPaintTick((t) => t + 1);
    }).catch(() => {});
  }, [p.api, p.sheet.index, p.revision, visible.r0, visible.r1, visible.c0, visible.c1, fr, fc]);

  // Keep the active cell in view when it moves by keyboard.
  useEffect(() => {
    const el = scroller.current;
    if (!el || drag.current) return;
    const { row, col } = p.sel;
    if (row > fr) {
      const top = rows.pos(row) - frozenH, bottom = rows.pos(row) + rows.size(row) - (size.h - hdrH);
      if (top < el.scrollTop) el.scrollTop = Math.max(0, top);
      else if (bottom > el.scrollTop) el.scrollTop = bottom;
    }
    if (col > fc) {
      const left = cols.pos(col) - frozenW, right = cols.pos(col) + cols.size(col) - (size.w - hdrW);
      if (left < el.scrollLeft) el.scrollLeft = Math.max(0, left);
      else if (right > el.scrollLeft) el.scrollLeft = right;
    }
  }, [p.sel.row, p.sel.col]); // eslint-disable-line react-hooks/exhaustive-deps

  // ---------- painting ----------
  useEffect(() => {
    const cv = canvas.current;
    if (!cv) return;
    const dpr = window.devicePixelRatio || 1;
    const W = size.w, H = size.h;
    if (cv.width !== Math.round(W * dpr) || cv.height !== Math.round(H * dpr)) {
      cv.width = Math.round(W * dpr); cv.height = Math.round(H * dpr);
      cv.style.width = W + "px"; cv.style.height = H + "px";
    }
    const g = cv.getContext("2d");
    if (!g) return;
    const t = p.theme;
    g.setTransform(dpr, 0, 0, dpr, 0, 0);
    g.clearRect(0, 0, W, H);
    g.textBaseline = "middle";
    const px = (v: number) => Math.round(v * dpr) / dpr; // snap lines to device pixels
    const half = 0.5 / dpr;
    const baseSize = Math.max(10, p.fontSize - 1);
    const fontOf = (st: DrawStyle) => `${st.i ? "italic " : ""}${st.b ? "700 " : ""}${st.sz ? Math.round(st.sz * 1.15) : baseSize}px ${p.font}`;

    // Regions: [rowFrom, rowTo, colFrom, colTo, clip rect]
    const dataX = hdrW + frozenW, dataY = hdrH + frozenH;
    const regions: [number, number, number, number, number, number, number, number][] = [
      [visible.r0, visible.r1, visible.c0, visible.c1, dataX, dataY, W - dataX, H - dataY],
    ];
    if (fr > 0) regions.push([1, fr, visible.c0, visible.c1, dataX, hdrH, W - dataX, frozenH]);
    if (fc > 0) regions.push([visible.r0, visible.r1, 1, fc, hdrW, dataY, frozenW, H - dataY]);
    if (fr > 0 && fc > 0) regions.push([1, fr, 1, fc, hdrW, hdrH, frozenW, frozenH]);

    g.fillStyle = t.cellBg;
    g.fillRect(hdrW, hdrH, W - hdrW, H - hdrH);
    const covered = (r: number, c: number) => merges.current.some((m) => r >= m.row && r <= m.row2 && c >= m.col && c <= m.col2 && !(r === m.row && c === m.col));
    const mergeAt = (r: number, c: number) => merges.current.find((m) => r === m.row && c === m.col);

    for (const [ra, rb, ca, cb, cx, cy, cw, ch] of regions) {
      if (cw <= 0 || ch <= 0) continue;
      g.save();
      g.beginPath(); g.rect(cx, cy, cw, ch); g.clip();
      // grid lines
      g.strokeStyle = t.gridLine; g.lineWidth = 1 / dpr;
      g.beginPath();
      for (let c = ca; c <= cb + 1; c++) { if (cols.hidden(c)) continue; const x = px(colX(c)) + half; g.moveTo(x, cy); g.lineTo(x, cy + ch); }
      for (let r = ra; r <= rb + 1; r++) { if (rows.hidden(r)) continue; const y = px(rowY(r)) + half; g.moveTo(cx, y); g.lineTo(cx + cw, y); }
      g.stroke();
      // fills and data bars
      const texts: (() => void)[] = [];
      const borders: (() => void)[] = [];
      for (let r = ra; r <= rb; r++) {
        const rh = rows.size(r);
        if (rh === 0) continue;
        for (let c = ca; c <= cb; c++) {
          const cwid = cols.size(c);
          if (cwid === 0 || covered(r, c)) continue;
          const cell = cache.current.get(ck(r, c));
          if (!cell) continue;
          const m = mergeAt(r, c);
          const x = colX(c), y = rowY(r);
          const w = m ? colX(m.col2) + cols.size(m.col2) - x : cwid;
          const h = m ? rowY(m.row2) + rows.size(m.row2) - y : rh;
          const st = cell.st;
          if (st.fill) { g.fillStyle = st.fill; g.fillRect(px(x) + 1 / dpr, px(y) + 1 / dpr, px(w) - 1 / dpr, px(h) - 1 / dpr); }
          if (cell.bar) {
            const [frac, color] = cell.bar;
            g.globalAlpha = 0.78; g.fillStyle = color;
            g.fillRect(x + 2, y + 4, Math.max(0, (w - 4) * Math.min(1, Math.max(0, frac))), h - 8);
            g.globalAlpha = 1;
          }
          if (st.borders.some((b) => b)) borders.push(() => drawBorders(g, st.borders, px(x) + half, px(y) + half, px(w), px(h), dpr));
          if (cell.v === "") continue;
          texts.push(() => {
            let color = st.color || (st.fill ? readableOn(st.fill) : t.text);
            if (!st.fill && st.color && contrastRatio(st.color, t.bg2) < 2.2) color = t.text; // keep dark-on-dark readable
            g.fillStyle = color;
            g.font = fontOf(st);
            const align = st.h === "center" || st.h === "centerContinuous" ? "center" : st.h === "right" ? "right" : st.h === "left" ? "left" : cell.k === 1 ? "right" : cell.k === 3 || cell.k === 4 ? "center" : "left";
            // Text may run into empty cells to its right, like Excel.
            let clipW = w;
            if (align === "left" && !st.wrap && !m) {
              const need = g.measureText(cell.v).width + 8;
              for (let n = c + 1; clipW < need && n <= cb + 8 && !cache.current.has(ck(r, n)); n++) clipW += cols.size(n);
            }
            g.save();
            g.beginPath(); g.rect(x + 1, y + 1, clipW - 2, h - 2); g.clip();
            const pad = 4;
            const lines = st.wrap ? wrapText(g, cell.v, w - pad * 2) : [cell.v];
            const lh = baseSize * 1.3;
            const total = lh * lines.length;
            let ty = st.v === "top" ? y + lh / 2 + 2 : st.v === "center" ? y + h / 2 - total / 2 + lh / 2 : y + h - total + lh / 2 - 3;
            if (!st.wrap && st.v !== "top" && st.v !== "center") ty = y + h / 2 + 1; // single lines sit in the middle: easier to read
            for (const line of lines) {
              const tx = align === "right" ? x + w - pad : align === "center" ? x + w / 2 : x + pad;
              g.textAlign = align;
              g.fillText(line, tx, ty);
              if (st.u || st.strike) {
                const lw = g.measureText(line).width;
                const sx = align === "right" ? tx - lw : align === "center" ? tx - lw / 2 : tx;
                g.fillRect(sx, st.u ? ty + baseSize * 0.55 : ty, lw, 1);
              }
              ty += lh;
            }
            g.restore();
          });
        }
      }
      texts.forEach((f) => f());
      borders.forEach((f) => f());
      g.restore();
    }

    // Frozen-pane dividers
    g.fillStyle = t.accent2;
    if (fr > 0) g.fillRect(hdrW, px(hdrH + frozenH) - 1, W - hdrW, 2);
    if (fc > 0) g.fillRect(px(hdrW + frozenW) - 1, hdrH, 2, H - hdrH);

    // Selection
    const s = p.sel;
    const box = (r1: number, c1: number, r2: number, c2: number) => {
      const x1 = colX(c1), y1 = rowY(r1);
      return { x: x1, y: y1, w: colX(c2) + cols.size(c2) - x1, h: rowY(r2) + rows.size(r2) - y1 };
    };
    g.save();
    g.beginPath(); g.rect(hdrW, hdrH, W - hdrW, H - hdrH); g.clip();
    const sb = box(s.r1, s.c1, Math.min(s.r2, extent.rows + 2000), Math.min(s.c2, extent.cols + 200));
    g.fillStyle = t.selection;
    g.fillRect(sb.x, sb.y, sb.w, sb.h);
    const ab = box(s.row, s.col, s.row, s.col);
    const am = merges.current.find((m) => m.row === s.row && m.col === s.col);
    const act = am ? box(am.row, am.col, am.row2, am.col2) : ab;
    if (s.r1 !== s.r2 || s.c1 !== s.c2) { g.clearRect(act.x + 1, act.y + 1, act.w - 1, act.h - 1); g.fillStyle = t.cellBg; g.fillRect(act.x + 1, act.y + 1, act.w - 1, act.h - 1); redrawCell(s.row, s.col); }
    g.strokeStyle = t.accent2; g.lineWidth = 2;
    g.strokeRect(px(sb.x) + 0.5, px(sb.y) + 0.5, px(sb.w) - 1, px(sb.h) - 1);
    if (!p.editing) {
      g.fillStyle = t.accent2;
      g.fillRect(sb.x + sb.w - HANDLE / 2 - 1, sb.y + sb.h - HANDLE / 2 - 1, HANDLE, HANDLE);
      g.strokeStyle = t.cellBg; g.lineWidth = 1; g.strokeRect(sb.x + sb.w - HANDLE / 2 - 1, sb.y + sb.h - HANDLE / 2 - 1, HANDLE, HANDLE);
    }
    const dv = dragView;
    if (dv?.kind === "fill" && dv.to) {
      const fb = box(dv.to.row, dv.to.col, dv.to.row2, dv.to.col2);
      g.setLineDash([5, 3]); g.strokeStyle = t.accent2; g.lineWidth = 1.5; g.strokeRect(fb.x + 0.5, fb.y + 0.5, fb.w - 1, fb.h - 1); g.setLineDash([]);
    }
    if (p.copyRect && p.copyRect.sheet === p.sheet.index) {
      const cb2 = box(p.copyRect.row, p.copyRect.col, p.copyRect.row2, p.copyRect.col2);
      g.setLineDash([6, 4]); g.strokeStyle = t.accent; g.lineWidth = 2; g.strokeRect(cb2.x + 1, cb2.y + 1, cb2.w - 2, cb2.h - 2); g.setLineDash([]);
    }
    g.restore();

    // Headers
    g.fillStyle = t.header;
    g.fillRect(0, 0, W, hdrH);
    g.fillRect(0, hdrH, hdrW, H - hdrH);
    g.font = `600 ${Math.max(10, p.fontSize - 2)}px ${p.font}`;
    g.textAlign = "center";
    const drawColHeaders = (ca: number, cb: number, clipX: number, clipW: number) => {
      g.save(); g.beginPath(); g.rect(clipX, 0, clipW, hdrH); g.clip();
      for (let c = ca; c <= cb; c++) {
        const w = cols.size(c); if (w === 0) continue;
        const x = colX(c);
        const on = c >= s.c1 && c <= s.c2;
        if (on) { g.fillStyle = t.selection; g.fillRect(x, 0, w, hdrH); g.fillStyle = t.accent2; g.fillRect(x, hdrH - 2, w, 2); }
        g.fillStyle = on ? t.text : t.headerText;
        g.fillText(colName(c), x + w / 2, hdrH / 2 + 1);
        g.fillStyle = t.gridLine; g.fillRect(px(x + w), 0, 1 / dpr, hdrH);
      }
      g.restore();
    };
    const drawRowHeaders = (ra: number, rb: number, clipY: number, clipH: number) => {
      g.save(); g.beginPath(); g.rect(0, clipY, hdrW, clipH); g.clip();
      for (let r = ra; r <= rb; r++) {
        const h = rows.size(r); if (h === 0) continue;
        const y = rowY(r);
        const on = r >= s.r1 && r <= s.r2;
        if (on) { g.fillStyle = t.selection; g.fillRect(0, y, hdrW, h); g.fillStyle = t.accent2; g.fillRect(hdrW - 2, y, 2, h); }
        g.fillStyle = on ? t.text : t.headerText;
        g.fillText(String(r), hdrW / 2, y + h / 2 + 1);
        g.fillStyle = t.gridLine; g.fillRect(0, px(y + h), hdrW, 1 / dpr);
      }
      g.restore();
    };
    drawColHeaders(visible.c0, visible.c1, hdrW + frozenW, W - hdrW - frozenW);
    if (fc > 0) drawColHeaders(1, fc, hdrW, frozenW);
    drawRowHeaders(visible.r0, visible.r1, hdrH + frozenH, H - hdrH - frozenH);
    if (fr > 0) drawRowHeaders(1, fr, hdrH, frozenH);
    g.fillStyle = t.border;
    g.fillRect(0, px(hdrH) - 1 / dpr, W, 1 / dpr);
    g.fillRect(px(hdrW) - 1 / dpr, 0, 1 / dpr, H);
    // corner
    g.fillStyle = t.header; g.fillRect(0, 0, hdrW - 1 / dpr, hdrH - 1 / dpr);
    g.fillStyle = t.headerText; g.beginPath(); g.moveTo(hdrW - 6, hdrH - 14); g.lineTo(hdrW - 6, hdrH - 6); g.lineTo(hdrW - 14, hdrH - 6); g.closePath(); g.fill();

    if (dv?.kind === "resizeCol") { g.fillStyle = t.accent2; g.fillRect(colX(dv.col) + dv.now - 1, 0, 2, H); }
    if (dv?.kind === "resizeRow") { g.fillStyle = t.accent2; g.fillRect(0, rowY(dv.row) + dv.now - 1, W, 2); }

    function redrawCell(r: number, c: number) {
      const cell = cache.current.get(ck(r, c));
      if (!cell || !g) return;
      const b = am ? act : ab;
      if (cell.st.fill) { g.fillStyle = cell.st.fill; g.fillRect(b.x + 1, b.y + 1, b.w - 1, b.h - 1); }
      if (cell.v) {
        g.save(); g.beginPath(); g.rect(b.x + 1, b.y + 1, b.w - 2, b.h - 2); g.clip();
        g.font = fontOf(cell.st);
        g.fillStyle = cell.st.color || (cell.st.fill ? readableOn(cell.st.fill) : t.text);
        const right = cell.st.h === "right" || (!cell.st.h && cell.k === 1);
        const center = cell.st.h === "center" || (!cell.st.h && (cell.k === 3 || cell.k === 4));
        g.textAlign = right ? "right" : center ? "center" : "left";
        g.fillText(cell.v, right ? b.x + b.w - 4 : center ? b.x + b.w / 2 : b.x + 4, b.y + b.h / 2 + 1);
        g.restore();
      }
    }
  }, [paintTick, size, scroll, p.sel, p.theme, p.font, p.fontSize, p.copyRect, p.editing, dragView, rows, cols, visible, fr, fc, frozenH, frozenW, hdrH, hdrW, colX, rowY, extent, p.sheet.index]);

  // Redraw when the screen's scaling changes (e.g. moving the window to another monitor).
  useEffect(() => {
    let mq: MediaQueryList | null = null;
    const listen = () => {
      mq?.removeEventListener("change", listen);
      mq = window.matchMedia(`(resolution: ${window.devicePixelRatio}dppx)`);
      mq.addEventListener("change", listen);
      setPaintTick((t) => t + 1);
    };
    listen();
    return () => mq?.removeEventListener("change", listen);
  }, []);

  // ---------- mouse ----------
  const local = (e: { clientX: number; clientY: number }) => {
    const r = scroller.current!.getBoundingClientRect();
    return { x: e.clientX - r.left, y: e.clientY - r.top };
  };
  const nearColEdge = (x: number): number | null => {
    const c = colAt(x);
    const right = colX(c) + cols.size(c);
    if (Math.abs(x - right) <= 4) return c;
    const left = colX(c);
    if (Math.abs(x - left) <= 4 && c > 1) return cols.visibleFrom(c - 1, -1);
    return null;
  };
  const nearRowEdge = (y: number): number | null => {
    const r = rowAt(y);
    const bottom = rowY(r) + rows.size(r);
    if (Math.abs(y - bottom) <= 3) return r;
    if (Math.abs(y - rowY(r)) <= 3 && r > 1) return rows.visibleFrom(r - 1, -1);
    return null;
  };
  const onHandle = (x: number, y: number) => {
    const s = p.sel;
    const bx = colX(s.c2) + cols.size(s.c2), by = rowY(s.r2) + rows.size(s.r2);
    return Math.abs(x - bx) <= HANDLE && Math.abs(y - by) <= HANDLE;
  };

  const onMouseDown = (e: React.MouseEvent) => {
    if (e.button === 2) {
      const { x, y } = local(e);
      if (x > hdrW && y > hdrH) {
        const r = rowAt(y), c = colAt(x);
        const s = p.sel;
        if (!(r >= s.r1 && r <= s.r2 && c >= s.c1 && c <= s.c2)) p.onSel(single(r, c));
      }
      return;
    }
    if (e.button !== 0) return;
    const { x, y } = local(e);
    if (x >= size.w || y >= size.h) return; // native scrollbars
    e.preventDefault();
    scroller.current?.focus();
    if (x < hdrW && y < hdrH) { p.onSel({ row: 1, col: 1, r1: 1, c1: 1, r2: MAX_ROW, c2: MAX_COL, er: MAX_ROW, ec: MAX_COL }); return; }
    if (y < hdrH) {
      const edge = nearColEdge(x);
      if (edge) { drag.current = { kind: "resizeCol", col: edge, start: x, size: cols.size(edge), now: cols.size(edge) }; setDragView(drag.current); return; }
      const c = colAt(x);
      const from = e.shiftKey ? p.sel.col : c;
      p.onSel({ row: 1, col: from, r1: 1, r2: MAX_ROW, c1: Math.min(from, c), c2: Math.max(from, c), er: MAX_ROW, ec: c });
      drag.current = { kind: "cols", from };
      return;
    }
    if (x < hdrW) {
      const edge = nearRowEdge(y);
      if (edge) { drag.current = { kind: "resizeRow", row: edge, start: y, size: rows.size(edge), now: rows.size(edge) }; setDragView(drag.current); return; }
      const r = rowAt(y);
      const from = e.shiftKey ? p.sel.row : r;
      p.onSel({ row: from, col: 1, r1: Math.min(from, r), r2: Math.max(from, r), c1: 1, c2: MAX_COL, er: r, ec: MAX_COL });
      drag.current = { kind: "rows", from };
      return;
    }
    const r = rowAt(y), c = colAt(x);
    if (p.pointMode) { p.onPointRef(r, c, false); drag.current = { kind: "point" }; return; }
    if (!p.editing && onHandle(x, y)) {
      drag.current = { kind: "fill", source: { sheet: p.sheet.index, row: p.sel.r1, col: p.sel.c1, row2: p.sel.r2, col2: p.sel.c2 }, to: null };
      setDragView(drag.current);
      return;
    }
    p.onSel(e.shiftKey ? extendTo(p.sel, r, c) : single(r, c));
    drag.current = { kind: "select" };
  };

  const [cursor, setCursor] = useState("cell");
  const onMouseMove = (e: React.MouseEvent) => {
    const { x, y } = local(e);
    const d = drag.current;
    if (!d) {
      if (y < hdrH && x > hdrW) setCursor(nearColEdge(x) ? "col-resize" : "s-resize");
      else if (x < hdrW && y > hdrH) setCursor(nearRowEdge(y) ? "row-resize" : "e-resize");
      else if (!p.editing && onHandle(x, y)) setCursor("crosshair");
      else setCursor("cell");
      return;
    }
    autoScroll(x, y);
    const r = rowAt(Math.max(hdrH + 1, y)), c = colAt(Math.max(hdrW + 1, x));
    if (d.kind === "select") p.onSel(extendTo(p.sel, r, c));
    else if (d.kind === "point") p.onPointRef(r, c, true);
    else if (d.kind === "cols") p.onSel({ ...p.sel, c1: Math.min(d.from, c), c2: Math.max(d.from, c), ec: c });
    else if (d.kind === "rows") p.onSel({ ...p.sel, r1: Math.min(d.from, r), r2: Math.max(d.from, r), er: r });
    else if (d.kind === "resizeCol") { d.now = Math.max(8, d.size + (x - d.start)); setDragView({ ...d }); }
    else if (d.kind === "resizeRow") { d.now = Math.max(8, d.size + (y - d.start)); setDragView({ ...d }); }
    else if (d.kind === "fill") { const t = fillTarget(d.source, r, c); d.to = t ? { ...d.source, ...t } : null; setDragView({ ...d }); }
  };
  const endDrag = () => {
    const d = drag.current;
    drag.current = null;
    setDragView(null);
    if (!d) return;
    if (d.kind === "resizeCol" && d.now !== d.size) p.onResizeCol(d.col, Math.round(d.now));
    if (d.kind === "resizeRow" && d.now !== d.size) p.onResizeRow(d.row, Math.round(d.now));
    if (d.kind === "fill" && d.to) p.onFill(d.source, d.to);
  };
  useEffect(() => {
    const up = () => endDrag();
    window.addEventListener("mouseup", up);
    return () => window.removeEventListener("mouseup", up);
  });
  const autoScroll = (x: number, y: number) => {
    const el = scroller.current!;
    if (y > size.h - 8) el.scrollTop += 24; else if (y < hdrH + 4 && el.scrollTop > 0) el.scrollTop -= 24;
    if (x > size.w - 8) el.scrollLeft += 30; else if (x < hdrW + 4 && el.scrollLeft > 0) el.scrollLeft -= 30;
  };
  const onDoubleClick = (e: React.MouseEvent) => {
    const { x, y } = local(e);
    if (y < hdrH && x > hdrW) { const edge = nearColEdge(x); if (edge) p.onResizeCol(edge, -1); return; }
    if (x > hdrW && y > hdrH) p.onEdit();
  };

  const totalW = hdrW + cols.pos(extent.cols + 1);
  const totalH = hdrH + rows.pos(extent.rows + 1);
  return (
    <div className="grid-wrap" ref={wrap}>
      <canvas ref={canvas} className="grid-canvas" aria-hidden="true" />
      <div
        ref={scroller}
        className="grid-scroller"
        tabIndex={0}
        role="grid"
        aria-label={`Sheet ${p.sheet.name}, cell ${colName(p.sel.col)}${p.sel.row}`}
        style={{ cursor }}
        onScroll={(e) => setScroll({ x: e.currentTarget.scrollLeft, y: e.currentTarget.scrollTop })}
        onMouseDown={onMouseDown}
        onMouseMove={onMouseMove}
        onDoubleClick={onDoubleClick}
        onContextMenu={(e) => { e.preventDefault(); p.onContext(e.clientX, e.clientY); }}
        onKeyDown={p.onKey}
      >
        <div style={{ width: totalW, height: totalH }} />
      </div>
      {p.overlay ? <div className="grid-overlay" style={{ left: hdrW, top: hdrH, right: 0, bottom: 0 }}>{p.overlay((() => { const b = boxOf(p.sel.row, p.sel.col); return { ...b, x: b.x - hdrW, y: b.y - hdrH }; })())}</div> : null}
    </div>
  );
});

function wrapText(g: CanvasRenderingContext2D, text: string, width: number): string[] {
  const out: string[] = [];
  for (const para of text.split("\n")) {
    let line = "";
    for (const word of para.split(" ")) {
      const test = line ? line + " " + word : word;
      if (g.measureText(test).width > width && line) { out.push(line); line = word; } else line = test;
    }
    out.push(line);
  }
  return out;
}

function drawBorders(g: CanvasRenderingContext2D, b: [string, string, string, string], x: number, y: number, w: number, h: number, dpr: number) {
  const seg = (spec: string, x1: number, y1: number, x2: number, y2: number) => {
    if (!spec) return;
    const [style, color] = spec.split(" ");
    const width = style === "thick" ? 3 : style?.startsWith("medium") || style === "double" ? 2 : 1;
    g.strokeStyle = color || "#888888";
    g.lineWidth = width / (width === 1 ? dpr : 1);
    g.setLineDash(style === "dotted" ? [1.5, 2] : style?.includes("Dash") || style === "dashed" ? [5, 3] : []);
    g.beginPath(); g.moveTo(x1, y1); g.lineTo(x2, y2); g.stroke();
  };
  seg(b[0], x, y, x + w, y);
  seg(b[1], x + w, y, x + w, y + h);
  seg(b[2], x, y + h, x + w, y + h);
  seg(b[3], x, y, x, y + h);
  g.setLineDash([]);
}
