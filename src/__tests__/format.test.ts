import { describe, expect, it } from "vitest";
import { formatPercent, formatUsd, validateThreshold } from "../lib/format";

describe("format utilities", () => {
  it("formats USD and percentage values cleanly", () => {
    expect(formatUsd(18.4)).toBe("$18.40");
    expect(formatUsd(null)).toBe("—");
    expect(formatPercent(82.4)).toBe("82%");
    expect(formatPercent(undefined)).toBe("—");
  });

  it("validates threshold configurations by mode", () => {
    expect(
      validateThreshold({
        mode: "percentage",
        monthly_limit_usd: 100,
        warning_value: 80,
        critical_value: 95,
      }),
    ).toBeNull();

    expect(
      validateThreshold({
        mode: "percentage",
        monthly_limit_usd: null,
        warning_value: 80,
        critical_value: 95,
      }),
    ).toContain("monthly limit");

    expect(
      validateThreshold({
        mode: "dollar_balance",
        monthly_limit_usd: null,
        warning_value: 5,
        critical_value: 10,
      }),
    ).toContain("higher than Critical");

    expect(
      validateThreshold({
        mode: "dollar_spend",
        monthly_limit_usd: null,
        warning_value: 50,
        critical_value: 100,
      }),
    ).toBeNull();

    expect(
      validateThreshold({
        mode: "dollar_balance",
        monthly_limit_usd: null,
        warning_value: 5,
        critical_value: 2,
        balance_snapshot_usd: -1,
      }),
    ).toContain("$0 or greater");
  });
});
