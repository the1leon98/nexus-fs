/**
 * Characters without a shape of their own that can change how a text reads: direction marks and
 * overrides, zero-width space and joiner marks. U+202E for example shows `report<U+202E>txt.bat`
 * as `reporttab.txt` (BUG-016). The joiners U+200C and U+200D stay, words and emoji need them.
 */
const HIDDEN = /[\u061C\u200B\u200E\u200F\u202A-\u202E\u2060-\u2069\uFEFF]/g;

/** Replaces hidden characters with a readable mark such as `[U+202E]`. For display only. */
export function showHidden(text: string): string {
  return text.replace(
    HIDDEN,
    (character) =>
      `[U+${character.charCodeAt(0).toString(16).toUpperCase().padStart(4, "0")}]`,
  );
}
