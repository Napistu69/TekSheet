// The Excel keyboard model as pure functions, so it can be tested without a screen.
import { MAX_COL, MAX_ROW, extendTo, isSingle, single, type Sel } from "./grid";

export type KeyCommand =
  | { kind: "move"; sel: Sel }
  | { kind: "jump"; dr: number; dc: number; extend: boolean }
  | { kind: "edit"; keep: boolean; text?: string }
  | { kind: "clear" } | { kind: "copy" } | { kind: "cut" } | { kind: "paste" }
  | { kind: "undo" } | { kind: "redo" } | { kind: "save" } | { kind: "saveAs" } | { kind: "open" } | { kind: "new" }
  | { kind: "find" } | { kind: "replace" } | { kind: "palette" } | { kind: "selectAll" }
  | { kind: "bold" } | { kind: "italic" } | { kind: "underline" }
  | null;

export interface KeyLike { key: string; ctrlKey: boolean; metaKey?: boolean; shiftKey: boolean; altKey: boolean }

const clamp = (v: number, hi: number) => Math.max(1, Math.min(hi, v));

/** Arrow keys: move the active cell, or with Shift stretch the selection's far corner. */
export function moveSel(s: Sel, dr: number, dc: number, extend: boolean): Sel {
  if (extend) return extendTo(s, clamp(s.er + dr, MAX_ROW), clamp(s.ec + dc, MAX_COL));
  return single(clamp(s.row + dr, MAX_ROW), clamp(s.col + dc, MAX_COL));
}

/** Enter/Tab: inside a multi-cell selection, walk through it (wrapping) and keep it selected. */
export function walkInside(s: Sel, dr: number, dc: number): Sel {
  if (isSingle(s)) return moveSel(s, dr, dc, false);
  let row = s.row, col = s.col;
  if (dc !== 0) {
    col += dc;
    if (col > s.c2) { col = s.c1; row = row + 1 > s.r2 ? s.r1 : row + 1; }
    if (col < s.c1) { col = s.c2; row = row - 1 < s.r1 ? s.r2 : row - 1; }
  } else {
    row += dr;
    if (row > s.r2) { row = s.r1; col = col + 1 > s.c2 ? s.c1 : col + 1; }
    if (row < s.r1) { row = s.r2; col = col - 1 < s.c1 ? s.c2 : col - 1; }
  }
  return { ...s, row, col };
}

/** What a key press does while the grid has focus and no cell is being edited. */
export function gridKey(e: KeyLike, s: Sel, pageRows: number): KeyCommand {
  const ctrl = e.ctrlKey || !!e.metaKey;
  const k = e.key;
  const arrows: Record<string, [number, number]> = { ArrowUp: [-1, 0], ArrowDown: [1, 0], ArrowLeft: [0, -1], ArrowRight: [0, 1] };
  if (arrows[k]) {
    const [dr, dc] = arrows[k];
    return ctrl ? { kind: "jump", dr, dc, extend: e.shiftKey } : { kind: "move", sel: moveSel(s, dr, dc, e.shiftKey) };
  }
  if (ctrl) {
    switch (k.toLowerCase()) {
      case "c": return { kind: "copy" };
      case "x": return { kind: "cut" };
      case "v": return { kind: "paste" };
      case "z": return e.shiftKey ? { kind: "redo" } : { kind: "undo" };
      case "y": return { kind: "redo" };
      case "s": return e.shiftKey ? { kind: "saveAs" } : { kind: "save" };
      case "o": return { kind: "open" };
      case "n": return { kind: "new" };
      case "f": return { kind: "find" };
      case "h": return { kind: "replace" };
      case "k": return { kind: "palette" };
      case "a": return { kind: "selectAll" };
      case "b": return { kind: "bold" };
      case "i": return { kind: "italic" };
      case "u": return { kind: "underline" };
      case "home": return { kind: "move", sel: e.shiftKey ? extendTo(s, 1, 1) : single(1, 1) };
    }
    return null;
  }
  switch (k) {
    case "Tab": return { kind: "move", sel: walkInside(s, 0, e.shiftKey ? -1 : 1) };
    case "Enter": return { kind: "move", sel: walkInside(s, e.shiftKey ? -1 : 1, 0) };
    case "F2": return { kind: "edit", keep: true };
    case "Delete": return { kind: "clear" };
    case "Backspace": return { kind: "edit", keep: false, text: "" };
    case "Home": return { kind: "move", sel: e.shiftKey ? extendTo(s, s.er, 1) : single(s.row, 1) };
    case "PageDown": return { kind: "move", sel: moveSel(s, pageRows, 0, e.shiftKey) };
    case "PageUp": return { kind: "move", sel: moveSel(s, -pageRows, 0, e.shiftKey) };
  }
  if (k.length === 1 && !e.altKey) return { kind: "edit", keep: false, text: k };
  return null;
}
