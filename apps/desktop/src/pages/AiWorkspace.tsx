import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import type { FormEvent, KeyboardEvent } from "react";
import { ArrowUp, Cloud, Cpu, Plus, Sparkle, Square, X } from "lucide-react";
import type {
  AiChatMessageDto,
  AiContextFileRef,
  AiPrepareContextResult,
  AiProviderDto,
} from "../generated/protocol";
import { useWorkspace } from "../app/workspace";
import { FileIcon } from "../components/FileIcon";
import { FileName } from "../components/FileName";
import { FilePickerDialog } from "../components/FilePickerDialog";
import { fileTypeInfo } from "../lib/fileRows";
import { Dialog, dialogPrimaryClass, dialogSecondaryClass } from "../components/Dialog";
import { NexusCallError, nexusCall } from "../lib/nexus";
import { listenNexusEvents } from "../lib/events";
import { formatBytes } from "../lib/fileList";
import {
  blockingMissingKeys,
  confirmationFileLines,
  contextFileKey,
  contextNotice,
  describeAiError,
  fileNameOf,
  localityExplanation,
  localityLabel,
  missingKeyText,
  nextAiRequestId,
  skipReasonLabel,
} from "../lib/ai";
import type { SettingsSection } from "./Settings";

interface AiWorkspacePageProps {
  readonly onOpenSettings?: (section: SettingsSection) => void;
}

interface ChatMessage {
  readonly id: string;
  readonly role: "user" | "assistant";
  readonly content: string;
  readonly providerLabel?: string;
  readonly status?: "streaming" | "done" | "cancelled" | "error";
  readonly errorText?: string;
}

interface ActiveRequest {
  readonly requestId: string;
  readonly assistantId: string;
}

interface ConfirmationState {
  readonly preview: AiPrepareContextResult;
  readonly text: string;
  readonly history: readonly AiChatMessageDto[];
}

function historyOf(messages: readonly ChatMessage[]): AiChatMessageDto[] {
  const entries: AiChatMessageDto[] = [];
  for (const message of messages) {
    if (
      message.role === "assistant" &&
      (message.status === "error" || message.status === "cancelled")
    ) {
      continue;
    }
    if (message.content.length === 0) {
      continue;
    }
    entries.push({ role: message.role, content: message.content });
  }
  return entries;
}

