import { describe, expect, it } from "vitest";
import { Axis, a1, colName, fillTarget, parseA1, rectLabel, MAX_ROW, single, extendTo, selRect, parseTsv } from "./grid";

describe("names", () => {
  it("column letters round-trip", () => {
    expect([1, 26, 27, 52, 702, 703, 16384].map(colName)).toEqual(["A", "Z", "AA", "AZ", "ZZ", "AAA", "XFD"]);
    expect(parseA1("$xfd$1048576")).toEqual({ row: 1048576, col: 16384 });
    expect(parseA1("A0")).toBeNull();
    expect(parseA1("XFE1")).toBeNull();
    expect(a1(12, 2)).toBe("B12");
  });
  it("labels whole rows and columns like Excel", () => {
    expect(rectLabel({ row: 1, col: 2, row2: MAX_ROW, col2: 3 })).toBe("B:C");
    expect(rectLabel({ row: 4, col: 1, row2: 6, col2: 16384 })).toBe("4:6");
    expect(rectLabel({ row: 2, col: 2, row2: 5, col2: 4 })).toBe("B2:D5");
  });
});

describe("axis geometry", () => {
  const ax = new Axis(25, [[3, 50], [5, 10]], [4], MAX_ROW);
  it("positions add up custom sizes and skip hidden rows", () => {
    expect(ax.pos(1)).toBe(0);
    expect(ax.pos(3)).toBe(50);
    expect(ax.pos(4)).toBe(100);
    expect(ax.pos(5)).toBe(100);
    expect(ax.pos(6)).toBe(110);
    expect(ax.pos(10)).toBe(110 + 4 * 25);
  });
  it("hit testing is the inverse of positions and never lands on a hidden row", () => {
    for (let i = 1; i < 40; i++) {
      if (ax.hidden(i)) continue;
      expect(ax.indexAt(ax.pos(i))).toBe(i);
      expect(ax.indexAt(ax.pos(i) + ax.size(i) - 0.01)).toBe(i);
    }
    expect(ax.hidden(4)).toBe(true);
    expect(ax.indexAt(-5)).toBe(1);
    expect(ax.indexAt(1e12)).toBe(MAX_ROW);
  });
  it("is quick on a million rows", () => {
    const big = new Axis(25, Array.from({ length: 2000 }, (_, i) => [i * 400 + 1, 40] as [number, number]), [], MAX_ROW);
    const t = performance.now();
    for (let i = 0; i < 2000; i++) big.indexAt(Math.random() * 25 * MAX_ROW);
    expect(performance.now() - t).toBeLessThan(500);
  });
});

describe("selection", () => {
  it("extends from the active cell", () => {
    const s = extendTo(single(3, 3), 1, 5);
    expect(selRect(s, 0)).toEqual({ sheet: 0, row: 1, col: 3, row2: 3, col2: 5 });
    expect([s.row, s.col]).toEqual([3, 3]);
  });
  it("fill handle only grows in one direction", () => {
    const src = { row: 2, col: 2, row2: 3, col2: 2 };
    expect(fillTarget(src, 9, 3)).toEqual({ row: 2, col: 2, row2: 9, col2: 2 });
    expect(fillTarget(src, 3, 6)).toEqual({ row: 2, col: 2, row2: 3, col2: 6 });
    expect(fillTarget(src, 3, 2)).toBeNull();
  });
  it("reads tab separated clipboard text", () => {
    expect(parseTsv("a\tb\r\nc\td\r\n")).toEqual([["a", "b"], ["c", "d"]]);
  });
});
