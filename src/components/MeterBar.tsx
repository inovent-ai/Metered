import type { HealthStatus, ThresholdConfig } from "../types";

interface MeterBarProps {
  percent: number | null;
  status: HealthStatus;
  threshold: ThresholdConfig;
}

export function MeterBar({ percent, status, threshold }: MeterBarProps) {
  const safePct =
    percent !== null && Number.isFinite(percent)
      ? Math.max(0, Math.min(100, percent))
      : 0;

  const fillClass =
    status === "critical"
      ? "meter-fill is-critical"
      : status === "warning" || status === "error"
        ? "meter-fill is-warning"
        : "meter-fill";

  let warnTick: number | null = null;
  let critTick: number | null = null;

  if (threshold.mode === "percentage") {
    warnTick = threshold.warning_value;
    critTick = threshold.critical_value;
  } else if (
    threshold.mode === "dollar_spend" &&
    threshold.monthly_limit_usd &&
    threshold.monthly_limit_usd > 0
  ) {
    warnTick = (threshold.warning_value / threshold.monthly_limit_usd) * 100;
    critTick = (threshold.critical_value / threshold.monthly_limit_usd) * 100;
  }

  return (
    <div className="meter-wrap">
      <div
        className="meter-track"
        role="progressbar"
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={Math.round(safePct)}
      >
        <div className={fillClass} style={{ width: `${safePct}%` }} />
        {warnTick !== null && warnTick > 0 && warnTick < 100 && (
          <span
            className="meter-tick"
            style={{ left: `${warnTick}%` }}
            title={`Warning at ${Math.round(warnTick)}%`}
          />
        )}
        {critTick !== null && critTick > 0 && critTick < 100 && (
          <span
            className="meter-tick"
            style={{ left: `${critTick}%` }}
            title={`Critical at ${Math.round(critTick)}%`}
          />
        )}
      </div>
      <span className="meter-pct tabular">
        {percent === null ? "—" : `${Math.round(percent)}%`}
      </span>
    </div>
  );
}
