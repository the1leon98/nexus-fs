import { useCallback, useEffect, useRef, useState } from "react";
import type { PathRef, ProjectDto, ProjectRole } from "../generated/protocol";
import { describeError } from "../lib/errors";
import { nexusCall } from "../lib/nexus";

export interface ProjectsState {
  readonly projects: readonly ProjectDto[];
  readonly loading: boolean;
  readonly error: string | null;
  readonly reload: () => Promise<void>;
  readonly create: (name: string) => Promise<ProjectDto>;
  readonly addFiles: (
    projectId: string,
    targets: readonly PathRef[],
    role?: ProjectRole,
  ) => Promise<ProjectDto>;
  readonly removeFiles: (projectId: string, targets: readonly PathRef[]) => Promise<ProjectDto>;
}

/** Loads the projects and changes them through `projects.*` (S5-11). */
export function useProjects(): ProjectsState {
  const [projects, setProjects] = useState<readonly ProjectDto[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const active = useRef(true);

  useEffect(() => {
    active.current = true;
    return () => {
      active.current = false;
    };
  }, []);

  const reload = useCallback(async () => {
    setLoading(true);
    try {
      const result = await nexusCall({ method: "projects.list", params: {} });
      if (active.current) {
        setProjects(result.projects);
        setError(null);
      }
    } catch (reason) {
      if (active.current) {
        setError(describeError(reason));
      }
    } finally {
      if (active.current) {
        setLoading(false);
      }
    }
  }, []);

  const replace = useCallback((project: ProjectDto) => {
    if (!active.current) {
      return;
    }
    setProjects((current) => {
      const index = current.findIndex((entry) => entry.project_id === project.project_id);
      if (index < 0) {
        return [...current, project];
      }
      return current.map((entry) => (entry.project_id === project.project_id ? project : entry));
    });
    setError(null);
  }, []);

  const create = useCallback(
    async (name: string): Promise<ProjectDto> => {
      const result = await nexusCall({ method: "projects.create", params: { name } });
      replace(result.project);
      return result.project;
    },
    [replace],
  );

  const addFiles = useCallback(
    async (
      projectId: string,
      targets: readonly PathRef[],
      role: ProjectRole = "member",
    ): Promise<ProjectDto> => {
      const result = await nexusCall({
        method: "projects.add_files",
        params: { project_id: projectId, targets: [...targets], role },
      });
      replace(result.project);
      return result.project;
    },
    [replace],
  );

  const removeFiles = useCallback(
    async (projectId: string, targets: readonly PathRef[]): Promise<ProjectDto> => {
      const result = await nexusCall({
        method: "projects.remove_files",
        params: { project_id: projectId, targets: [...targets] },
      });
      replace(result.project);
      return result.project;
    },
    [replace],
  );

  useEffect(() => {
    void reload();
  }, [reload]);

  return { projects, loading, error, reload, create, addFiles, removeFiles };
}
