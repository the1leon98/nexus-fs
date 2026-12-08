import { useEffect, useState } from "react";
import { nexusCall } from "../lib/nexus";
import { formatSelectionBytes } from "../lib/fileList";
import { useWorkspace } from "./workspace";

interface CoreConnection {
  readonly protocolVersion: string | null;
  readonly failed: boolean;
}

function loadProtocolVersion(): Promise<string> {
  return nexusCall({ method: "system.status", params: {} }).then(
    (result) => result.protocol_version,
  );
}

/**
 * Reads the protocol version from the core so the shell proves the transport works without
 * turning the status bar into a dashboard.
 */
function useCoreConnection(): CoreConnection {
  const [connection, setConnection] = useState<CoreConnection>({
    protocolVersion: null,
    failed: false,
  });

  useEffect(() => {
    let active = true;

    loadProtocolVersion()
      .then((protocolVersion) => {
        if (active) {
          setConnection({ protocolVersion, failed: false });
        }
      })
      .catch(() => {
        if (active) {
          setConnection({ protocolVersion: null, failed: true });
        }
      });

    return () => {
      active = false;
    };
  }, []);

  return connection;
}

/**
 * Status bar with real counters (UI_SPEC.md 3.4).
 *
 * The index, agent and approval areas stay hidden until their features exist; the bar never shows
 * invented numbers. The protocol version still comes from `system.status`.
 */
export function StatusBar() {
  const { protocolVersion, failed } = useCoreConnection();
  const { currentRoot, listing, selection } = useWorkspace();
  const coreLabel =
    protocolVersion !== null ? `Protocol ${protocolVersion}` : failed ? "Core offline" : "Protocol …";

  const counterLabel =
    currentRoot === null
      ? "No storage area selected"
      : `${listing.folders} folders · ${listing.files} files here`;
  const selectionLabel =
    selection.count > 0
      ? `${selection.count} selected · ${formatSelectionBytes(selection.sizeBytes)}`
      : null;

  return (
    <footer className="flex h-statusbar flex-none items-center gap-[18px] border-t border-border-subtle bg-bg-chrome px-4 text-sm text-text-faint">
      <span className="whitespace-nowrap">{counterLabel}</span>
      {selectionLabel === null ? null : (
        <span className="hidden whitespace-nowrap text-text-muted xl:inline">{selectionLabel}</span>
      )}
      <span className="flex-1" />
      <span className="hidden items-center gap-1.5 whitespace-nowrap lg:flex">
        <span aria-hidden="true" className="h-1.5 w-1.5 rounded-full bg-text-placeholder" />
        Not indexed yet
      </span>
      <span
        className="hidden whitespace-nowrap text-xs text-text-faint xl:inline"
        title={failed ? "The NEXUS core is not reachable." : "Protocol version reported by the NEXUS core."}
      >
        {coreLabel}
      </span>
    </footer>
  );
}
