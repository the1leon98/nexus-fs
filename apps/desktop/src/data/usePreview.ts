import { useEffect, useMemo, useState } from "react";
import { formatBytes } from "../lib/fileList";
import { imageDataUrl, isTextEncoding, previewPlanFor } from "../lib/preview";
import { nexusCall } from "../lib/nexus";

/** Wait this long without a selection change before the preview reads the file (D-139). */
export const PREVIEW_DELAY_MS = 150;

/** What the details panel shows for the selected file. */
export type PreviewState =
  | { readonly status: "idle" }
  | { readonly status: "loading" }
  | { readonly status: "text"; readonly text: string; readonly truncated: boolean }
  | { readonly status: "image"; readonly dataUrl: string }
  | { readonly status: "note"; readonly message: string };

const UNSUPPORTED_NOTE = "No preview for this file type.";
const LOAD_ERROR_NOTE = "This file could not be previewed.";

/**
 * Loads the preview of one file after the selection settled.
 *
 * Only `files.read` is used, with the size limits from D-139. Older answers are ignored through
 * the effect cleanup, so switching files quickly never shows the previous file's content.
 */
export function usePreview(
  rootId: string | null,
  relPath: string | null,
  name: string,
  sizeBytes: number | null,
): PreviewState {
  const [state, setState] = useState<PreviewState>({ status: "idle" });
  const plan = useMemo(() => previewPlanFor(name, sizeBytes), [name, sizeBytes]);

  useEffect(() => {
    if (rootId === null || relPath === null || relPath.length === 0) {
      setState({ status: "idle" });
      return;
    }

    if (plan.kind === "unsupported") {
      setState({ status: "note", message: UNSUPPORTED_NOTE });
      return;
    }
    if (plan.kind === "too-large") {
      setState({
        status: "note",
        message: `Too large to preview (limit ${formatBytes(plan.limitBytes)}).`,
      });
      return;
    }

    const imagePlan = plan.kind === "image" ? plan : null;
    const textPlan = plan.kind === "text" ? plan : null;
    let active = true;
    setState({ status: "loading" });

    const timer = setTimeout(() => {
      void nexusCall({
        method: "files.read",
        params: {
          target: { root_id: rootId, rel_path: relPath },
          offset: 0,
          max_bytes: plan.maxBytes,
          encoding: plan.encoding,
        },
      })
        .then((result) => {
          if (!active) {
            return;
          }

          if (imagePlan !== null) {
            if (result.total_size > imagePlan.maxBytes) {
              setState({
                status: "note",
                message: `Too large to preview (limit ${formatBytes(imagePlan.maxBytes)}).`,
              });
              return;
            }
            const dataUrl = imageDataUrl(imagePlan.mime, result.content);
            setState(
              dataUrl === null
                ? { status: "note", message: UNSUPPORTED_NOTE }
                : { status: "image", dataUrl },
            );
            return;
          }

          if (textPlan === null || !isTextEncoding(result.encoding)) {
            // A probed file turned out to be binary: it gets no preview.
            setState({ status: "note", message: UNSUPPORTED_NOTE });
            return;
          }

          setState({ status: "text", text: result.content, truncated: result.truncated });
        })
        .catch(() => {
          if (active) {
            setState({ status: "note", message: LOAD_ERROR_NOTE });
          }
        });
    }, PREVIEW_DELAY_MS);

    return () => {
      active = false;
      clearTimeout(timer);
    };
  }, [plan, relPath, rootId]);

  return state;
}
