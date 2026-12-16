import { useCallback, useEffect, useMemo, useState } from "react";
import type { FormEvent } from "react";
import { Check, Folder, Lock, Plus } from "lucide-react";
import type {
  AgentProfileDto,
  GrantDto,
  PermissionDto,
} from "../generated/protocol";
import { Avatar } from "../components/Avatar";
import { ConfirmDialog } from "../components/ConfirmDialog";
import { nexusCall } from "../lib/nexus";
import { describeError } from "../lib/errors";
import {
  ACCESS_LEVELS,
  GRANTABLE_PERMISSIONS,
  accessLevelOf,
  describeAgentError,
  desiredGrants,
  type AccessLevel,
} from "../lib/agentText";
import { formatBytes } from "../lib/fileList";
import { DISPLAY_NAME_KEY } from "../data/useSettings";
import { useRoots } from "../data/useRoots";

type SettingsSection = "storage" | "agents" | "providers" | "security";

const sections: readonly {
  readonly id: SettingsSection;
  readonly label: string;
}[] = [
  { id: "storage", label: "Storage areas" },
  { id: "agents", label: "AI agents" },
  { id: "providers", label: "AI providers" },
  { id: "security", label: "Security & backup" },
];

/** Settings with the AI agents section (UI_SPEC.md 4.6, D-127, S6-07). */
export function SettingsPage() {
  const roots = useRoots();
  const managed = roots.roots.filter((root) => root.kind === "managed");
  const [section, setSection] = useState<SettingsSection>("agents");

  const [profiles, setProfiles] = useState<readonly AgentProfileDto[]>([]);
  const [grants, setGrants] = useState<readonly GrantDto[]>([]);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [agentsLoading, setAgentsLoading] = useState(true);
  const [agentsError, setAgentsError] = useState<string | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const [busy, setBusy] = useState<string | null>(null);

  const [createOpen, setCreateOpen] = useState(false);
  const [newProfileId, setNewProfileId] = useState("");
  const [newDisplayName, setNewDisplayName] = useState("");

  const [editName, setEditName] = useState("");
  const [editEnabled, setEditEnabled] = useState(true);
  const [editRateLimit, setEditRateLimit] = useState("120");
  const [editMaxRead, setEditMaxRead] = useState("1048576");
  const [deleteTarget, setDeleteTarget] = useState<AgentProfileDto | null>(null);

  // Personal display name and managed folder list (kept from S1/S2 under Storage areas).
  const [name, setName] = useState("");
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);
  const [formMessage, setFormMessage] = useState<string | null>(null);
  const [formError, setFormError] = useState<string | null>(null);

  const loadAgents = useCallback(async () => {
    try {
      const [profileResult, grantResult] = await Promise.all([
        nexusCall({ method: "profiles.list", params: {} }),
        nexusCall({ method: "grants.list", params: {} }),
      ]);
      setProfiles(profileResult.profiles);
      setGrants(grantResult.grants);
      setAgentsError(null);
      setSelectedId((current) => {
        if (
          current !== null &&
          profileResult.profiles.some((profile) => profile.profile_id === current)
        ) {
          return current;
        }
        return profileResult.profiles[0]?.profile_id ?? null;
      });
    } catch (reason) {
      setAgentsError(describeAgentError(reason));
    } finally {
      setAgentsLoading(false);
    }
  }, []);

  useEffect(() => {
    void loadAgents();
  }, [loadAgents]);

  const selected = useMemo(
    () => profiles.find((profile) => profile.profile_id === selectedId) ?? null,
    [profiles, selectedId],
  );

  useEffect(() => {
    if (selected === null) {
      return;
    }
    setEditName(selected.display_name);
    setEditEnabled(selected.enabled);
    setEditRateLimit(String(selected.rate_limit_per_min));
    setEditMaxRead(String(selected.max_read_bytes));
  }, [selected]);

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
          setFormError(describeError(reason));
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

  async function saveDisplayName(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setSaving(true);
    setFormMessage(null);
    setFormError(null);
    try {
      const result = await nexusCall({
        method: "settings.set",
        params: { key: DISPLAY_NAME_KEY, value: name.trim() },
      });
      const stored = result.setting.value;
      setName(typeof stored === "string" ? stored : "");
      setFormMessage("Saved");
    } catch (reason) {
      setFormError(describeError(reason));
    } finally {
      setSaving(false);
    }
  }

  async function createProfile(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setBusy("create");
    setMessage(null);
    setAgentsError(null);
    try {
      const result = await nexusCall({
        method: "profiles.create",
        params: {
          profile_id: newProfileId.trim(),
          display_name: newDisplayName.trim(),
        },
      });
      setProfiles((current) => [...current, result.profile]);
      setSelectedId(result.profile.profile_id);
      setCreateOpen(false);
      setNewProfileId("");
      setNewDisplayName("");
      setMessage(`Created agent "${result.profile.display_name}".`);
      await loadAgents();
    } catch (reason) {
      setAgentsError(describeAgentError(reason));
    } finally {
      setBusy(null);
    }
  }

  async function saveProfile(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (selected === null) {
      return;
    }
    setBusy("save");
    setMessage(null);
    setAgentsError(null);
    const rate = Number(editRateLimit);
    const maxRead = Number(editMaxRead);
    try {
      const result = await nexusCall({
        method: "profiles.update",
        params: {
          profile_id: selected.profile_id,
          display_name: editName.trim(),
          enabled: editEnabled,
          rate_limit_per_min: Number.isInteger(rate) ? rate : undefined,
          max_read_bytes: Number.isInteger(maxRead) ? maxRead : undefined,
        },
      });
      setProfiles((current) =>
        current.map((profile) =>
          profile.profile_id === result.profile.profile_id
            ? result.profile
            : profile,
        ),
      );
      setMessage("Agent saved.");
      await loadAgents();
    } catch (reason) {
      setAgentsError(describeAgentError(reason));
    } finally {
      setBusy(null);
    }
  }

  async function deleteProfile() {
    const target = deleteTarget;
    setDeleteTarget(null);
    if (target === null) {
      return;
    }
    setBusy("delete");
    setMessage(null);
    setAgentsError(null);
    try {
      await nexusCall({
        method: "profiles.delete",
        params: { profile_id: target.profile_id },
      });
      setMessage(`Deleted agent "${target.display_name}".`);
      await loadAgents();
    } catch (reason) {
      setAgentsError(describeAgentError(reason));
    } finally {
      setBusy(null);
    }
  }

  async function applyAccessLevel(
    profile: AgentProfileDto,
    rootId: string,
    level: AccessLevel,
  ) {
    setBusy(`grant:${profile.profile_id}:${rootId}`);
    setMessage(null);
    setAgentsError(null);
    const desired = desiredGrants(level);
    const current = new Map<PermissionDto, "allow" | "approval_required">(
      grants
        .filter(
          (grant) =>
            grant.profile_id === profile.profile_id && grant.root_id === rootId,
        )
        .map((grant) => [grant.permission, grant.mode]),
    );
    try {
      for (const permission of GRANTABLE_PERMISSIONS) {
        const wanted = desired[permission];
        const existing = current.get(permission) ?? null;
        if (wanted === existing) {
          continue;
        }
        await nexusCall({
          method: "grants.set",
          params: {
            profile_id: profile.profile_id,
            root_id: rootId,
            assign_root: false,
            permission,
            mode: wanted,
          },
        });
      }
      await loadAgents();
      setMessage("Folder access updated.");
    } catch (reason) {
      setAgentsError(describeAgentError(reason));
      await loadAgents();
    } finally {
      setBusy(null);
    }
  }

  return (
    <div className="flex h-full min-h-0">
      <h1 className="sr-only">Settings</h1>
      <nav
        aria-label="Settings sections"
        className="flex w-56 flex-none flex-col gap-1 border-r border-border-subtle bg-bg-window px-4 py-6"
      >
        <span className="mb-3 px-2 text-sm text-text-faint">Settings</span>
        {sections.map((entry) => {
          const active = section === entry.id;
          return (
            <button
              key={entry.id}
              type="button"
              aria-current={active ? "page" : undefined}
              onClick={() => setSection(entry.id)}
              className={`relative flex h-10 items-center rounded-lg px-3 text-left text-base ${
                active
                  ? "bg-surface-selected text-text-primary"
                  : "text-text-tertiary hover:bg-surface-hover hover:text-text-primary"
              }`}
            >
              {active ? (
                <span
                  aria-hidden="true"
                  className="absolute left-0 top-2 h-6 w-[3px] rounded-r-2xs bg-accent-default shadow-[0_0_10px_1px_var(--nx-color-accent-glow)]"
                />
              ) : null}
              {entry.label}
            </button>
          );
        })}
      </nav>

      <div className="min-w-0 flex-1 overflow-y-auto px-7 py-6">
        {section === "agents" ? (
          <section aria-label="AI agents">
            <h2 className="m-0 text-2xl font-semibold tracking-[-0.01em] text-text-primary">
              AI agents
            </h2>
            <p className="mb-0 mt-1 text-base text-text-subtle">
              Agents connect through the NEXUS Agent API. Set what each one may
              see and propose, per folder.
            </p>

            {agentsError !== null ? (
              <p
                role="alert"
                className="m-0 mt-4 rounded-lg border border-border-default bg-surface-card px-3 py-2 text-sm text-text-danger"
              >
                {agentsError}
              </p>
            ) : null}
            {message !== null ? (
              <p role="status" className="m-0 mt-4 text-sm text-text-subtle">
                {message}
              </p>
            ) : null}

            <div className="mt-5 flex items-center">
              <h3 className="m-0 flex-1 text-base font-semibold text-text-secondary">
                Agent profiles
              </h3>
              <button
                type="button"
                onClick={() => {
                  setCreateOpen((open) => !open);
                  setAgentsError(null);
                }}
                className="flex h-8 items-center gap-1.5 rounded-lg border border-border-strong bg-surface-input px-3 text-base text-text-secondary hover:bg-surface-hover-strong hover:text-text-primary"
              >
                <Plus size={14} strokeWidth={1.75} aria-hidden="true" />
                New agent
              </button>
            </div>

            {createOpen ? (
              <form
                aria-label="New agent"
                className="mt-3 flex flex-wrap items-end gap-3 rounded-xl border border-border-default bg-surface-card p-4"
                onSubmit={(event) => void createProfile(event)}
              >
                <label className="flex flex-col gap-1 text-sm text-text-secondary">
                  Agent ID
                  <input
                    type="text"
                    value={newProfileId}
                    onChange={(event) => setNewProfileId(event.target.value)}
                    placeholder="scribe"
                    className="h-9 w-44 rounded-lg border border-border-strong bg-surface-input px-3 text-base text-text-primary outline-none focus-visible:border-focus-ring"
                  />
                </label>
                <label className="flex flex-col gap-1 text-sm text-text-secondary">
                  Display name
                  <input
                    type="text"
                    value={newDisplayName}
                    onChange={(event) => setNewDisplayName(event.target.value)}
                    placeholder="Scribe"
                    className="h-9 w-52 rounded-lg border border-border-strong bg-surface-input px-3 text-base text-text-primary outline-none focus-visible:border-focus-ring"
                  />
                </label>
                <button
                  type="submit"
                  disabled={busy !== null}
                  className="h-9 rounded-lg border border-accent-button bg-accent-button px-3 text-base font-medium text-text-strong hover:brightness-110 disabled:opacity-60"
                >
                  Create agent
                </button>
                <button
                  type="button"
                  onClick={() => setCreateOpen(false)}
                  className="h-9 rounded-lg border border-border-strong bg-surface-input px-3 text-base text-text-secondary hover:bg-surface-hover-strong"
                >
                  Cancel
                </button>
              </form>
            ) : null}

            {agentsLoading ? (
              <p className="mb-0 mt-4 text-base text-text-placeholder">
                Loading agents…
              </p>
            ) : profiles.length === 0 ? (
              <p className="mb-0 mt-4 rounded-xl border border-dashed border-border-strong bg-surface-card px-4 py-6 text-center text-base text-text-placeholder">
                No agent profiles yet. Create one so an MCP client can connect.
              </p>
            ) : (
              <div className="mt-3 grid grid-cols-1 gap-3 md:grid-cols-2 xl:grid-cols-3">
                {profiles.map((profile) => {
                  const active = profile.profile_id === selectedId;
                  const initial = (
                    profile.display_name.trim().charAt(0) || "A"
                  ).toUpperCase();
                  return (
                    <button
                      key={profile.profile_id}
                      type="button"
                      aria-pressed={active}
                      onClick={() => {
                        setSelectedId(profile.profile_id);
                        setMessage(null);
                        setAgentsError(null);
                      }}
                      className={`flex flex-col gap-2 rounded-xl border p-4 text-left ${
                        active
                          ? "border-accent-tint-border bg-surface-card"
                          : "border-border-default bg-surface-card hover:border-border-strong"
                      }`}
                    >
                      <span className="flex items-center gap-2.5">
                        <Avatar initial={initial} label={profile.display_name} />
                        <span className="flex min-w-0 flex-col">
                          <span className="truncate text-base font-semibold text-text-primary">
                            {profile.display_name}
                          </span>
                          <span className="truncate text-sm text-text-faint">
                            {profile.profile_id}
                          </span>
                        </span>
                      </span>
                      <span className="truncate text-sm text-text-subtle">
                        {profile.enabled ? "Agent · enabled" : "Agent · disabled"}
                      </span>
                      <span className="flex items-center gap-1.5 text-sm text-text-faint">
                        {profile.enabled ? (
                          <Check
                            size={13}
                            strokeWidth={2.2}
                            aria-hidden="true"
                            className="text-status-success"
                          />
                        ) : null}
                        <span>
                          {profile.enabled ? "Active" : "Disabled"} ·{" "}
                          {profile.rate_limit_per_min}/min · read{" "}
                          {formatBytes(profile.max_read_bytes)}
                        </span>
                      </span>
                    </button>
                  );
                })}
              </div>
            )}

            {selected !== null ? (
              <>
                <form
                  aria-label="Edit agent"
                  onSubmit={(event) => void saveProfile(event)}
                  className="mt-4 grid grid-cols-1 gap-3 rounded-xl border border-border-default bg-surface-card p-4 md:grid-cols-2 xl:grid-cols-5"
                >
                  <label className="flex flex-col gap-1 text-sm text-text-secondary">
                    Display name
                    <input
                      type="text"
                      value={editName}
                      onChange={(event) => setEditName(event.target.value)}
                      className="h-9 rounded-lg border border-border-strong bg-surface-input px-3 text-base text-text-primary outline-none focus-visible:border-focus-ring"
                    />
                  </label>
                  <label className="flex flex-col gap-1 text-sm text-text-secondary">
                    Rate limit per minute
                    <input
                      type="number"
                      min={1}
                      max={1000000}
                      value={editRateLimit}
                      onChange={(event) => setEditRateLimit(event.target.value)}
                      className="h-9 rounded-lg border border-border-strong bg-surface-input px-3 text-base text-text-primary outline-none focus-visible:border-focus-ring"
                    />
                  </label>
                  <label className="flex flex-col gap-1 text-sm text-text-secondary">
                    Max read bytes
                    <input
                      type="number"
                      min={4}
                      max={67108864}
                      value={editMaxRead}
                      onChange={(event) => setEditMaxRead(event.target.value)}
                      className="h-9 rounded-lg border border-border-strong bg-surface-input px-3 text-base text-text-primary outline-none focus-visible:border-focus-ring"
                    />
                  </label>
                  <label className="flex items-center gap-2 self-end pb-2 text-base text-text-secondary">
                    <input
                      type="checkbox"
                      checked={editEnabled}
                      onChange={(event) => setEditEnabled(event.target.checked)}
                    />
                    Enabled
                  </label>
                  <div className="flex items-end gap-2">
                    <button
                      type="submit"
                      disabled={busy !== null}
                      className="h-9 rounded-lg border border-border-strong bg-surface-panel px-3 text-base text-text-primary hover:bg-surface-hover-strong disabled:opacity-60"
                    >
                      Save changes
                    </button>
                  </div>
                </form>

                <div className="mt-6 flex items-center">
                  <h3 className="m-0 flex-1 text-lg font-semibold text-text-primary">
                    Folder permissions for {selected.display_name}
                  </h3>
                  <button
                    type="button"
                    disabled={busy !== null}
                    onClick={() => setDeleteTarget(selected)}
                    className="h-8 rounded-lg border border-border-strong bg-surface-input px-3 text-sm text-text-danger hover:bg-surface-danger-hover disabled:opacity-60"
                  >
                    Delete agent
                  </button>
                </div>

                <div className="mt-3 overflow-hidden rounded-xl border border-border-default bg-surface-panel">
                  <div className="grid grid-cols-[minmax(0,1fr)_auto] gap-4 border-b border-border-subtle px-4 py-2 text-sm text-text-faint">
                    <span>Folder</span>
                    <span>Access</span>
                  </div>
                  {roots.roots.length === 0 ? (
                    <p className="m-0 px-4 py-6 text-center text-base text-text-placeholder">
                      Add a storage area first, then assign it to an agent.
                    </p>
                  ) : (
                    roots.roots.map((root) => {
                      const level = accessLevelOf(
                        grants,
                        selected.profile_id,
                        root.root_id,
                      );
                      const rowBusy = busy === `grant:${selected.profile_id}:${root.root_id}`;
                      return (
                        <div
                          key={root.root_id}
                          className="grid grid-cols-[minmax(0,1fr)_auto] items-center gap-4 border-b border-border-subtle px-4 py-3 last:border-b-0"
                        >
                          <span className="flex min-w-0 items-center gap-2 text-base text-text-secondary">
                            <Folder
                              size={16}
                              strokeWidth={1.75}
                              aria-hidden="true"
                              className="flex-none text-text-faint"
                            />
                            <span className="truncate">{root.display_name}</span>
                          </span>
                          <div
                            role="group"
                            aria-label={`Access for ${root.display_name}`}
                            className="flex items-center gap-0.5 rounded-lg border border-border-default bg-surface-input p-0.5"
                          >
                            {ACCESS_LEVELS.map((option) => (
                              <button
                                key={option.id}
                                type="button"
                                aria-pressed={level === option.id}
                                disabled={rowBusy || busy !== null}
                                onClick={() =>
                                  void applyAccessLevel(
                                    selected,
                                    root.root_id,
                                    option.id,
                                  )
                                }
                                className={`h-7 rounded-md px-2.5 text-sm ${
                                  level === option.id
                                    ? "bg-surface-hover-strong text-text-primary"
                                    : "text-text-faint hover:text-text-secondary"
                                } disabled:opacity-60`}
                              >
                                {option.label}
                              </button>
                            ))}
                          </div>
                        </div>
                      );
                    })
                  )}
                </div>

                <div className="mt-4 flex items-start gap-2.5 rounded-xl border border-border-default bg-surface-card px-4 py-3 text-base text-text-secondary">
                  <Lock
                    size={16}
                    strokeWidth={1.75}
                    aria-hidden="true"
                    className="mt-0.5 flex-none text-text-faint"
                  />
                  <span>
                    Agents never write directly. Every proposed change lands in
                    Activity and is applied only after you approve it — and
                    stays undoable for 30 days. Agents can never delete files.
                  </span>
                </div>
              </>
            ) : null}
          </section>
        ) : null}

        {section === "storage" ? (
          <section aria-label="Storage areas">
            <h2 className="m-0 text-2xl font-semibold tracking-[-0.01em]">
              Storage areas
            </h2>
            <p className="mb-0 mt-1 text-base text-text-subtle">
              Personal display name and the folders NEXUS stores.
            </p>
            <div className="mt-6 max-w-xl rounded-xl border border-border-default bg-surface-card p-6">
              <h3 className="m-0 text-lg font-semibold">Personal</h3>
              <form className="mt-4 flex flex-col gap-2" onSubmit={saveDisplayName}>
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
                      setFormMessage(null);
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
                {formMessage !== null ? (
                  <p role="status" className="m-0 text-sm text-text-subtle">
                    {formMessage}
                  </p>
                ) : null}
                {formError !== null ? (
                  <p role="alert" className="m-0 text-sm text-text-subtle">
                    {formError}
                  </p>
                ) : null}
              </form>
            </div>

            <div className="mt-4 max-w-xl rounded-xl border border-border-default bg-surface-card p-6">
              <h3 className="m-0 text-lg font-semibold">Storage</h3>
              <p className="mb-0 mt-2 text-base text-text-subtle">
                NEXUS stores the files of a managed folder as normal files in the
                file system.
              </p>
              {managed.length === 0 ? (
                <p className="mb-0 mt-2 text-base text-text-faint">
                  No managed folder yet.
                </p>
              ) : (
                <ul className="m-0 mt-2 flex list-none flex-col gap-2 p-0">
                  {managed.map((root) => (
                    <li key={root.root_id} className="flex flex-col gap-0.5">
                      <span className="text-base text-text-secondary">
                        {root.display_name}
                      </span>
                      <span className="break-all text-sm text-text-faint">
                        {root.path}
                      </span>
                    </li>
                  ))}
                </ul>
              )}
              <p className="mb-0 mt-3 text-sm text-text-faint">
                Uninstalling NEXUS never deletes this folder.
              </p>
            </div>
          </section>
        ) : null}

        {section === "providers" ? (
          <section aria-label="AI providers">
            <h2 className="m-0 text-2xl font-semibold tracking-[-0.01em]">
              AI providers
            </h2>
            <p className="mb-0 mt-2 text-base text-text-subtle">
              AI providers arrive in Sprint 7. Nothing is configured yet.
            </p>
          </section>
        ) : null}

        {section === "security" ? (
          <section aria-label="Security and backup">
            <h2 className="m-0 text-2xl font-semibold tracking-[-0.01em]">
              Security &amp; backup
            </h2>
            <p className="mb-0 mt-2 text-base text-text-subtle">
              Snapshots and the protection list are managed by NEXUS. Agents can
              only propose changes and never delete files.
            </p>
          </section>
        ) : null}
      </div>

      {deleteTarget !== null ? (
        <ConfirmDialog
          title="Delete this agent profile?"
          message={`Delete the agent "${deleteTarget.display_name}" and its folder permissions?`}
          detail="Its open approvals are rejected. Files that it already changed stay as they are."
          confirmLabel="Delete agent"
          tone="danger"
          onConfirm={() => void deleteProfile()}
          onCancel={() => setDeleteTarget(null)}
        />
      ) : null}
    </div>
  );
}
