/**
 * Whether a keyboard event belongs to a text field.
 *
 * Every file shortcut of the Explorer ignores keys while a field owns the focus: Delete must not
 * recycle a file while the rename field or the search box is edited (task S5-10).
 */
export function isEditableTarget(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) {
    return false;
  }
  const tag = target.tagName;
  return (
    tag === "INPUT" ||
    tag === "TEXTAREA" ||
    tag === "SELECT" ||
    target.isContentEditable
  );
}

/** `true` for Ctrl or Cmd without Alt, used by the file shortcuts. */
export function isPlainControl(event: {
  readonly ctrlKey: boolean;
  readonly metaKey: boolean;
  readonly altKey: boolean;
}): boolean {
  return (event.ctrlKey || event.metaKey) && !event.altKey;
}

/** The last segment of a root-relative Windows path. */
export function baseName(relPath: string): string {
  const cut = relPath.lastIndexOf("\\");
  return cut < 0 ? relPath : relPath.slice(cut + 1);
}

/** Joins a folder and a name below a storage root. */
export function joinRelative(folder: string, name: string): string {
  return folder.length === 0 ? name : `${folder}\\${name}`;
}
