import { useCallback, useEffect, useState } from "react";
import {
  Activity,
  Gauge,
  KeyRound,
  Plus,
  RefreshCw,
  SlidersHorizontal,
} from "lucide-react";
import { api, isTauriRuntime } from "./lib/tauri";
import type {
  AccountSummary,
  AppSettings,
  CreateAccountInput,
  DashboardState,
  UpdateAccountInput,
} from "./types";
import { AccountFormDialog } from "./components/AccountFormDialog";
import { AccountsView } from "./components/AccountsView";
import { OverviewView } from "./components/OverviewView";
import { PreferencesView } from "./components/PreferencesView";
import { StatusPill } from "./components/StatusPill";

type TabId = "overview" | "accounts" | "preferences";

const INITIAL_FALLBACK_STATE: DashboardState = {
  accounts: [],
  metrics: {},
  settings: {
    poll_interval_minutes: 10,
    notifications_enabled: true,
    theme: "system",
  },
  overall_status: "normal",
  last_poll_at: null,
  is_polling: false,
};

export function App() {
  const [state, setState] = useState<DashboardState>(INITIAL_FALLBACK_STATE);
  const [activeTab, setActiveTab] = useState<TabId>("overview");
  const [highlightedId, setHighlightedId] = useState<string | null>(null);
  const [formOpen, setFormOpen] = useState(false);
  const [editingAccount, setEditingAccount] = useState<AccountSummary | null>(
    null,
  );
  const [toast, setToast] = useState<string | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);

  const showToast = useCallback((message: string) => {
    setToast(message);
  }, []);

  useEffect(() => {
    if (!toast) return;
    const timer = window.setTimeout(() => setToast(null), 3200);
    return () => window.clearTimeout(timer);
  }, [toast]);

  useEffect(() => {
    document.documentElement.setAttribute("data-theme", state.settings.theme);
  }, [state.settings.theme]);

  useEffect(() => {
    if (!isTauriRuntime()) {
      return;
    }

    let cancelled = false;
    let unlistenState: (() => void) | undefined;
    let unlistenNav: (() => void) | undefined;

    api
      .getDashboardState()
      .then((initial) => {
        if (!cancelled) {
          setState(initial);
          if (initial.accounts.length === 0) {
            setActiveTab("accounts");
          }
        }
      })
      .catch((err) => {
        if (!cancelled) {
          setLoadError(err instanceof Error ? err.message : String(err));
        }
      });

    api.onStateUpdated((next) => {
      if (!cancelled) setState(next);
    }).then((fn) => {
      unlistenState = fn;
    });

    api.onNavigate((payload) => {
      if (!cancelled) {
        setActiveTab(payload.tab);
        setHighlightedId(payload.accountId);
      }
    }).then((fn) => {
      unlistenNav = fn;
    });

    return () => {
      cancelled = true;
      unlistenState?.();
      unlistenNav?.();
    };
  }, []);

  const openAddDialog = () => {
    setEditingAccount(null);
    setFormOpen(true);
  };

  const openEditDialog = (account: AccountSummary) => {
    setEditingAccount(account);
    setFormOpen(true);
  };

  const handleRefreshAll = async () => {
    try {
      const next = await api.refreshNow(null);
      setState(next);
      showToast("Metrics refreshed");
    } catch (err) {
      showToast(err instanceof Error ? err.message : String(err));
    }
  };

  const handleRefreshAccount = async (accountId: string) => {
    try {
      const next = await api.refreshNow(accountId);
      setState(next);
    } catch (err) {
      showToast(err instanceof Error ? err.message : String(err));
    }
  };

  const handleCreateAccount = async (input: CreateAccountInput) => {
    const next = await api.addAccount(input);
    setState(next);
    setActiveTab("overview");
    showToast(`Added ${input.name}`);
  };

  const handleUpdateAccount = async (input: UpdateAccountInput) => {
    const next = await api.updateAccount(input);
    setState(next);
    showToast(`Updated ${input.name}`);
  };

  const handleRenameAccount = async (id: string, name: string) => {
    const next = await api.renameAccount(id, name);
    setState(next);
    showToast(`Renamed to ${name}`);
  };

  const handleToggleEnabled = async (account: AccountSummary) => {
    const next = await api.updateAccount({
      id: account.id,
      name: account.name,
      provider: account.provider,
      api_key: null,
      threshold: account.threshold,
      enabled: !account.enabled,
    });
    setState(next);
  };

  const handleDeleteAccount = async (id: string) => {
    const next = await api.deleteAccount(id);
    setState(next);
    showToast("Account removed");
  };

  const handleUpdateSettings = async (settings: AppSettings) => {
    const next = await api.updateSettings(settings);
    setState(next);
    showToast("Preferences saved");
  };

  const handleSendTestNotification = async () => {
    try {
      await api.sendTestNotification();
      showToast("Test notification dispatched");
    } catch (err) {
      showToast(err instanceof Error ? err.message : String(err));
    }
  };

  const handleClearCache = async () => {
    const next = await api.clearMetricsCache();
    setState(next);
    showToast("Cached metrics cleared");
  };

  const tabMeta: Record<TabId, { title: string; subtitle: string }> = {
    overview: {
      title: "Usage & Balances",
      subtitle: "Live spend, prepaid balances, and threshold status across connected APIs.",
    },
    accounts: {
      title: "Accounts & Thresholds",
      subtitle: "Manage OS keychain credentials, labels, and per-account alert rules.",
    },
    preferences: {
      title: "Preferences",
      subtitle: "Polling cadence, desktop alert delivery, and local cache settings.",
    },
  };

  return (
    <div className="app-shell">
      <aside className="nav-rail" aria-label="Primary navigation">
        <div>
          <div className="brand-lockup">
            <div className="brand-mark">
              <Gauge size={16} />
            </div>
            <div>
              <div className="brand-name">Metered</div>
              <div className="brand-sub">Tray Resource Monitor</div>
            </div>
          </div>

          <nav className="nav-list">
            <button
              type="button"
              className={`nav-item${activeTab === "overview" ? " is-active" : ""}`}
              onClick={() => setActiveTab("overview")}
            >
              <span className="nav-item-main">
                <Activity size={15} />
                <span>Overview</span>
              </span>
              <span className="nav-count tabular">{state.accounts.length}</span>
            </button>

            <button
              type="button"
              className={`nav-item${activeTab === "accounts" ? " is-active" : ""}`}
              onClick={() => setActiveTab("accounts")}
            >
              <span className="nav-item-main">
                <KeyRound size={15} />
                <span>Accounts</span>
              </span>
            </button>

            <button
              type="button"
              className={`nav-item${activeTab === "preferences" ? " is-active" : ""}`}
              onClick={() => setActiveTab("preferences")}
            >
              <span className="nav-item-main">
                <SlidersHorizontal size={15} />
                <span>Preferences</span>
              </span>
            </button>
          </nav>
        </div>

        <div className="rail-footer">
          <div className="rail-meta">
            <span>Tray Status</span>
            <StatusPill status={state.overall_status} />
          </div>
          <div className="rail-meta">
            <span>Poll Interval</span>
            <span className="tabular">{state.settings.poll_interval_minutes}m</span>
          </div>
        </div>
      </aside>

      <main className="workspace">
        <header className="workspace-header">
          <div>
            <h1 className="workspace-title">{tabMeta[activeTab].title}</h1>
            <p className="workspace-subtitle">{tabMeta[activeTab].subtitle}</p>
          </div>
          <div className="workspace-actions">
            <button
              type="button"
              className="btn"
              disabled={state.is_polling || state.accounts.length === 0}
              onClick={() => void handleRefreshAll()}
            >
              <RefreshCw size={14} className={state.is_polling ? "spin" : ""} />
              {state.is_polling ? "Refreshing..." : "Refresh Now"}
            </button>
            <button
              type="button"
              className="btn btn-primary"
              onClick={openAddDialog}
            >
              <Plus size={14} />
              Add Account
            </button>
          </div>
        </header>

        <div className="workspace-body">
          {loadError && (
            <div className="inline-banner is-crit" role="alert" style={{ marginBottom: 14 }}>
              <span>Failed to load state: {loadError}</span>
            </div>
          )}

          {activeTab === "overview" && (
            <OverviewView
              state={state}
              highlightedAccountId={highlightedId}
              onRefreshAccount={(id) => void handleRefreshAccount(id)}
              onEditAccount={openEditDialog}
              onAddAccount={openAddDialog}
            />
          )}

          {activeTab === "accounts" && (
            <AccountsView
              accounts={state.accounts}
              onAddAccount={openAddDialog}
              onEditAccount={openEditDialog}
              onRenameAccount={handleRenameAccount}
              onToggleEnabled={handleToggleEnabled}
              onDeleteAccount={handleDeleteAccount}
            />
          )}

          {activeTab === "preferences" && (
            <PreferencesView
              settings={state.settings}
              onUpdateSettings={handleUpdateSettings}
              onSendTestNotification={handleSendTestNotification}
              onClearCache={handleClearCache}
            />
          )}
        </div>
      </main>

      <AccountFormDialog
        open={formOpen}
        editing={editingAccount}
        onClose={() => {
          setFormOpen(false);
          setEditingAccount(null);
        }}
        onCreate={handleCreateAccount}
        onUpdate={handleUpdateAccount}
        onTestConnection={(input) => api.testAccountConnection(input)}
      />

      {toast && (
        <div className="toast" role="status" aria-live="polite">
          {toast}
        </div>
      )}
    </div>
  );
}

export default App;
