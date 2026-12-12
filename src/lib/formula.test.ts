import { describe, expect, it } from "vitest";
import { applyCompletion, argHint, completionAt, suggest, tokenize } from "./formula";
import catalog from "./functions.json";
import type { FunctionInfo } from "./types";

const fns = catalog as FunctionInfo[];

describe("function catalog", () => {
  it("lists all 497 engine functions once each, with help", () => {
    expect(fns.length).toBe(497);
    expect(new Set(fns.map((f) => f.name)).size).toBe(497);
    expect(fns.find((f) => f.name === "VLOOKUP")?.signature).toMatch(/^VLOOKUP\(/);
    expect(fns.every((f) => f.description.length > 0)).toBe(true);
  });
});

describe("tokenizer", () => {
  it("colours functions, references, numbers, text and errors", () => {
    const t = tokenize('=SUM(A1:B2, Sheet2!C3) * 1.5 & "x" & #N/A');
    const kinds = t.filter((x) => x.kind !== "space").map((x) => `${x.kind}:${x.text}`);
    expect(kinds).toEqual(["op:=", "fn:SUM", "paren:(", "ref:A1:B2", "sep:,", "ref:Sheet2!C3", "paren:)", "op:*", "num:1.5", "op:&", 'str:"x"', "op:&", "err:#N/A"]);
    expect(t.map((x) => x.text).join("")).toBe('=SUM(A1:B2, Sheet2!C3) * 1.5 & "x" & #N/A');
  });
  it("plain text is not treated as a formula", () => {
    expect(tokenize("SUM(A1)")).toEqual([{ kind: "text", text: "SUM(A1)", start: 0 }]);
  });
  it("keeps text intact for any input (round trip)", () => {
    for (const s of ["=", "=(", '="unterminated', "=A1+$B$2-'My Sheet'!C:C", "=IF(A1>=2,TRUE,FALSE)%", "=1e5+.5"]) expect(tokenize(s).map((x) => x.text).join("")).toBe(s);
  });
});

describe("autocomplete", () => {
  it("suggests after = ( , and operators, but not inside text or on cell names", () => {
    expect(completionAt("=VLO", 4)).toEqual({ prefix: "VLO", start: 1 });
    expect(completionAt("=SUM(A1,ave", 11)).toEqual({ prefix: "ave", start: 8 });
    expect(completionAt('="VLO', 5)).toBeNull();
    expect(completionAt("=A12", 4)).toBeNull();
    expect(completionAt("VLO", 3)).toBeNull();
  });
  it("ranks names that start with the prefix first", () => {
    const s = suggest("sum", fns).map((f) => f.name);
    expect(s[0]).toBe("SUM");
    expect(s).toContain("SUMIF");
    expect(s.every((n) => n.includes("SUM"))).toBe(true);
  });
  it("inserts the name and an opening bracket", () => {
    expect(applyCompletion("=vlo", { start: 1 }, 4, "VLOOKUP")).toEqual({ text: "=VLOOKUP(", cursor: 9 });
    expect(applyCompletion("=su(A1)", { start: 1 }, 3, "SUM")).toEqual({ text: "=SUM(A1)", cursor: 5 });
  });
  it("knows which argument you are typing", () => {
    expect(argHint("=VLOOKUP(A1, B:C, ", 18)).toEqual({ name: "VLOOKUP", arg: 2 });
    expect(argHint("=IF(SUM(A1,", 11)).toEqual({ name: "SUM", arg: 1 });
    expect(argHint("=IF(SUM(A1,2),", 14)).toEqual({ name: "IF", arg: 1 });
    expect(argHint("=A1+2", 5)).toBeNull();
  });
});
