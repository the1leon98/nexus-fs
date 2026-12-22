import { useEffect } from "react";
import { Check } from "lucide-react";
import { nexusCall } from "../lib/nexus";
import {
  reportServiceReachable,
  reportServiceUnreachable,
  useServiceConnection,
} from "../lib/serviceConnection";
import { formatSelectionBytes } from "../lib/fileList";
import { useIndexStatus, type IndexStatus } from "../data/useIndexStatus";
import { useApprovals } from "../data/useApprovals";
import { useWorkspace } from "./workspace";

function loadProtocolVersion(): Promise<string> {
  return nexusCall({ method: "system.status", params: {} }).then(
    (result) => result.protocol_version,
  );
}

/**
 * Reads the protocol version from the service so the shell proves the transport works without
 * turning the status bar into a dashboard. The connection state is shared with the banner.
 */
function useCoreConnection() {
  const connection = useServiceConnection();

  useEffect(() => {
    let active = true;

    loadProtocolVersion()
      .then((protocolVersion) => {
        if (active) {
          reportServiceReachable(protocolVersion);
        }
      })
      .catch(() => {
        if (active) {
          reportServiceUnreachable();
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
 * The index area follows `system.status` and the live `index.progress` events; the connection
 * area shows whether the NEXUS service is reachable and which protocol it speaks (S6-03).
 */
export function StatusBar({
  onOpenActivity,
}: {
  readonly onOpenActivity?: () => void;
}) {
  const { reachable, protocolVersion } = useCoreConnection();
  const index = useIndexStatus();
  const { pendingCount } = useApprovals();
  const { currentRoot, listing, selection } = useWorkspace();
  const coreLabel = !reachable
    ? "NEXUS service not reachable"
    : protocolVersion !== null
      ? `Connected · Protocol ${protocolVersion}`
      : "Protocol …";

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
        <span className="hidden whitespace-nowrap text-text-secondary xl:inline">{selectionLabel}</span>
      )}
      <span className="flex-1" />
      <span className="hidden items-center gap-1.5 whitespace-nowrap lg:flex">
        <IndexIndicator status={index} />
      </span>
      {pendingCount > 0 ? (
        <button
          type="button"
          onClick={onOpenActivity}
          disabled={onOpenActivity === undefined}
          className="flex items-center gap-1.5 whitespace-nowrap border-0 bg-transparent p-0 text-sm text-text-secondary hover:text-text-primary disabled:pointer-events-none"
        >
          <span
            aria-hidden="true"
            className="h-1.5 w-1.5 rounded-full bg-status-danger shadow-accent-dot"
          />
          {pendingCount} awaiting approval
        </button>
      ) : null}
      <span
        className="hidden items-center gap-1.5 whitespace-nowrap text-xs text-text-faint xl:flex"
        title={
          reachable
            ? "Connection to the NEXUS service and protocol version reported by it."
            : "The NEXUS service is not reachable."
        }
      >
        <span
          aria-hidden="true"
          className={`h-1.5 w-1.5 rounded-full ${
            reachable ? "bg-status-success" : "bg-status-danger"
          }`}
        />
        {coreLabel}
      </span>
    </footer>
  );
}
