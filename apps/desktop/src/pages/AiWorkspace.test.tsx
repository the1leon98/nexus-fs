// @vitest-environment jsdom
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type {
  AiPrepareContextResult,
  AiProviderDto,
  Event,
  RootDto,
} from "../generated/protocol";
import { WorkspaceProvider } from "../app/workspace";
import { AiWorkspacePage } from "./AiWorkspace";
import { NexusCallError, nexusCall } from "../lib/nexus";
import { listenNexusEvents } from "../lib/events";

vi.mock("../lib/nexus", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../lib/nexus")>();
  return { ...actual, nexusCall: vi.fn() };
});

vi.mock("../lib/events", () => ({
  listenNexusEvents: vi.fn(),
}));

const root: RootDto = {
  root_id: "root-demo",
  kind: "native",
  display_name: "Projects (D:)",
  path: "D:\\NEXUS Demo\\Projects",
  volume_label: "Projects",
  fs_type: "NTFS",
  status: "online",
  free_bytes: 1000,
  total_bytes: 2000,
  ai_cloud_allowed: false,
  created_at: 1796544000000,
};

function provider(overrides: Partial<AiProviderDto> = {}): AiProviderDto {
  return {
    provider_id: "anthropic-cloud",
    kind: "openai_compatible",
    display_name: "Anthropic Claude",
    base_url: "https://api.anthropic.example/v1",
    default_model: "claude-sonnet",
    locality: "cloud",
    effective_locality: "cloud",
    allow_file_content: true,
    enabled: true,
    has_secret: true,
    created_at: 1796544000000,
    updated_at: 1796544000000,
    ...overrides,
  };
}

function previewFor(
  files: readonly { root_id: string; path: string }[],
  cloudProvider: AiProviderDto,
  missingKeys: AiPrepareContextResult["missing_keys"] = ["user_confirmation"],
): AiPrepareContextResult {
  const included = files.filter((file) => !file.path.endsWith(".env"));
  const skipped = files
    .filter((file) => file.path.endsWith(".env"))
    .map((file) => ({
      root_id: file.root_id,
      path: file.path,
      reason: "SENSITIVE_FILE" as const,
    }));
  return {
    context_id: "ctx-test-1",
    provider: cloudProvider,
    effective_locality: cloudProvider.effective_locality,
    files: included.map((file) => ({
      root_id: file.root_id,
      path: file.path,
      bytes: file.path === "notes.txt" ? 1240 : 600,
      hash: "blake3:test",
    })),
    skipped,
    total_bytes: included.length * 1240,
    leaves_device: cloudProvider.effective_locality === "cloud" && included.length > 0,
    missing_keys: missingKeys,
  };
}

let eventHandlers: Array<(event: Event) => void> = [];
let providersToReturn: AiProviderDto[] = [provider()];
let previewMissingKeys: AiPrepareContextResult["missing_keys"] = [
  "user_confirmation",
];
let chatCalls: Array<Record<string, unknown>> = [];
let chatFailure: Error | null = null;

function installNexusMock() {
  const mocked = vi.mocked(nexusCall);
  mocked.mockImplementation(async (request) => {
    switch (request.method) {
      case "roots.list":
        return { roots: [root] } as never;
      case "files.list":
        return {
          items: [
            {
              name: "notes.txt",
              rel_path: "notes.txt",
              kind: "file",
              size: 1240,
              created_at: 1,
              modified_at: 1,
              hidden: false,
              read_only: false,
            },
            {
              name: "secrets.env",
              rel_path: "secrets.env",
              kind: "file",
              size: 60,
              created_at: 1,
              modified_at: 1,
              hidden: false,
              read_only: false,
            },
          ],
          folders: 0,
          files: 2,
          next_cursor: null,
          index_fresh_at: null,
          skipped: 0,
        } as never;
      case "ai.providers.list":
        return { providers: providersToReturn } as never;
      case "ai.prepare_context": {
        const selected = providersToReturn[0]!;
        return previewFor(
          request.params.files,
          selected,
          previewMissingKeys,
        ) as never;
      }
      case "ai.chat":
        chatCalls = [...chatCalls, request.params as unknown as Record<string, unknown>];
        if (chatFailure !== null) {
          throw chatFailure;
        }
        return { request_id: request.params.request_id } as never;
      case "ai.cancel":
        return { request_id: request.params.request_id, cancelled: true } as never;
      default:
        throw new Error(`Unexpected call ${request.method}`);
    }
  });
}

function renderWorkspace(onOpenSettings = vi.fn()) {
  return render(
    <WorkspaceProvider>
      <AiWorkspacePage onOpenSettings={onOpenSettings} />
    </WorkspaceProvider>,
  );
}

