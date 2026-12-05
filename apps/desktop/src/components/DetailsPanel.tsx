import { Plus, ShieldCheck, Sparkles, X } from "lucide-react";
import type { FileEntry, FileKind } from "../demo/demoData";
import { demoAgentAccess } from "../demo/demoData";
import { formatSelectionBytes } from "../lib/fileList";
import { Avatar } from "./Avatar";
import { FileIcon } from "./FileIcon";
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

interface DetailsPanelProps {
  readonly file: FileEntry | null;
  readonly selectedCount: number;
  readonly selectedSizeBytes: number;
  readonly onClose: () => void;
  readonly onAction: (label: string) => void;
}

/** Details panel with metadata, tags and folder-level agent access (UI_SPEC.md 3.7). */
export function DetailsPanel({
  file,
  selectedCount,
  selectedSizeBytes,
  onClose,
  onAction,
}: DetailsPanelProps) {
  return (
    <aside
      aria-label="Details"
      className="flex w-details-panel flex-none flex-col overflow-y-auto border-l border-border-subtle bg-surface-panel"
    >
      <div className="flex h-12 flex-none items-center px-[18px]">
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
        <div className="flex flex-1 items-center justify-center px-3 py-10 text-center text-base text-text-placeholder">
          Select a file to see its details.
        </div>
      ) : (
        <div className="flex flex-col gap-4 px-[18px] pb-5">
          <div className="flex h-[150px] items-center justify-center rounded-xl border border-border-default bg-surface-inset">
            <FileIcon icon={file.icon} size={64} />
          </div>

          <div className="flex flex-col gap-1">
            <span className="break-words text-lg font-semibold text-text-primary">{file.name}</span>
            <span className="text-base text-text-subtle">
              {`${kindLabel[file.kind]} · ${file.sizeLabel}`}
            </span>
            {selectedCount > 1 ? (
              <span className="text-base text-text-faint">
                {`${selectedCount} files selected · ${formatSelectionBytes(selectedSizeBytes)} total — showing the last one.`}
              </span>
            ) : null}
          </div>

          <div className="flex gap-2">
            <button
              type="button"
              onClick={() => onAction("Open")}
              className="flex h-9 flex-1 items-center justify-center rounded-lg border border-border-strong bg-surface-input text-base font-medium text-text-secondary hover:bg-surface-hover-strong hover:text-text-primary"
            >
              Open
            </button>
            <button
              type="button"
              onClick={() => onAction("Add to AI context")}
              className="flex h-9 flex-1 items-center justify-center gap-1.5 rounded-lg border border-border-strong bg-surface-input text-base font-medium text-text-secondary hover:bg-surface-hover-strong hover:text-text-primary"
            >
              <Sparkles size={15} strokeWidth={1.75} aria-hidden="true" />
              Add to AI context
            </button>
          </div>

          <dl className="flex flex-col gap-2 text-base">
            <MetaRow label="Modified" value={file.modifiedLabel} />
            <MetaRow
              label="Modified by"
              value={
                file.approvalAgent ? `${file.approvalAgent} (approved by you)` : "You"
              }
            />
            <MetaRow label="Location" value={"D:\\Clients\\Halden Studio\\Brand Refresh 2026"} />
            <div className="flex items-start gap-3">
              <dt className="w-20 flex-none pt-1 text-text-placeholder">Tags</dt>
              <dd className="flex min-w-0 flex-wrap items-center gap-1.5">
                {file.tags.map((tag) => (
                  <TagChip key={tag.name} name={tag.name} color={tag.color} />
                ))}
                <button
                  type="button"
                  onClick={() => onAction("Add tag")}
                  className="flex h-6 items-center gap-1 rounded-md border border-border-strong border-dashed px-1.5 text-sm text-text-faint hover:text-text-secondary"
                >
                  <Plus size={12} strokeWidth={2} aria-hidden="true" />
                  Tag
                </button>
              </dd>
            </div>
          </dl>

          <div className="flex flex-col gap-2 border-t border-border-subtle pt-4">
            <div className="flex items-center">
              <span className="flex-1 text-base font-semibold text-text-secondary">Agent access</span>
              <button
                type="button"
                onClick={() => onAction("Manage agent access")}
                className="rounded-xs text-sm text-text-faint hover:text-text-primary"
              >
                Manage
              </button>
            </div>
            {demoAgentAccess.map((agent) => (
              <div key={agent.name} className="flex items-center gap-2.5 py-0.5">
                <Avatar initial={agent.initial} label={agent.name} className="h-6 w-6 text-2xs" />
                <span className="flex-1 text-base text-text-secondary">{agent.name}</span>
                <span className="text-sm text-text-faint">{agent.scope}</span>
              </div>
            ))}
          </div>

          <div className="flex gap-2.5 rounded-lg border border-border-default bg-surface-inset p-3 text-base text-text-subtle">
            <ShieldCheck size={17} strokeWidth={1.75} aria-hidden="true" className="mt-0.5 flex-none" />
            <span>
              Agents can only propose changes here. Nothing is written until you approve it.
            </span>
          </div>
        </div>
      )}
    </aside>
  );
}

function MetaRow({ label, value }: { label: string; value: string }) {
  return (
    <div className="flex items-start gap-3">
      <dt className="w-20 flex-none text-text-placeholder">{label}</dt>
      <dd className="min-w-0 flex-1 break-words text-text-secondary">{value}</dd>
    </div>
  );
}
