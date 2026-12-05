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
    <div className="app-frame">
      <header className="titlebar" data-tauri-drag-region>
        <div className="titlebar-brand" data-tauri-drag-region>
          <span className="brand-mark" aria-hidden="true" />
          <span className="brand-name">NEXUS FS</span>
        </div>
        <div className="window-controls">
          <button
            type="button"
            className="window-control"
            aria-label="Minimize"
            title="Minimize"
            onClick={() => void appWindow.minimize()}
          >
            <span aria-hidden="true">&#x2212;</span>
          </button>
          <button
            type="button"
            className="window-control"
            aria-label="Maximize or restore"
            title="Maximize or restore"
            onClick={() => void appWindow.toggleMaximize()}
          >
            <span aria-hidden="true">&#x25A1;</span>
          </button>
          <button
            type="button"
            className="window-control window-control-close"
            aria-label="Close"
            title="Close"
            onClick={() => void appWindow.close()}
          >
            <span aria-hidden="true">&#x00D7;</span>
          </button>
        </div>
      </header>

      <main className="status-view">
        <p className="eyebrow">Desktop foundation</p>
        <h1>NEXUS FS</h1>
        <p className="lede">
          The desktop app is connected to the NEXUS core through the in-process transport.
        </p>

        <section className="status-card" aria-live="polite">
          {status === null && error === null ? (
            <p className="status-message">Loading core status&hellip;</p>
          ) : null}

          {error !== null ? (
            <div className="status-error" role="alert">
              <strong>Core status unavailable</strong>
              <p>{error}</p>
            </div>
          ) : null}

          {status !== null ? (
            <>
              <div className="status-heading">
                <span className="status-dot" aria-hidden="true" />
                <span>Core online</span>
              </div>
              <dl className="status-grid">
                <div>
                  <dt>Protocol version</dt>
                  <dd>{status.protocolVersion}</dd>
                </div>
                <div>
                  <dt>Server version</dt>
                  <dd>{status.serverVersion}</dd>
                </div>
                <div>
                  <dt>Uptime</dt>
                  <dd>{status.uptime}</dd>
                </div>
                <div>
                  <dt>Roots</dt>
                  <dd>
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
