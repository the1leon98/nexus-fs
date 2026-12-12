import { describe, expect, it } from "vitest";
import type { RecoveryStatusInfo } from "../generated/protocol";
import { recoveryHasActivity, recoverySummary } from "./useRecoveryNotice";

function report(overrides: Partial<RecoveryStatusInfo> = {}): RecoveryStatusInfo {
  return {
    recovered_at: 1_764_832_800_000,
    operations: 0,
    items_done: 0,
    items_failed: 0,
    temp_files_removed: 0,
    snapshots_purged: 0,
    snapshots_missing: 0,
    snapshots_orphaned: 0,
    database_restored: false,
    ...overrides,
  };
}

describe("recovery notice", () => {
  it("stays hidden when the recovery did nothing", () => {
    expect(recoveryHasActivity(null)).toBe(false);
    expect(recoveryHasActivity(report())).toBe(false);
  });

  it("is shown for interrupted operations and restored databases", () => {
    expect(recoveryHasActivity(report({ operations: 1 }))).toBe(true);
    expect(recoveryHasActivity(report({ database_restored: true }))).toBe(true);
  });

  it("describes the real counters", () => {
    expect(
      recoverySummary(report({ operations: 1, items_done: 1, items_failed: 2 })),
    ).toContain("1 interrupted operation, 1 completed and 2 not completed");
    expect(recoverySummary(report({ database_restored: true }))).toContain("backup");
    expect(recoverySummary(report({ temp_files_removed: 2 }))).toContain("2 temporary file(s)");
  });
});
