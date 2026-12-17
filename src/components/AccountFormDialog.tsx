import { useEffect, useRef, useState } from "react";
import { Eye, EyeOff, Loader2, PlugZap, X } from "lucide-react";
import { formatRelativeTime, validateThreshold } from "../lib/format";
import {
  getProviderMeta,
  PROVIDER_CATALOG,
  type AccountSummary,
  type CreateAccountInput,
  type ProviderKind,
  type TestConnectionInput,
  type TestConnectionResult,
  type ThresholdMode,
  type UpdateAccountInput,
} from "../types";
import { ProviderBadge } from "./ProviderBadge";

interface AccountFormDialogProps {
  open: boolean;
  editing: AccountSummary | null;
  onClose: () => void;
  onCreate: (input: CreateAccountInput) => Promise<void>;
  onUpdate: (input: UpdateAccountInput) => Promise<void>;
  onTestConnection: (
    input: TestConnectionInput,
  ) => Promise<TestConnectionResult>;
}

export function AccountFormDialog({
  open,
  editing,
  onClose,
  onCreate,
  onUpdate,
  onTestConnection,
}: AccountFormDialogProps) {
  const dialogRef = useRef<HTMLDialogElement>(null);

  const [provider, setProvider] = useState<ProviderKind>("openai");
  const [name, setName] = useState("");
  const [apiKey, setApiKey] = useState("");
  const [showKey, setShowKey] = useState(false);
  const [enabled, setEnabled] = useState(true);
  const [mode, setMode] = useState<ThresholdMode>("percentage");
  const [monthlyLimit, setMonthlyLimit] = useState<string>("100");
  const [warningVal, setWarningVal] = useState<string>("80");
  const [criticalVal, setCriticalVal] = useState<string>("95");
  const [balanceSnapshot, setBalanceSnapshot] = useState<string>("");
  const [balanceSnapshotAt, setBalanceSnapshotAt] = useState<string | null>(
    null,
  );

  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const [testResult, setTestResult] = useState<TestConnectionResult | null>(
    null,
  );
  const [isTesting, setIsTesting] = useState(false);
  const [isSaving, setIsSaving] = useState(false);

  useEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog) return;
    if (open) {
      setErrorMsg(null);
      setTestResult(null);
      setShowKey(false);
      if (editing) {
        setProvider(editing.provider);
        setName(editing.name);
        setApiKey("");
        setEnabled(editing.enabled);
        setMode(editing.threshold.mode);
        setMonthlyLimit(
          editing.threshold.monthly_limit_usd !== null
            ? String(editing.threshold.monthly_limit_usd)
            : "",
        );
        setWarningVal(String(editing.threshold.warning_value));
        setCriticalVal(String(editing.threshold.critical_value));
        setBalanceSnapshot(
          editing.threshold.balance_snapshot_usd !== undefined &&
            editing.threshold.balance_snapshot_usd !== null
            ? String(editing.threshold.balance_snapshot_usd)
            : "",
        );
        setBalanceSnapshotAt(editing.threshold.balance_snapshot_at ?? null);
      } else {
        const meta = getProviderMeta("openai");
        setProvider("openai");
        setName("");
        setApiKey("");
        setEnabled(true);
        setMode(meta.defaultThreshold.mode);
        setMonthlyLimit(
          meta.defaultThreshold.monthly_limit_usd !== null
            ? String(meta.defaultThreshold.monthly_limit_usd)
            : "",
        );
        setWarningVal(String(meta.defaultThreshold.warning_value));
        setCriticalVal(String(meta.defaultThreshold.critical_value));
        setBalanceSnapshot("");
        setBalanceSnapshotAt(null);
      }
      if (!dialog.open) {
        dialog.showModal();
      }
    } else if (dialog.open) {
      dialog.close();
    }
  }, [open, editing]);

  const handleProviderChange = (next: ProviderKind) => {
    setProvider(next);
    setTestResult(null);
    if (!editing) {
      const meta = getProviderMeta(next);
      setMode(meta.defaultThreshold.mode);
      setMonthlyLimit(
        meta.defaultThreshold.monthly_limit_usd !== null
          ? String(meta.defaultThreshold.monthly_limit_usd)
          : "",
      );
      setWarningVal(String(meta.defaultThreshold.warning_value));
      setCriticalVal(String(meta.defaultThreshold.critical_value));
      setBalanceSnapshot("");
      setBalanceSnapshotAt(null);
    }
  };

  const handleVapiBalanceChange = (raw: string) => {
    setBalanceSnapshot(raw);
    setBalanceSnapshotAt(null);
    if (raw.trim() !== "" && mode === "dollar_spend") {
      setMode("dollar_balance");
      setMonthlyLimit("");
      if (warningVal === "20" && criticalVal === "50") {
        setWarningVal("5");
        setCriticalVal("2");
      }
    }
  };

  const buildThreshold = () => {
    const parsedLimit =
      monthlyLimit.trim() === "" ? null : Number(monthlyLimit);
    const parsedSnapshot =
      provider === "vapi" && balanceSnapshot.trim() !== ""
        ? Number(balanceSnapshot)
        : null;
    return {
      mode,
      monthly_limit_usd:
        provider === "vapi" && parsedSnapshot !== null ? null : parsedLimit,
      warning_value: Number(warningVal),
      critical_value: Number(criticalVal),
      balance_snapshot_usd: parsedSnapshot,
      balance_snapshot_at: parsedSnapshot !== null ? balanceSnapshotAt : null,
    };
  };

  const handleTest = async () => {
    setErrorMsg(null);
    setTestResult(null);
    const threshold = buildThreshold();
    const validationErr = validateThreshold(threshold);
    if (validationErr) {
      setErrorMsg(validationErr);
      return;
    }
    if (!editing && !apiKey.trim()) {
      setErrorMsg("Enter an API key first to test the connection.");
      return;
    }
    setIsTesting(true);
    try {
      const res = await onTestConnection({
        account_id: editing ? editing.id : null,
        name: name.trim() || null,
        provider,
        api_key: apiKey.trim() || null,
        threshold,
      });
      setTestResult(res);
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    } finally {
      setIsTesting(false);
    }
  };

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    setErrorMsg(null);

    const trimmedName = name.trim();
    if (!trimmedName) {
      setErrorMsg("Display name is required.");
      return;
    }
    if (!editing && !apiKey.trim()) {
      setErrorMsg("API key is required.");
      return;
    }

    const threshold = buildThreshold();
    const validationErr = validateThreshold(threshold);
    if (validationErr) {
      setErrorMsg(validationErr);
      return;
    }

    setIsSaving(true);
    try {
      if (editing) {
        await onUpdate({
          id: editing.id,
          name: trimmedName,
          provider,
          api_key: apiKey.trim() ? apiKey.trim() : null,
          threshold,
          enabled,
        });
      } else {
        await onCreate({
          name: trimmedName,
          provider,
          api_key: apiKey.trim(),
          threshold,
          enabled,
        });
      }
      onClose();
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    } finally {
      setIsSaving(false);
    }
  };

  const meta = getProviderMeta(provider);
  const thresholdUnit = mode === "percentage" ? "%" : "$";

  return (
    <dialog
      ref={dialogRef}
      className="modal-dialog"
      aria-labelledby="account-form-title"
      {...({ closedby: "closerequest" } as Record<string, string>)}
      onClose={onClose}
    >
      <form onSubmit={(e) => void handleSubmit(e)}>
        <div className="dialog-head">
          <h1 id="account-form-title" className="dialog-title">
            {editing ? `Edit ${editing.name}` : "Add Monitored Account"}
          </h1>
          <button
            type="button"
            className="btn btn-icon"
            aria-label="Close dialog"
            onClick={onClose}
          >
            <X size={14} />
          </button>
        </div>

        <div className="dialog-body">
          <div className="field">
            <span className="field-label">Service Provider</span>
            <div className="provider-picker" role="radiogroup" aria-label="Service Provider">
              {PROVIDER_CATALOG.map((item) => (
                <button
                  key={item.kind}
                  type="button"
                  role="radio"
                  aria-checked={provider === item.kind}
                  className={`provider-option${provider === item.kind ? " is-selected" : ""}`}
                  onClick={() => handleProviderChange(item.kind)}
                >
                  <ProviderBadge provider={item.kind} size={17} />
                  <span>{item.label}</span>
                </button>
              ))}
            </div>
            <span className="field-hint">{meta.hint}</span>
          </div>

          <div className="field">
            <label className="field-label" htmlFor="acc-name">
              Display Name
            </label>
            <input
              id="acc-name"
              className="input"
              placeholder={`${meta.label} - Production`}
              value={name}
              onChange={(e) => setName(e.target.value)}
              autoFocus
              required
            />
          </div>

          <div className="field">
            <label className="field-label" htmlFor="acc-key">
              {meta.keyLabel}
            </label>
            <div className="input-with-action">
              <input
                id="acc-key"
                type={showKey ? "text" : "password"}
                className="input mono"
                placeholder={
                  editing
                    ? `Leave blank to keep ${editing.masked_key}`
                    : meta.placeholder
                }
                value={apiKey}
                onChange={(e) => setApiKey(e.target.value)}
                autoComplete="off"
                spellCheck={false}
              />
              <button
                type="button"
                className="btn btn-icon"
                aria-label={showKey ? "Hide API key" : "Show API key"}
                onClick={() => setShowKey((prev) => !prev)}
              >
                {showKey ? <EyeOff size={14} /> : <Eye size={14} />}
              </button>
            </div>
            <span className="field-hint">
              Stored exclusively in your OS keychain; never written to disk caches.
            </span>
          </div>

          {provider === "vapi" && (
            <div className="field">
              <label className="field-label" htmlFor="vapi-balance-snapshot">
                Current Vapi Balance ($){" "}
                {balanceSnapshotAt && (
                  <span className="field-hint" style={{ fontWeight: 400 }}>
                    · Calibrated {formatRelativeTime(balanceSnapshotAt)}
                  </span>
                )}
              </label>
              <input
                id="vapi-balance-snapshot"
                type="number"
                step="0.01"
                min="0"
                className="input tabular"
                placeholder="e.g. 8.31 from Vapi Billing (optional)"
                value={balanceSnapshot}
                onChange={(e) => handleVapiBalanceChange(e.target.value)}
              />
              <span className="field-hint">
                Vapi has no public balance API. Enter your current balance from
                Vapi Billing and Metered will deduct new calls going forward, or
                leave blank to monitor month-to-date spend.
              </span>
            </div>
          )}

          <div className={provider === "vapi" && mode === "dollar_balance" ? "field" : "grid-2"}>
            <div className="field">
              <label className="field-label" htmlFor="threshold-mode">
                Alert Threshold Rule
              </label>
              <select
                id="threshold-mode"
                className="select"
                value={mode}
                onChange={(e) => setMode(e.target.value as ThresholdMode)}
              >
                <option value="percentage">% of Monthly Limit</option>
                <option value="dollar_balance">Remaining Dollar Balance ($)</option>
                <option value="dollar_spend">Monthly Dollar Spend ($)</option>
              </select>
            </div>

            {!(provider === "vapi" && mode === "dollar_balance") && (
              <div className="field">
                <label className="field-label" htmlFor="monthly-limit">
                  Monthly Quota / Limit ($)
                </label>
                <input
                  id="monthly-limit"
                  type="number"
                  step="0.01"
                  min="0"
                  className="input tabular"
                  placeholder={mode === "percentage" ? "100.00" : "Optional"}
                  value={monthlyLimit}
                  onChange={(e) => setMonthlyLimit(e.target.value)}
                />
              </div>
            )}
          </div>

          <div className="grid-2">
            <div className="field">
              <label className="field-label" htmlFor="warn-threshold">
                Warning Threshold ({thresholdUnit})
              </label>
              <input
                id="warn-threshold"
                type="number"
                step="0.01"
                min="0"
                className="input tabular"
                value={warningVal}
                onChange={(e) => setWarningVal(e.target.value)}
                required
              />
            </div>

            <div className="field">
              <label className="field-label" htmlFor="crit-threshold">
                Critical Threshold ({thresholdUnit})
              </label>
              <input
                id="crit-threshold"
                type="number"
                step="0.01"
                min="0"
                className="input tabular"
                value={criticalVal}
                onChange={(e) => setCriticalVal(e.target.value)}
                required
              />
            </div>
          </div>

          {testResult && (
            <div
              className={`inline-banner ${testResult.ok ? "" : "is-crit"}`}
              role="status"
            >
              <span>{testResult.summary}</span>
            </div>
          )}

          {errorMsg && (
            <div className="inline-banner is-crit" role="alert">
              <span>{errorMsg}</span>
            </div>
          )}
        </div>

        <div className="dialog-foot">
          <button
            type="button"
            className="btn"
            disabled={isTesting || isSaving}
            onClick={() => void handleTest()}
          >
            {isTesting ? (
              <Loader2 size={14} className="spin" />
            ) : (
              <PlugZap size={14} />
            )}
            Test Connection
          </button>

          <div className="dialog-foot-right">
            <button type="button" className="btn" onClick={onClose}>
              Cancel
            </button>
            <button
              type="submit"
              className="btn btn-primary"
              disabled={isSaving || isTesting}
            >
              {isSaving ? "Saving..." : editing ? "Save Changes" : "Add Account"}
            </button>
          </div>
        </div>
      </form>
    </dialog>
  );
}
