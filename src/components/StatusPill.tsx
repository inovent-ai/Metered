import { statusLabel } from "../lib/format";
import type { HealthStatus } from "../types";

interface StatusPillProps {
  status: HealthStatus;
  labelOverride?: string;
}

export function StatusPill({ status, labelOverride }: StatusPillProps) {
  return (
    <span className={`status-pill status-${status}`}>
      <span className="status-dot" aria-hidden="true" />
      <span>{labelOverride ?? statusLabel(status)}</span>
    </span>
  );
}
