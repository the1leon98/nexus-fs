import { useState } from "react";
import type { PathRef, ProjectDto } from "../generated/protocol";
import { describeError } from "../lib/errors";
import { useProjects } from "../data/useProjects";
import { Dialog, dialogSecondaryClass } from "./Dialog";

interface AddToProjectDialogProps {
  readonly targets: readonly PathRef[];
  readonly onClose: () => void;
  readonly onAdded: (project: ProjectDto) => void;
}

/** Chooses one project for the selected files (S5-11). Files stay where they are. */
export function AddToProjectDialog({ targets, onClose, onAdded }: AddToProjectDialogProps) {
  const projects = useProjects();
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  async function choose(project: ProjectDto) {
    setSaving(true);
    setError(null);
    try {
      const changed = await projects.addFiles(project.project_id, targets);
      onAdded(changed);
    } catch (reason) {
      setError(describeError(reason));
      setSaving(false);
    }
  }

  return (
    <Dialog
      title="Add to project"
      description="The files stay where they are; the project only lists them."
      onClose={onClose}
      footer={
        <button type="button" onClick={onClose} className={dialogSecondaryClass}>
          Cancel
        </button>
      }
    >
      {projects.loading && projects.projects.length === 0 ? (
        <p className="m-0 text-base text-text-subtle">Loading projects…</p>
      ) : projects.projects.length === 0 ? (
        <p className="m-0 text-base text-text-subtle">
          No projects yet. Create one in the sidebar first.
        </p>
      ) : (
        <ul className="m-0 flex list-none flex-col gap-1 p-0">
          {projects.projects.map((project) => (
            <li key={project.project_id}>
              <button
                type="button"
                disabled={saving}
                onClick={() => void choose(project)}
                className="flex w-full flex-col items-start rounded-lg border border-border-default bg-surface-input px-3 py-2 text-left hover:bg-surface-hover-strong disabled:opacity-60"
              >
                <span className="text-base text-text-primary">{project.name}</span>
                <span className="text-sm text-text-faint">
                  {project.files.length === 1
                    ? "1 file"
                    : `${project.files.length} files`}
                </span>
              </button>
            </li>
          ))}
        </ul>
      )}
      {projects.error !== null ? (
        <p role="alert" className="m-0 mt-2 text-sm text-text-subtle">
          {projects.error}
        </p>
      ) : null}
      {error !== null ? (
        <p role="alert" className="m-0 mt-2 text-sm text-text-subtle">
          {error}
        </p>
      ) : null}
    </Dialog>
  );
}
