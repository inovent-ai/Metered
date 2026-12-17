import { useEffect, useRef, useState } from "react";
import { Check, Pencil, Plus, Trash2, X } from "lucide-react";
import { formatUsd } from "../lib/format";
import { getProviderMeta, type AccountSummary } from "../types";
import { ProviderBadge } from "./ProviderBadge";

interface AccountsViewProps {
  accounts: AccountSummary[];
  onAddAccount: () => void;
  onEditAccount: (account: AccountSummary) => void;
  onRenameAccount: (id: string, name: string) => Promise<void>;
  onToggleEnabled: (account: AccountSummary) => Promise<void>;
  onDeleteAccount: (id: string) => Promise<void>;
}

export function AccountsView({
  accounts,
  onAddAccount,
  onEditAccount,
  onRenameAccount,
  onToggleEnabled,
  onDeleteAccount,
}: AccountsViewProps) {
  const [renamingId, setRenamingId] = useState<string | null>(null);
  const [renameDraft, setRenameDraft] = useState("");
  const [busyId, setBusyId] = useState<string | null>(null);
  const [deleteTarget, setDeleteTarget] = useState<AccountSummary | null>(null);
  const deleteDialogRef = useRef<HTMLDialogElement>(null);

  useEffect(() => {
    const dialog = deleteDialogRef.current;
    if (!dialog) return;
    if (deleteTarget && !dialog.open) {
      dialog.showModal();
    } else if (!deleteTarget && dialog.open) {
      dialog.close();
    }
  }, [deleteTarget]);

  // Fallback light-dismiss when closedby="any" is unsupported (e.g. WebKit)
  useEffect(() => {
    const dialog = deleteDialogRef.current;
    if (!dialog || "closedBy" in HTMLDialogElement.prototype) return;

    const outside = (e: PointerEvent) => {
      const r = dialog.getBoundingClientRect();
      return (
        e.clientX < r.left ||
        e.clientX > r.right ||
        e.clientY < r.top ||
        e.clientY > r.bottom
      );
    };

    let pressedOutside = false;
    const onDown = (e: PointerEvent) => {
      pressedOutside = outside(e);
    };
    const onUp = (e: PointerEvent) => {
      if (pressedOutside && outside(e)) {
        setDeleteTarget(null);
      }
      pressedOutside = false;
    };

    dialog.addEventListener("pointerdown", onDown);
    dialog.addEventListener("pointerup", onUp);
    return () => {
      dialog.removeEventListener("pointerdown", onDown);
      dialog.removeEventListener("pointerup", onUp);
    };
  }, []);

  const commitRename = async (id: string) => {
    const trimmed = renameDraft.trim();
    if (!trimmed) return;
    setBusyId(id);
    try {
      await onRenameAccount(id, trimmed);
      setRenamingId(null);
    } finally {
      setBusyId(null);
    }
  };

  const confirmDelete = async () => {
    if (!deleteTarget) return;
    setBusyId(deleteTarget.id);
    try {
      await onDeleteAccount(deleteTarget.id);
      setDeleteTarget(null);
    } finally {
      setBusyId(null);
    }
  };

  return (
    <>
      <div className="panel">
        <div className="panel-header">
          <div>
            <h2 className="panel-title">Connected Accounts</h2>
            <p className="panel-desc">
              Stored as a consolidated JSON array in your OS keychain under{" "}
              <span className="mono">metered-app</span>.
            </p>
          </div>
          <button
            type="button"
            className="btn btn-primary btn-sm"
            onClick={onAddAccount}
          >
            <Plus size={14} />
            Add Account
          </button>
        </div>

        {accounts.length === 0 ? (
          <div className="panel-row">
            <span className="field-hint">
              No accounts configured. Click "Add Account" to connect your first
              API provider.
            </span>
          </div>
        ) : (
          accounts.map((account) => {
            const meta = getProviderMeta(account.provider);
            const isRenaming = renamingId === account.id;
            const isBusy = busyId === account.id;

            return (
              <div key={account.id} className="panel-row">
                <div className="account-identity">
                  <div className="provider-badge">
                    <ProviderBadge provider={account.provider} />
                  </div>
                  <div className="account-title-group">
                    {isRenaming ? (
                      <div className="input-with-action">
                        <input
                          className="input"
                          value={renameDraft}
                          aria-label="New account name"
                          onChange={(e) => setRenameDraft(e.target.value)}
                          onKeyDown={(e) => {
                            if (e.key === "Enter") {
                              e.preventDefault();
                              void commitRename(account.id);
                            } else if (e.key === "Escape") {
                              setRenamingId(null);
                            }
                          }}
                          autoFocus
                        />
                        <button
                          type="button"
                          className="btn btn-primary btn-sm"
                          disabled={isBusy || !renameDraft.trim()}
                          onClick={() => void commitRename(account.id)}
                          aria-label="Save name"
                        >
                          <Check size={13} />
                        </button>
                        <button
                          type="button"
                          className="btn btn-sm"
                          onClick={() => setRenamingId(null)}
                          aria-label="Cancel rename"
                        >
                          <X size={13} />
                        </button>
                      </div>
                    ) : (
                      <div className="account-name-line">
                        <span className="account-name">{account.name}</span>
                        <span className="provider-tag">{meta.label}</span>
                      </div>
                    )}
                    <div className="account-subline">
                      <span className="mono">{account.masked_key}</span>
                      <span>·</span>
                      <span>
                        {account.threshold.monthly_limit_usd !== null
                          ? `Budget ${formatUsd(account.threshold.monthly_limit_usd)}`
                          : "No fixed budget"}
                      </span>
                    </div>
                  </div>
                </div>

                <div className="row-actions">
                  <button
                    type="button"
                    role="switch"
                    aria-checked={account.enabled}
                    aria-label={`Enable polling for ${account.name}`}
                    className={`switch-btn${account.enabled ? " is-on" : ""}`}
                    onClick={() => void onToggleEnabled(account)}
                  >
                    <span className="switch-thumb" />
                  </button>
                  <button
                    type="button"
                    className="btn btn-sm"
                    onClick={() => {
                      setRenamingId(account.id);
                      setRenameDraft(account.name);
                    }}
                  >
                    Rename
                  </button>
                  <button
                    type="button"
                    className="btn btn-sm"
                    onClick={() => onEditAccount(account)}
                  >
                    <Pencil size={12} />
                    Edit
                  </button>
                  <button
                    type="button"
                    className="btn btn-sm btn-danger"
                    aria-label={`Delete ${account.name}`}
                    onClick={() => setDeleteTarget(account)}
                  >
                    <Trash2 size={12} />
                  </button>
                </div>
              </div>
            );
          })
        )}
      </div>

      <dialog
        ref={deleteDialogRef}
        className="modal-dialog modal-sm"
        aria-labelledby="delete-dialog-title"
        {...({ closedby: "any" } as Record<string, string>)}
        onClose={() => setDeleteTarget(null)}
      >
        <div className="dialog-head">
          <h1 id="delete-dialog-title" className="dialog-title">
            Delete Account?
          </h1>
        </div>
        <div className="dialog-body">
          <p style={{ margin: 0 }}>
            Remove <strong>{deleteTarget?.name}</strong> from your OS keychain
            and stop polling its metrics? This cannot be undone.
          </p>
        </div>
        <div className="dialog-foot">
          <span />
          <div className="dialog-foot-right">
            <button
              type="button"
              className="btn"
              autoFocus
              onClick={() => setDeleteTarget(null)}
            >
              Cancel
            </button>
            <button
              type="button"
              className="btn btn-danger"
              disabled={busyId !== null}
              onClick={() => void confirmDelete()}
            >
              Delete Account
            </button>
          </div>
        </div>
      </dialog>
    </>
  );
}
