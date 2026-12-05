import { useEffect, useState } from "react";
import { Bot, Check } from "lucide-react";
import { nexusCall } from "../lib/nexus";
import { formatSelectionBytes } from "../lib/fileList";
import { demoFiles, demoStatus, demoSubfolders } from "../demo/demoData";
import { useDemoWorkspace } from "./demoWorkspace";

interface CoreConnection {
  readonly protocolVersion: string | null;
  readonly failed: boolean;
}

function loadProtocolVersion(): Promise<string> {
  return nexusCall<Record<string, unknown>>({ method: "system.status" }).then((result) =>
    typeof result["protocol_version"] === "string" ? result["protocol_version"] : "unknown",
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

interface StatusBarProps {
  readonly onShowActivity: () => void;
}

/** Status bar with live demo counters, connection hints and the core protocol version (UI_SPEC.md 3.4). */
export function StatusBar({ onShowActivity }: StatusBarProps) {
  const { protocolVersion, failed } = useCoreConnection();
  const { selectedFiles, approvals } = useDemoWorkspace();
  const coreLabel =
    protocolVersion !== null ? `Protocol ${protocolVersion}` : failed ? "Core offline" : "Protocol …";
  const selectedSizeBytes = selectedFiles.reduce((sum, file) => sum + file.sizeBytes, 0);
  const selectionLabel =
    selectedFiles.length > 0
      ? `${selectedFiles.length} selected · ${formatSelectionBytes(selectedSizeBytes)}`
      : null;

  return (
    <footer className="flex h-statusbar flex-none items-center gap-[18px] border-t border-border-subtle bg-bg-chrome px-4 text-sm text-text-faint">
      <span className="whitespace-nowrap">{`${demoSubfolders.length} folders · ${demoFiles.length} files here · ${demoStatus.filesTotal} in total`}</span>
      {selectionLabel === null ? null : (
        <span className="hidden whitespace-nowrap text-text-muted xl:inline">{selectionLabel}</span>
      )}
      <span className="flex-1" />
      <span className="hidden items-center gap-1.5 whitespace-nowrap lg:flex">
        <Check size={12} strokeWidth={2.4} aria-hidden="true" className="text-status-success" />
        {`Index up to date · ${demoStatus.index}`}
      </span>
      <span className="flex items-center gap-1.5 whitespace-nowrap">
        <Bot size={13} strokeWidth={1.9} aria-hidden="true" />
        {`${demoStatus.agentsConnected} agents connected`}
      </span>
      <button
        type="button"
        onClick={onShowActivity}
        title="Open Activity"
        className="flex items-center gap-1.5 whitespace-nowrap rounded-xs text-text-secondary hover:text-text-primary"
      >
        <span
          aria-hidden="true"
          className="block h-1.5 w-1.5 rounded-2xs bg-accent-default shadow-[0_0_6px_var(--nx-color-accent-glow)]"
        />
        {`${approvals.length} awaiting approval`}
      </button>
      <span
        className="hidden whitespace-nowrap text-xs text-text-faint xl:inline"
        title={failed ? "The NEXUS core is not reachable." : "Protocol version reported by the NEXUS core."}
      >
        {coreLabel}
      </span>
    </footer>
  );
}
