import { useEffect, useState } from "react";
import { Check } from "lucide-react";
import { nexusCall } from "../lib/nexus";
import { formatSelectionBytes } from "../lib/fileList";
import { useIndexStatus, type IndexStatus } from "../data/useIndexStatus";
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

/** Text of the index area in the status bar (UI_SPEC.md 3.4). */
export function indexLabel(status: IndexStatus): string {
  if (!status.known) {
    return "Not indexed yet";
  }
  if (status.scanning) {
    return `Indexing… ${status.files} files`;
  }
  if (status.lastIndexedAt === null) {
    return "Indexed";
  }
  const time = new Date(status.lastIndexedAt).toLocaleTimeString([], {
    hour: "2-digit",
    minute: "2-digit",
    hour12: false,
  });
  return `Indexed · ${time}`;
}

function IndexIndicator({ status }: { readonly status: IndexStatus }) {
  if (!status.known) {
    return (
      <>
        <span aria-hidden="true" className="h-1.5 w-1.5 rounded-full bg-text-placeholder" />
        <span>{indexLabel(status)}</span>
      </>
    );
  }
  if (status.scanning) {
    return (
      <>
        <span aria-hidden="true" className="h-1.5 w-1.5 rounded-full bg-status-warning" />
        <span>{indexLabel(status)}</span>
      </>
    );
  }
  return (
    <>
      <Check size={13} strokeWidth={2.4} aria-hidden="true" className="text-status-success" />
      <span title={`${status.files} files indexed`}>{indexLabel(status)}</span>
    </>
  );
}

/**
 * Status bar with real counters (UI_SPEC.md 3.4).
 *
 * The index area follows `system.status` and the live `index.progress` events; agent and
 * approval areas stay hidden until their features exist, so the bar never shows invented numbers.
 */
export function StatusBar() {
  const { protocolVersion, failed } = useCoreConnection();
  const index = useIndexStatus();
  const { currentRoot, listing, selection } = useWorkspace();
  const coreLabel =
    protocolVersion !== null ? `Protocol ${protocolVersion}` : failed ? "Core offline" : "Protocol …";

  const counterLabel =
    currentRoot === null
      ? "No storage area selected"
      : `${listing.folders} folders · ${listing.files} files here`;
  const selectionLabel =
    selection.count > 0
      ? `${selection.count} selected${
          selection.sizeBytes === null
            ? ""
            : ` · ${formatSelectionBytes(selection.sizeBytes)}`
        }`
      : null;

  return (
    <footer className="flex h-statusbar flex-none items-center gap-[18px] border-t border-border-subtle bg-bg-chrome px-4 text-sm text-text-faint">
      <span className="whitespace-nowrap">{counterLabel}</span>
      {selectionLabel === null ? null : (
        <span className="hidden whitespace-nowrap text-text-muted xl:inline">{selectionLabel}</span>
      )}
      <span className="flex-1" />
      <span className="hidden items-center gap-1.5 whitespace-nowrap lg:flex">
        <IndexIndicator status={index} />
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
