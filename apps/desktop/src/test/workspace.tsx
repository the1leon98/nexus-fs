import type { ReactElement } from "react";
import { render } from "@testing-library/react";
import { DemoWorkspaceProvider } from "../app/demoWorkspace";

/** Renders a page inside the shared demo state, matching how the shell mounts it. */
export function renderWithWorkspace(ui: ReactElement) {
  return render(<DemoWorkspaceProvider>{ui}</DemoWorkspaceProvider>);
}
