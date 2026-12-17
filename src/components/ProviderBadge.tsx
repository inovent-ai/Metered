import type { ProviderKind } from "../types";

interface ProviderBadgeProps {
  provider: ProviderKind;
  size?: number;
}

export function ProviderBadge({ provider, size = 18 }: ProviderBadgeProps) {
  switch (provider) {
    case "openai":
      return (
        <svg
          width={size}
          height={size}
          viewBox="0 0 24 24"
          fill="none"
          aria-hidden="true"
        >
          <circle
            cx="12"
            cy="12"
            r="8.2"
            stroke="currentColor"
            strokeWidth="1.75"
          />
          <path
            d="M12 3.8v4.2m0 8v4.2M4.9 7.9l3.6 2.1m7 4l3.6 2.1M19.1 7.9l-3.6 2.1m-7 4l-3.6 2.1"
            stroke="currentColor"
            strokeWidth="1.6"
            strokeLinecap="round"
          />
        </svg>
      );
    case "vapi":
      return (
        <svg
          width={size}
          height={size}
          viewBox="0 0 24 24"
          fill="none"
          aria-hidden="true"
        >
          <path
            d="M5 7l7 11 7-11"
            stroke="currentColor"
            strokeWidth="2"
            strokeLinecap="round"
            strokeLinejoin="round"
          />
          <circle cx="12" cy="7" r="1.7" fill="currentColor" />
        </svg>
      );
    case "claude":
      return (
        <svg
          width={size}
          height={size}
          viewBox="0 0 24 24"
          fill="none"
          aria-hidden="true"
        >
          <path
            d="M12 3.5v17M4.6 7.8l14.8 8.4M19.4 7.8L4.6 16.2"
            stroke="currentColor"
            strokeWidth="1.9"
            strokeLinecap="round"
          />
        </svg>
      );
    case "dataforseo":
      return (
        <svg
          width={size}
          height={size}
          viewBox="0 0 24 24"
          fill="none"
          aria-hidden="true"
        >
          <rect
            x="4"
            y="13"
            width="3.5"
            height="6.5"
            rx="1"
            fill="currentColor"
          />
          <rect
            x="10.25"
            y="9"
            width="3.5"
            height="10.5"
            rx="1"
            fill="currentColor"
          />
          <rect
            x="16.5"
            y="4.5"
            width="3.5"
            height="15"
            rx="1"
            fill="currentColor"
          />
        </svg>
      );
    case "perplexity":
      return (
        <svg
          width={size}
          height={size}
          viewBox="0 0 24 24"
          fill="none"
          aria-hidden="true"
        >
          <path
            d="M12 3v18M5.5 7.5L12 12l6.5-4.5M5.5 16.5L12 12l6.5 4.5"
            stroke="currentColor"
            strokeWidth="1.75"
            strokeLinecap="round"
            strokeLinejoin="round"
          />
          <rect
            x="5.5"
            y="6"
            width="13"
            height="12"
            rx="1.5"
            stroke="currentColor"
            strokeWidth="1.4"
          />
        </svg>
      );
    case "gemini":
      return (
        <svg
          width={size}
          height={size}
          viewBox="0 0 24 24"
          fill="none"
          aria-hidden="true"
        >
          <path
            d="M12 3c.9 5 4 8.1 9 9-5 .9-8.1 4-9 9-.9-5-4-8.1-9-9 5-.9 8.1-4 9-9Z"
            stroke="currentColor"
            strokeWidth="1.75"
            strokeLinejoin="round"
          />
        </svg>
      );
    case "grok":
      return (
        <svg
          width={size}
          height={size}
          viewBox="0 0 24 24"
          fill="none"
          aria-hidden="true"
        >
          <circle
            cx="12"
            cy="12"
            r="8.2"
            stroke="currentColor"
            strokeWidth="1.7"
          />
          <path
            d="M7.5 16.5L16.5 7.5"
            stroke="currentColor"
            strokeWidth="2"
            strokeLinecap="round"
          />
        </svg>
      );
  }
}
