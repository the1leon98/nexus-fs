import { useEffect, useState } from "react";
import type { FileEntryDto } from "../generated/protocol";
import { nexusCall } from "../lib/nexus";
import { folderCardLabels } from "../lib/fileRows";
import { FOLDER_PAGE_SIZE } from "./useFolder";

/** File-type labels for folder cards, keyed by the folder's relative path. */
export type FolderLabels = Readonly<Record<string, readonly [string, string]>>;

/** UI_SPEC.md 3.5 asks for at most eight subfolders queried in parallel. */
const MAX_CONCURRENT_FOLDERS = 8;

const NO_LABELS: readonly [string, string] = ["", ""];

function labelsFor(items: readonly FileEntryDto[]): readonly [string, string] {
  return folderCardLabels(
    items.filter((entry) => entry.kind !== "folder").map((entry) => entry.name),
  );
}

/**
 * Loads the first page of each subfolder to label its folder card with that folder's file types.
 *
 * A failing or empty listing produces no labels. Requests run in a small queue so a folder with
 * many subfolders never opens more than eight `files.list` calls at once.
 */
export function useFolderLabels(
  rootId: string | null,
  folderPaths: readonly string[],
): FolderLabels {
  const pathKey = folderPaths.join("\u0000");
  const [labels, setLabels] = useState<FolderLabels>({});

  useEffect(() => {
    const paths = pathKey.length === 0 ? [] : pathKey.split("\u0000");
    setLabels({});
    if (rootId === null || paths.length === 0) {
      return;
    }
    const root = rootId;

    let active = true;
    let next = 0;

    async function loadNext(): Promise<void> {
      while (active && next < paths.length) {
        const relPath = paths[next]!;
        next += 1;
        let nextLabels = NO_LABELS;
        try {
          const result = await nexusCall({
            method: "files.list",
            params: {
              root_id: root,
              rel_path: relPath,
              sort: "name",
              order: "asc",
              limit: FOLDER_PAGE_SIZE,
            },
          });
          nextLabels = labelsFor(result.items);
        } catch {
          nextLabels = NO_LABELS;
        }
        if (!active) {
          return;
        }
        setLabels((current) => ({ ...current, [relPath]: nextLabels }));
      }
    }

    const workers = Array.from(
      { length: Math.min(MAX_CONCURRENT_FOLDERS, paths.length) },
      () => loadNext(),
    );
    void Promise.all(workers);

    return () => {
      active = false;
    };
  }, [pathKey, rootId]);

  return labels;
}
