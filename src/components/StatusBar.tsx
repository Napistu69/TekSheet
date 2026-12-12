import type { Stats } from "../lib/types";
import { fmtNumber } from "../lib/format";

export function StatusBar({ stats, mode, message, saved }: { stats: Stats | null; mode: string; message: string; saved: string }) {
  const show = stats && stats.count > 1;
  return (
    <div className="status" role="status" aria-live="polite">
      <span className="st-mode">{mode}</span>
      <span className="st-msg ellipsis">{message}</span>
      <span className="st-stats">
        {show && stats!.count_numbers > 0 ? (
          <>
            <span>Sum <b>{fmtNumber(stats!.sum)}</b></span>
            <span>Average <b>{fmtNumber(stats!.average)}</b></span>
            <span>Min <b>{fmtNumber(stats!.min)}</b></span>
            <span>Max <b>{fmtNumber(stats!.max)}</b></span>
          </>
        ) : null}
        {show ? <span>Count <b>{stats!.count}</b></span> : null}
      </span>
      <span className="st-saved">{saved}</span>
    </div>
  );
}
