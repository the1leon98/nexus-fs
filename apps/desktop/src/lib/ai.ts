import type {
  AiContextFileRef,
  AiMissingKey,
  AiPrepareContextResult,
  AiProviderDto,
} from "../generated/protocol";
import { NexusCallError } from "./nexus";
import { describeError } from "./errors";
import { formatBytes } from "./fileList";

/** The locality badge text of a provider (UI_SPEC.md 4.4). */
export function localityLabel(provider: AiProviderDto): "Local" | "Cloud" {
  return provider.effective_locality === "local" ? "Local" : "Cloud";
}

/** One sentence that explains where a request goes. */
export function localityExplanation(provider: AiProviderDto): string {
  if (provider.effective_locality === "local") {
    return "Runs on this PC – nothing leaves the device";
  }
  return `Sent to ${provider.display_name} over an encrypted connection`;
}

/** Whether a URL points at this PC (D-146: only these stay local). */
export function isLoopbackBaseUrl(rawUrl: string): boolean {
  let url: URL;
  try {
    url = new URL(rawUrl.trim());
  } catch {
    return false;
  }
  if (url.protocol !== "http:" && url.protocol !== "https:") {
    return false;
  }
  const host = url.hostname.toLowerCase();
  return host === "localhost" || host === "127.0.0.1" || host === "[::1]" || host === "::1";
}

/** Effective locality of provider values before they are saved (D-146). */
export function effectiveLocalityOf(provider: {
  readonly base_url: string;
  readonly locality: "local" | "cloud";
}): "local" | "cloud" {
  return provider.locality === "local" && isLoopbackBaseUrl(provider.base_url)
    ? "local"
    : "cloud";
}

/** True when a provider is configured as local but its URL is not loopback. */
export function localUrlWarning(provider: {
  readonly base_url: string;
  readonly locality: "local" | "cloud";
}): string | null {
  if (provider.locality !== "local" || isLoopbackBaseUrl(provider.base_url)) {
    return null;
  }
  return "This URL is not a loopback address. NEXUS treats this provider as cloud: file contents would leave this PC.";
}

/** Human label of a skipped file reason (API.md 4). */
export function skipReasonLabel(reason: "SENSITIVE_FILE" | "BINARY_CONTENT"): string {
  return reason === "SENSITIVE_FILE" ? "Protected file" : "Not UTF-8 text";
}

/** Keys the human must change in settings before a cloud transfer may start. */
export function blockingMissingKeys(keys: readonly AiMissingKey[]): AiMissingKey[] {
  return keys.filter(
    (key) => key === "provider_allow_file_content" || key === "root_ai_cloud_allowed",
  );
}

/** Plain sentence for a key that still blocks sending. */
export function missingKeyText(
  key: AiMissingKey,
  providerName: string,
): string {
  switch (key) {
    case "provider_allow_file_content":
      return `File contents are not allowed for ${providerName}. Turn on "Allow file contents" in Settings → AI providers.`;
    case "root_ai_cloud_allowed":
      return "Cloud AI may not read contents of a storage area yet. Turn on \"Cloud AI may read contents\" in Settings → Storage areas.";
    case "user_confirmation":
      return "You will confirm before any file content leaves this PC.";
  }
}

/** The line above the input field (UI_SPEC.md 4.4). */
export function contextNotice(preview: AiPrepareContextResult): string {
  const provider = preview.provider.display_name;
  const locality = preview.effective_locality === "local" ? "Local" : "Cloud";
  if (preview.files.length === 0) {
    return preview.skipped.length > 0
      ? `No file contents will be sent to ${provider} (${locality}).`
      : `No files selected. Only your message will be sent to ${provider} (${locality}).`;
  }
  const count = preview.files.length;
  return `${count} ${count === 1 ? "file" : "files"} · ${formatBytes(preview.total_bytes)} will be sent to ${provider} (${locality}). Nothing else leaves this PC.`;
}

/** File name of a root-relative path for compact lists. */
export function fileNameOf(path: string): string {
  const parts = path.split(/[\\/]/).filter(Boolean);
  return parts[parts.length - 1] ?? path;
}

/** Dedupe key for a context file. */
export function contextFileKey(file: AiContextFileRef): string {
  return `${file.root_id}|${file.path}`;
}

let requestCounter = 0;

/** Client-chosen id for `ai.chat` and its events. */
export function nextAiRequestId(): string {
  requestCounter += 1;
  return `ai-${Date.now().toString(36)}-${requestCounter}`;
}

/** Readable error for AI provider and chat calls. */
export function describeAiError(error: unknown): string {
  if (error instanceof NexusCallError) {
    switch (error.code) {
      case "CLOUD_TRANSFER_DENIED": {
        const missing = error.details?.["missing_keys"];
        if (Array.isArray(missing) && missing.length > 0) {
          return `Nothing was sent: ${missing
            .map((key) => missingKeyText(key as AiMissingKey, "this provider"))
            .join(" ")}`;
        }
        return "Nothing was sent: the cloud transfer is not allowed.";
      }
      case "CONFLICT":
        if (error.details?.["reason"] === "context_changed") {
          return "A selected file changed since the preview. Review the new preview and send again.";
        }
        if (error.details?.["reason"] === "chat_in_progress") {
          return "A request is already running. Wait for it or stop it first.";
        }
        return describeError(error);
      case "NOT_FOUND":
        if (typeof error.message === "string" && error.message.toLowerCase().includes("context")) {
          return "The context expired. Review the new preview and send again.";
        }
        return describeError(error);
      case "TOO_LARGE":
        return "The selected files are too large for one AI request.";
      case "PERMISSION_DENIED":
        if (error.details?.["reason"] === "provider_auth") {
          return "The provider rejected the stored key. Check the key in Settings → AI providers.";
        }
        return describeError(error);
      case "PROVIDER_ERROR":
        if (error.details?.["reason"] === "timeout") {
          return "The provider did not answer in time.";
        }
        return describeError(error);
      default:
        break;
    }
  }
  return describeError(error);
}

/** Summary lines of a confirmation dialog before cloud file contents leave the PC. */
export function confirmationFileLines(preview: AiPrepareContextResult): string[] {
  return preview.files.map(
    (file) => `${fileNameOf(file.path)} · ${formatBytes(file.bytes)}`,
  );
}
