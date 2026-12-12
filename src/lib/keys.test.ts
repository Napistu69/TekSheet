import { describe, expect, it } from "vitest";
import { gridKey, walkInside } from "./keys";
import { extendTo, single } from "./grid";

const k = (key: string, mods: Partial<{ ctrlKey: boolean; shiftKey: boolean; altKey: boolean }> = {}) => ({ key, ctrlKey: false, shiftKey: false, altKey: false, ...mods });

describe("Excel keyboard", () => {
  it("arrows move, Shift+arrows stretch, Ctrl+arrows jump", () => {
    expect(gridKey(k("ArrowDown"), single(1, 1), 20)).toEqual({ kind: "move", sel: single(2, 1) });
    expect(gridKey(k("ArrowUp"), single(1, 1), 20)).toEqual({ kind: "move", sel: single(1, 1) });
    const r = gridKey(k("ArrowRight", { shiftKey: true }), single(2, 2), 20);
    expect(r?.kind === "move" && [r.sel.r1, r.sel.c1, r.sel.r2, r.sel.c2, r.sel.row, r.sel.col]).toEqual([2, 2, 2, 3, 2, 2]);
    expect(gridKey(k("ArrowDown", { ctrlKey: true }), single(1, 1), 20)).toEqual({ kind: "jump", dr: 1, dc: 0, extend: false });
    expect(gridKey(k("ArrowLeft", { ctrlKey: true, shiftKey: true }), single(1, 1), 20)).toEqual({ kind: "jump", dr: 0, dc: -1, extend: true });
  });
  it("Tab and Enter move right and down, with Shift going back", () => {
    expect(gridKey(k("Tab"), single(3, 3), 20)).toEqual({ kind: "move", sel: single(3, 4) });
    expect(gridKey(k("Tab", { shiftKey: true }), single(3, 3), 20)).toEqual({ kind: "move", sel: single(3, 2) });
    expect(gridKey(k("Enter"), single(3, 3), 20)).toEqual({ kind: "move", sel: single(4, 3) });
    expect(gridKey(k("Enter", { shiftKey: true }), single(3, 3), 20)).toEqual({ kind: "move", sel: single(2, 3) });
  });
  it("Enter walks inside a selected block and wraps around", () => {
    let s = extendTo(single(1, 1), 2, 2);
    const seen: string[] = [];
    for (let i = 0; i < 5; i++) { seen.push(`${s.row},${s.col}`); s = walkInside(s, 1, 0); }
    expect(seen).toEqual(["1,1", "2,1", "1,2", "2,2", "1,1"]);
    expect([s.r1, s.c1, s.r2, s.c2]).toEqual([1, 1, 2, 2]);
  });
  it("F2 edits, typing replaces, Delete clears", () => {
    expect(gridKey(k("F2"), single(1, 1), 20)).toEqual({ kind: "edit", keep: true });
    expect(gridKey(k("x"), single(1, 1), 20)).toEqual({ kind: "edit", keep: false, text: "x" });
    expect(gridKey(k("="), single(1, 1), 20)).toEqual({ kind: "edit", keep: false, text: "=" });
    expect(gridKey(k("Delete"), single(1, 1), 20)).toEqual({ kind: "clear" });
    expect(gridKey(k("Backspace"), single(1, 1), 20)).toEqual({ kind: "edit", keep: false, text: "" });
  });
  it("Ctrl shortcuts map to commands", () => {
    const m = (key: string, shiftKey = false) => gridKey(k(key, { ctrlKey: true, shiftKey }), single(1, 1), 20)?.kind;
    expect(["c", "x", "v", "z", "y", "s", "f", "h", "k", "b", "a"].map((x) => m(x))).toEqual(["copy", "cut", "paste", "undo", "redo", "save", "find", "replace", "palette", "bold", "selectAll"]);
    expect(m("Z", true)).toBe("redo");
    expect(m("S", true)).toBe("saveAs");
  });
  it("PageDown moves a screen at a time", () => {
    expect(gridKey(k("PageDown"), single(5, 2), 30)).toEqual({ kind: "move", sel: single(35, 2) });
  });
});
