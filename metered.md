# Metered — System Tray Resource Monitor Specification

## 1. Overview & Architecture
- **Project Name:** Metered
- **Framework:** Tauri (Rust backend + Web frontend)
- **App Type:** Desktop System Tray / Status Bar Application
- **Core Engine:** Rust-based background polling service running at configurable intervals (e.g., every 5–15 minutes).
- **Data Layer:** Local OS Secure Storage for credentials and lightweight local caching for usage metrics.

## 2. Secure Storage Module
- **Implementation:** Utilize the Rust `keyring` crate to integrate with native OS keychains (Windows Credential Manager, macOS Keychain, Linux Secret Service).
- **Format:** Serialize all connected accounts into a single consolidated JSON array inside the keychain under a service identifier (e.g., `metered-app`). Each entry includes a unique `id`, a user-defined `name` (label), the `provider` type, and its credentials/thresholds:
  ```json
  {
    "accounts": [
      {
        "id": "uuid-1",
        "name": "OpenAI - Personal",
        "provider": "openai",
        "api_key": "sk-..."
      },
      {
        "id": "uuid-2",
        "name": "OpenAI - Work",
        "provider": "openai",
        "api_key": "sk-..."
      },
      {
        "id": "uuid-3",
        "name": "Vapi Production",
        "provider": "vapi",
        "api_key": "key_..."
      },
      {
        "id": "uuid-4",
        "name": "Claude Console",
        "provider": "claude",
        "api_key": "sk-ant-..."
      },
      {
        "id": "uuid-5",
        "name": "DataForSEO Main",
        "provider": "dataforseo",
        "api_key": "login:password_hash"
      },
      {
        "id": "uuid-6",
        "name": "Perplexity API",
        "provider": "perplexity",
        "api_key": "pplx-..."
      }
    ]
  }
  ```
- **Operations:** Read/write operations should be handled strictly in the Rust layer to keep sensitive tokens out of the frontend state whenever possible.

## 3. Monitored Services & Integrations
Each service provider will implement a standardized Rust trait for fetching resource metrics, accepting an account's credentials and returning its normalized usage/balance data:

1. **Vapi:** Poll balance/credit endpoints to monitor remaining prepaid funds.
2. **OpenAI:** Poll usage/costs APIs to track monthly usage against set account limits.
3. **Claude (Anthropic):** Fetch usage and rate limit status via Console metrics endpoints.
4. **DataForSEO:** Query the `/v3/user_data` endpoint to retrieve remaining account balance.
5. **Perplexity:** Poll analytics or account usage endpoints to track remaining credit and query limits.

*Note: Multiple accounts can share the same provider adapter, keyed independently by their unique `id`.*

## 4. System Tray UI & Notifications
- **Tray Icon:** 
  - Dynamic status badge indicating overall account health (reflects the worst status across all connected accounts).
  - Color indicator: Green (Normal), Yellow (Warning threshold reached), Red (Critical threshold / depleted).
- **Quick-Access Menu:** Clicking the Metered system tray icon displays a flyout menu with:
  - List of all connected accounts identified by their custom `name` (e.g., *OpenAI - Personal*, *OpenAI - Work*) along with their provider icon/tag and remaining balance or monthly spend.
  - Last updated timestamp and a manual "Refresh Now" trigger.
  - Quick link to open full app settings.
- **Desktop Notifications:** Trigger native OS alerts referencing the specific account's custom `name` when it crosses user-defined threshold limits (e.g., `"OpenAI - Work has reached 80% of its monthly quota"` or `"Vapi Production balance is under $5.00"`).

## 5. Configuration & Settings Window
- Accessible via the tray menu to manage:
  - Polling interval duration.
  - Connected accounts list with options to **Add**, **Rename**, **Edit**, or **Delete** accounts.
  - Per-account threshold alerts (warning % and critical %, or dollar balance thresholds).
  - Form to securely input/update provider type, custom display name, and API key.