import type { ReactElement } from "react";
import { render } from "@testing-library/react";
import { UiDataProvider } from "../app/uiData";
import { WorkspaceProvider } from "../app/workspace";
import { OperationsProvider } from "../data/useOperations";

/** Renders a page inside the shared workspace state, matching how the shell mounts it. */
export function renderWithWorkspace(ui: ReactElement) {
  return render(
    <WorkspaceProvider>
      <UiDataProvider>
        <OperationsProvider>{ui}</OperationsProvider>
      </UiDataProvider>
    </WorkspaceProvider>,
  );
}

/** Renders the Explorer or Sidebar with the real workspace providers. */
export function renderWithNexusWorkspace(ui: ReactElement) {
  return renderWithWorkspace(ui);
}
