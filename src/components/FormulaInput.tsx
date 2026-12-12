// A text box that colours formulas as you type and suggests function names.
import { forwardRef, useImperativeHandle, useMemo, useRef, useState, useLayoutEffect } from "react";
import { applyCompletion, argHint, completionAt, REF_COLOURS, suggest, tokenize } from "../lib/formula";
import type { FunctionInfo } from "../lib/types";

export interface FormulaInputHandle { focus(cursor?: number): void; insert(text: string, replacePrev?: number): void; el(): HTMLTextAreaElement | null }
interface Props {
  value: string; catalog: FunctionInfo[]; className?: string; multiline?: boolean; autoFocus?: boolean; placeholder?: string; ariaLabel: string;
  onChange(text: string, cursor: number): void;
  onCommit(dr: number, dc: number): void; onCancel(): void; onFocus?(): void; onCursor?(cursor: number): void;
}

export const FormulaInput = forwardRef<FormulaInputHandle, Props>(function FormulaInput(p, ref) {
  const ta = useRef<HTMLTextAreaElement>(null);
  const mirror = useRef<HTMLPreElement>(null);
  const [cursor, setCursor] = useState(p.value.length);
  const [pick, setPick] = useState(0);
  const [closed, setClosed] = useState(false);
  const at = completionAt(p.value, cursor);
  const list = useMemo(() => (at && !closed ? suggest(at.prefix, p.catalog) : []), [at?.prefix, closed, p.catalog]); // eslint-disable-line react-hooks/exhaustive-deps
  const hint = argHint(p.value, cursor);
  const hintFn = hint ? p.catalog.find((f) => f.name === hint.name) : undefined;

  useImperativeHandle(ref, () => ({
    focus: (c) => { const el = ta.current; if (!el) return; el.focus(); const pos = c ?? el.value.length; el.setSelectionRange(pos, pos); setCursor(pos); },
    insert: (text, replacePrev = 0) => {
      const el = ta.current; if (!el) return;
      const c = el.selectionStart ?? p.value.length;
      const next = p.value.slice(0, c - replacePrev) + text + p.value.slice(el.selectionEnd ?? c);
      const pos = c - replacePrev + text.length;
      p.onChange(next, pos);
      requestAnimationFrame(() => { el.focus(); el.setSelectionRange(pos, pos); setCursor(pos); });
    },
    el: () => ta.current,
  }));

  useLayoutEffect(() => { if (p.autoFocus) { const el = ta.current; if (el) { el.focus(); el.setSelectionRange(el.value.length, el.value.length); } } }, [p.autoFocus]);
  const syncScroll = () => { if (mirror.current && ta.current) { mirror.current.scrollLeft = ta.current.scrollLeft; mirror.current.scrollTop = ta.current.scrollTop; } };

  const accept = (f: FunctionInfo) => {
    if (!at) return;
    const r = applyCompletion(p.value, at, cursor, f.name);
    p.onChange(r.text, r.cursor);
    requestAnimationFrame(() => { ta.current?.setSelectionRange(r.cursor, r.cursor); setCursor(r.cursor); });
    setPick(0);
  };

  const onKeyDown = (e: React.KeyboardEvent<HTMLTextAreaElement>) => {
    if (list.length) {
      if (e.key === "ArrowDown") { e.preventDefault(); setPick((i) => (i + 1) % list.length); return; }
      if (e.key === "ArrowUp") { e.preventDefault(); setPick((i) => (i - 1 + list.length) % list.length); return; }
      if (e.key === "Tab") { e.preventDefault(); accept(list[Math.min(pick, list.length - 1)]); return; }
      if (e.key === "Escape") { e.preventDefault(); setClosed(true); return; }
    }
    if (e.key === "Enter" && e.altKey) {
      e.preventDefault();
      const el = e.currentTarget, c = el.selectionStart;
      const next = p.value.slice(0, c) + "\n" + p.value.slice(el.selectionEnd);
      p.onChange(next, c + 1);
      requestAnimationFrame(() => el.setSelectionRange(c + 1, c + 1));
      return;
    }
    if (e.key === "Enter") { e.preventDefault(); p.onCommit(e.shiftKey ? -1 : 1, 0); return; }
    if (e.key === "Tab") { e.preventDefault(); p.onCommit(0, e.shiftKey ? -1 : 1); return; }
    if (e.key === "Escape") { e.preventDefault(); p.onCancel(); return; }
  };

  let refN = 0;
  const toks = tokenize(p.value);
  return (
    <div className={"fx " + (p.className ?? "")}>
      <pre ref={mirror} className="fx-mirror" aria-hidden="true">
        {toks.map((t, i) => {
          const style = t.kind === "ref" ? { color: REF_COLOURS[refN++ % REF_COLOURS.length] } : t.kind === "paren" ? { color: REF_COLOURS[(t.depth ?? 0) % REF_COLOURS.length] } : undefined;
          return <span key={i} className={"tk-" + t.kind} style={style}>{t.text}</span>;
        })}
        {"\u200b"}
      </pre>
      <textarea
        ref={ta}
        className="fx-input"
        spellCheck={false}
        rows={1}
        wrap={p.multiline ? "soft" : "off"}
        value={p.value}
        aria-label={p.ariaLabel}
        placeholder={p.placeholder}
        onChange={(e) => { setClosed(false); setPick(0); const c = e.target.selectionStart; setCursor(c); p.onChange(e.target.value, c); }}
        onSelect={(e) => { const c = e.currentTarget.selectionStart; setCursor(c); p.onCursor?.(c); syncScroll(); }}
        onScroll={syncScroll}
        onKeyDown={onKeyDown}
        onFocus={p.onFocus}
      />
      {list.length ? (
        <ul className="fx-suggest glass" role="listbox" aria-label="Function suggestions">
          {list.map((f, i) => (
            <li key={f.name} role="option" aria-selected={i === pick} className={i === pick ? "on" : ""} onMouseDown={(e) => { e.preventDefault(); accept(f); }}>
              <b>{f.name}</b><span className="muted">{f.category}</span>
              {i === pick ? <div className="fx-desc">{f.signature}<br />{f.description}</div> : null}
            </li>
          ))}
        </ul>
      ) : hintFn ? (
        <div className="fx-hint glass" role="status">{renderSig(hintFn.signature, hint!.arg)}</div>
      ) : null}
    </div>
  );
});

function renderSig(sig: string, arg: number) {
  const open = sig.indexOf("("), close = sig.lastIndexOf(")");
  if (open < 0) return sig;
  const parts = sig.slice(open + 1, close < 0 ? undefined : close).split(",");
  return (
    <span>
      {sig.slice(0, open + 1)}
      {parts.map((a, i) => <span key={i} className={i === Math.min(arg, parts.length - 1) ? "fx-arg-on" : ""}>{i ? "," : ""}{a}</span>)}
      )
    </span>
  );
}
