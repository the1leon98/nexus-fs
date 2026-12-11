/**
 * Preview rules for user files (D-139, SECURITY.md 11).
 *
 * File content is only ever shown as plain text or as an image inside `<img>`. HTML, SVG and
 * Markdown stay source text; SVG is additionally allowed as an image through a `data:` URL.
 * No other display can execute content from a user file.
 */

/** Largest text part the details panel reads and shows. */
export const TEXT_PREVIEW_BYTES = 64 * 1024;
/** Largest raster image the details panel reads and shows. */
export const IMAGE_PREVIEW_BYTES = 8 * 1024 * 1024;
/** An SVG is markup, so it gets the stricter limit from D-139. */
export const SVG_PREVIEW_BYTES = 1024 * 1024;

/** Raster image extensions and their MIME type for a `data:` URL in `<img>`. */
const IMAGE_MIME: Readonly<Record<string, string>> = {
  png: "image/png",
  jpg: "image/jpeg",
  jpeg: "image/jpeg",
  gif: "image/gif",
  webp: "image/webp",
  bmp: "image/bmp",
  ico: "image/x-icon",
};

/**
 * Extensions that are read as text even when the content is valid UTF-8 binary.
 *
 * Unknown extensions are still probed with `encoding: auto`; the core answers `base64` for
 * binary files, and those get no preview.
 */
const TEXT_EXTENSIONS: ReadonlySet<string> = new Set([
  "txt",
  "md",
  "markdown",
  "log",
  "json",
  "jsonc",
  "js",
  "mjs",
  "cjs",
  "ts",
  "tsx",
  "jsx",
  "css",
  "scss",
  "html",
  "htm",
  "xml",
  "yml",
  "yaml",
  "toml",
  "ini",
  "cfg",
  "conf",
  "csv",
  "tsv",
  "py",
  "rb",
  "rs",
  "go",
  "java",
  "c",
  "h",
  "cpp",
  "hpp",
  "cs",
  "php",
  "sh",
  "ps1",
  "bat",
  "cmd",
  "sql",
]);

/**
 * Known container and binary formats. They get a type icon and a notice instead of a probe, so a
 * PDF or Office file never ends up in a text preview.
 */
const BINARY_EXTENSIONS: ReadonlySet<string> = new Set([
  "pdf",
  "doc",
  "docx",
  "xls",
  "xlsx",
  "ppt",
  "pptx",
  "odt",
  "ods",
  "odp",
  "pages",
  "numbers",
  "key",
  "zip",
  "rar",
  "7z",
  "gz",
  "tar",
  "mp3",
  "wav",
  "flac",
  "ogg",
  "mp4",
  "mkv",
  "mov",
  "avi",
  "webm",
  "exe",
  "dll",
  "msi",
  "sys",
  "bin",
  "iso",
  "ttf",
  "otf",
  "woff",
  "woff2",
]);

/** What the details panel asks the core for one selected file. */
export type PreviewPlan =
  | {
      readonly kind: "text";
      readonly encoding: "auto";
      readonly maxBytes: number;
      /** Whether the extension is unknown and the content may turn out to be binary. */
      readonly probe: boolean;
    }
  | {
      readonly kind: "image";
      readonly encoding: "base64";
      readonly maxBytes: number;
      readonly mime: string;
    }
  | { readonly kind: "too-large"; readonly limitBytes: number }
  | { readonly kind: "unsupported" };

/** Returns the extension without the dot, lowercased. */
export function extensionOf(name: string): string {
  const dot = name.lastIndexOf(".");
  return dot > 0 ? name.slice(dot + 1).toLowerCase() : "";
}

/** Maps a file name and its known size to the only allowed preview read. */
export function previewPlanFor(name: string, sizeBytes: number | null): PreviewPlan {
  const extension = extensionOf(name);

  if (extension === "svg") {
    if (sizeBytes !== null && sizeBytes > SVG_PREVIEW_BYTES) {
      return { kind: "too-large", limitBytes: SVG_PREVIEW_BYTES };
    }
    return {
      kind: "image",
      encoding: "base64",
      maxBytes: SVG_PREVIEW_BYTES,
      mime: "image/svg+xml",
    };
  }

  const mime = IMAGE_MIME[extension];
  if (mime !== undefined) {
    if (sizeBytes !== null && sizeBytes > IMAGE_PREVIEW_BYTES) {
      return { kind: "too-large", limitBytes: IMAGE_PREVIEW_BYTES };
    }
    return { kind: "image", encoding: "base64", maxBytes: IMAGE_PREVIEW_BYTES, mime };
  }

  if (TEXT_EXTENSIONS.has(extension)) {
    return { kind: "text", encoding: "auto", maxBytes: TEXT_PREVIEW_BYTES, probe: false };
  }

  if (BINARY_EXTENSIONS.has(extension)) {
    return { kind: "unsupported" };
  }

  // Unknown extension: read the first part and let the detected encoding decide.
  return { kind: "text", encoding: "auto", maxBytes: TEXT_PREVIEW_BYTES, probe: true };
}

/** Whether a `files.read` result is text that may be shown in a `<pre>`. */
export function isTextEncoding(encoding: string): boolean {
  return encoding === "utf8" || encoding === "utf16le" || encoding === "utf16be";
}

const BASE64_PATTERN = /^[A-Za-z0-9+/]*={0,2}$/;

/** Whether the value is strict Base64 (so it can be placed in a `data:` URL). */
export function isBase64(value: string): boolean {
  return (
    value.length > 0 &&
    value.length % 4 === 0 &&
    BASE64_PATTERN.test(value) &&
    !value.includes("data:")
  );
}

/**
 * Builds the only allowed image URL: `data:<image mime>;base64,<content>`.
 * Returns `null` instead of passing through anything that is not strict Base64.
 */
export function imageDataUrl(mime: string, content: string): string | null {
  if (!mime.startsWith("image/")) {
    return null;
  }
  if (!isBase64(content)) {
    return null;
  }
  return `data:${mime};base64,${content}`;
}
