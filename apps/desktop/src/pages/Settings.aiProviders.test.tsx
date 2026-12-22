// @vitest-environment jsdom
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AiProviderDto, RootDto } from "../generated/protocol";
import { WorkspaceProvider } from "../app/workspace";
import { SettingsPage } from "./Settings";
import { nexusCall } from "../lib/nexus";

vi.mock("../lib/nexus", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../lib/nexus")>();
  return { ...actual, nexusCall: vi.fn() };
});

vi.mock("../lib/events", () => ({
  listenNexusEvents: vi.fn(async () => () => {}),
}));

const TEST_KEY = "sk-test-NEXUS-DO-NOT-LOG";

function baseRoot(overrides: Partial<RootDto> = {}): RootDto {
  return {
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
    ...overrides,
  };
}

function baseProvider(overrides: Partial<AiProviderDto> = {}): AiProviderDto {
  return {
    provider_id: "llama-local",
    kind: "openai_compatible",
    display_name: "Llama 3.1 8B",
    base_url: "http://127.0.0.1:11434/v1",
    default_model: "llama3.1:8b",
    locality: "local",
    effective_locality: "local",
    allow_file_content: true,
    enabled: true,
    has_secret: true,
    created_at: 1796544000000,
    updated_at: 1796544000000,
    ...overrides,
  };
}

let roots: RootDto[] = [baseRoot()];
let providers: AiProviderDto[] = [baseProvider()];
let rootUpdates: Array<Record<string, unknown>> = [];
let secretCalls: Array<Record<string, unknown>> = [];
let rootUpdateError: Error | null = null;

function installMock() {
  vi.mocked(nexusCall).mockImplementation(async (request) => {
    switch (request.method) {
      case "roots.list":
        return { roots: roots.map((root) => ({ ...root })) } as never;
      case "roots.update": {
        if (rootUpdateError !== null) {
          throw rootUpdateError;
        }
        rootUpdates = [
          ...rootUpdates,
          request.params as unknown as Record<string, unknown>,
        ];
        roots = roots.map((root) =>
          root.root_id === request.params.root_id
            ? {
                ...root,
                display_name: request.params.display_name,
                ai_cloud_allowed: request.params.ai_cloud_allowed ?? false,
              }
            : root,
        );
        return { ...roots.find((root) => root.root_id === request.params.root_id)! } as never;
      }
      case "profiles.list":
        return { profiles: [] } as never;
      case "grants.list":
        return { grants: [] } as never;
      case "settings.get":
        return {
          settings: [{ key: "user.display_name", value: "" }],
        } as never;
      case "ai.providers.list":
        return { providers: providers.map((entry) => ({ ...entry })) } as never;
      case "ai.providers.add": {
        const params = request.params;
        const created: AiProviderDto = {
          provider_id: params.provider_id,
          kind: "openai_compatible",
          display_name: params.display_name,
          base_url: params.base_url,
          default_model: params.default_model,
          locality: params.locality,
          effective_locality: params.locality,
          allow_file_content: params.allow_file_content ?? false,
          enabled: params.enabled ?? true,
          has_secret: false,
          created_at: 1,
          updated_at: 1,
        };
        providers = [...providers, created];
        return { provider: { ...created } } as never;
      }
      case "ai.providers.update": {
        const params = request.params;
        const existing = providers.find(
          (entry) => entry.provider_id === params.provider_id,
        )!;
        const updated: AiProviderDto = {
          ...existing,
          display_name: params.display_name ?? existing.display_name,
          base_url: params.base_url ?? existing.base_url,
          default_model: params.default_model ?? existing.default_model,
          locality: params.locality ?? existing.locality,
          effective_locality: params.locality ?? existing.locality,
          allow_file_content:
            params.allow_file_content ?? existing.allow_file_content,
          enabled: params.enabled ?? existing.enabled,
        };
        providers = providers.map((entry) =>
          entry.provider_id === updated.provider_id ? updated : entry,
        );
        return { provider: { ...updated } } as never;
      }
      case "ai.providers.set_secret": {
        secretCalls = [
          ...secretCalls,
          request.params as unknown as Record<string, unknown>,
        ];
        providers = providers.map((entry) =>
          entry.provider_id === request.params.provider_id
            ? { ...entry, has_secret: true }
            : entry,
        );
        return {
          provider_id: request.params.provider_id,
          has_secret: true,
        } as never;
      }
      case "ai.providers.test":
        return {
          provider_id: request.params.provider_id,
          ok: true,
          models: ["llama3.1:8b"],
          duration_ms: 12,
        } as never;
      case "ai.providers.remove":
        providers = providers.filter(
          (entry) => entry.provider_id !== request.params.provider_id,
        );
        return { provider_id: request.params.provider_id } as never;
      default:
        throw new Error(`Unexpected call ${request.method}`);
    }
  });
}

function renderSettings(
  section?: "storage" | "agents" | "providers" | "security",
) {
  return render(
    <WorkspaceProvider>
      <SettingsPage initialSection={section} />
    </WorkspaceProvider>,
  );
}

beforeEach(() => {
  roots = [baseRoot()];
  providers = [baseProvider()];
  rootUpdates = [];
  secretCalls = [];
  rootUpdateError = null;
  installMock();
});

afterEach(() => {
  vi.clearAllMocks();
});

