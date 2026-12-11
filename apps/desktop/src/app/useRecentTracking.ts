import { useEffect, useRef } from "react";
import { useUiData } from "./uiData";
import { useWorkspace } from "./workspace";

/**
 * Records every folder that is opened as "Recently opened" (S4-07: opening a folder calls
 * `ui.recent.touch`), wherever it was opened: Explorer, sidebar tree, breadcrumb, search or Home.
 *
 * The storage root itself is not recorded. The same folder is recorded once while it stays open.
 */
export function useRecentTracking(): void {
  const { currentRoot, relPath } = useWorkspace();
  const { touchRecent } = useUiData();
  const rootId = currentRoot?.root_id ?? null;
  const last = useRef<string | null>(null);

  useEffect(() => {
    if (rootId === null || relPath.length === 0) {
      last.current = null;
      return;
    }
    const key = `${rootId}\u0000${relPath}`;
    if (last.current === key) {
      return;
    }
    last.current = key;
    void touchRecent({ root_id: rootId, rel_path: relPath });
  }, [rootId, relPath, touchRecent]);
}
