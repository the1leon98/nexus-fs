/** The parts of a file row that survive a rename outside NEXUS. */
export interface SelectionRow {
  /** Path below the root, the identifier used for selection in the Explorer. */
  readonly id: string;
  /** Stable file identity from the index, or `null` when the listing was read from disk. */
  readonly uid: string | null;
}

/**
 * Keeps the selection across a listing change when a selected entry was renamed outside NEXUS.
 *
 * A selected path that still exists stays selected. A path that disappeared is looked up by its
 * stable `uid`; if the same file now has another path, the new path is selected. Everything else
 * is dropped, so a real deletion never leaves a selection behind.
 */
export function keepSelection<T extends SelectionRow>(
  previous: readonly T[],
  current: readonly T[],
  selectedIds: readonly string[],
): readonly string[] {
  if (selectedIds.length === 0) {
    return selectedIds;
  }
  const previousById = new Map(previous.map((row) => [row.id, row]));
  const currentById = new Set(current.map((row) => row.id));
  const currentByUid = new Map(
    current
      .filter((row) => row.uid !== null)
      .map((row) => [row.uid as string, row]),
  );
  const next: string[] = [];
  for (const id of selectedIds) {
    if (currentById.has(id)) {
      next.push(id);
      continue;
    }
    const uid = previousById.get(id)?.uid ?? null;
    if (uid === null) {
      continue;
    }
    const moved = currentByUid.get(uid);
    if (moved !== undefined) {
      next.push(moved.id);
    }
  }
  return [...new Set(next)];
}

/** Whether two selections contain the same identifiers. */
export function sameSelection(
  left: readonly string[],
  right: readonly string[],
): boolean {
  return (
    left.length === right.length && left.every((id, index) => id === right[index])
  );
}
