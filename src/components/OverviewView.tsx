import { AlertTriangle, Gauge, Pencil, Plus, RefreshCw } from "lucide-react";
import { formatRelativeTime, formatUsd } from "../lib/format";
import { getProviderMeta, type AccountSummary, type DashboardState } from "../types";
import { MeterBar } from "./MeterBar";
import { ProviderBadge } from "./ProviderBadge";
import { StatusPill } from "./StatusPill";

interface OverviewViewProps {
  state: DashboardState;
  highlightedAccountId: string | null;
  onRefreshAccount: (accountId: string) => void;
  onEditAccount: (account: AccountSummary) => void;
  onAddAccount: () => void;
}

export function OverviewView({
  state,
  highlightedAccountId,
  onRefreshAccount,
  onEditAccount,
  onAddAccount,
}: OverviewViewProps) {
  const { accounts, metrics, last_poll_at, is_polling } = state;

  if (accounts.length === 0) {
    return (
      <div className="empty-state">
        <div className="empty-state-icon">
          <Gauge size={20} />
        </div>
        <h2>No monitored accounts yet</h2>
        <p>
          Connect your OpenAI, Vapi, Claude, DataForSEO, or Perplexity keys to
          track usage and credit balances directly from the system tray.
        </p>
        <button type="button" className="btn btn-primary" onClick={onAddAccount}>
          <Plus size={15} />
          Add First Account
        </button>
      </div>
    );
  }

  let normalCount = 0;
  let warnCount = 0;
  let critCount = 0;
  for (const acc of accounts) {
    if (!acc.enabled) continue;
    const status = metrics[acc.id]?.status ?? "unknown";
    if (status === "critical") critCount += 1;
    else if (status === "warning" || status === "error") warnCount += 1;
    else if (status === "normal") normalCount += 1;
  }

  return (
    <>
      <div className="summary-strip" aria-label="Health summary">
        <div className="summary-cell">
          <span className="summary-label">Monitored</span>
          <span className="summary-value tabular">{accounts.length}</span>
        </div>
        <div className="summary-cell">
          <span className="summary-label">Normal</span>
          <span className="summary-value tabular">{normalCount}</span>
        </div>
        <div className="summary-cell">
          <span className="summary-label">Warning / Critical</span>
          <span className="summary-value tabular">
            {warnCount} / {critCount}
          </span>
        </div>
        <div className="summary-cell">
          <span className="summary-label">Last Synced</span>
          <span className="summary-value">
            {is_polling ? "Syncing..." : formatRelativeTime(last_poll_at)}
          </span>
        </div>
      </div>

      <div className="account-list">
        {accounts.map((account) => {
          const snap = metrics[account.id];
          const meta = getProviderMeta(account.provider);
          const status = !account.enabled
            ? "unknown"
            : (snap?.status ?? "unknown");

          const primaryFigure = (() => {
            if (!account.enabled) return "Paused";
            if (!snap) return "Pending";
            if (snap.metric_mode === "balance") {
              return snap.remaining_balance_usd !== null
                ? `${formatUsd(snap.remaining_balance_usd)} left`
                : (snap.primary_label ?? "—");
            }
            if (snap.current_spend_usd !== null && snap.limit_usd !== null) {
              return `${formatUsd(snap.current_spend_usd)} / ${formatUsd(snap.limit_usd)}`;
            }
            if (snap.current_spend_usd !== null) {
              return `${formatUsd(snap.current_spend_usd)} MTD`;
            }
            if (snap.primary_label) {
              return snap.primary_label;
            }
            return "—";
          })();

          const secondaryFigure = (() => {
            if (!snap) return "Awaiting first poll";
            if (snap.secondary_label) return snap.secondary_label;
            if (snap.metric_mode === "balance" && snap.current_spend_usd !== null) {
              return `MTD spend ${formatUsd(snap.current_spend_usd)}`;
            }
            return `Updated ${formatRelativeTime(snap.fetched_at)}`;
          })();

          return (
            <article
              key={account.id}
              className={`account-row${highlightedAccountId === account.id ? " is-highlighted" : ""}`}
            >
              <div className="account-row-top">
                <div className="account-identity">
                  <div className="provider-badge" title={meta.label}>
                    <ProviderBadge provider={account.provider} />
                  </div>
                  <div className="account-title-group">
                    <div className="account-name-line">
                      <span className="account-name">{account.name}</span>
                      <span className="provider-tag">{meta.label}</span>
                      <StatusPill
                        status={status}
                        labelOverride={!account.enabled ? "Paused" : undefined}
                      />
                    </div>
                    <div className="account-subline">
                      <span className="mono">{account.masked_key}</span>
                      <span>·</span>
                      <span>{secondaryFigure}</span>
                    </div>
                  </div>
                </div>

                <div className="account-figure-group">
                  <div className="account-figure">
                    <div className="figure-primary tabular">{primaryFigure}</div>
                    <div className="figure-secondary tabular">
                      {account.threshold.mode === "percentage" &&
                        `Warn ${account.threshold.warning_value}% · Crit ${account.threshold.critical_value}%`}
                      {account.threshold.mode === "dollar_balance" &&
                        `Warn < ${formatUsd(account.threshold.warning_value)} · Crit < ${formatUsd(account.threshold.critical_value)}`}
                      {account.threshold.mode === "dollar_spend" &&
                        `Warn ${formatUsd(account.threshold.warning_value)} · Crit ${formatUsd(account.threshold.critical_value)}`}
                    </div>
                  </div>
                  <div className="row-actions">
                    <button
                      type="button"
                      className="btn btn-icon"
                      title={`Refresh ${account.name}`}
                      aria-label={`Refresh ${account.name}`}
                      disabled={!account.enabled || is_polling}
                      onClick={() => onRefreshAccount(account.id)}
                    >
                      <RefreshCw size={13} className={is_polling ? "spin" : ""} />
                    </button>
                    <button
                      type="button"
                      className="btn btn-icon"
                      title={`Edit ${account.name}`}
                      aria-label={`Edit ${account.name}`}
                      onClick={() => onEditAccount(account)}
                    >
                      <Pencil size={13} />
                    </button>
                  </div>
                </div>
              </div>

              {account.enabled && snap && snap.usage_percent !== null && (
                <MeterBar
                  percent={snap.usage_percent}
                  status={status}
                  threshold={account.threshold}
                />
              )}

              {snap?.error && (
                <div className="inline-banner is-warn" role="alert">
                  <AlertTriangle size={14} />
                  <span>{snap.error}</span>
                </div>
              )}

              {!snap?.error && snap?.status_reason && (
                <div
                  className={`inline-banner ${
                    snap.status === "critical" ? "is-crit" : "is-warn"
                  }`}
                >
                  <AlertTriangle size={14} />
                  <span>{snap.status_reason}</span>
                </div>
              )}
            </article>
          );
        })}
      </div>
    </>
  );
}
