import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { FormEvent } from "react";
import {
  Check,
  Download,
  FileText,
  Folder,
  Lock,
  Plus,
  Trash2,
  TriangleAlert,
} from "lucide-react";
import type {
  AgentProfileDto,
  AiProviderDto,
  DiagnosticsReportResult,
  GrantDto,
  PermissionDto,
  RootDto,
} from "../generated/protocol";
import { Avatar } from "../components/Avatar";
import { ConfirmDialog } from "../components/ConfirmDialog";
import {
  Dialog,
  dialogPrimaryClass,
  dialogSecondaryClass,
} from "../components/Dialog";
import { useWorkspace } from "../app/workspace";
import { nexusCall } from "../lib/nexus";
import { describeError } from "../lib/errors";
import { pickFolder } from "../lib/pickFolder";
import {
  ACCESS_LEVELS,
  GRANTABLE_PERMISSIONS,
  accessLevelOf,
  describeAgentError,
  desiredGrants,
  type AccessLevel,
} from "../lib/agentText";
import {
  describeAiError,
  effectiveLocalityOf,
  localUrlWarning,
  localityLabel,
} from "../lib/ai";
import { formatBytes } from "../lib/fileList";
import { DISPLAY_NAME_KEY } from "../data/useSettings";

export type SettingsSection = "storage" | "agents" | "providers" | "security";

function fileLabelWithoutFolder(folderName: string, file: string): string {
  const prefix = `${folderName}/`;
  return file.startsWith(prefix) ? file.slice(prefix.length) : file;
}

const sections: readonly {
  readonly id: SettingsSection;
  readonly label: string;
}[] = [
  { id: "storage", label: "Storage areas" },
  { id: "agents", label: "AI agents" },
  { id: "providers", label: "AI providers" },
  { id: "security", label: "Security & backup" },
];

interface SettingsPageProps {
  readonly initialSection?: SettingsSection;
}

