import type { HealthStatus, ThresholdConfig } from "../types";

export function formatUsd(value: number | null | undefined): string {
  if (value === null || value === undefined || !Number.isFinite(value)) {
    return "—";
  }
  return new Intl.NumberFormat("en-US", {
    style: "currency",
    currency: "USD",
    minimumFractionDigits: 2,
    maximumFractionDigits: 2,
  }).format(value);
}

export function formatPercent(value: number | null | undefined): string {
  if (value === null || value === undefined || !Number.isFinite(value)) {
    return "—";
  }
  return `${Math.round(value)}%`;
}

export function formatRelativeTime(iso: string | null | undefined): string {
  if (!iso) {
    return "Not synced yet";
  }
  const timestamp = Date.parse(iso);
  if (Number.isNaN(timestamp)) {
    return "Not synced yet";
  }
  const diffSeconds = Math.max(0, Math.floor((Date.now() - timestamp) / 1000));
  if (diffSeconds < 45) {
    return "Just now";
  }
  if (diffSeconds < 3600) {
    return `${Math.floor(diffSeconds / 60)}m ago`;
  }
  if (diffSeconds < 86400) {
    return `${Math.floor(diffSeconds / 3600)}h ago`;
  }
  return new Date(timestamp).toLocaleDateString("en-US", {
    month: "short",
    day: "numeric",
  });
}

export function statusLabel(status: HealthStatus): string {
  switch (status) {
    case "normal":
      return "Normal";
    case "warning":
      return "Warning";
    case "critical":
      return "Critical";
    case "error":
      return "Error";
    case "unknown":
      return "Pending";
  }
}

export function validateThreshold(config: ThresholdConfig): string | null {
  if (!Number.isFinite(config.warning_value) || config.warning_value < 0) {
    return "Warning threshold must be 0 or greater.";
  }
  if (!Number.isFinite(config.critical_value) || config.critical_value < 0) {
    return "Critical threshold must be 0 or greater.";
  }
  if (config.monthly_limit_usd !== null) {
    if (
      !Number.isFinite(config.monthly_limit_usd) ||
      config.monthly_limit_usd <= 0
    ) {
      return "Monthly limit / budget must be greater than $0.";
    }
  }

  if (
    config.balance_snapshot_usd !== undefined &&
    config.balance_snapshot_usd !== null
  ) {
    if (
      !Number.isFinite(config.balance_snapshot_usd) ||
      config.balance_snapshot_usd < 0
    ) {
      return "Current balance calibration must be $0 or greater.";
    }
  }

  if (config.mode === "percentage") {
    if (config.monthly_limit_usd === null) {
      return "Percentage thresholds require a monthly limit or budget ($).";
    }
    if (config.warning_value >= config.critical_value) {
      return "Warning % must be lower than Critical %.";
    }
    if (config.critical_value > 100) {
      return "Critical % cannot exceed 100%.";
    }
  } else if (config.mode === "dollar_spend") {
    if (config.warning_value >= config.critical_value) {
      return "Warning spend ($) must be lower than Critical spend ($).";
    }
  } else if (config.mode === "dollar_balance") {
    if (config.warning_value <= config.critical_value) {
      return "Warning balance ($) must be higher than Critical balance ($).";
    }
  }

  return null;
}
