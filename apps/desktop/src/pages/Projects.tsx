import { useState } from "react";
import { Folder, Trash2 } from "lucide-react";
import type { ProjectDto, ProjectFileDto } from "../generated/protocol";
import { useProjects } from "../data/useProjects";
import { describeError } from "../lib/errors";

interface ProjectsPageProps {
  readonly projectId: string | null;
  readonly onSelect: (projectId: string) => void;
}

/** Project page with the virtual file list (S5-11); files stay where they are. */
export function ProjectsPage({ projectId, onSelect }: ProjectsPageProps) {
  const projects = useProjects();
  const [error, setError] = useState<string | null>(null);
  const project =
    projects.projects.find((entry) => entry.project_id === projectId) ?? null;

  async function removeFile(current: ProjectDto, file: ProjectFileDto) {
    setError(null);
    try {
      await projects.removeFiles(current.project_id, [
        { root_id: file.root_id, rel_path: file.rel_path },
      ]);
    } catch (reason) {
      setError(describeError(reason));
    }
  }

  return (
    <div className="flex min-h-0 flex-1">
      <div className="flex w-64 flex-none flex-col gap-1 overflow-y-auto border-r border-border-subtle px-2.5 py-4">
        <span className="select-none px-2 pb-1.5 text-md font-medium text-text-placeholder">
          Projects
        </span>
        {projects.projects.length === 0 ? (
          <p className="m-0 px-2 text-sm text-text-placeholder">
            No projects yet. Create one in the sidebar.
          </p>
        ) : (
          projects.projects.map((entry) => (
            <button
              key={entry.project_id}
              type="button"
              onClick={() => onSelect(entry.project_id)}
              aria-current={entry.project_id === projectId ? "page" : undefined}
              className={`flex h-8 items-center gap-2 rounded-md px-2 text-left text-base ${
                entry.project_id === projectId
                  ? "bg-surface-selected text-text-primary"
                  : "text-text-tertiary hover:bg-surface-hover"
              }`}
            >
              <Folder size={15} strokeWidth={1.75} aria-hidden="true" />
              <span className="min-w-0 flex-1 truncate">{entry.name}</span>
              <span className="text-sm text-text-faint">{entry.files.length}</span>
            </button>
          ))
        )}
      </div>

      <div className="min-w-0 flex-1 overflow-y-auto px-7 py-6">
        {project === null ? (
          <>
            <h1 className="m-0 text-2xl font-semibold tracking-[-0.01em] text-text-primary">
              Projects
            </h1>
            <p className="m-0 mt-1 text-base text-text-subtle">
              Choose a project on the left. A project is a virtual collection; its files stay where
              they are.
            </p>
          </>
        ) : (
          <>
            <h1 className="m-0 text-2xl font-semibold tracking-[-0.01em] text-text-primary">
              {project.name}
            </h1>
            <p className="m-0 mt-1 text-base text-text-subtle">
              {project.files.length === 1 ? "1 file" : `${project.files.length} files`}
            </p>
            {project.description ? (
              <p className="m-0 mt-3 max-w-2xl text-base text-text-secondary">
                {project.description}
              </p>
            ) : null}

            <h2 className="mb-3 mt-6 text-lg font-semibold text-text-primary">Files</h2>
            {project.files.length === 0 ? (
              <p className="m-0 rounded-xl border border-dashed border-border-strong bg-surface-card px-4 py-5 text-base text-text-placeholder">
                No files yet. Use “Add to project” in the Explorer.
              </p>
            ) : (
              <ul className="m-0 flex list-none flex-col gap-1 p-0">
                {project.files.map((file) => (
                  <li
                    key={`${file.root_id}\u0000${file.rel_path}`}
                    className="flex items-center gap-3 rounded-lg border border-border-default bg-surface-card px-3 py-2"
                  >
                    <span className="min-w-0 flex-1 truncate text-base text-text-secondary">
                      {file.rel_path}
                    </span>
                    <span className="flex-none text-sm text-text-faint">{file.role}</span>
                    <button
                      type="button"
                      aria-label={`Remove ${file.name}`}
                      onClick={() => void removeFile(project, file)}
                      className="flex h-7 w-7 flex-none items-center justify-center rounded-md text-text-faint hover:bg-surface-hover hover:text-text-primary"
                    >
                      <Trash2 size={14} strokeWidth={1.75} aria-hidden="true" />
                    </button>
                  </li>
                ))}
              </ul>
            )}
          </>
        )}
        {error !== null || projects.error !== null ? (
          <p role="alert" className="m-0 mt-3 text-sm text-text-subtle">
            {error ?? projects.error}
          </p>
        ) : null}
      </div>
    </div>
  );
}
