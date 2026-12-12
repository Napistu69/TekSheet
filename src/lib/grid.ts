// Pure grid geometry: where rows and columns sit, and which one is under the mouse.
import type { SheetLayout } from "./types";

export const MAX_ROW = 1_048_576;
export const MAX_COL = 16_384;

export function colName(c: number): string {
  let s = "";
  for (let n = c; n > 0; n = Math.floor((n - 1) / 26)) s = String.fromCharCode(65 + ((n - 1) % 26)) + s;
  return s;
}
export function a1(row: number, col: number): string { return colName(col) + row; }
export function parseA1(s: string): { row: number; col: number } | null {
  const m = /^\$?([A-Za-z]{1,3})\$?(\d{1,7})$/.exec(s.trim());
  if (!m) return null;
  let col = 0;
  for (const ch of m[1].toUpperCase()) col = col * 26 + (ch.charCodeAt(0) - 64);
  const row = Number(m[2]);
  if (row < 1 || row > MAX_ROW || col > MAX_COL) return null;
  return { row, col };
}

/** One axis (rows or columns): default size plus a sorted list of exceptions (hidden = 0). */
export class Axis {
  private ov: [number, number][];
  constructor(readonly def: number, sizes: [number, number][], hidden: number[], readonly max: number) {
    const m = new Map<number, number>(sizes);
    for (const h of hidden) m.set(h, 0);
    this.ov = [...m.entries()].filter(([, s]) => s !== def).sort((a, b) => a[0] - b[0]);
  }
  static fromLayout(l: SheetLayout, rows: boolean, zoom = 1): Axis {
    const z = (p: [number, number][]) => p.map(([i, s]) => [i, s * zoom] as [number, number]);
    return rows
      ? new Axis(l.default_row_height * zoom, z(l.rows), l.hidden_rows, MAX_ROW)
      : new Axis(l.default_col_width * zoom, z(l.cols), l.hidden_cols, MAX_COL);
  }
  size(i: number): number {
    const hit = this.ov.find(([j]) => j === i);
    return hit ? hit[1] : this.def;
  }
  /** Offset of the start of index i (1-based) from the start of index 1. */
  pos(i: number): number {
    let p = (i - 1) * this.def;
    for (const [j, s] of this.ov) {
      if (j >= i) break;
      p += s - this.def;
    }
    return p;
  }
  /** Index under offset x (clamped to 1..max). Hidden indexes are never returned. */
  indexAt(x: number): number {
    if (x < 0) return 1;
    let base = 0, idx = 1;
    for (const [j, s] of this.ov) {
      const startJ = base + (j - idx) * this.def;
      if (x < startJ) return Math.min(this.max, idx + Math.floor((x - base) / this.def));
      if (x < startJ + s) return j;
      base = startJ + s;
      idx = j + 1;
    }
    return Math.min(this.max, idx + Math.floor((x - base) / this.def));
  }
  hidden(i: number): boolean { return this.size(i) === 0; }
  /** Next visible index from i in direction step, or i if none. */
  visibleFrom(i: number, step: number): number {
    let j = i;
    while (j >= 1 && j <= this.max && this.hidden(j)) j += step;
    return j < 1 || j > this.max ? i : j;
  }
}

/** A selection: the active cell (row, col), the selected rectangle, and the corner Shift+Arrow moves (er, ec). */
export interface Sel { row: number; col: number; r1: number; c1: number; r2: number; c2: number; er: number; ec: number }
export function single(row: number, col: number): Sel { return { row, col, r1: row, c1: col, r2: row, c2: col, er: row, ec: col }; }
/** Stretch the selection from the active cell to (er, ec). */
export function extendTo(s: Sel, er: number, ec: number): Sel {
  return { ...s, er, ec, r1: Math.min(s.row, er), r2: Math.max(s.row, er), c1: Math.min(s.col, ec), c2: Math.max(s.col, ec) };
}
export function selRect(s: Sel, sheet: number) { return { sheet, row: s.r1, col: s.c1, row2: s.r2, col2: s.c2 }; }
export function isSingle(s: Sel): boolean { return s.r1 === s.r2 && s.c1 === s.c2; }
export function rectLabel(r: { row: number; col: number; row2: number; col2: number }): string {
  if (r.row === r.row2 && r.col === r.col2) return a1(r.row, r.col);
  if (r.row === 1 && r.row2 === MAX_ROW) return colName(r.col) + ":" + colName(r.col2);
  if (r.col === 1 && r.col2 === MAX_COL) return r.row + ":" + r.row2;
  return a1(r.row, r.col) + ":" + a1(r.row2, r.col2);
}

/** Stretch a fill-handle drag so it only grows along one direction, like Excel. */
export function fillTarget(src: { row: number; col: number; row2: number; col2: number }, row: number, col: number) {
  const down = row - src.row2, up = src.row - row, right = col - src.col2, left = src.col - col;
  const v = Math.max(down, up), h = Math.max(right, left);
  if (v <= 0 && h <= 0) return null;
  if (v >= h) return down > 0 ? { ...src, row2: row } : { ...src, row };
  return right > 0 ? { ...src, col2: col } : { ...src, col };
}

/** Text of a cell as a table for pasting into other apps (tab separated). */
export function parseTsv(text: string): string[][] {
  return text.replace(/\r\n/g, "\n").replace(/\n$/, "").split("\n").map((l) => l.split("\t"));
}