/** Settings with AI agents, AI providers and the cloud-content root switches (UI_SPEC.md 4.6, S7-04). */
export function SettingsPage({ initialSection }: SettingsPageProps = {}) {
  const workspace = useWorkspace();
  const roots = workspace.roots;
  const managed = roots.filter((root) => root.kind === "managed");
  const [section, setSection] = useState<SettingsSection>(
    initialSection ?? "agents",
  );

  useEffect(() => {
    if (initialSection !== undefined) {
      setSection(initialSection);
    }
  }, [initialSection]);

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

  // AI providers (S7-04).
  const [providers, setProviders] = useState<readonly AiProviderDto[]>([]);
  const [providersLoading, setProvidersLoading] = useState(true);
  const [providersError, setProvidersError] = useState<string | null>(null);
  const [providerMessage, setProviderMessage] = useState<string | null>(null);
  const [editingProviderId, setEditingProviderId] = useState<string | null>(null);
  const editingProviderIdRef = useRef<string | null>(null);
  const [providerFormOpen, setProviderFormOpen] = useState(true);
  const [providerId, setProviderId] = useState("");
  const [providerName, setProviderName] = useState("");
  const [providerBaseUrl, setProviderBaseUrl] = useState("");
  const [providerModel, setProviderModel] = useState("");
  const [providerLocality, setProviderLocality] = useState<"local" | "cloud">(
    "local",
  );
  const [providerAllowContent, setProviderAllowContent] = useState(false);
  const [providerEnabled, setProviderEnabled] = useState(true);
  const [providerSecret, setProviderSecret] = useState("");
  const [providerTestResult, setProviderTestResult] = useState<string | null>(
    null,
  );
  const [providerTestError, setProviderTestError] = useState<string | null>(
    null,
  );
  const [removeProviderTarget, setRemoveProviderTarget] =
    useState<AiProviderDto | null>(null);

  // Root cloud-content switch (S7-04).
  const [rootConfirm, setRootConfirm] = useState<RootDto | null>(null);
  const [rootMessage, setRootMessage] = useState<string | null>(null);
  const [rootError, setRootError] = useState<string | null>(null);

  // Local problem report (S8-04).
  const [reportBusy, setReportBusy] = useState(false);
  const [reportPreview, setReportPreview] = useState<{
    readonly targetDir: string;
    readonly result: DiagnosticsReportResult;
  } | null>(null);
  const [reportMessage, setReportMessage] = useState<string | null>(null);
  const [reportError, setReportError] = useState<string | null>(null);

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

  const selectEditingProvider = useCallback((providerId: string | null) => {
    editingProviderIdRef.current = providerId;
    setEditingProviderId(providerId);
  }, []);

  const applyProviderForm = useCallback((provider: AiProviderDto) => {
    setProviderId(provider.provider_id);
    setProviderName(provider.display_name);
    setProviderBaseUrl(provider.base_url);
    setProviderModel(provider.default_model);
    setProviderLocality(provider.locality);
    setProviderAllowContent(provider.allow_file_content);
    setProviderEnabled(provider.enabled);
    setProviderSecret("");
    setProviderTestResult(null);
    setProviderTestError(null);
  }, []);

  const loadProviders = useCallback(async () => {
    try {
      const result = await nexusCall({ method: "ai.providers.list", params: {} });
      setProviders(result.providers);
      setProvidersError(null);
      const current = editingProviderIdRef.current;
      const stillExists =
        current !== null &&
        result.providers.some((provider) => provider.provider_id === current);
      if (!stillExists) {
        const next = result.providers[0] ?? null;
        selectEditingProvider(next?.provider_id ?? null);
        if (next !== null) {
          applyProviderForm(next);
        }
      }
      if (result.providers.length === 0) {
        setProviderFormOpen(true);
      }
    } catch (reason) {
      setProvidersError(describeAiError(reason));
    } finally {
      setProvidersLoading(false);
    }
  }, [applyProviderForm, selectEditingProvider]);

  useEffect(() => {
    if (section !== "providers") {
      return;
    }
    void loadProviders();
  }, [loadProviders, section]);

  const editingProvider = useMemo(
    () =>
      providers.find((provider) => provider.provider_id === editingProviderId) ??
      null,
    [editingProviderId, providers],
  );
  const providerFormCloud =
    providerLocality === "cloud" ||
    (providerBaseUrl.trim().length > 0 &&
      effectiveLocalityOf({
        base_url: providerBaseUrl,
        locality: providerLocality,
      }) === "cloud");

  function startNewProvider() {
    selectEditingProvider(null);
    setProviderFormOpen(true);
    setProviderId("");
    setProviderName("");
    setProviderBaseUrl("");
    setProviderModel("");
    setProviderLocality("local");
    setProviderAllowContent(false);
    setProviderEnabled(true);
    setProviderSecret("");
    setProviderTestResult(null);
    setProviderTestError(null);
    setProviderMessage(null);
    setProvidersError(null);
  }

  async function saveProvider(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setBusy("provider");
    setProviderMessage(null);
    setProvidersError(null);
    setProviderTestResult(null);
    setProviderTestError(null);
    try {
      let saved: AiProviderDto;
      if (editingProviderId === null) {
        const result = await nexusCall({
          method: "ai.providers.add",
          params: {
            provider_id: providerId.trim(),
            kind: "openai_compatible",
            display_name: providerName.trim(),
            base_url: providerBaseUrl.trim(),
            default_model: providerModel.trim(),
            locality: providerLocality,
            allow_file_content: providerAllowContent,
            enabled: providerEnabled,
          },
        });
        saved = result.provider;
        setProviders((current) => [...current, saved]);
        selectEditingProvider(saved.provider_id);
      } else {
        const result = await nexusCall({
          method: "ai.providers.update",
          params: {
            provider_id: editingProviderId,
            display_name: providerName.trim(),
            base_url: providerBaseUrl.trim(),
            default_model: providerModel.trim(),
            locality: providerLocality,
            allow_file_content: providerAllowContent,
            enabled: providerEnabled,
          },
        });
        saved = result.provider;
        setProviders((current) =>
          current.map((provider) =>
            provider.provider_id === saved.provider_id ? saved : provider,
          ),
        );
      }
      const secret = providerSecret.trim();
      if (secret.length > 0) {
        const secretResult = await nexusCall({
          method: "ai.providers.set_secret",
          params: { provider_id: saved.provider_id, secret },
        });
        saved = { ...saved, has_secret: secretResult.has_secret };
        setProviders((current) =>
          current.map((provider) =>
            provider.provider_id === saved.provider_id ? saved : provider,
          ),
        );
      }
      applyProviderForm(saved);
      setProviderMessage(`Saved provider "${saved.display_name}".`);
    } catch (reason) {
      setProvidersError(describeAiError(reason));
    } finally {
      setBusy(null);
    }
  }

  async function testProvider(providerIdToTest: string) {
    setBusy(`test:${providerIdToTest}`);
    setProviderTestResult(null);
    setProviderTestError(null);
    setProvidersError(null);
    try {
      const result = await nexusCall({
        method: "ai.providers.test",
        params: { provider_id: providerIdToTest },
      });
      const models =
        result.models.length === 0
          ? "no models reported"
          : result.models.slice(0, 4).join(", ");
      setProviderTestResult(`Connection OK · ${models} · ${result.duration_ms} ms`);
    } catch (reason) {
      setProviderTestError(describeAiError(reason));
    } finally {
      setBusy(null);
    }
  }

  async function removeProvider() {
    const target = removeProviderTarget;
    setRemoveProviderTarget(null);
    if (target === null) {
      return;
    }
    setBusy("provider-remove");
    setProviderMessage(null);
    setProvidersError(null);
    try {
      await nexusCall({
        method: "ai.providers.remove",
        params: { provider_id: target.provider_id },
      });
      const remaining = providers.filter(
        (provider) => provider.provider_id !== target.provider_id,
      );
      setProviders(remaining);
      if (editingProviderId === target.provider_id) {
        const next = remaining[0];
        if (next === undefined) {
          startNewProvider();
        } else {
          selectEditingProvider(next.provider_id);
          applyProviderForm(next);
        }
      }
      setProviderMessage(`Removed provider "${target.display_name}".`);
    } catch (reason) {
      setProvidersError(describeAiError(reason));
    } finally {
      setBusy(null);
    }
  }

  async function updateRootCloudAllowed(root: RootDto, allowed: boolean) {
    setRootConfirm(null);
    setBusy(`root:${root.root_id}`);
    setRootMessage(null);
    setRootError(null);
    try {
      await nexusCall({
        method: "roots.update",
        params: {
          root_id: root.root_id,
          display_name: root.display_name,
          ai_cloud_allowed: allowed,
        },
      });
      workspace.reloadRoots();
      setRootMessage(
        `Cloud AI ${allowed ? "may now read" : "may no longer read"} contents of "${root.display_name}".`,
      );
    } catch (reason) {
      setRootError(describeError(reason));
    } finally {
      setBusy(null);
    }
  }

  async function prepareProblemReport() {
    setReportBusy(true);
    setReportMessage(null);
    setReportError(null);
    try {
      const folder = await pickFolder();
      if (folder === null) {
        return;
      }
      const result = await nexusCall({
        method: "diagnostics.report",
        params: { target_dir: folder, dry_run: true },
      });
      setReportPreview({ targetDir: folder, result });
    } catch (reason) {
      setReportError(describeError(reason));
    } finally {
      setReportBusy(false);
    }
  }

  async function saveProblemReport() {
    if (reportPreview === null) {
      return;
    }
    setReportBusy(true);
    setReportError(null);
    try {
      const result = await nexusCall({
        method: "diagnostics.report",
        params: { target_dir: reportPreview.targetDir, dry_run: false },
      });
      setReportPreview(null);
      setReportMessage(
        `Saved the problem report to ${result.directory}\\${result.folder_name}.`,
      );
    } catch (reason) {
      setReportPreview(null);
      setReportError(describeError(reason));
    } finally {
      setReportBusy(false);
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
        className="flex w-[220px] flex-none flex-col gap-0.5 border-r border-border-subtle bg-bg-window px-2.5 py-[22px]"
      >
        <span className="px-2.5 pb-2 text-md font-medium text-text-placeholder">Settings</span>
        {sections.map((entry) => {
          const active = section === entry.id;
          return (
            <button
              key={entry.id}
              type="button"
              aria-current={active ? "page" : undefined}
              onClick={() => setSection(entry.id)}
              className={`relative flex h-[34px] items-center rounded-md px-2.5 text-left text-body ${
                active
                  ? "bg-surface-selected text-text-primary"
                  : "text-text-tertiary hover:bg-surface-hover hover:text-text-primary"
              }`}
            >
              {active ? (
                <span
                  aria-hidden="true"
                  className="absolute -left-2.5 top-[9px] h-4 w-[3px] rounded-r-2xs bg-accent-default shadow-accent-bar"
                />
              ) : null}
              {entry.label}
            </button>
          );
        })}
      </nav>

      <div className="min-w-0 flex-1 overflow-y-auto px-8 pb-8 pt-6 [&>section]:max-w-[820px]">
        {section === "agents" ? (
          <section aria-label="AI agents">
            <h2 className="m-0 text-xl font-semibold text-text-primary">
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
                      className={`flex flex-col gap-2 rounded-xl border p-3.5 text-left ${
                        active
                          ? "border-border-card-selected bg-surface-menu-hover"
                          : "border-border-default bg-surface-card hover:border-border-selected"
                      }`}
                    >
                      <span className="flex items-center gap-2.5">
                        <Avatar initial={initial} label={profile.display_name} />
                        <span className="flex min-w-0 flex-col">
                          <span className="truncate text-body font-semibold text-text-primary">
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
                  <div className="grid h-9 grid-cols-[minmax(0,1fr)_340px] items-center gap-4 border-b border-border-default bg-surface-header px-4 text-md text-text-faint">
                    <span>Folder</span>
                    <span>Access</span>
                  </div>
                  {roots.length === 0 ? (
                    <p className="m-0 px-4 py-6 text-center text-base text-text-placeholder">
                      Add a storage area first, then assign it to an agent.
                    </p>
                  ) : (
                    roots.map((root) => {
                      const level = accessLevelOf(
                        grants,
                        selected.profile_id,
                        root.root_id,
                      );
                      const rowBusy = busy === `grant:${selected.profile_id}:${root.root_id}`;
                      return (
                        <div
                          key={root.root_id}
                          className="grid min-h-[50px] grid-cols-[minmax(0,1fr)_340px] items-center gap-4 border-b border-border-subtle px-4 last:border-b-0"
                        >
                          <span className="flex min-w-0 items-center gap-2.5 text-body text-text-primary">
                            <Folder
                              size={16}
                              strokeWidth={1.6}
                              fill="currentColor"
                              fillOpacity={0.35}
                              aria-hidden="true"
                              className="flex-none text-text-faint"
                            />
                            <span className="truncate">{root.display_name}</span>
                          </span>
                          <div
                            role="group"
                            aria-label={`Access for ${root.display_name}`}
                            className="flex w-max items-center rounded-lg border border-border-default bg-surface-code p-[3px]"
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
                                className={`h-[26px] whitespace-nowrap rounded-sm px-[11px] text-md ${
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

                <div className="mt-3.5 flex items-start gap-2.5 rounded-xl border border-border-default bg-surface-header px-3.5 py-3 text-base leading-normal text-text-tertiary">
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
            <h2 className="m-0 text-xl font-semibold">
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

            <div className="mt-4 max-w-2xl rounded-xl border border-border-default bg-surface-card p-6">
              <h3 className="m-0 text-lg font-semibold">Cloud AI access</h3>
              <p className="mb-0 mt-2 text-base text-text-subtle">
                Choose which storage areas cloud providers may read file contents
                from. Off by default; every request still shows a preview and asks
                for confirmation.
              </p>
              {rootError !== null ? (
                <p role="alert" className="mb-0 mt-3 text-sm text-text-danger">
                  {rootError}
                </p>
              ) : null}
              {rootMessage !== null ? (
                <p role="status" className="mb-0 mt-3 text-sm text-text-subtle">
                  {rootMessage}
                </p>
              ) : null}
              {roots.length === 0 ? (
                <p className="mb-0 mt-3 text-base text-text-faint">
                  No storage area yet.
                </p>
              ) : (
                <ul className="m-0 mt-3 flex list-none flex-col gap-2 p-0">
                  {roots.map((root) => (
                    <li
                      key={root.root_id}
                      className="flex items-center gap-3 rounded-lg border border-border-default bg-surface-input px-3 py-2"
                    >
                      <span className="min-w-0 flex-1">
                        <span className="block truncate text-base text-text-secondary">
                          {root.display_name}
                        </span>
                        <span className="block break-all text-sm text-text-faint">
                          {root.path}
                        </span>
                      </span>
                      <label className="flex flex-none items-center gap-2 text-sm text-text-secondary">
                        <input
                          type="checkbox"
                          aria-label={`Cloud AI may read contents for ${root.display_name}`}
                          checked={root.ai_cloud_allowed}
                          disabled={busy !== null}
                          onChange={(event) => {
                            if (event.target.checked) {
                              setRootConfirm(root);
                            } else {
                              void updateRootCloudAllowed(root, false);
                            }
                          }}
                        />
                        Cloud AI may read contents
                      </label>
                    </li>
                  ))}
                </ul>
              )}
            </div>
          </section>
        ) : null}

        {section === "providers" ? (
          <section aria-label="AI providers">
            <h2 className="m-0 text-xl font-semibold">
              AI providers
            </h2>
            <p className="mb-0 mt-1 text-base text-text-subtle">
              Local or cloud OpenAI-compatible providers. Keys live only in the
              Windows Credential Manager and are never shown again.
            </p>

            {providersError !== null ? (
              <p
                role="alert"
                className="mb-0 mt-4 rounded-lg border border-border-default bg-surface-card px-3 py-2 text-sm text-text-danger"
              >
                {providersError}
              </p>
            ) : null}
            {providerMessage !== null ? (
              <p role="status" className="mb-0 mt-4 text-sm text-text-subtle">
                {providerMessage}
              </p>
            ) : null}

            <div className="mt-5 flex items-center">
              <h3 className="m-0 flex-1 text-base font-semibold text-text-secondary">
                Configured providers
              </h3>
              <button
                type="button"
                onClick={startNewProvider}
                className="flex h-8 items-center gap-1.5 rounded-lg border border-border-strong bg-surface-input px-3 text-base text-text-secondary hover:bg-surface-hover-strong hover:text-text-primary"
              >
                <Plus size={14} strokeWidth={1.75} aria-hidden="true" />
                New provider
              </button>
            </div>

            {providersLoading ? (
              <p className="mb-0 mt-3 text-base text-text-placeholder">
                Loading providers…
              </p>
            ) : providers.length === 0 ? (
              <p className="mb-0 mt-3 rounded-xl border border-dashed border-border-strong bg-surface-card px-4 py-5 text-center text-base text-text-placeholder">
                No AI provider yet. Add one below to use the AI Workspace.
              </p>
            ) : (
              <div className="mt-3 grid grid-cols-1 gap-3 md:grid-cols-2 xl:grid-cols-3">
                {providers.map((provider) => {
                  const active = provider.provider_id === editingProviderId;
                  const warning = localUrlWarning(provider);
                  return (
                    <button
                      key={provider.provider_id}
                      type="button"
                      aria-pressed={active}
                      onClick={() => {
                        if (editingProviderId !== provider.provider_id) {
                          selectEditingProvider(provider.provider_id);
                          applyProviderForm(provider);
                        }
                        setProviderFormOpen(true);
                        setProviderMessage(null);
                        setProvidersError(null);
                      }}
                      className={`flex flex-col gap-2 rounded-xl border p-3.5 text-left ${
                        active
                          ? "border-border-card-selected bg-surface-menu-hover"
                          : "border-border-default bg-surface-card hover:border-border-selected"
                      }`}
                    >
                      <span className="flex items-center gap-2">
                        <span className="min-w-0 flex-1 truncate text-base font-semibold text-text-primary">
                          {provider.display_name}
                        </span>
                        <span className="rounded-xs border border-border-strong bg-surface-input px-1.5 py-0.5 text-xs text-text-faint">
                          {localityLabel(provider)}
                        </span>
                      </span>
                      <span className="truncate text-sm text-text-subtle">
                        {provider.default_model}
                      </span>
                      <span className="break-all text-sm text-text-faint">
                        {provider.base_url}
                      </span>
                      <span className="flex items-center gap-1.5 text-sm text-text-faint">
                        {provider.has_secret ? (
                          <Check
                            size={13}
                            strokeWidth={2.2}
                            aria-hidden="true"
                            className="text-status-success"
                          />
                        ) : null}
                        <span>
                          {provider.has_secret ? "Key stored" : "No key stored"} ·{" "}
                          {provider.allow_file_content
                            ? "File contents allowed"
                            : "File contents off"}
                        </span>
                      </span>
                      {warning !== null ? (
                        <span className="flex items-start gap-1.5 text-sm text-status-warning">
                          <TriangleAlert
                            size={13}
                            strokeWidth={1.75}
                            aria-hidden="true"
                            className="mt-0.5 flex-none"
                          />
                          <span>Non-loopback URL: treated as Cloud</span>
                        </span>
                      ) : null}
                    </button>
                  );
                })}
              </div>
            )}

            {providerFormOpen ? (
              <form
                aria-label={
                  editingProviderId === null ? "New provider" : "Edit provider"
                }
                onSubmit={(event) => void saveProvider(event)}
                className="mt-5 flex max-w-3xl flex-col gap-3 rounded-xl border border-border-default bg-surface-card p-4"
              >
                <h3 className="m-0 text-base font-semibold text-text-secondary">
                  {editingProviderId === null
                    ? "Add provider"
                    : `Edit ${editingProvider?.display_name ?? editingProviderId}`}
                </h3>
                {providerFormCloud ? (
                  <p
                    role="note"
                    className="m-0 flex items-start gap-2 rounded-lg border border-border-default bg-surface-input px-3 py-2 text-sm text-status-warning"
                  >
                    <TriangleAlert
                      size={14}
                      strokeWidth={1.75}
                      aria-hidden="true"
                      className="mt-0.5 flex-none"
                    />
                    <span>
                      <strong>Experimental:</strong> cloud providers are experimental in this version.
                      Sending to a real cloud provider has not been fully verified yet.
                    </span>
                  </p>
                ) : null}
                <div className="grid grid-cols-1 gap-3 md:grid-cols-2">
                  {editingProviderId === null ? (
                    <label className="flex flex-col gap-1 text-sm text-text-secondary">
                      Provider ID
                      <input
                        type="text"
                        value={providerId}
                        onChange={(event) => setProviderId(event.target.value)}
                        placeholder="ollama-local"
                        pattern="[a-z0-9-]{2,40}"
                        className="h-9 rounded-lg border border-border-strong bg-surface-input px-3 text-base text-text-primary outline-none focus-visible:border-focus-ring"
                      />
                    </label>
                  ) : (
                    <span className="flex flex-col gap-1 text-sm text-text-secondary">
                      Provider ID
                      <span className="flex h-9 items-center rounded-lg border border-border-default bg-surface-input px-3 text-base text-text-faint">
                        {editingProviderId}
                      </span>
                    </span>
                  )}
                  <label className="flex flex-col gap-1 text-sm text-text-secondary">
                    Name
                    <input
                      type="text"
                      value={providerName}
                      onChange={(event) => setProviderName(event.target.value)}
                      placeholder="Llama 3.1 8B"
                      className="h-9 rounded-lg border border-border-strong bg-surface-input px-3 text-base text-text-primary outline-none focus-visible:border-focus-ring"
                    />
                  </label>
                  <label className="flex flex-col gap-1 text-sm text-text-secondary">
                    Base URL
                    <input
                      type="url"
                      value={providerBaseUrl}
                      onChange={(event) => setProviderBaseUrl(event.target.value)}
                      placeholder="http://127.0.0.1:11434/v1"
                      className="h-9 rounded-lg border border-border-strong bg-surface-input px-3 text-base text-text-primary outline-none focus-visible:border-focus-ring"
                    />
                  </label>
                  <label className="flex flex-col gap-1 text-sm text-text-secondary">
                    Model
                    <input
                      type="text"
                      value={providerModel}
                      onChange={(event) => setProviderModel(event.target.value)}
                      placeholder="llama3.1:8b"
                      className="h-9 rounded-lg border border-border-strong bg-surface-input px-3 text-base text-text-primary outline-none focus-visible:border-focus-ring"
                    />
                  </label>
                  <label className="flex flex-col gap-1 text-sm text-text-secondary">
                    Locality
                    <select
                      value={providerLocality}
                      onChange={(event) =>
                        setProviderLocality(
                          event.target.value === "cloud" ? "cloud" : "local",
                        )
                      }
                      className="h-9 rounded-lg border border-border-strong bg-surface-input px-3 text-base text-text-primary outline-none focus-visible:border-focus-ring"
                    >
                      <option value="local">Local</option>
                      <option value="cloud">Cloud</option>
                    </select>
                  </label>
                  <div className="flex flex-col justify-end gap-1 text-sm text-text-secondary">
                    <span
                      className={`mb-1 self-start rounded-xs border border-border-strong bg-surface-input px-1.5 py-0.5 text-xs ${
                        providerLocality === "local" &&
                        localUrlWarning({
                          base_url: providerBaseUrl,
                          locality: providerLocality,
                        }) === null
                          ? "text-text-faint"
                          : "text-status-warning"
                      }`}
                    >
                      {providerLocality === "local" &&
                      localUrlWarning({
                        base_url: providerBaseUrl,
                        locality: providerLocality,
                      }) === null
                        ? "Runs on this PC"
                        : "Leaves this PC"}
                    </span>
                  </div>
                </div>
                {localUrlWarning({
                  base_url: providerBaseUrl,
                  locality: providerLocality,
                }) !== null ? (
                  <p
                    role="alert"
                    className="m-0 flex items-start gap-2 rounded-lg border border-border-default bg-surface-input px-3 py-2 text-sm text-status-warning"
                  >
                    <TriangleAlert
                      size={14}
                      strokeWidth={1.75}
                      aria-hidden="true"
                      className="mt-0.5 flex-none"
                    />
                    {localUrlWarning({
                      base_url: providerBaseUrl,
                      locality: providerLocality,
                    })}
                  </p>
                ) : null}
                <div className="flex flex-wrap items-center gap-4 text-base text-text-secondary">
                  <label className="flex items-center gap-2">
                    <input
                      type="checkbox"
                      checked={providerAllowContent}
                      onChange={(event) =>
                        setProviderAllowContent(event.target.checked)
                      }
                    />
                    Allow file contents
                  </label>
                  <label className="flex items-center gap-2">
                    <input
                      type="checkbox"
                      checked={providerEnabled}
                      onChange={(event) =>
                        setProviderEnabled(event.target.checked)
                      }
                    />
                    Enabled
                  </label>
                </div>
                <label className="flex flex-col gap-1 text-sm text-text-secondary">
                  API key
                  <div className="flex items-center gap-2">
                    <input
                      type="password"
                      autoComplete="off"
                      aria-label="API key"
                      value={providerSecret}
                      onChange={(event) => setProviderSecret(event.target.value)}
                      placeholder={
                        editingProvider?.has_secret
                          ? "Enter a new key to replace it"
                          : "Enter API key"
                      }
                      className="h-9 min-w-0 flex-1 rounded-lg border border-border-strong bg-surface-input px-3 text-base text-text-primary outline-none focus-visible:border-focus-ring"
                    />
                    <span
                      role="status"
                      className="flex min-w-24 flex-none items-center gap-1.5 text-sm text-text-faint"
                    >
                      {editingProvider?.has_secret ? (
                        <>
                          <Check
                            size={13}
                            strokeWidth={2.2}
                            aria-hidden="true"
                            className="text-status-success"
                          />
                          Key stored
                        </>
                      ) : (
                        "No key stored"
                      )}
                    </span>
                  </div>
                </label>
                {providerTestResult !== null ? (
                  <p role="status" className="m-0 text-sm text-status-success">
                    {providerTestResult}
                  </p>
                ) : null}
                {providerTestError !== null ? (
                  <p role="alert" className="m-0 text-sm text-text-danger">
                    {providerTestError}
                  </p>
                ) : null}
                <div className="flex flex-wrap items-center gap-2">
                  <button
                    type="submit"
                    disabled={busy !== null}
                    className="h-9 rounded-lg border border-accent-button bg-accent-button px-3 text-base font-medium text-text-strong hover:brightness-110 disabled:opacity-60"
                  >
                    Save provider
                  </button>
                  {editingProviderId !== null ? (
                    <>
                      <button
                        type="button"
                        disabled={busy !== null}
                        onClick={() => void testProvider(editingProviderId)}
                        className="h-9 rounded-lg border border-border-strong bg-surface-input px-3 text-base text-text-secondary hover:bg-surface-hover-strong disabled:opacity-60"
                      >
                        Test
                      </button>
                      <button
                        type="button"
                        disabled={busy !== null}
                        onClick={() => setRemoveProviderTarget(editingProvider)}
                        className="ml-auto flex h-9 items-center gap-1.5 rounded-lg border border-border-strong bg-surface-input px-3 text-base text-text-danger hover:bg-surface-danger-hover disabled:opacity-60"
                      >
                        <Trash2 size={14} strokeWidth={1.75} aria-hidden="true" />
                        Remove provider
                      </button>
                    </>
                  ) : null}
                </div>
              </form>
            ) : null}
          </section>
        ) : null}

        {section === "security" ? (
          <section aria-label="Security and backup">
            <h2 className="m-0 text-xl font-semibold">
              Security &amp; backup
            </h2>
            <p className="mb-0 mt-2 text-base text-text-subtle">
              Snapshots and the protection list are managed by NEXUS. Agents can
              only propose changes and never delete files.
            </p>

            <div className="mt-6 max-w-2xl rounded-xl border border-border-default bg-surface-card p-6">
              <h3 className="m-0 text-lg font-semibold">Problem report</h3>
              <p className="mb-0 mt-2 text-base text-text-subtle">
                Save a local folder with the NEXUS version, Windows build,
                non-secret settings and the newest logs for a problem report.
                NEXUS sends nothing. Usernames in log paths are replaced with
                %USERPROFILE%; file and folder names may still appear in logs.
              </p>
              {reportMessage !== null ? (
                <p role="status" className="mb-0 mt-3 text-sm text-text-subtle">
                  {reportMessage}
                </p>
              ) : null}
              {reportError !== null ? (
                <p role="alert" className="mb-0 mt-3 text-sm text-text-danger">
                  {reportError}
                </p>
              ) : null}
              <button
                type="button"
                disabled={reportBusy}
                onClick={() => void prepareProblemReport()}
                className="mt-4 flex h-9 items-center gap-1.5 rounded-lg border border-accent-button bg-accent-button px-3 text-base font-medium text-text-strong hover:brightness-110 disabled:opacity-60"
              >
                <Download size={14} strokeWidth={1.75} aria-hidden="true" />
                Create problem report
              </button>
            </div>
          </section>
        ) : null}
      </div>

      {reportPreview !== null ? (
        <Dialog
          title="Save problem report"
          description="Review the files before saving. NEXUS sends nothing."
          onClose={() => setReportPreview(null)}
          footer={
            <>
              <button
                type="button"
                disabled={reportBusy}
                onClick={() => setReportPreview(null)}
                className={dialogSecondaryClass}
              >
                Cancel
              </button>
              <button
                type="button"
                disabled={reportBusy}
                onClick={() => void saveProblemReport()}
                className={dialogPrimaryClass}
              >
                Save report
              </button>
            </>
          }
        >
          <p className="m-0 text-base text-text-secondary">
            Target folder:{" "}
            <span className="break-all text-text-primary">
              {reportPreview.result.directory}
            </span>
          </p>
          <p className="mb-1 mt-3 text-sm text-text-faint">Files to save</p>
          <ul
            aria-label="Files to save"
            className="m-0 flex list-none flex-col gap-1 rounded-lg border border-border-default bg-surface-card p-3"
          >
            {reportPreview.result.files.map((file) => (
              <li
                key={file}
                className="flex items-center gap-2 break-all font-mono text-sm text-text-primary"
              >
                <FileText
                  size={13}
                  strokeWidth={1.75}
                  aria-hidden="true"
                  className="flex-none text-text-faint"
                />
                {fileLabelWithoutFolder(
                  reportPreview.result.folder_name,
                  file,
                )}
              </li>
            ))}
          </ul>
          <p className="mb-0 mt-3 text-sm text-text-faint">
            Version {reportPreview.result.version} · Windows{" "}
            {reportPreview.result.windows_build}. File and folder names may
            still appear in logs; usernames in log paths are replaced with
            %USERPROFILE%. Existing files are never overwritten.
          </p>
        </Dialog>
      ) : null}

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

      {removeProviderTarget !== null ? (
        <ConfirmDialog
          title="Remove this AI provider?"
          message={`Remove "${removeProviderTarget.display_name}" and its stored key?`}
          detail="The key is deleted from the Windows Credential Manager. Existing chats stay in this window only."
          confirmLabel="Remove provider"
          tone="danger"
          onConfirm={() => void removeProvider()}
          onCancel={() => setRemoveProviderTarget(null)}
        />
      ) : null}

      {rootConfirm !== null ? (
        <ConfirmDialog
          title="Allow cloud AI to read contents?"
          message={`Cloud AI providers may receive file contents from "${rootConfirm.display_name}".`}
          detail="You still see a preview and confirm every single request before anything leaves this PC."
          confirmLabel="Allow cloud access"
          tone="danger"
          onConfirm={() => void updateRootCloudAllowed(rootConfirm, true)}
          onCancel={() => setRootConfirm(null)}
        />
      ) : null}
    </div>
  );
}
