// Formula bar helpers: colour tokens, autocomplete and the "which argument am I on" hint.
import type { FunctionInfo } from "./types";

export type TokKind = "fn" | "ref" | "num" | "str" | "op" | "paren" | "sep" | "err" | "bool" | "name" | "text" | "space";
export interface Tok { kind: TokKind; text: string; start: number; depth?: number }

const REF = /^(?:'[^']+'|[A-Za-z_][\w.]*)?!?\$?[A-Za-z]{1,3}\$?\d{1,7}(?::\$?[A-Za-z]{1,3}\$?\d{1,7})?|^\$?[A-Za-z]{1,3}:\$?[A-Za-z]{1,3}\b|^\$?\d{1,7}:\$?\d{1,7}\b/;

export function tokenize(src: string): Tok[] {
  if (!src.startsWith("=")) return src ? [{ kind: "text", text: src, start: 0 }] : [];
  const out: Tok[] = [{ kind: "op", text: "=", start: 0 }];
  let i = 1, depth = 0;
  while (i < src.length) {
    const rest = src.slice(i);
    let m: RegExpExecArray | null;
    const push = (kind: TokKind, text: string, d?: number) => { out.push({ kind, text, start: i, depth: d }); i += text.length; };
    if ((m = /^\s+/.exec(rest))) push("space", m[0]);
    else if (rest[0] === '"') { const end = rest.indexOf('"', 1); push("str", end < 0 ? rest : rest.slice(0, end + 1)); }
    else if ((m = /^#(?:NULL!|DIV\/0!|VALUE!|REF!|NAME\?|NUM!|N\/A|SPILL!|CALC!|CIRC!|ERROR!)/i.exec(rest))) push("err", m[0]);
    else if ((m = /^[A-Za-z_][\w.]*(?=\s*\()/.exec(rest))) push("fn", m[0]);
    else if ((m = REF.exec(rest)) && /[\d:]/.test(m[0])) push("ref", m[0]);
    else if ((m = /^(?:TRUE|FALSE)\b/i.exec(rest))) push("bool", m[0]);
    else if ((m = /^\d+(?:\.\d*)?(?:[eE][+-]?\d+)?%?|^\.\d+/.exec(rest))) push("num", m[0]);
    else if ((m = /^[A-Za-z_][\w.]*/.exec(rest))) push("name", m[0]);
    else if (rest[0] === "(") { push("paren", "(", depth); depth++; }
    else if (rest[0] === ")") { depth = Math.max(0, depth - 1); push("paren", ")", depth); }
    else if (rest[0] === "," || rest[0] === ";") push("sep", rest[0]);
    else if ((m = /^(?:<=|>=|<>|[-+*/^&=<>%:])/.exec(rest))) push("op", m[0]);
    else push("text", rest[0]);
  }
  return out;
}

/** The word being typed at the cursor, if a function name could go there. */
export function completionAt(src: string, cursor: number): { prefix: string; start: number } | null {
  if (!src.startsWith("=")) return null;
  const before = src.slice(0, cursor);
  if ((before.match(/"/g) ?? []).length % 2 === 1) return null;
  const m = /([A-Za-z_][\w.]*)$/.exec(before);
  if (!m) return null;
  const start = cursor - m[1].length;
  const prev = before.slice(0, start).trimEnd().slice(-1);
  if (prev && !"=(,;+-*/^&<>:".includes(prev)) return null;
  if (/^[A-Za-z]{1,3}\d+$/.test(m[1])) return null;
  return { prefix: m[1], start };
}

/** Best matches: names starting with the prefix first (shortest first), then names containing it. */
export function suggest(prefix: string, catalog: FunctionInfo[], limit = 8): FunctionInfo[] {
  const p = prefix.toUpperCase();
  if (!p) return [];
  const starts = catalog.filter((f) => f.name.startsWith(p)).sort((a, b) => a.name.length - b.name.length || a.name.localeCompare(b.name));
  const inside = catalog.filter((f) => !f.name.startsWith(p) && f.name.includes(p));
  return [...starts, ...inside].slice(0, limit);
}

/** Put the chosen function into the text: returns the new text and where the cursor goes (inside the brackets). */
export function applyCompletion(src: string, at: { start: number }, cursor: number, name: string): { text: string; cursor: number } {
  const after = src.slice(cursor);
  const open = after.startsWith("(") ? "" : "(";
  const text = src.slice(0, at.start) + name + open + after;
  return { text, cursor: at.start + name.length + 1 };
}

/** Innermost unfinished function call at the cursor and which argument (0-based) the cursor is on. */
export function argHint(src: string, cursor: number): { name: string; arg: number } | null {
  const toks = tokenize(src.slice(0, cursor));
  const stack: { name: string; arg: number }[] = [];
  let lastFn = "";
  for (const t of toks) {
    if (t.kind === "fn") lastFn = t.text;
    else if (t.kind === "paren" && t.text === "(") { stack.push({ name: lastFn.toUpperCase(), arg: 0 }); lastFn = ""; }
    else if (t.kind === "paren" && t.text === ")") stack.pop();
    else if (t.kind === "sep" && stack.length) stack[stack.length - 1].arg++;
    else if (t.kind !== "space") lastFn = "";
  }
  const top = stack[stack.length - 1];
  return top && top.name ? top : null;
}

/** Colour for each kind of token in the formula bar. References cycle through a small palette. */
export const REF_COLOURS = ["#6fb7ff", "#ff8a65", "#b388ff", "#4dd0a1", "#ffd54f", "#f48fb1"];
