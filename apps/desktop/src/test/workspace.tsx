import type { ReactElement } from "react";
import { render } from "@testing-library/react";
import { DemoWorkspaceProvider } from "../app/demoWorkspace";
import { UiDataProvider } from "../app/uiData";
import { WorkspaceProvider } from "../app/workspace";

/** Renders a page inside the shared demo state, matching how the shell mounts it. */
export function renderWithWorkspace(ui: ReactElement) {
  return render(
    <DemoWorkspaceProvider>
      <WorkspaceProvider>
        <UiDataProvider>{ui}</UiDataProvider>
      </WorkspaceProvider>
    </DemoWorkspaceProvider>,
  );
}

/** Renders the Explorer or Sidebar with the real workspace providers. */
export function renderWithNexusWorkspace(ui: ReactElement) {
  return renderWithWorkspace(ui);
}
