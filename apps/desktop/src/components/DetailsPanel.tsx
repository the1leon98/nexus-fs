import { useState } from "react";
import { Plus, ShieldCheck, Sparkle, X } from "lucide-react";
import type { FileMetadataDto, TagDto } from "../generated/protocol";
import type { FileEntry, FileKind } from "../demo/demoData";
import { formatSelectionBytes } from "../lib/fileList";
import { describeError } from "../lib/errors";
import type { AccessLevel } from "../lib/agentText";
import type { AgentAccessState } from "../data/useAgentAccess";
import { Avatar } from "./Avatar";
import { FileName } from "./FileName";
import { Preview } from "./Preview";
import { TagChip } from "./TagChip";

const kindLabel: Record<FileKind, string> = {
  document: "Document",
  pdf: "PDF document",
  image: "Image",
  code: "Code",
  spreadsheet: "Spreadsheet",
  archive: "Archive",
  audio: "Audio",
  video: "Video",
  system: "System",
};

const accessLabel: Record<AccessLevel, string> = {
  no_access: "No access",
  read: "Read",
  propose: "Read · propose changes",
};

interface DetailsPanelProps {
  readonly file: FileEntry | null;
  /** Storage area of the selected file; the preview reads through it. */
  readonly rootId: string | null;
  readonly metadata: FileMetadataDto | null;
  readonly selectedCount: number;
  /** "files" or "items" when folders are part of the selection. */
  readonly selectedNoun?: string;
  readonly selectedSizeBytes: number | null;
  readonly tags: readonly TagDto[];
  readonly tagPickerOpen: boolean;
  readonly onTagPickerOpenChange: (open: boolean) => void;
  readonly onClose: () => void;
  readonly onOpen: () => void;
  readonly onAction: (label: string) => void;
  readonly agentAccess: AgentAccessState;
  readonly onManageAgents: () => void;
  readonly onAssignTag: (tagId: string) => Promise<void>;
  readonly onCreateTag: (name: string) => Promise<void>;
  readonly onUnassignTag: (tagId: string) => Promise<void>;
}

