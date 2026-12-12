import { useEffect, useState } from "react";
import type { RecoveryStatusInfo } from "../generated/protocol";
import { nexusCall } from "../lib/nexus";

/**
 * Whether the startup recovery has something worth telling the person about (S5-07).
 *
 * A report with only zero counters is not shown; the core already leaves the field out in that
 * case, but the check keeps the UI quiet if a future server sends it anyway.
 */
export function recoveryHasActivity(report: RecoveryStatusInfo | null): boolean {
  if (report === null) {
    return false;
  }
  return (
    report.operations > 0 ||
    report.database_restored ||
    report.temp_files_removed > 0 ||
    report.snapshots_purged > 0 ||
    report.snapshots_missing > 0 ||
    report.snapshots_orphaned > 0
  );
}

/** One sentence for the banner, without inventing numbers. */
export function recoverySummary(report: RecoveryStatusInfo): string {
  if (report.database_restored) {
    return "NEXUS restored its database from a backup after the last stop was not clean.";
  }
  const parts: string[] = [];
  if (report.operations > 0) {
    const operations = report.operations === 1 ? "1 interrupted operation" : `${report.operations} interrupted operations`;
    parts.push(`${operations}, ${report.items_done} completed and ${report.items_failed} not completed`);
  }
  if (report.temp_files_removed > 0) {
    parts.push(`${report.temp_files_removed} temporary file(s) removed`);
  }
  if (report.snapshots_orphaned > 0) {
    parts.push(`${report.snapshots_orphaned} orphaned snapshot(s) removed`);
  }
  return parts.length === 0
    ? "NEXUS checked the last session after an unexpected stop."
    : `NEXUS checked the last session: ${parts.join("; ")}.`;
}

/** Reads the optional recovery notice from `system.status` once per mount. */
export function useRecoveryNotice(): RecoveryStatusInfo | null {
  const [notice, setNotice] = useState<RecoveryStatusInfo | null>(null);

  useEffect(() => {
    let active = true;
    void nexusCall({ method: "system.status", params: {} })
      .then((result) => {
        if (active) {
          setNotice(result.recovery ?? null);
        }
      })
      .catch(() => {
        // A missing core is reported by the status bar, not here.
      });
    return () => {
      active = false;
    };
  }, []);

  return notice;
}
