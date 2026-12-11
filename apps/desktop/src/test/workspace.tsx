import type { ReactElement } from "react";
import { render } from "@testing-library/react";
import { UiDataProvider } from "../app/uiData";
import { WorkspaceProvider } from "../app/workspace";

/** Renders a page inside the shared workspace state, matching how the shell mounts it. */
export function renderWithWorkspace(ui: ReactElement) {
  return render(
    <WorkspaceProvider>
      <UiDataProvider>{ui}</UiDataProvider>
    </WorkspaceProvider>,
  );
}

/** Renders the Explorer or Sidebar with the real workspace providers. */
export function renderWithNexusWorkspace(ui: ReactElement) {
  return renderWithWorkspace(ui);
}