/** Details panel with real metadata, tags and agent access notice (UI_SPEC.md 3.7). */
export function DetailsPanel({
  file,
  rootId,
  metadata,
  selectedCount,
  selectedNoun = "files",
  selectedSizeBytes,
  tags,
  tagPickerOpen,
  onTagPickerOpenChange,
  onClose,
  onOpen,
  onAction,
  agentAccess,
  onManageAgents,
  onAssignTag,
  onCreateTag,
  onUnassignTag,
}: DetailsPanelProps) {
  return (
    <aside
      aria-label="Details"
      className="flex w-details-panel flex-none flex-col overflow-y-auto border-l border-border-subtle bg-surface-panel"
    >
      <div className="flex flex-none items-center px-[18px] pb-3.5 pt-[18px]">
        <span className="flex-1 text-body font-semibold">Details</span>
        <button
          type="button"
          aria-label="Close details"
          title="Close details"
          onClick={onClose}
          className="flex h-[26px] w-[26px] items-center justify-center rounded-sm border-0 bg-transparent text-text-faint hover:bg-surface-hover-strong hover:text-text-primary"
        >
          <X size={15} strokeWidth={2} aria-hidden="true" />
        </button>
      </div>

      {file === null ? (
        <div className="flex flex-1 flex-col items-center justify-center gap-2 px-3 py-10 text-center text-base text-text-placeholder">
          {selectedCount > 1 ? (
            <span className="text-text-faint">
              {`${selectedCount} ${selectedNoun} selected${
                selectedSizeBytes === null
                  ? ""
                  : ` · ${formatSelectionBytes(selectedSizeBytes)} total`
              }`}
            </span>
          ) : null}
          <span>Select a file to see its details.</span>
        </div>
      ) : (
        <div className="flex flex-col gap-3.5 px-[18px] pb-6">
          <Preview rootId={rootId} file={file} />

          <div className="flex flex-col gap-1">
            <h2 className="m-0 break-words text-lg font-semibold text-text-primary">
              <FileName name={file.name} kind={file.kind} />
            </h2>
            <span className="text-md text-text-subtle">
              {`${kindLabel[file.kind]} · ${file.sizeLabel}`}
            </span>
            {selectedCount > 1 ? (
              <span className="mt-2 text-md text-text-tertiary">
                {`${selectedCount} ${selectedNoun} selected${
                  selectedSizeBytes === null
                    ? ""
                    : ` · ${formatSelectionBytes(selectedSizeBytes)} total`
                } — showing the last one.`}
              </span>
            ) : null}
          </div>

          <div className="flex gap-2">
            <button
              type="button"
              onClick={onOpen}
              className="flex h-8 flex-1 items-center rounded-lg border border-border-strong bg-surface-input px-3 text-base font-medium text-text-secondary hover:bg-surface-hover-strong hover:text-text-primary"
            >
              Open
            </button>
            <button
              type="button"
              onClick={() => onAction("Add to AI context")}
              className="flex h-8 flex-[1.6] items-center gap-1.5 whitespace-nowrap rounded-lg border border-border-strong bg-surface-input px-3 text-base font-medium text-text-secondary hover:bg-surface-hover-strong hover:text-text-primary"
            >
              <Sparkle size={14} strokeWidth={1.75} aria-hidden="true" />
              Add to AI context
            </button>
          </div>

          <dl className="m-0 flex flex-col gap-[9px] border-t border-border-default pt-3.5 text-md">
            <MetaRow label="Modified" value={file.modifiedLabel} />
            <MetaRow label="Modified by" value="—" />
            <MetaRow label="Location" value={metadata?.path ?? "—"} />
            <div className="flex items-start gap-3">
              <dt className="w-20 flex-none pt-0.5 text-text-placeholder">Tags</dt>
              <dd className="m-0 flex min-w-0 flex-wrap items-center gap-1.5">
                {file.tags.map((tag) => (
                  <TagChip
                    key={tag.id ?? tag.name}
                    name={tag.name}
                    color={tag.color}
                    hex={tag.hex}
                    onRemove={
                      tag.id === undefined
                        ? undefined
                        : () => {
                            void onUnassignTag(tag.id!).catch(() => {
                              // The shared UI data reports the error; the chip stays as it was.
                            });
                          }
                    }
                  />
                ))}
                <button
                  type="button"
                  aria-expanded={tagPickerOpen}
                  onClick={() => onTagPickerOpenChange(!tagPickerOpen)}
                  className="flex h-[22px] items-center gap-1 rounded-[6px] border border-dashed border-border-strong px-2 text-sm text-text-faint hover:text-text-secondary"
                >
                  <Plus size={12} strokeWidth={2} aria-hidden="true" />
                  Tag
                </button>
              </dd>
            </div>
          </dl>

          {tagPickerOpen ? (
            <TagPicker
              tags={tags}
              assigned={file.tags.flatMap((tag) => (tag.id === undefined ? [] : [tag.id]))}
              onAssign={onAssignTag}
              onCreate={onCreateTag}
              onClose={() => onTagPickerOpenChange(false)}
            />
          ) : null}

          <div className="flex flex-col gap-2 border-t border-border-default pt-3.5">
            <div className="flex items-center">
              <span className="flex-1 text-base font-semibold text-text-primary">Agent access</span>
              <button
                type="button"
                onClick={onManageAgents}
                className="rounded-xs text-md text-text-muted hover:text-text-primary"
              >
                Manage
              </button>
            </div>
            <AgentAccessList state={agentAccess} />
          </div>

          <div className="flex gap-2.5 rounded-lg border border-border-default bg-surface-header p-3 text-md leading-normal text-text-subtle">
            <ShieldCheck size={14} strokeWidth={1.75} aria-hidden="true" className="mt-0.5 flex-none" />
            <span>
              Agents can only propose changes here. Nothing is written until you approve it.
            </span>
          </div>
        </div>
      )}
    </aside>
  );
}

