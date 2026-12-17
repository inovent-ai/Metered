export type ProviderKind =
  | "openai"
  | "vapi"
  | "claude"
  | "dataforseo"
  | "perplexity"
  | "gemini"
  | "grok";

export type ThresholdMode = "percentage" | "dollar_balance" | "dollar_spend";

export type HealthStatus =
  | "normal"
  | "warning"
  | "critical"
  | "error"
  | "unknown";

export type MetricMode = "balance" | "spend";

export type ThemePreference = "system" | "light" | "dark";

export interface ThresholdConfig {
  mode: ThresholdMode;
  monthly_limit_usd: number | null;
  warning_value: number;
  critical_value: number;
  balance_snapshot_usd?: number | null;
  balance_snapshot_at?: string | null;
}

export interface AccountSummary {
  id: string;
  name: string;
  provider: ProviderKind;
  masked_key: string;
  threshold: ThresholdConfig;
  enabled: boolean;
}

export interface ProviderMetric {
  metric_mode: MetricMode;
  currency: string;
  current_spend_usd: number | null;
  remaining_balance_usd: number | null;
  limit_usd: number | null;
  usage_percent: number | null;
  primary_label?: string | null;
  secondary_label: string | null;
  fetched_at: string;
}

export interface AccountMetricSnapshot extends ProviderMetric {
  account_id: string;
  provider: ProviderKind;
  status: HealthStatus;
  status_reason: string | null;
  error: string | null;
}

export interface AppSettings {
  poll_interval_minutes: number;
  notifications_enabled: boolean;
  theme: ThemePreference;
}

export interface DashboardState {
  accounts: AccountSummary[];
  metrics: Record<string, AccountMetricSnapshot>;
  settings: AppSettings;
  overall_status: HealthStatus;
  last_poll_at: string | null;
  is_polling: boolean;
}

export interface CreateAccountInput {
  name: string;
  provider: ProviderKind;
  api_key: string;
  threshold: ThresholdConfig;
  enabled: boolean;
}

export interface UpdateAccountInput {
  id: string;
  name: string;
  provider: ProviderKind;
  api_key: string | null;
  threshold: ThresholdConfig;
  enabled: boolean;
}

export interface TestConnectionInput {
  account_id: string | null;
  name: string | null;
  provider: ProviderKind;
  api_key: string | null;
  threshold: ThresholdConfig | null;
}

export interface TestConnectionResult {
  ok: boolean;
  summary: string;
  metric: ProviderMetric | null;
}

export interface ProviderMeta {
  kind: ProviderKind;
  label: string;
  keyLabel: string;
  placeholder: string;
  hint: string;
  defaultThreshold: ThresholdConfig;
}

export const PROVIDER_CATALOG: ProviderMeta[] = [
  {
    kind: "openai",
    label: "OpenAI",
    keyLabel: "Admin API Key",
    placeholder: "sk-admin-...",
    hint: "Uses GET /v1/organization/costs with an OpenAI Admin key (api.usage.read scope).",
    defaultThreshold: {
      mode: "percentage",
      monthly_limit_usd: 100,
      warning_value: 80,
      critical_value: 95,
    },
  },
  {
    kind: "vapi",
    label: "Vapi",
    keyLabel: "Private API Key",
    placeholder: "key_...",
    hint: "Vapi's API exposes call spend via POST /analytics (not live balance). Track MTD spend directly, or enter your current Vapi balance below to deduct future calls automatically.",
    defaultThreshold: {
      mode: "dollar_spend",
      monthly_limit_usd: null,
      warning_value: 20,
      critical_value: 50,
      balance_snapshot_usd: null,
      balance_snapshot_at: null,
    },
  },
  {
    kind: "claude",
    label: "Claude",
    keyLabel: "Anthropic Admin Key",
    placeholder: "sk-ant-admin01-...",
    hint: "Queries GET /v1/organizations/cost_report using an Anthropic Admin API key.",
    defaultThreshold: {
      mode: "percentage",
      monthly_limit_usd: 100,
      warning_value: 80,
      critical_value: 95,
    },
  },
  {
    kind: "dataforseo",
    label: "DataForSEO",
    keyLabel: "Login : Password (or Base64)",
    placeholder: "login@domain.com:password",
    hint: "Queries GET /v3/appendix/user_data via HTTP Basic Auth for live account balance.",
    defaultThreshold: {
      mode: "dollar_balance",
      monthly_limit_usd: null,
      warning_value: 15,
      critical_value: 5,
    },
  },
  {
    kind: "perplexity",
    label: "Perplexity",
    keyLabel: "Org Analytics API Key",
    placeholder: "pplx-...",
    hint: "Queries GET /v1/analytics/computer/usage for organization credit consumption.",
    defaultThreshold: {
      mode: "percentage",
      monthly_limit_usd: 50,
      warning_value: 80,
      critical_value: 95,
    },
  },
  {
    kind: "gemini",
    label: "Gemini",
    keyLabel: "AI Studio Key (or project_id:oauth_token)",
    placeholder: "AIza... or gcp-project:ya29....",
    hint: "Google AI Studio has no public billing API. Pass an AIza... key for live key/quota health, or project_id:oauth_token for MTD Cloud Monitoring request counts.",
    defaultThreshold: {
      mode: "dollar_spend",
      monthly_limit_usd: null,
      warning_value: 20,
      critical_value: 50,
    },
  },
  {
    kind: "grok",
    label: "Grok",
    keyLabel: "Team ID : Management Key",
    placeholder: "team_id:xai-mgmt-...",
    hint: "Queries xAI Management API (GET /v1/billing/teams/{team_id}/prepaid/balance) for live prepaid credit balance.",
    defaultThreshold: {
      mode: "dollar_balance",
      monthly_limit_usd: null,
      warning_value: 15,
      critical_value: 5,
    },
  },
];

export function getProviderMeta(kind: ProviderKind): ProviderMeta {
  return (
    PROVIDER_CATALOG.find((item) => item.kind === kind) ?? PROVIDER_CATALOG[0]
  );
}
