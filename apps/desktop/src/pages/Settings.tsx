import { useEffect, useState } from "react";
import type { FormEvent } from "react";
import { nexusCall } from "../lib/nexus";
import { describeError } from "../lib/errors";
import { DISPLAY_NAME_KEY } from "../data/useSettings";
import { useRoots } from "../data/useRoots";

/** Settings shell; storage areas and agent permissions follow in Sprint 6. */
export function SettingsPage() {
  const roots = useRoots();
  const managed = roots.roots.filter((root) => root.kind === "managed");
  const [name, setName] = useState("");
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);
  const [message, setMessage] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let active = true;
    void nexusCall({
      method: "settings.get",
      params: { keys: [DISPLAY_NAME_KEY] },
    })
      .then((result) => {
        if (!active) {
          return;
        }
        const value = result.settings.find(
          (setting) => setting.key === DISPLAY_NAME_KEY,
        )?.value;
        setName(typeof value === "string" ? value : "");
      })
      .catch((reason: unknown) => {
        if (active) {
          setError(describeError(reason));
        }
      })
      .finally(() => {
        if (active) {
          setLoading(false);
        }
      });
    return () => {
      active = false;
    };
  }, []);

  async function save(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setSaving(true);
    setMessage(null);
    setError(null);
    try {
      const result = await nexusCall({
        method: "settings.set",
        params: { key: DISPLAY_NAME_KEY, value: name.trim() },
      });
      const stored = result.setting.value;
      setName(typeof stored === "string" ? stored : "");
      setMessage("Saved");
    } catch (reason) {
      setError(describeError(reason));
    } finally {
      setSaving(false);
    }
  }

  return (
    <div className="h-full overflow-y-auto px-7 py-6">
      <h1 className="m-0 text-2xl font-semibold tracking-[-0.01em]">Settings</h1>
      <p className="mb-0 mt-1 text-base text-text-subtle">
        Storage areas, AI agents, providers and security.
      </p>

      <section className="mt-6 max-w-xl rounded-xl border border-border-default bg-surface-card p-6">
        <h2 className="m-0 text-lg font-semibold">Personal</h2>
        <form className="mt-4 flex flex-col gap-2" onSubmit={save}>
          <label className="text-base text-text-secondary" htmlFor="display-name">
            Display name
          </label>
          <div className="flex items-center gap-3">
            <input
              id="display-name"
              type="text"
              maxLength={40}
              value={name}
              disabled={loading || saving}
              onChange={(event) => {
                setName(event.target.value);
                setMessage(null);
              }}
              className="h-10 min-w-0 flex-1 rounded-lg border border-border-strong bg-surface-input px-3 text-base text-text-primary outline-none focus-visible:border-focus-ring"
              placeholder="Your name"
            />
            <button
              type="submit"
              disabled={loading || saving}
              className="h-10 rounded-lg border border-border-strong bg-surface-panel px-4 text-base text-text-primary disabled:opacity-60"
            >
              Save
            </button>
          </div>
          <p className="m-0 text-sm text-text-faint">
            Shown in the greeting on Home. Empty names are allowed.
          </p>
          {message !== null ? (
            <p role="status" className="m-0 text-sm text-text-subtle">
              {message}
            </p>
          ) : null}
          {error !== null ? (
            <p role="alert" className="m-0 text-sm text-text-subtle">
              {error}
            </p>
          ) : null}
        </form>
      </section>

      <section className="mt-4 max-w-xl rounded-xl border border-border-default bg-surface-card p-6">
        <h2 className="m-0 text-lg font-semibold">Storage</h2>
        <p className="mb-0 mt-2 text-base text-text-subtle">
          NEXUS stores the files of a managed folder as normal files in the file system.
        </p>
        {managed.length === 0 ? (
          <p className="mb-0 mt-2 text-base text-text-faint">
            No managed folder yet.
          </p>
        ) : (
          <ul className="m-0 mt-2 flex list-none flex-col gap-2 p-0">
            {managed.map((root) => (
              <li key={root.root_id} className="flex flex-col gap-0.5">
                <span className="text-base text-text-secondary">{root.display_name}</span>
                <span className="break-all text-sm text-text-faint">{root.path}</span>
              </li>
            ))}
          </ul>
        )}
        <p className="mb-0 mt-3 text-sm text-text-faint">
          Uninstalling NEXUS never deletes this folder.
        </p>
      </section>
    </div>
  );
}
