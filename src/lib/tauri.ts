import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  AppSettings,
  CreateAccountInput,
  DashboardState,
  TestConnectionInput,
  TestConnectionResult,
  UpdateAccountInput,
} from "../types";

export interface NavigateEventPayload {
  tab: "overview" | "accounts" | "preferences";
  accountId: string | null;
}

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export const api = {
  getDashboardState(): Promise<DashboardState> {
    return invoke<DashboardState>("get_dashboard_state");
  },
  addAccount(input: CreateAccountInput): Promise<DashboardState> {
    return invoke<DashboardState>("add_account", { input });
  },
  updateAccount(input: UpdateAccountInput): Promise<DashboardState> {
    return invoke<DashboardState>("update_account", { input });
  },
  renameAccount(id: string, name: string): Promise<DashboardState> {
    return invoke<DashboardState>("rename_account", { id, name });
  },
  deleteAccount(id: string): Promise<DashboardState> {
    return invoke<DashboardState>("delete_account", { id });
  },
  testAccountConnection(
    input: TestConnectionInput,
  ): Promise<TestConnectionResult> {
    return invoke<TestConnectionResult>("test_account_connection", { input });
  },
  refreshNow(accountId: string | null = null): Promise<DashboardState> {
    return invoke<DashboardState>("refresh_now", { accountId });
  },
  updateSettings(settings: AppSettings): Promise<DashboardState> {
    return invoke<DashboardState>("update_settings", { settings });
  },
  sendTestNotification(): Promise<void> {
    return invoke<void>("send_test_notification");
  },
  clearMetricsCache(): Promise<DashboardState> {
    return invoke<DashboardState>("clear_metrics_cache");
  },
  onStateUpdated(cb: (state: DashboardState) => void): Promise<UnlistenFn> {
    return listen<DashboardState>("metered://state-updated", (event) => {
      cb(event.payload);
    });
  },
  onNavigate(cb: (payload: NavigateEventPayload) => void): Promise<UnlistenFn> {
    return listen<NavigateEventPayload>("metered://navigate", (event) => {
      cb(event.payload);
    });
  },
};