describe("SettingsPage AI providers", () => {
  it("clears the password field after saving and shows only that a key is stored", async () => {
    renderSettings("providers");
    await screen.findByRole("heading", { name: "AI providers" });
    await screen.findByText("Configured providers");

    fireEvent.click(screen.getByRole("button", { name: "New provider" }));
    fireEvent.change(screen.getByLabelText("Provider ID"), {
      target: { value: "ollama-test" },
    });
    fireEvent.change(screen.getByLabelText("Name"), {
      target: { value: "Local Test" },
    });
    fireEvent.change(screen.getByLabelText("Base URL"), {
      target: { value: "http://127.0.0.1:11434/v1" },
    });
    fireEvent.change(screen.getByLabelText("Model"), {
      target: { value: "mistral:7b" },
    });
    fireEvent.click(screen.getByLabelText("Allow file contents"));
    const keyField = screen.getByLabelText("API key") as HTMLInputElement;
    expect(keyField.type).toBe("password");
    fireEvent.change(keyField, { target: { value: TEST_KEY } });
    expect(keyField.value).toBe(TEST_KEY);

    fireEvent.click(screen.getByRole("button", { name: "Save provider" }));

    await screen.findByText('Saved provider "Local Test".');
    expect((screen.getByLabelText("API key") as HTMLInputElement).value).toBe("");
    expect(
      (screen.getByLabelText("Allow file contents") as HTMLInputElement).checked,
    ).toBe(true);
    expect(screen.getAllByText("Key stored").length).toBeGreaterThan(0);
    expect(secretCalls).toEqual([
      { provider_id: "ollama-test", secret: TEST_KEY },
    ]);
    expect(document.body.textContent ?? "").not.toContain(TEST_KEY);
  });

  it("keeps unsaved provider inputs when the provider list is loaded again", async () => {
    providers = [baseProvider({ allow_file_content: false })];
    renderSettings("providers");
    await screen.findByRole("heading", { name: "AI providers" });
    const nameField = (await screen.findByLabelText("Name")) as HTMLInputElement;
    expect(nameField.value).toBe("Llama 3.1 8B");
    fireEvent.change(nameField, { target: { value: "Unsaved name" } });
    const allowField = screen.getByLabelText(
      "Allow file contents",
    ) as HTMLInputElement;
    expect(allowField.checked).toBe(false);
    fireEvent.click(allowField);
    expect(allowField.checked).toBe(true);

    providers = [baseProvider({ display_name: "Server name" })];
    fireEvent.click(screen.getByRole("button", { name: "Storage areas" }));
    await screen.findByRole("heading", { name: "Storage areas" });
    fireEvent.click(screen.getByRole("button", { name: "AI providers" }));
    await screen.findByRole("button", { name: /Server name/ });

    expect((screen.getByLabelText("Name") as HTMLInputElement).value).toBe(
      "Unsaved name",
    );
    expect(
      (screen.getByLabelText("Allow file contents") as HTMLInputElement).checked,
    ).toBe(true);
  });

  it("marks a cloud provider as experimental in the provider form", async () => {
    providers = [
      baseProvider({
        provider_id: "anthropic-cloud",
        display_name: "Anthropic Claude",
        base_url: "https://api.anthropic.example/v1",
        default_model: "claude-sonnet",
        locality: "cloud",
        effective_locality: "cloud",
      }),
    ];
    renderSettings("providers");
    await screen.findByRole("heading", { name: "AI providers" });
    const form = await screen.findByRole("form", { name: "Edit provider" });
    await within(form).findByText(/Experimental:/);

    fireEvent.click(screen.getByRole("button", { name: "New provider" }));
    const newForm = screen.getByRole("form", { name: "New provider" });
    expect(within(newForm).queryByText(/Experimental:/)).toBeNull();
    fireEvent.change(within(newForm).getByLabelText("Locality"), {
      target: { value: "cloud" },
    });
    expect(within(newForm).getByText(/Experimental:/)).toBeTruthy();
  });

  it("warns about a local provider with a non-loopback URL and tests the provider", async () => {
    providers = [
      baseProvider({
        base_url: "https://api.example.test/v1",
        locality: "local",
        effective_locality: "cloud",
      }),
    ];
    renderSettings("providers");
    await screen.findByRole("heading", { name: "AI providers" });
    const card = await screen.findByRole("button", { name: /Llama 3\.1 8B/ });
    expect(card.textContent).toContain("Non-loopback URL: treated as Cloud");
    const form = screen.getByRole("form", { name: "Edit provider" });
    expect(
      within(form).getByText(/This URL is not a loopback address/),
    ).toBeTruthy();

    fireEvent.click(within(form).getByRole("button", { name: "Test" }));
    await screen.findByText("Connection OK · llama3.1:8b · 12 ms");
  });
});

describe("SettingsPage cloud access switches", () => {
  it("keeps cloud access off by default and asks before enabling it", async () => {
    renderSettings("storage");
    await screen.findByRole("heading", { name: "Storage areas" });
    const toggle = (await screen.findByLabelText(
      "Cloud AI may read contents for Projects (D:)",
    )) as HTMLInputElement;
    expect(toggle.checked).toBe(false);

    fireEvent.click(toggle);
    const dialog = await screen.findByRole("dialog", {
      name: "Allow cloud AI to read contents?",
    });
    expect(rootUpdates).toHaveLength(0);

    fireEvent.click(
      within(dialog).getByRole("button", { name: "Allow cloud access" }),
    );
    await waitFor(() =>
      expect(rootUpdates).toEqual([
        {
          root_id: "root-demo",
          display_name: "Projects (D:)",
          ai_cloud_allowed: true,
        },
      ]),
    );
    await waitFor(() =>
      expect(
        (
          screen.getByLabelText(
            "Cloud AI may read contents for Projects (D:)",
          ) as HTMLInputElement
        ).checked,
      ).toBe(true),
    );
  });
});
