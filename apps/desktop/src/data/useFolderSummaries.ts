import { useEffect, useState } from "react";
import type { UiColor } from "../generated/protocol";
import { folderCardLabels } from "../lib/fileRows";
import { nexusCall } from "../lib/nexus";
import { FOLDER_PAGE_SIZE } from "./useFolder";

/** Colour, item count and type labels of one folder card. */
export interface FolderSummary {
  readonly color: UiColor;
  readonly total: number;
  readonly labels: readonly [string, string];
}

/** Where a folder card points to. */
export interface FolderSummaryTarget {
  readonly rootId: string;
  readonly relPath: string;
}

export type FolderSummaries = Readonly<Record<string, FolderSummary>>;

/** UI_SPEC.md 3.5 asks for at most eight folders queried in parallel. */
const MAX_CONCURRENT_FOLDERS = 8;

const EMPTY: FolderSummary = { color: "grey", total: 0, labels: ["", ""] };

/** Key of a summary in the returned record. */
export function summaryKey(rootId: string, relPath: string): string {
  return `${rootId}\u0000${relPath}`;
}

/**
 * Loads the colour, total item count and two most common file types of each folder card.
 *
 * The count comes from `files.list` totals, so it covers every page; the labels use the first
 * page only. At most eight folders are queried at once. A failing folder keeps a neutral card.
 */
export function useFolderSummaries(
  targets: readonly FolderSummaryTarget[],
  revision: number,
): FolderSummaries {
  const key = targets.map((target) => summaryKey(target.rootId, target.relPath)).join("\u0001");
  const [summaries, setSummaries] = useState<FolderSummaries>({});

  useEffect(() => {
    const list = key.length === 0 ? [] : key.split("\u0001");
    setSummaries({});
    if (list.length === 0) {
      return;
    }

    let active = true;
    let next = 0;

    async function loadNext(): Promise<void> {
      while (active && next < targets.length) {
        const target = targets[next]!;
        next += 1;
        const summaryKeyValue = summaryKey(target.rootId, target.relPath);
        const [metadata, listing] = await Promise.allSettled([
          nexusCall({
            method: "files.get_metadata",
            params: {
              target: { root_id: target.rootId, rel_path: target.relPath },
              include_hash: false,
            },
          }),
          nexusCall({
            method: "files.list",
            params: {
              root_id: target.rootId,
              rel_path: target.relPath,
              sort: "name",
              order: "asc",
              limit: FOLDER_PAGE_SIZE,
            },
          }),
        ]);

        const summary: FolderSummary = {
          color: metadata.status === "fulfilled" ? metadata.value.entry.color ?? "grey" : "grey",
          total:
            listing.status === "fulfilled"
              ? listing.value.folders + listing.value.files
              : EMPTY.total,
          labels:
            listing.status === "fulfilled"
              ? folderCardLabels(
                  listing.value.items.filter((entry) => entry.kind !== "folder").map((entry) => entry.name),
                )
              : EMPTY.labels,
        };
        if (!active) {
          return;
        }
        setSummaries((current) => ({ ...current, [summaryKeyValue]: summary }));
      }
    }

    const workers = Array.from(
      { length: Math.min(MAX_CONCURRENT_FOLDERS, targets.length) },
      () => loadNext(),
    );
    void Promise.all(workers);

    return () => {
      active = false;
    };
    // The key captures root and path of every target; the array identity must not restart the load.
  }, [key, revision]);

  return summaries;
}