async function addFiles(names: readonly string[]) {
  await screen.findByRole("button", { name: /Anthropic Claude/ });
  fireEvent.click(screen.getByRole("button", { name: "Add files" }));
  const dialog = await screen.findByRole("dialog", {
    name: "Add files to context",
  });
  for (const name of names) {
    fireEvent.click(within(dialog).getByLabelText(name));
  }
  fireEvent.click(
    within(dialog).getByRole("button", {
      name: `Add ${names.length} ${names.length === 1 ? "file" : "files"}`,
    }),
  );
}

function emitEvent(event: Event) {
  for (const handler of eventHandlers) {
    handler(event);
  }
}

beforeEach(() => {
  eventHandlers = [];
  providersToReturn = [provider()];
  previewMissingKeys = ["user_confirmation"];
  chatCalls = [];
  chatFailure = null;
  installNexusMock();
  vi.mocked(listenNexusEvents).mockImplementation(async (handler) => {
    eventHandlers.push(handler);
    return () => {};
  });
});

afterEach(() => {
  vi.clearAllMocks();
});

describe("AiWorkspacePage", () => {
  it("shows files, bytes and skipped files from the context preview", async () => {
    renderWorkspace();
    await addFiles(["notes.txt", "secrets.env"]);

    const preview = await screen.findByRole("region", { name: "Before you send" });
    await within(preview).findByText("notes.txt");
    expect(within(preview).getAllByText("1.2 KB").length).toBeGreaterThan(0);
    expect(within(preview).getByText("secrets.env")).toBeTruthy();
    expect(within(preview).getByText("Protected file")).toBeTruthy();
    expect(within(preview).getByText("Leaves this PC")).toBeTruthy();
    expect(preview.textContent).toContain("Anthropic Claude · Cloud");
    expect(preview.textContent).toContain("You will confirm before anything leaves this PC.");
  });

  it("marks a selected cloud provider as experimental and leaves a local provider unmarked", async () => {
    providersToReturn = [
      provider(),
      provider({
        provider_id: "llama-local",
        display_name: "Llama 3.1 8B",
        base_url: "http://127.0.0.1:11434/v1",
        default_model: "llama3.1:8b",
        locality: "local",
        effective_locality: "local",
        has_secret: false,
      }),
    ];
    renderWorkspace();

    await screen.findByRole("button", { name: /Anthropic Claude/ });
    expect(screen.getByRole("note").textContent).toContain("Experimental");

    fireEvent.click(screen.getByRole("button", { name: /Llama 3\.1 8B/ }));
    await waitFor(() => expect(screen.queryByRole("note")).toBeNull());
  });

  it("blocks a cloud send until the confirmation dialog is accepted", async () => {
    renderWorkspace();
    await addFiles(["notes.txt"]);
    await screen.findByRole("region", { name: "Before you send" });
    await within(screen.getByRole("region", { name: "Before you send" })).findByText(
      "notes.txt",
    );

    fireEvent.change(screen.getByLabelText("Message"), {
      target: { value: "Summarize the notes" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Send" }));

    const dialog = await screen.findByRole("dialog", {
      name: "Send file contents to the cloud?",
    });
    expect(within(dialog).getByText(/notes\.txt/)).toBeTruthy();
    expect(chatCalls).toHaveLength(0);

    fireEvent.click(within(dialog).getByRole("button", { name: "Cancel" }));
    expect(screen.queryByRole("dialog", { name: "Send file contents to the cloud?" })).toBeNull();
    expect(chatCalls).toHaveLength(0);

    fireEvent.click(screen.getByRole("button", { name: "Send" }));
    const second = await screen.findByRole("dialog", {
      name: "Send file contents to the cloud?",
    });
    fireEvent.click(within(second).getByRole("button", { name: "Send files" }));

    await waitFor(() => expect(chatCalls).toHaveLength(1));
    expect(chatCalls[0]?.["confirmed"]).toBe(true);
    expect(chatCalls[0]?.["context_id"]).toBe("ctx-test-1");
  });

  it("locks sending when a required key is missing and links to the setting", async () => {
    previewMissingKeys = ["provider_allow_file_content", "root_ai_cloud_allowed"];
    const onOpenSettings = vi.fn();
    renderWorkspace(onOpenSettings);
    await addFiles(["notes.txt"]);

    const preview = await screen.findByRole("region", { name: "Before you send" });
    await within(preview).findByText(/File contents are not allowed for Anthropic Claude/);
    expect(preview.textContent).toContain("Cloud AI may not read contents of a storage area");

    fireEvent.change(screen.getByLabelText("Message"), {
      target: { value: "Hello" },
    });
    const send = screen.getByRole("button", { name: "Send" });
    expect((send as HTMLButtonElement).disabled).toBe(true);

    fireEvent.click(within(preview).getByRole("button", { name: "Open AI providers" }));
    expect(onOpenSettings).toHaveBeenCalledWith("providers");
    fireEvent.click(within(preview).getByRole("button", { name: "Open Storage areas" }));
    expect(onOpenSettings).toHaveBeenCalledWith("storage");
    expect(chatCalls).toHaveLength(0);
  });

  it("renders a model answer containing HTML as plain text without creating elements", async () => {
    providersToReturn = [provider()];
    previewMissingKeys = [];
    renderWorkspace();

    await screen.findByRole("button", { name: /Anthropic Claude/ });
    fireEvent.change(screen.getByLabelText("Message"), {
      target: { value: "Say something unsafe" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Send" }));

    await waitFor(() => expect(chatCalls).toHaveLength(1));
    await waitFor(() => expect(eventHandlers.length).toBeGreaterThan(0));
    const requestId = chatCalls[0]?.["request_id"] as string;
    act(() => {
      emitEvent({
        event: "ai.chunk",
        request_id: requestId,
        delta: '<img src=x onerror=alert(1)> <a href="https://example.test">link</a>',
      });
      emitEvent({ event: "ai.done", request_id: requestId });
    });

    const conversation = screen.getByRole("log", { name: "Conversation" });
    await within(conversation).findByText(/<img src=x onerror=alert\(1\)>/);
    expect(conversation.querySelector("img")).toBeNull();
    expect(conversation.querySelector("a")).toBeNull();
    expect(conversation.textContent).toContain('<a href="https://example.test">link</a>');
  });

  it("calls ai.cancel from the Stop button while a request is streaming", async () => {
    previewMissingKeys = [];
    renderWorkspace();

    await screen.findByRole("button", { name: /Anthropic Claude/ });
    fireEvent.change(screen.getByLabelText("Message"), {
      target: { value: "Stream a long answer" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Send" }));

    await waitFor(() => expect(chatCalls).toHaveLength(1));
    const requestId = chatCalls[0]?.["request_id"] as string;
    fireEvent.click(await screen.findByRole("button", { name: "Stop" }));

    await waitFor(() =>
      expect(vi.mocked(nexusCall)).toHaveBeenCalledWith({
        method: "ai.cancel",
        params: { request_id: requestId },
      }),
    );
  });

  it("shows Stopped by you. when Stop is pressed before the first text", async () => {
    previewMissingKeys = [];
    renderWorkspace();

    await screen.findByRole("button", { name: /Anthropic Claude/ });
    fireEvent.change(screen.getByLabelText("Message"), {
      target: { value: "Wait for the first token" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Send" }));

    await waitFor(() => expect(chatCalls).toHaveLength(1));
    const requestId = chatCalls[0]?.["request_id"] as string;
    fireEvent.click(await screen.findByRole("button", { name: "Stop" }));
    await waitFor(() =>
      expect(vi.mocked(nexusCall)).toHaveBeenCalledWith({
        method: "ai.cancel",
        params: { request_id: requestId },
      }),
    );
    act(() => {
      emitEvent({
        event: "ai.error",
        request_id: requestId,
        code: "CANCELLED",
        message: "The AI request was cancelled",
      });
    });

    const conversation = screen.getByRole("log", { name: "Conversation" });
    await within(conversation).findByText("Stopped by you.");
    expect(within(conversation).getByText("Wait for the first token")).toBeTruthy();
    expect(screen.queryByRole("alert")).toBeNull();
    expect(conversation.textContent).not.toContain("The AI request was cancelled");
  });

  it("shows Stopped by you. without an error when ai.chat itself answers CANCELLED", async () => {
    previewMissingKeys = [];
    chatFailure = new NexusCallError("CANCELLED", "The AI request was cancelled");
    renderWorkspace();

    await screen.findByRole("button", { name: /Anthropic Claude/ });
    fireEvent.change(screen.getByLabelText("Message"), {
      target: { value: "Stop right away" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Send" }));

    const conversation = await screen.findByRole("log", { name: "Conversation" });
    await within(conversation).findByText("Stopped by you.");
    expect(within(conversation).getByText("Stop right away")).toBeTruthy();
    expect(screen.queryByRole("alert")).toBeNull();
    expect(conversation.textContent).not.toContain("The AI request was cancelled");
  });
});
