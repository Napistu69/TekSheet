import { describe, expect, it } from "vitest";
import { demoApi, LINKS, REPO, checkForUpdate } from "./api";
import { newerVersion } from "./format";
import type { SheetInfo, Stats, Viewport } from "./types";
import { vi } from "vitest";

describe("browser preview backend", () => {
  it("shows the sample harvest workbook", async () => {
    const api = demoApi();
    const sheets = await api.apply<SheetInfo[]>({ op: "sheets" });
    expect(sheets.map((s) => s.name)).toEqual(["Harvest", "Seeds", "Budget 2027"]);
    expect(sheets[0].frozen_rows).toBe(1);
    const vp = await api.apply<Viewport>({ op: "viewport", rect: { sheet: 0, row: 1, col: 1, row2: 3, col2: 6 } });
    expect(vp.cells.find((c) => c.r === 1 && c.c === 1)?.v).toBe("Crop");
    expect(vp.cells.some((c) => c.bar)).toBe(true);
  });
  it("edits, sums and undoes", async () => {
    const api = demoApi();
    await api.apply({ op: "setInput", sheet: 1, row: 1, col: 1, text: "5" });
    await api.apply({ op: "setInput", sheet: 1, row: 2, col: 1, text: "7" });
    const st = await api.apply<Stats>({ op: "stats", rect: { sheet: 1, row: 1, col: 1, row2: 2, col2: 1 } });
    expect([st.sum, st.count, st.min, st.max]).toEqual([12, 2, 5, 7]);
    expect((await api.docInfo()).canUndo).toBe(true);
    await api.apply({ op: "undo" });
    expect((await api.apply<{ content: string }>({ op: "content", sheet: 1, row: 2, col: 1 })).content).toBe("");
  });
});

describe("demo backend answers in the same shapes as the Rust side", () => {
  it("content, copy, detectHeader and validationAt", async () => {
    const api = demoApi();
    const c = await api.apply<{ content: string; style: { b: boolean } }>({ op: "content", sheet: 0, row: 1, col: 1 });
    expect(c.content).toBe("Crop");
    expect(typeof c.style.b).toBe("boolean");
    expect((await api.apply<{ text: string }>({ op: "copy", rect: { sheet: 0, row: 1, col: 1, row2: 2, col2: 1 }, cut: false })).text).toBe("Crop\nTomatoes");
    expect(await api.apply({ op: "detectHeader", rect: { sheet: 0, row: 1, col: 1, row2: 3, col2: 1 } })).toEqual({ header: true });
    const v = await api.apply<{ validation: { rule: { type: string } } | null; list: string[] }>({ op: "validationAt", sheet: 0, row: 3, col: 2 });
    expect(v.validation?.rule.type).toBe("list");
    expect(v.list).toContain("North");
    const j = await api.apply<{ row: number; col: number }>({ op: "jump", sheet: 0, row: 1, col: 1, dr: 1, dc: 0 });
    expect(j.col).toBe(1);
    expect(j.row).toBeGreaterThan(1);
  });
});

describe("links and updates", () => {
  it("points at the right GitHub repo and site", () => {
    expect(REPO).toBe("Napistu69/TekSheet");
    expect(LINKS).toEqual({ github: "https://github.com/Napistu69/TekSheet", overseer: "https://overseer.ae" });
  });
  it("compares versions", () => {
    expect(newerVersion("v0.2.0", "0.1.0")).toBe(true);
    expect(newerVersion("0.1.0", "0.1.0")).toBe(false);
    expect(newerVersion("0.1.10", "0.1.9")).toBe(true);
    expect(newerVersion("0.0.9", "0.1.0")).toBe(false);
  });
  it("the update check only asks GitHub for the latest release", async () => {
    const f = vi.fn(async () => new Response(JSON.stringify({ tag_name: "v0.2.0", html_url: "https://github.com/Napistu69/TekSheet/releases/tag/v0.2.0" })));
    vi.stubGlobal("fetch", f);
    expect(await checkForUpdate("0.1.0")).toEqual({ latest: "0.2.0", url: "https://github.com/Napistu69/TekSheet/releases/tag/v0.2.0" });
    expect(f).toHaveBeenCalledTimes(1);
    expect((f.mock.calls[0] as unknown as [string])[0]).toBe("https://api.github.com/repos/Napistu69/TekSheet/releases/latest");
    vi.unstubAllGlobals();
  });
});
