import { useCallback, useEffect, useRef, useState } from "react";
import type { RootDto } from "../generated/protocol";
import { listenNexusEvents } from "../lib/events";
import { nexusCall } from "../lib/nexus";
import { describeError } from "../lib/errors";

export interface RootsState {
  readonly roots: readonly RootDto[];
  readonly loading: boolean;
  readonly error: string | null;
  readonly reload: () => Promise<void>;
  readonly addRoot: (path: string, displayName?: string) => Promise<RootDto>;
  readonly createManaged: (path?: string) => Promise<RootDto>;
  /** Takes a storage area out of NEXUS; its files stay where they are. */
  readonly removeRoot: (rootId: string) => Promise<void>;
}

/**
 * Loads the configured storage roots from the core and adds new ones.
 *
 * The core decides whether a folder may become a root (overlap, system folder, own data folder);
 * `describeRootAddError` turns its `details.reason` into a sentence for the sidebar.
 */
export function useRoots(): RootsState {
  const [roots, setRoots] = useState<readonly RootDto[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const active = useRef(true);
  const request = useRef(0);

  useEffect(() => {
    active.current = true;
    return () => {
      active.current = false;
    };
  }, []);

  const reload = useCallback(async () => {
    const requestId = request.current + 1;
    request.current = requestId;
    setLoading(true);
    try {
      const result = await nexusCall({ method: "roots.list", params: {} });
      if (active.current && request.current === requestId) {
        setRoots(result.roots);
        setError(null);
      }
    } catch (reason) {
      if (active.current && request.current === requestId) {
        setError(describeError(reason));
      }
    } finally {
      if (active.current && request.current === requestId) {
        setLoading(false);
      }
    }
  }, []);

  const addRoot = useCallback(
    async (path: string, displayName?: string): Promise<RootDto> => {
      const root = await nexusCall({
        method: "roots.add",
        params: displayName === undefined ? { path } : { path, display_name: displayName },
      });
      if (active.current) {
        setRoots((current) => [...current, root]);
        setError(null);
      }
      return root;
    },
    [],
  );

  const createManaged = useCallback(
    async (path?: string): Promise<RootDto> => {
      const root = await nexusCall({
        method: "roots.create_managed",
        params: path === undefined ? {} : { path },
      });
      if (active.current) {
        setRoots((current) => [...current, root]);
        setError(null);
      }
      return root;
    },
    [],
  );

  const removeRoot = useCallback(async (rootId: string): Promise<void> => {
    await nexusCall({ method: "roots.remove", params: { root_id: rootId } });
    if (active.current) {
      setRoots((current) => current.filter((root) => root.root_id !== rootId));
      setError(null);
    }
  }, []);

  useEffect(() => {
    void reload();
  }, [reload]);

  // A root that goes offline or comes back is shown in the sidebar without a manual reload.
  useEffect(() => {
    let active = true;
    let unlisten: (() => void) | undefined;

    void listenNexusEvents((event) => {
      if (!active || event.event !== "root.status_changed") {
        return;
      }
      setRoots((current) =>
        current.map((root) =>
          root.root_id === event.root_id ? { ...root, status: event.status } : root,
        ),
      );
    })
      .then((stop) => {
        if (active) {
          unlisten = stop;
        } else {
          stop();
        }
      })
      .catch(() => {
        // Without the event channel the sidebar keeps the status from `roots.list`.
      });

    return () => {
      active = false;
      unlisten?.();
    };
  }, []);

  return { roots, loading, error, reload, addRoot, createManaged, removeRoot };
}
