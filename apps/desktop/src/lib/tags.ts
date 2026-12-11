import type { TagDto } from "../generated/protocol";
import type { FileTag } from "../demo/demoData";

/**
 * Converts a protocol tag into the display chip shape.
 *
 * The core stores a free `#rrggbb` colour; the chip shows it directly. The `color` key is only the
 * fallback for entries without a stored colour.
 */
export function tagToFileTag(tag: TagDto): FileTag {
  return {
    id: tag.tag_id,
    name: tag.name,
    color: "gray",
    hex: tag.color ?? null,
  };
}

/** Converts the tags of one listing entry. */
export function tagsToFileTags(tags: readonly TagDto[] | undefined): FileTag[] {
  return (tags ?? []).map(tagToFileTag);
}
