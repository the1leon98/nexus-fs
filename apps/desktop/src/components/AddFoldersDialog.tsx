import { useEffect, useMemo, useState } from "react";
import {
  Download,
  FileText,
  FolderOpen,
  HardDrive,
  Image,
  Monitor,
  Music,
  Video,
} from "lucide-react";
import type { LucideIcon } from "lucide-react";
import type { RootDto, VolumeDto } from "../generated/protocol";
import { describeError } from "../lib/errors";
import { nexusCall } from "../lib/nexus";
import { showHidden } from "../lib/visibleText";
import {
  folderSuggestions,
  loadWindowsFolders,
  type FolderSuggestion,
  type WindowsFolders,
} from "../lib/windowsFolders";
import { CheckMark } from "./CheckMark";
import { Dialog, dialogPrimaryClass, dialogSecondaryClass } from "./Dialog";

const ICONS: Record<FolderSuggestion["kind"], LucideIcon> = {
  desktop: Monitor,
  documents: FileText,
  downloads: Download,
  pictures: Image,
  music: Music,
  videos: Video,
  drive: HardDrive,
};

interface AddFoldersDialogProps {
  readonly roots: readonly RootDto[];
  /** Adds the folders and returns an error text for each refused path. */
  readonly onAdd: (
    paths: readonly string[],
  ) => Promise<ReadonlyMap<string, string>>;
  readonly onChooseFolder: () => void;
  readonly onClose: () => void;
}

/**
 * Offers the folders people know from the Windows Explorer as storage areas (S9-02).
 *
 * Nothing is copied or moved: NEXUS shows the files where they are. Personal folders are ticked;
 * whole drives are not, because reading them for the first time can take a while.
 */
export function AddFoldersDialog({
  roots,
  onAdd,
  onChooseFolder,
  onClose,
}: AddFoldersDialogProps) {
  const [source, setSource] = useState<{
    readonly windows: WindowsFolders;
    readonly volumes: readonly VolumeDto[];
  } | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [changed, setChanged] = useState<ReadonlyMap<string, boolean>>(
    new Map(),
  );
  const [errors, setErrors] = useState<ReadonlyMap<string, string>>(new Map());
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    let active = true;
    Promise.all([
      loadWindowsFolders(),
      nexusCall({ method: "volumes.list", params: {} }),
    ])
      .then(([windows, result]) => {
        if (active) {
          setSource({ windows, volumes: result.volumes });
        }
      })
      .catch((reason: unknown) => {
        if (active) {
          setLoadError(describeError(reason));
        }
      });
    return () => {
      active = false;
    };
  }, []);

  const suggestions = useMemo(
    () =>
      source === null
        ? []
        : folderSuggestions(source.windows, source.volumes, roots),
    [roots, source],
  );
  const isChecked = (entry: FolderSuggestion) =>
    entry.blocked === null &&
    (changed.get(entry.path) ?? entry.kind !== "drive");
  const chosen = suggestions.filter(isChecked).map((entry) => entry.path);

  async function add() {
    setBusy(true);
    const refused = await onAdd(chosen);
    setBusy(false);
    if (refused.size === 0) {
      onClose();
      return;
    }
    setErrors(refused);
  }

  return (
    <Dialog
      wide
      title="Add storage areas"
      description="Your files stay where they are. NEXUS only shows and indexes them."
      onClose={onClose}
      footer={
        <>
          <button
            type="button"
            onClick={onChooseFolder}
            disabled={busy}
            className={dialogSecondaryClass}
          >
            <FolderOpen size={14} strokeWidth={1.75} aria-hidden="true" />
            Choose another folder…
          </button>
          <span className="flex-1" />
          <button
            type="button"
            onClick={onClose}
            className={dialogSecondaryClass}
          >
            Cancel
          </button>
          <button
            type="button"
            disabled={busy || chosen.length === 0}
            onClick={() => void add()}
            className={dialogPrimaryClass}
          >
            {busy
              ? "Adding…"
              : chosen.length === 1
                ? "Add 1 folder"
                : `Add ${chosen.length} folders`}
          </button>
        </>
      }
    >
      {loadError !== null ? (
        <p role="alert" className="m-0 text-base text-text-danger">
          {loadError}
        </p>
      ) : source === null ? (
        <p className="m-0 text-base text-text-placeholder">
          Looking for your Windows folders…
        </p>
      ) : (
        <ul
          aria-label="Windows folders"
          className="m-0 flex list-none flex-col gap-0.5 p-0"
        >
          {suggestions.map((entry) => {
            const Icon = ICONS[entry.kind];
            const checked = isChecked(entry);
            const error = errors.get(entry.path);
            return (
              <li key={entry.path}>
                <label
                  className={`relative flex items-center gap-3 rounded-md px-2 py-1.5 ${
                    entry.blocked === null
                      ? "cursor-pointer hover:bg-surface-hover"
                      : "opacity-60"
                  }`}
                >
                  <input
                    type="checkbox"
                    className="sr-only"
                    checked={checked}
                    disabled={busy || entry.blocked !== null}
                    aria-label={entry.label}
                    onChange={() =>
                      setChanged((current) =>
                        new Map(current).set(entry.path, !checked),
                      )
                    }
                  />
                  <CheckMark state={checked ? "on" : "off"} />
                  <Icon
                    size={16}
                    strokeWidth={1.75}
                    className="flex-none text-text-subtle"
                    aria-hidden="true"
                  />
                  <span className="flex min-w-0 flex-1 flex-col">
                    <span className="truncate text-base text-text-primary">
                      {showHidden(entry.label)}
                    </span>
                    <span
                      className="truncate text-sm text-text-faint"
                      title={showHidden(entry.path)}
                    >
                      {showHidden(entry.path)}
                    </span>
                    {error === undefined ? null : (
                      <span role="alert" className="text-sm text-text-danger">
                        {error}
                      </span>
                    )}
                  </span>
                  {entry.blocked === null ? null : (
                    <span className="flex-none text-sm text-text-placeholder">
                      {showHidden(entry.blocked)}
                    </span>
                  )}
                </label>
              </li>
            );
          })}
        </ul>
      )}
      <p className="mb-0 mt-3 text-sm text-text-subtle">
        AI agents cannot see a new storage area until you give them access in
        Settings. The Windows drive as a whole is not offered, because NEXUS
        never manages system folders.
      </p>
    </Dialog>
  );
}
