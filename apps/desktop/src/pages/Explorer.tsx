import { demoFolder } from "../demo/demoData";
import { PagePlaceholder } from "./PagePlaceholder";

/** Explorer shell with the demo folder header; list and grid views arrive in a later sprint. */
export function ExplorerPage() {
  return (
    <PagePlaceholder
      title={demoFolder.name}
      subtitle={demoFolder.meta}
      note="Folders and files appear here once the file engine is connected."
    />
  );
}