/** AI Workspace with provider choice, context preview and confirmation (UI_SPEC.md 4.4, S7-04). */
export function AiWorkspacePage({ onOpenSettings }: AiWorkspacePageProps) {
  const workspace = useWorkspace();
  const contextFiles = workspace.aiContextFiles;

  const [providers, setProviders] = useState<readonly AiProviderDto[]>([]);
  const [providersLoading, setProvidersLoading] = useState(true);
  const [providersError, setProvidersError] = useState<string | null>(null);
  const [selectedProviderId, setSelectedProviderId] = useState<string | null>(null);

  const [preview, setPreview] = useState<AiPrepareContextResult | null>(null);
  const [previewLoading, setPreviewLoading] = useState(false);
  const [previewError, setPreviewError] = useState<string | null>(null);
  const [previewNonce, setPreviewNonce] = useState(0);

  const [pickerOpen, setPickerOpen] = useState(false);
  const [input, setInput] = useState("");
  const [messages, setMessages] = useState<readonly ChatMessage[]>([]);
  const [sending, setSending] = useState(false);
  const [activeRequestId, setActiveRequestId] = useState<string | null>(null);
  const [sendError, setSendError] = useState<string | null>(null);
  const [confirm, setConfirm] = useState<ConfirmationState | null>(null);
  const activeRequestRef = useRef<ActiveRequest | null>(null);

  useEffect(() => {
    let active = true;
    void nexusCall({ method: "ai.providers.list", params: {} })
      .then((result) => {
        if (!active) {
          return;
        }
        setProviders(result.providers);
        setProvidersError(null);
      })
      .catch((reason: unknown) => {
        if (active) {
          setProvidersError(describeAiError(reason));
        }
      })
      .finally(() => {
        if (active) {
          setProvidersLoading(false);
        }
      });
    return () => {
      active = false;
    };
  }, []);

  const selectedProvider = useMemo(
    () =>
      providers.find((provider) => provider.provider_id === selectedProviderId) ??
      providers.find((provider) => provider.enabled) ??
      providers[0] ??
      null,
    [providers, selectedProviderId],
  );

  // The preview follows provider and context changes; stale answers are ignored.
  useEffect(() => {
    if (selectedProvider === null || contextFiles.length === 0) {
      setPreview(null);
      setPreviewError(null);
      setPreviewLoading(false);
      return;
    }
    let active = true;
    setPreviewLoading(true);
    void nexusCall({
      method: "ai.prepare_context",
      params: {
        provider_id: selectedProvider.provider_id,
        files: [...contextFiles],
      },
    })
      .then((result) => {
        if (!active) {
          return;
        }
        setPreview(result);
        setPreviewError(null);
      })
      .catch((reason: unknown) => {
        if (active) {
          setPreview(null);
          setPreviewError(describeAiError(reason));
        }
      })
      .finally(() => {
        if (active) {
          setPreviewLoading(false);
        }
      });
    return () => {
      active = false;
    };
  }, [contextFiles, previewNonce, selectedProvider]);

  // Streaming events of the running chat request.
  useEffect(() => {
    let active = true;
    let unlisten: (() => void) | undefined;
    const finish = () => {
      activeRequestRef.current = null;
      setActiveRequestId(null);
      setPreviewNonce((value) => value + 1);
    };
    void listenNexusEvents((event) => {
      if (!active) {
        return;
      }
      const running = activeRequestRef.current;
      if (running === null) {
        return;
      }
      if (event.event === "ai.chunk") {
        if (event.request_id !== running.requestId) {
          return;
        }
        setMessages((current) =>
          current.map((message) =>
            message.id === running.assistantId
              ? { ...message, content: message.content + event.delta }
              : message,
          ),
        );
        return;
      }
      if (event.event === "ai.done") {
        if (event.request_id !== running.requestId) {
          return;
        }
        setMessages((current) =>
          current.map((message) =>
            message.id === running.assistantId
              ? { ...message, status: "done" }
              : message,
          ),
        );
        finish();
        return;
      }
      if (event.event === "ai.error") {
        if (event.request_id !== running.requestId) {
          return;
        }
        const cancelled = event.code === "CANCELLED";
        setMessages((current) =>
          current.map((message) =>
            message.id === running.assistantId
              ? {
                  ...message,
                  status: cancelled ? "cancelled" : "error",
                  errorText: cancelled ? undefined : event.message,
                }
              : message,
          ),
        );
        if (!cancelled) {
          setSendError(event.message);
        }
        finish();
      }
    })
      .then((stop) => {
        if (active) {
          unlisten = stop;
        } else {
          stop();
        }
      })
      .catch(() => {
        // Without the event channel a started request cannot stream; the error surfaces on send.
      });
    return () => {
      active = false;
      unlisten?.();
    };
  }, []);

  const startChat = useCallback(
    async (
      bundle: AiPrepareContextResult | null,
      text: string,
      history: readonly AiChatMessageDto[],
      confirmed: boolean,
    ) => {
      if (selectedProvider === null) {
        return;
      }
      const requestId = nextAiRequestId();
      const now = Date.now().toString(36);
      const userId = `user-${now}-${requestId}`;
      const assistantId = `assistant-${now}-${requestId}`;
      const providerLabel = `${selectedProvider.display_name} · ${localityLabel(selectedProvider)}`;
      activeRequestRef.current = { requestId, assistantId };
      setActiveRequestId(requestId);
      setSending(true);
      setSendError(null);
      setMessages((current) => [
        ...current,
        { id: userId, role: "user", content: text },
        {
          id: assistantId,
          role: "assistant",
          content: "",
          providerLabel,
          status: "streaming",
        },
      ]);
      setInput("");
      const params: {
        request_id: string;
        provider_id: string;
        model: string;
        messages: AiChatMessageDto[];
        context_id?: string;
        confirmed?: boolean;
      } = {
        request_id: requestId,
        provider_id: selectedProvider.provider_id,
        model: selectedProvider.default_model,
        messages: [...history, { role: "user", content: text }],
      };
      if (bundle !== null) {
        params.context_id = bundle.context_id;
        params.confirmed = confirmed;
      }
      try {
        await nexusCall({ method: "ai.chat", params });
        setSending(false);
      } catch (reason) {
        activeRequestRef.current = null;
        setActiveRequestId(null);
        setSending(false);
        if (reason instanceof NexusCallError && reason.code === "CANCELLED") {
          setMessages((current) =>
            current.map((message) =>
              message.id === assistantId
                ? {
                    ...message,
                    status: "cancelled",
                    errorText: undefined,
                  }
                : message,
            ),
          );
          return;
        }
        setMessages((current) =>
          current.filter(
            (message) => message.id !== userId && message.id !== assistantId,
          ),
        );
        setInput(text);
        setSendError(describeAiError(reason));
      }
    },
    [selectedProvider],
  );

  const blockingKeys =
    preview !== null && preview.files.length > 0
      ? blockingMissingKeys(preview.missing_keys)
      : [];
  const hasBlockingKey = blockingKeys.length > 0;
  const contextReady =
    contextFiles.length === 0 ||
    (preview !== null && !previewLoading && previewError === null);
  const busy = sending || activeRequestId !== null;

  async function send() {
    const text = input.trim();
    if (text.length === 0 || selectedProvider === null || busy || hasBlockingKey) {
      return;
    }
    if (contextFiles.length > 0 && !contextReady) {
      return;
    }
    const history = historyOf(messages);
    if (contextFiles.length === 0) {
      await startChat(null, text, history, false);
      return;
    }
    setSending(true);
    setSendError(null);
    let fresh: AiPrepareContextResult;
    try {
      fresh = await nexusCall({
        method: "ai.prepare_context",
        params: {
          provider_id: selectedProvider.provider_id,
          files: [...contextFiles],
        },
      });
    } catch (reason) {
      setSending(false);
      setSendError(describeAiError(reason));
      return;
    }
    setPreview(fresh);
    setPreviewError(null);
    if (fresh.files.length > 0 && blockingMissingKeys(fresh.missing_keys).length > 0) {
      setSending(false);
      setSendError(
        blockingMissingKeys(fresh.missing_keys)
          .map((key) => missingKeyText(key, selectedProvider.display_name))
          .join(" "),
      );
      return;
    }
    if (fresh.files.length === 0) {
      setSending(false);
      await startChat(null, text, history, false);
      return;
    }
    if (fresh.leaves_device) {
      setSending(false);
      setConfirm({ preview: fresh, text, history });
      return;
    }
    await startChat(fresh, text, history, false);
  }

  function onSubmit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    void send();
  }

  function onKeyDown(event: KeyboardEvent<HTMLTextAreaElement>) {
    if (event.key === "Enter" && !event.shiftKey) {
      event.preventDefault();
      void send();
    }
  }

  async function stop() {
    const requestId = activeRequestId;
    if (requestId === null) {
      return;
    }
    try {
      await nexusCall({ method: "ai.cancel", params: { request_id: requestId } });
    } catch (reason) {
      setSendError(describeAiError(reason));
    }
  }

  const notice =
    contextFiles.length === 0
      ? selectedProvider === null
        ? "No AI provider configured yet."
        : `Only your message will be sent to ${selectedProvider.display_name} (${localityLabel(selectedProvider)}). No files are selected.`
      : preview !== null
        ? contextNotice(preview)
        : previewLoading
          ? "Checking what would be sent…"
          : "Choose a provider to preview what would be sent.";

  return (
    <div className="flex min-h-0 flex-1">
      <h1 className="sr-only">AI Workspace</h1>
      <div className="flex min-h-0 min-w-0 flex-1 flex-col">
        <div
          role="log"
          aria-label="Conversation"
          className="flex min-h-0 flex-1 flex-col gap-[22px] overflow-y-auto px-10 pb-5 pt-7 [&>*]:mx-auto [&>*]:w-full [&>*]:max-w-[720px]"
        >
          {messages.length === 0 ? (
            <div className="flex flex-1 flex-col items-center justify-center gap-2 px-6 text-center">
              <span className="flex h-10 w-10 items-center justify-center rounded-full border border-border-strong bg-surface-card text-text-faint">
                <Sparkle size={18} strokeWidth={1.75} aria-hidden="true" />
              </span>
              <p className="m-0 text-lg font-semibold text-text-secondary">
                Talk to a local or cloud model
              </p>
              <p className="m-0 max-w-md text-base text-text-faint">
                Pick a provider and add the files you want to ask about. You will
                see exactly what would leave this PC before you send.
              </p>
            </div>
          ) : (
            messages.map((message) =>
              message.role === "user" ? (
                <div
                  key={message.id}
                  className="flex justify-end"
                >
                  <p className="m-0 max-w-[78%] whitespace-pre-wrap break-words rounded-[14px] rounded-br-[4px] border border-border-strong bg-surface-hover-strong px-3.5 py-3 text-[13.5px] leading-[1.55] text-text-primary">
                    {message.content}
                  </p>
                </div>
              ) : (
                <div key={message.id} className="flex items-start gap-3">
                  <span className="flex h-7 w-7 flex-none items-center justify-center rounded-lg border border-border-strong bg-surface-badge text-text-secondary">
                    <Sparkle size={14} strokeWidth={1.75} aria-hidden="true" />
                  </span>
                  <div className="flex min-w-0 flex-1 flex-col gap-1">
                    {message.providerLabel !== undefined ? (
                      <span className="text-sm text-text-placeholder">
                        {message.providerLabel}
                      </span>
                    ) : null}
                    <div>
                      {message.status === "streaming" && message.content.length === 0 ? (
                        <p className="m-0 text-base text-text-faint">Thinking…</p>
                      ) : (
                        <p className="m-0 whitespace-pre-wrap break-words text-[13.5px] leading-[1.6] text-text-secondary">
                          {message.content}
                        </p>
                      )}
                      {message.status === "error" ? (
                        <p role="alert" className="mb-0 mt-2 text-sm text-text-danger">
                          {message.errorText ?? "The request failed."}
                        </p>
                      ) : null}
                      {message.status === "cancelled" ? (
                        <p className="mb-0 mt-2 text-sm text-text-faint">
                          Stopped by you.
                        </p>
                      ) : null}
                    </div>
                  </div>
                </div>
              ),
            )
          )}
        </div>

        <form onSubmit={onSubmit} className="mx-auto w-full max-w-[800px] flex-none px-10 pb-5">
          {sendError !== null ? (
            <p
              role="alert"
              className="mb-2 rounded-lg border border-accent-tint-border bg-accent-tint px-3 py-2 text-sm text-text-danger"
            >
              {sendError}
            </p>
          ) : null}
          <div className="overflow-hidden rounded-xl border border-border-strong bg-surface-inset focus-within:border-text-placeholder">
            <div className="flex items-center gap-2 border-b border-border-strong bg-surface-header px-3 py-[9px] text-md text-text-tertiary">
              {selectedProvider?.effective_locality === "cloud" ? (
                <Cloud size={15} strokeWidth={1.75} aria-hidden="true" className="flex-none" />
              ) : (
                <Cpu size={15} strokeWidth={1.75} aria-hidden="true" className="flex-none" />
              )}
              <span className={preview === null ? "" : "font-medium text-text-primary"}>{notice}</span>
            </div>
            <textarea
              aria-label="Message"
              rows={2}
              value={input}
              onChange={(event) => setInput(event.target.value)}
              onKeyDown={onKeyDown}
              placeholder="Ask about the selected files…"
              className="w-full resize-none border-0 bg-transparent px-3.5 pb-0 pt-3 text-[13.5px] leading-normal text-text-primary outline-none placeholder:text-text-placeholder"
            />
            <div className="flex items-center gap-2 pb-2.5 pl-3.5 pr-3 pt-1.5">
              <span className="flex-1 text-sm text-text-placeholder">
                Enter to send · Shift Enter for new line
              </span>
              {activeRequestId !== null ? (
                <button
                  type="button"
                  onClick={() => void stop()}
                  className="flex h-8 items-center gap-1.5 rounded-lg border border-border-strong bg-surface-input px-3 text-base text-text-secondary hover:bg-surface-hover-strong hover:text-text-primary"
                >
                  <Square size={11} strokeWidth={2} aria-hidden="true" />
                  Stop
                </button>
              ) : null}
              <button
                type="submit"
                disabled={
                  busy ||
                  selectedProvider === null ||
                  input.trim().length === 0 ||
                  hasBlockingKey ||
                  (contextFiles.length > 0 && !contextReady)
                }
                className="flex h-8 items-center gap-1.5 rounded-lg border border-accent-button bg-accent-button px-3 text-base font-semibold text-text-strong hover:brightness-110 disabled:cursor-not-allowed disabled:opacity-50"
              >
                Send
                <ArrowUp size={14} strokeWidth={2} aria-hidden="true" />
              </button>
            </div>
          </div>
        </form>
      </div>

      <aside
        aria-label="AI settings"
        className="flex w-[320px] flex-none flex-col gap-5 overflow-y-auto border-l border-border-subtle bg-surface-panel px-[18px] py-5"
      >
        <section aria-label="Model">
          <h2 className="m-0 text-body font-semibold text-text-primary">Model</h2>
          {providersLoading ? (
            <p className="mb-0 mt-2 text-base text-text-placeholder">
              Loading providers…
            </p>
          ) : providersError !== null ? (
            <p role="alert" className="mb-0 mt-2 text-sm text-text-danger">
              {providersError}
            </p>
          ) : providers.length === 0 ? (
            <div className="mt-2 flex flex-col items-start gap-2">
              <p className="m-0 text-base text-text-faint">
                No AI provider configured yet.
              </p>
              {onOpenSettings !== undefined ? (
                <button
                  type="button"
                  onClick={() => onOpenSettings("providers")}
                  className={dialogSecondaryClass}
                >
                  Open AI providers
                </button>
              ) : null}
            </div>
          ) : (
            <div className="mt-3 flex flex-col gap-2">
              {providers.map((provider) => {
                const active = provider.provider_id === selectedProvider?.provider_id;
                return (
                  <button
                    key={provider.provider_id}
                    type="button"
                    aria-pressed={active}
                    disabled={!provider.enabled}
                    onClick={() => {
                      setSelectedProviderId(provider.provider_id);
                      setSendError(null);
                    }}
                    className={`flex flex-col gap-1 rounded-xl border p-3 text-left ${
                      active
                        ? "border-border-card-selected bg-surface-menu-hover"
                        : "border-border-default bg-surface-card hover:border-border-selected"
                    } disabled:cursor-not-allowed disabled:opacity-50`}
                  >
                    <span className="flex items-center gap-1.5">
                      <span
                        aria-hidden="true"
                        className={`mr-1 flex h-4 w-4 flex-none items-center justify-center rounded-full border-[1.5px] ${
                          active
                            ? "border-accent-default"
                            : "border-border-checkbox"
                        }`}
                      >
                        {active ? (
                          <span className="h-1.5 w-1.5 rounded-full bg-accent-default" />
                        ) : null}
                      </span>
                      <span className="min-w-0 truncate text-body font-semibold text-text-primary">
                        {provider.display_name}
                      </span>
                      <span className="flex h-[18px] flex-none items-center rounded-xs bg-surface-row-selected px-1.5 text-2xs text-text-tertiary">
                        {localityLabel(provider)}
                      </span>
                    </span>
                    <span className="pl-7 text-sm text-text-faint">
                      {localityExplanation(provider)}
                    </span>
                  </button>
                );
              })}
            </div>
          )}
          {selectedProvider !== null &&
          selectedProvider.effective_locality === "cloud" ? (
            <p
              role="note"
              className="mb-0 mt-3 rounded-lg border border-border-default bg-surface-input px-2.5 py-2 text-sm text-status-warning"
            >
              <strong>Experimental:</strong> cloud providers are experimental in this version.
            </p>
          ) : null}
        </section>

        <section aria-label="Context">
          <div className="flex items-center gap-2">
            <h2 className="m-0 flex-1 text-body font-semibold text-text-primary">
              Context
              <span className="ml-1 font-medium text-text-placeholder">
                {contextFiles.length}
              </span>
            </h2>
            <button
              type="button"
              onClick={() => setPickerOpen(true)}
              className="flex h-7 items-center gap-1 text-md text-text-muted hover:text-text-primary"
            >
              <Plus size={13} strokeWidth={2} aria-hidden="true" />
              Add files
            </button>
          </div>
          {contextFiles.length === 0 ? (
            <p className="mb-0 mt-2 text-sm text-text-faint">
              No files in the context yet.
            </p>
          ) : (
            <ul className="m-0 mt-2 flex list-none flex-col gap-1.5 p-0">
              {contextFiles.map((file) => {
                const key = contextFileKey(file);
                const detail = preview?.files.find(
                  (entry) =>
                    entry.root_id === file.root_id && entry.path === file.path,
                );
                const skipped = preview?.skipped.find(
                  (entry) =>
                    entry.root_id === file.root_id && entry.path === file.path,
                );
                return (
                  <li
                    key={key}
                    className="flex h-10 items-center gap-2.5 rounded-lg border border-border-default bg-surface-inset pl-2.5 pr-1.5"
                  >
                    <FileIcon icon={fileTypeInfo(fileNameOf(file.path)).icon} size={22} />
                    <span
                      className="min-w-0 flex-1 truncate text-base text-text-primary"
                      title={fileNameOf(file.path)}
                    >
                      <FileName
                        name={fileNameOf(file.path)}
                        kind={fileTypeInfo(fileNameOf(file.path)).kind}
                      />
                    </span>
                    <span className="flex-none text-sm text-text-faint">
                      {detail !== undefined
                        ? formatBytes(detail.bytes)
                        : skipped !== undefined
                          ? skipReasonLabel(skipped.reason)
                          : "—"}
                    </span>
                    <button
                      type="button"
                      aria-label={`Remove ${fileNameOf(file.path)}`}
                      onClick={() => workspace.removeAiContextFile(file)}
                      className="flex h-6 w-6 flex-none items-center justify-center rounded-md text-text-faint hover:bg-surface-hover-strong hover:text-text-primary"
                    >
                      <X size={13} strokeWidth={1.75} aria-hidden="true" />
                    </button>
                  </li>
                );
              })}
            </ul>
          )}
        </section>

        <section
          aria-label="Before you send"
          className="rounded-xl border border-border-chip bg-surface-input p-3.5"
        >
          <h2 className="m-0 text-md font-normal text-text-muted">
            Before you send
          </h2>
          {contextFiles.length === 0 ? (
            <p className="mb-0 mt-2 text-sm text-text-faint">
              Only your message is sent. Add files to inspect what would leave
              this PC.
            </p>
          ) : previewLoading ? (
            <p className="mb-0 mt-2 text-sm text-text-faint">
              Checking what would be sent…
            </p>
          ) : previewError !== null ? (
            <p role="alert" className="mb-0 mt-2 text-sm text-text-danger">
              {previewError}
            </p>
          ) : preview !== null ? (
            <div className="mt-2.5 flex flex-col gap-2.5 text-sm">
              <dl className="m-0 flex flex-col gap-2 text-base">
                <div className="flex items-center gap-2">
                  <dt className="flex-1 text-text-faint">Files</dt>
                  <dd className="m-0 text-text-secondary">{preview.files.length}</dd>
                </div>
                <div className="flex items-center gap-2">
                  <dt className="flex-1 text-text-faint">Size</dt>
                  <dd className="m-0 text-text-secondary">
                    {formatBytes(preview.total_bytes)}
                  </dd>
                </div>
                <div className="flex items-center gap-2">
                  <dt className="flex-1 text-text-faint">Provider</dt>
                  <dd className="m-0 text-right text-text-secondary">
                    {preview.provider.display_name} ·{" "}
                    {localityLabel(preview.provider)}
                  </dd>
                </div>
                <div className="flex items-center gap-2">
                  <dt className="flex-1 text-text-faint">Leaves this PC</dt>
                  <dd
                    className={`m-0 text-right font-semibold ${
                      preview.leaves_device
                        ? "text-text-primary"
                        : "text-status-success"
                    }`}
                  >
                    {preview.leaves_device
                      ? formatBytes(preview.total_bytes)
                      : "No"}
                  </dd>
                </div>
              </dl>
              {preview.files.length > 0 ? (
                <ul
                  aria-label="Files in context"
                  className="m-0 flex list-none flex-col gap-1 border-t border-border-subtle pt-2 p-0"
                >
                  {preview.files.map((file) => (
                    <li
                      key={`${file.root_id}|${file.path}`}
                      className="flex items-center gap-2"
                    >
                      <span className="min-w-0 flex-1 truncate text-text-secondary">
                        {fileNameOf(file.path)}
                      </span>
                      <span className="flex-none text-xs text-text-faint">
                        {formatBytes(file.bytes)}
                      </span>
                    </li>
                  ))}
                </ul>
              ) : null}
              {preview.skipped.length > 0 ? (
                <div className="border-t border-border-subtle pt-2">
                  <span className="block text-sm text-text-faint">
                    Skipped
                  </span>
                  <ul
                    aria-label="Skipped files"
                    className="m-0 mt-1 flex list-none flex-col gap-1 p-0"
                  >
                    {preview.skipped.map((file) => (
                      <li
                        key={`${file.root_id}|${file.path}`}
                        className="flex items-center gap-2"
                      >
                        <span className="min-w-0 flex-1 truncate text-text-secondary">
                          {fileNameOf(file.path)}
                        </span>
                        <span className="flex-none text-xs text-text-faint">
                          {skipReasonLabel(file.reason)}
                        </span>
                      </li>
                    ))}
                  </ul>
                </div>
              ) : null}
              {hasBlockingKey ? (
                <div
                  role="alert"
                  className="flex flex-col gap-2 rounded-lg border border-accent-tint-border bg-accent-tint p-2 text-text-secondary"
                >
                  {blockingKeys.map((key) => (
                    <p key={key} className="m-0 text-xs">
                      {missingKeyText(
                        key,
                        preview.provider.display_name,
                      )}
                    </p>
                  ))}
                  <div className="flex flex-wrap gap-2">
                    {blockingKeys.includes("provider_allow_file_content") &&
                    onOpenSettings !== undefined ? (
                      <button
                        type="button"
                        onClick={() => onOpenSettings("providers")}
                        className={dialogSecondaryClass}
                      >
                        Open AI providers
                      </button>
                    ) : null}
                    {blockingKeys.includes("root_ai_cloud_allowed") &&
                    onOpenSettings !== undefined ? (
                      <button
                        type="button"
                        onClick={() => onOpenSettings("storage")}
                        className={dialogSecondaryClass}
                      >
                        Open Storage areas
                      </button>
                    ) : null}
                  </div>
                </div>
              ) : null}
              {preview.missing_keys.includes("user_confirmation") ? (
                <p className="m-0 text-xs text-text-faint">
                  You will confirm before anything leaves this PC.
                </p>
              ) : null}
            </div>
          ) : (
            <p className="mb-0 mt-2 text-sm text-text-faint">
              Choose a provider to preview.
            </p>
          )}
        </section>
      </aside>

      {pickerOpen ? (
        <FilePickerDialog
          roots={workspace.roots}
          existing={contextFiles}
          onAdd={(files: readonly AiContextFileRef[]) =>
            workspace.addAiContextFiles(files)
          }
          onClose={() => setPickerOpen(false)}
        />
      ) : null}

      {confirm !== null ? (
        <Dialog
          wide
          title="Send file contents to the cloud?"
          description={`${confirm.preview.files.length} ${
            confirm.preview.files.length === 1 ? "file" : "files"
          } · ${formatBytes(confirm.preview.total_bytes)} will be sent to ${confirm.preview.provider.display_name} (Cloud).`}
          onClose={() => setConfirm(null)}
          footer={
            <>
              <button
                type="button"
                onClick={() => setConfirm(null)}
                className={dialogSecondaryClass}
              >
                Cancel
              </button>
              <button
                type="button"
                autoFocus
                onClick={() => {
                  const pending = confirm;
                  setConfirm(null);
                  void startChat(
                    pending.preview,
                    pending.text,
                    pending.history,
                    true,
                  );
                }}
                className={dialogPrimaryClass}
              >
                Send files
              </button>
            </>
          }
        >
          <p className="m-0 text-base text-text-secondary">
            These files leave this PC. Nothing else is sent.
          </p>
          <ul
            aria-label="Files leaving this PC"
            className="m-0 mt-3 flex list-none flex-col gap-1.5 rounded-lg border border-border-default bg-surface-input p-3"
          >
            {confirmationFileLines(confirm.preview).map((line, index) => (
              <li key={`${line}-${index}`} className="text-base text-text-primary">
                {line}
              </li>
            ))}
          </ul>
        </Dialog>
      ) : null}
    </div>
  );
}
