import { useState } from "react";
import { BellRing, ShieldCheck, Trash2 } from "lucide-react";
import type { AppSettings, ThemePreference } from "../types";

interface PreferencesViewProps {
  settings: AppSettings;
  onUpdateSettings: (next: AppSettings) => Promise<void>;
  onSendTestNotification: () => Promise<void>;
  onClearCache: () => Promise<void>;
}

const INTERVAL_PRESETS = [5, 10, 15, 30];

export function PreferencesView({
  settings,
  onUpdateSettings,
  onSendTestNotification,
  onClearCache,
}: PreferencesViewProps) {
  const [customMinutes, setCustomMinutes] = useState<string>(
    String(settings.poll_interval_minutes),
  );
  const [busy, setBusy] = useState(false);

  const applyInterval = async (mins: number) => {
    const clamped = Math.max(1, Math.min(120, Math.round(mins)));
    setCustomMinutes(String(clamped));
    setBusy(true);
    try {
      await onUpdateSettings({ ...settings, poll_interval_minutes: clamped });
    } finally {
      setBusy(false);
    }
  };

  const applyTheme = async (theme: ThemePreference) => {
    await onUpdateSettings({ ...settings, theme });
  };

  const toggleNotifications = async () => {
    await onUpdateSettings({
      ...settings,
      notifications_enabled: !settings.notifications_enabled,
    });
  };

  return (
    <>
      <div className="panel">
        <div className="panel-header">
          <div>
            <h2 className="panel-title">Polling Schedule</h2>
            <p className="panel-desc">
              Configure how often Metered polls connected provider APIs in the
              background.
            </p>
          </div>
        </div>
        <div className="panel-row">
          <div>
            <div className="field-label">Refresh Interval</div>
            <div className="field-hint">
              Recommended: every 5–15 minutes to keep metrics fresh without
              hitting rate limits.
            </div>
          </div>
          <div className="row-actions">
            <div className="segmented" role="group" aria-label="Interval presets">
              {INTERVAL_PRESETS.map((mins) => (
                <button
                  key={mins}
                  type="button"
                  className={`segmented-btn tabular${settings.poll_interval_minutes === mins ? " is-active" : ""}`}
                  disabled={busy}
                  onClick={() => void applyInterval(mins)}
                >
                  {mins}m
                </button>
              ))}
            </div>
            <input
              type="number"
              min={1}
              max={120}
              aria-label="Custom polling interval in minutes"
              className="input tabular"
              style={{ width: "74px" }}
              value={customMinutes}
              onChange={(e) => setCustomMinutes(e.target.value)}
              onBlur={() => {
                const n = Number(customMinutes);
                if (Number.isFinite(n) && n >= 1) {
                  void applyInterval(n);
                } else {
                  setCustomMinutes(String(settings.poll_interval_minutes));
                }
              }}
              onKeyDown={(e) => {
                if (e.key === "Enter") {
                  const n = Number(customMinutes);
                  if (Number.isFinite(n) && n >= 1) {
                    void applyInterval(n);
                  }
                }
              }}
            />
          </div>
        </div>
      </div>

      <div className="panel">
        <div className="panel-header">
          <div>
            <h2 className="panel-title">Desktop Alerts & Appearance</h2>
            <p className="panel-desc">
              Native OS notifications trigger when an account crosses its
              warning or critical threshold.
            </p>
          </div>
        </div>
        <div className="panel-row">
          <div>
            <div className="field-label">Enable Threshold Notifications</div>
            <div className="field-hint">
              Fires once when crossing into Warning or escalating to Critical.
            </div>
          </div>
          <div className="row-actions">
            <button
              type="button"
              className="btn btn-sm"
              onClick={() => void onSendTestNotification()}
            >
              <BellRing size={13} />
              Test Alert
            </button>
            <button
              type="button"
              role="switch"
              aria-checked={settings.notifications_enabled}
              aria-label="Enable threshold notifications"
              className={`switch-btn${settings.notifications_enabled ? " is-on" : ""}`}
              onClick={() => void toggleNotifications()}
            >
              <span className="switch-thumb" />
            </button>
          </div>
        </div>

        <div className="panel-row">
          <div>
            <div className="field-label">Window Theme</div>
            <div className="field-hint">
              Match your OS appearance or lock Metered to light or dark mode.
            </div>
          </div>
          <div className="segmented" role="group" aria-label="Window Theme">
            {(["system", "light", "dark"] as ThemePreference[]).map((theme) => (
              <button
                key={theme}
                type="button"
                className={`segmented-btn${settings.theme === theme ? " is-active" : ""}`}
                onClick={() => void applyTheme(theme)}
              >
                {theme.charAt(0).toUpperCase() + theme.slice(1)}
              </button>
            ))}
          </div>
        </div>
      </div>

      <div className="panel">
        <div className="panel-header">
          <div>
            <h2 className="panel-title">Keychain & Metrics Cache</h2>
            <p className="panel-desc">
              Credentials stay inside the Rust backend and native OS keychain.
            </p>
          </div>
        </div>
        <div className="panel-row">
          <div className="account-identity">
            <div className="provider-badge">
              <ShieldCheck size={16} />
            </div>
            <div>
              <div className="field-label">
                OS Keychain Service: <span className="mono">metered-app</span>
              </div>
              <div className="field-hint">
                API keys are never sent to the WebView or stored in local cache
                JSON.
              </div>
            </div>
          </div>
          <button
            type="button"
            className="btn btn-sm"
            onClick={() => void onClearCache()}
          >
            <Trash2 size={13} />
            Clear Cache
          </button>
        </div>
      </div>
    </>
  );
}
