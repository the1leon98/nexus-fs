import { useEffect, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { nexusCall, NexusCallError } from "./lib/nexus";

interface StatusView {
  protocolVersion: string;
  serverVersion: string;
  uptime: string;
  rootsOnline: number;
  rootsTotal: number;
}

function asText(value: unknown, fallback = "unknown"): string {
  return typeof value === "string" && value.length > 0 ? value : fallback;
}

function asNumber(value: unknown): number {
  return typeof value === "number" && Number.isFinite(value) ? value : 0;
}

function formatUptime(value: unknown): string {
  const milliseconds = asNumber(value);
  const seconds = Math.floor(milliseconds / 1000);
  if (seconds < 60) {
    return `${seconds} s`;
  }
  const minutes = Math.floor(seconds / 60);
  const remainingSeconds = seconds % 60;
  return `${minutes} min ${remainingSeconds} s`;
}

async function loadStatus(): Promise<StatusView> {
  const result = await nexusCall<Record<string, unknown>>({ method: "system.status" });
  return {
    protocolVersion: asText(result["protocol_version"]),
    serverVersion: asText(result["server_version"]),
    uptime: formatUptime(result["uptime_ms"]),
    rootsOnline: asNumber(result["roots_online"]),
    rootsTotal: asNumber(result["roots_total"]),
  };
}

function App() {
  const [status, setStatus] = useState<StatusView | null>(null);
  const [error, setError] = useState<string | null>(null);
  const appWindow = getCurrentWindow();

  useEffect(() => {
    let active = true;

    loadStatus()
      .then((value) => {
        if (active) {
          setStatus(value);
        }
      })
      .catch((cause: unknown) => {
        if (!active) {
          return;
        }
        setError(
          cause instanceof NexusCallError
            ? `${cause.code}: ${cause.message}`
            : "The core could not be reached.",
        );
      });

    return () => {
      active = false;
    };
  }, []);

  return (
    <div className="flex min-h-full flex-col">
      <header
        className="flex h-titlebar flex-none select-none items-center justify-between border-b border-border-subtle bg-bg-chrome"
        data-tauri-drag-region
      >
        <div className="flex items-center gap-2.5 px-3.5 text-md font-semibold tracking-[0.16em]" data-tauri-drag-region>
          <span className="h-2.5 w-2.5 rounded-2xs border border-accent-default bg-accent-default" aria-hidden="true" />
          <span>NEXUS FS</span>
        </div>
        <div className="flex h-full">
          <button
            type="button"
            className="grid h-titlebar w-titlebar-button cursor-default place-items-center border-0 bg-transparent text-body leading-none text-text-primary hover:bg-surface-hover-strong"
            aria-label="Minimize"
            title="Minimize"
            onClick={() => void appWindow.minimize()}
          >
            <span aria-hidden="true">&#x2212;</span>
          </button>
          <button
            type="button"
            className="grid h-titlebar w-titlebar-button cursor-default place-items-center border-0 bg-transparent text-body leading-none text-text-primary hover:bg-surface-hover-strong"
            aria-label="Maximize or restore"
            title="Maximize or restore"
            onClick={() => void appWindow.toggleMaximize()}
          >
            <span aria-hidden="true">&#x25A1;</span>
          </button>
          <button
            type="button"
            className="grid h-titlebar w-titlebar-button cursor-default place-items-center border-0 bg-transparent text-body leading-none text-text-primary hover:bg-accent-close-hover"
            aria-label="Close"
            title="Close"
            onClick={() => void appWindow.close()}
          >
            <span aria-hidden="true">&#x00D7;</span>
          </button>
        </div>
      </header>

      <main className="mx-auto w-full max-w-[760px] px-6 py-14">
        <p className="mb-2 mt-0 text-xs font-semibold uppercase tracking-[0.18em] text-text-muted">
          Desktop foundation
        </p>
        <h1 className="m-0 text-2xl font-semibold tracking-[0.04em]">NEXUS FS</h1>
        <p className="mb-7 mt-3 max-w-[60ch] text-lg leading-relaxed text-text-muted">
          The desktop app is connected to the NEXUS core through the in-process transport.
        </p>

        <section className="rounded-xl border border-border-default bg-surface-card p-6" aria-live="polite">
          {status === null && error === null ? (
            <p className="m-0 text-text-muted">Loading core status&hellip;</p>
          ) : null}

          {error !== null ? (
            <div className="text-text-danger" role="alert">
              <strong>Core status unavailable</strong>
              <p className="mb-0 mt-1.5">{error}</p>
            </div>
          ) : null}

          {status !== null ? (
            <>
              <div className="mb-5 flex items-center gap-2 text-body font-semibold">
                <span className="h-2 w-2 rounded-full bg-accent-default" aria-hidden="true" />
                <span>Core online</span>
              </div>
              <dl className="m-0 grid grid-cols-2 gap-5">
                <div>
                  <dt className="text-md text-text-muted">Protocol version</dt>
                  <dd className="mt-1 text-xl tabular-nums">{status.protocolVersion}</dd>
                </div>
                <div>
                  <dt className="text-md text-text-muted">Server version</dt>
                  <dd className="mt-1 text-xl tabular-nums">{status.serverVersion}</dd>
                </div>
                <div>
                  <dt className="text-md text-text-muted">Uptime</dt>
                  <dd className="mt-1 text-xl tabular-nums">{status.uptime}</dd>
                </div>
                <div>
                  <dt className="text-md text-text-muted">Roots</dt>
                  <dd className="mt-1 text-xl tabular-nums">
                    {status.rootsOnline} online / {status.rootsTotal} total
                  </dd>
                </div>
              </dl>
            </>
          ) : null}
        </section>
      </main>
    </div>
  );
}

export default App;