/** Every enabled agent with its real right in this storage area. */
function AgentAccessList({ state }: { state: AgentAccessState }) {
  if (state.failed) {
    return <span className="text-md text-text-faint">Agent permissions could not be loaded.</span>;
  }
  if (state.agents === null) {
    return <span className="text-md text-text-faint">Loading…</span>;
  }
  if (state.agents.length === 0) {
    return <span className="text-md text-text-faint">No agents yet.</span>;
  }
  return (
    <ul aria-label="Agent access" className="m-0 flex list-none flex-col gap-2 p-0">
      {state.agents.map((agent) => (
        <li key={agent.id} className="flex items-center gap-2.5 text-md">
          <Avatar
            initial={agent.name.charAt(0).toUpperCase()}
            label={agent.name}
            className="!h-6 !w-6 !rounded-sm"
          />
          <span className="min-w-0 flex-1 truncate text-text-secondary">{agent.name}</span>
          <span className="flex-none text-text-subtle">{accessLabel[agent.level]}</span>
        </li>
      ))}
    </ul>
  );
}

function TagPicker({
  tags,
  assigned,
  onAssign,
  onCreate,
  onClose,
}: {
  tags: readonly TagDto[];
  assigned: readonly string[];
  onAssign: (tagId: string) => Promise<void>;
  onCreate: (name: string) => Promise<void>;
  onClose: () => void;
}) {
  const [name, setName] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const available = tags.filter((tag) => !assigned.includes(tag.tag_id));

  async function run(task: () => Promise<void>) {
    setBusy(true);
    setError(null);
    try {
      await task();
      onClose();
    } catch (reason) {
      setError(describeError(reason));
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="flex flex-col gap-2 rounded-lg border border-border-default bg-surface-card p-3">
      <div className="flex items-center">
        <span className="flex-1 text-base font-medium text-text-secondary">Add a tag</span>
        <button
          type="button"
          aria-label="Close tag picker"
          onClick={onClose}
          className="text-sm text-text-faint hover:text-text-primary"
        >
          Close
        </button>
      </div>
      {available.length > 0 ? (
        <div className="flex flex-wrap gap-1.5">
          {available.map((tag) => (
            <button
              key={tag.tag_id}
              type="button"
              disabled={busy}
              onClick={() => void run(() => onAssign(tag.tag_id))}
              className="disabled:opacity-50"
            >
              <TagChip name={tag.name} color="gray" hex={tag.color} />
            </button>
          ))}
        </div>
      ) : (
        <span className="text-sm text-text-faint">Every tag is already on this file.</span>
      )}
      <form
        className="flex items-center gap-1.5"
        onSubmit={(event) => {
          event.preventDefault();
          const trimmed = name.trim();
          if (trimmed.length > 0) {
            void run(() => onCreate(trimmed));
          }
        }}
      >
        <input
          aria-label="New tag name"
          placeholder="New tag…"
          value={name}
          onChange={(event) => setName(event.target.value)}
          maxLength={40}
          className="h-8 min-w-0 flex-1 rounded-md border border-border-strong bg-surface-input px-2 text-base text-text-primary placeholder:text-text-placeholder"
        />
        <button
          type="submit"
          disabled={busy || name.trim().length === 0}
          className="flex h-8 items-center rounded-md border border-border-strong bg-surface-input px-2.5 text-sm text-text-secondary hover:bg-surface-hover-strong disabled:opacity-50"
        >
          Add
        </button>
      </form>
      {error === null ? null : (
        <p role="alert" className="m-0 text-sm text-text-danger">
          {error}
        </p>
      )}
    </div>
  );
}

function MetaRow({ label, value }: { label: string; value: string }) {
  return (
    <div className="flex items-start gap-3">
      <dt className="w-20 flex-none text-text-placeholder">{label}</dt>
      <dd className="m-0 min-w-0 flex-1 break-words text-text-secondary">{value}</dd>
    </div>
  );
}
