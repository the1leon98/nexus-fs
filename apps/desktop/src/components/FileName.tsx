import type { FileKind } from "../demo/demoData";
import { fileTypeTextClass, splitFileName } from "../lib/fileList";

/** File name with the extension in the colour of its type (UI_SPEC.md 3.6). */
export function FileName({ name, kind }: { readonly name: string; readonly kind: FileKind }) {
  const { base, extension } = splitFileName(name);
  return (
    <>
      {base}
      <span className={fileTypeTextClass[kind]}>{extension}</span>
    </>
  );
}
