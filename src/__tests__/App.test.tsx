import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import App from "../App";
import type { DashboardState } from "../types";

const invokeMock = vi.fn();
const listenMock = vi.fn();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: (...args: unknown[]) => listenMock(...args),
}));

const populatedState: DashboardState = {
  accounts: [
    {
      id: "uuid-1",
      name: "OpenAI - Personal",
      provider: "openai",
      masked_key: "sk-a••••1234",
      threshold: {
        mode: "percentage",
        monthly_limit_usd: 100,
        warning_value: 80,
        critical_value: 95,
      },
      enabled: true,
    },
    {
      id: "uuid-3",
      name: "Vapi Production",
      provider: "vapi",
      masked_key: "key_••••9999",
      threshold: {
        mode: "dollar_balance",
        monthly_limit_usd: 50,
        warning_value: 10,
        critical_value: 5,
      },
      enabled: true,
    },
  ],
  metrics: {
    "uuid-1": {
      account_id: "uuid-1",
      provider: "openai",
      metric_mode: "spend",
      currency: "USD",
      current_spend_usd: 82.5,
      remaining_balance_usd: 17.5,
      limit_usd: 100,
      usage_percent: 82.5,
      secondary_label: "Month-to-date organization spend",
      status: "warning",
      status_reason: "OpenAI - Personal has reached 83% of its monthly quota",
      fetched_at: new Date().toISOString(),
      error: null,
    },
    "uuid-3": {
      account_id: "uuid-3",
      provider: "vapi",
      metric_mode: "balance",
      currency: "USD",
      current_spend_usd: 18,
      remaining_balance_usd: 32,
      limit_usd: 50,
      usage_percent: 36,
      secondary_label: "12 calls · 6.5 min",
      status: "normal",
      status_reason: null,
      fetched_at: new Date().toISOString(),
      error: null,
    },
  },
  settings: {
    poll_interval_minutes: 10,
    notifications_enabled: true,
    theme: "system",
  },
  overall_status: "warning",
  last_poll_at: new Date().toISOString(),
  is_polling: false,
};

describe("Metered App", () => {
  beforeEach(() => {
    invokeMock.mockReset();
    listenMock.mockReset();
    listenMock.mockResolvedValue(() => {});
    (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = {};
  });

  it("renders empty onboarding state when no accounts are configured", async () => {
    invokeMock.mockResolvedValueOnce({
      ...populatedState,
      accounts: [],
      metrics: {},
      overall_status: "normal",
      last_poll_at: null,
    });

    render(<App />);
    await waitFor(() => {
      expect(screen.getByText("Connected Accounts")).toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole("button", { name: /Overview/i }));
    expect(screen.getByText("No monitored accounts yet")).toBeInTheDocument();
  });

  it("renders accounts, validates add form, and updates polling interval", async () => {
    invokeMock.mockImplementation(async (cmd: string, args?: Record<string, unknown>) => {
      if (cmd === "get_dashboard_state") return populatedState;
      if (cmd === "add_account") {
        const input = args?.input as { name: string; provider: string };
        return {
          ...populatedState,
          accounts: [
            ...populatedState.accounts,
            {
              id: "uuid-new",
              name: input.name,
              provider: input.provider,
              masked_key: "sk-a••••abcd",
              threshold: {
                mode: "percentage",
                monthly_limit_usd: 100,
                warning_value: 80,
                critical_value: 95,
              },
              enabled: true,
            },
          ],
        };
      }
      if (cmd === "update_settings") {
        return {
          ...populatedState,
          settings: args?.settings,
        };
      }
      return populatedState;
    });

    render(<App />);

    await waitFor(() => {
      expect(screen.getByText("OpenAI - Personal")).toBeInTheDocument();
      expect(screen.getByText("Vapi Production")).toBeInTheDocument();
    });

    // Open Add Account dialog
    fireEvent.click(screen.getByRole("button", { name: /Add Account/i }));
    fireEvent.change(screen.getByLabelText("Display Name"), {
      target: { value: "OpenAI - Work" },
    });
    fireEvent.change(screen.getByLabelText("Admin API Key"), {
      target: { value: "sk-admin-work-key" },
    });
    const submitBtns = screen.getAllByRole("button", { name: "Add Account" });
    fireEvent.click(submitBtns[submitBtns.length - 1]);

    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith(
        "add_account",
        expect.objectContaining({
          input: expect.objectContaining({ name: "OpenAI - Work", provider: "openai" }),
        }),
      );
    });

    // Update polling interval in Preferences
    fireEvent.click(screen.getByRole("button", { name: /Preferences/i }));
    fireEvent.click(screen.getByRole("button", { name: "15m" }));

    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("update_settings", {
        settings: expect.objectContaining({ poll_interval_minutes: 15 }),
      });
    });
  });

  it("supports Vapi balance calibration in Add Account dialog", async () => {
    invokeMock.mockImplementation(async (cmd: string) => {
      if (cmd === "get_dashboard_state") {
        return { ...populatedState, accounts: [], metrics: {} };
      }
      return populatedState;
    });

    render(<App />);
    await waitFor(() => {
      expect(screen.getByText("Connected Accounts")).toBeInTheDocument();
    });

    fireEvent.click(screen.getAllByRole("button", { name: /Add Account/i })[0]);
    fireEvent.click(screen.getByRole("radio", { name: "Vapi" }));
    fireEvent.change(screen.getByLabelText("Display Name"), {
      target: { value: "Vapi Main" },
    });
    fireEvent.change(screen.getByLabelText("Private API Key"), {
      target: { value: "key_vapi_live" },
    });
    fireEvent.change(screen.getByLabelText(/Current Vapi Balance/i), {
      target: { value: "8.31" },
    });

    const submitBtns = screen.getAllByRole("button", { name: "Add Account" });
    fireEvent.click(submitBtns[submitBtns.length - 1]);

    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith(
        "add_account",
        expect.objectContaining({
          input: expect.objectContaining({
            name: "Vapi Main",
            provider: "vapi",
            threshold: expect.objectContaining({
              mode: "dollar_balance",
              monthly_limit_usd: null,
              balance_snapshot_usd: 8.31,
            }),
          }),
        }),
      );
    });
  });

  it("supports Gemini and Grok in provider picker and account creation", async () => {
    invokeMock.mockImplementation(async (cmd: string) => {
      if (cmd === "get_dashboard_state") {
        return { ...populatedState, accounts: [], metrics: {} };
      }
      return populatedState;
    });

    render(<App />);
    await waitFor(() => {
      expect(screen.getByText("Connected Accounts")).toBeInTheDocument();
    });

    fireEvent.click(screen.getAllByRole("button", { name: /Add Account/i })[0]);
    expect(screen.getByRole("radio", { name: "Gemini" })).toBeInTheDocument();

    fireEvent.click(screen.getByRole("radio", { name: "Grok" }));
    fireEvent.change(screen.getByLabelText("Display Name"), {
      target: { value: "xAI Grok Team" },
    });
    fireEvent.change(screen.getByLabelText("Team ID : Management Key"), {
      target: { value: "team_abc:xai-mgmt-secret" },
    });

    const submitBtns = screen.getAllByRole("button", { name: "Add Account" });
    fireEvent.click(submitBtns[submitBtns.length - 1]);

    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith(
        "add_account",
        expect.objectContaining({
          input: expect.objectContaining({
            name: "xAI Grok Team",
            provider: "grok",
            api_key: "team_abc:xai-mgmt-secret",
          }),
        }),
      );
    });
  });
});
