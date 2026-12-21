//! Typed requests for every protocol method (API.md 2 and 5).

use serde::{Deserialize, Serialize};

use crate::ids::{FileId, OperationId, RootId};
use crate::methods::ai::{
    AiCancelParams, AiChatMessageDto, AiChatParams, AiContextFileRef, AiPrepareContextParams,
    AiProviderKindDto, AiProviderLocalityDto, AiProvidersAddParams, AiProvidersListParams,
    AiProvidersRemoveParams, AiProvidersSetSecretParams, AiProvidersTestParams,
    AiProvidersUpdateParams,
};
use crate::methods::approvals::{ApprovalDecision, ApprovalsDecideParams, ApprovalsListParams};
use crate::methods::audit::{AuditEventTypeDto, AuditExportParams, AuditListParams};
use crate::methods::diagnostics::DiagnosticsReportParams;
use crate::methods::files::{
    ConflictPolicy, CreateKind, FileFilter, FileSort, FilesCopyParams, FilesCreateParams,
    FilesDeleteParams, FilesEditParams, FilesGetMetadataParams, FilesListParams, FilesMoveParams,
    FilesOpenExternalParams, FilesReadParams, FilesRenameParams, PathRef, ReadEncoding, SortOrder,
    TextEdit,
};
use crate::methods::grants::{GrantsListParams, GrantsSetParams};
use crate::methods::ops::{OpsGetParams, OpsHistoryParams, OpsUndoParams};
use crate::methods::profiles::{
    ProfilesCreateParams, ProfilesDeleteParams, ProfilesListParams, ProfilesUpdateParams,
};
use crate::methods::projects::{
    ProjectRole, ProjectsAddFilesParams, ProjectsCreateParams, ProjectsGetContextParams,
    ProjectsListParams, ProjectsRemoveFilesParams, ProjectsUpdateParams,
};
use crate::methods::roots::{
    RootsAddParams, RootsCreateManagedParams, RootsListParams, RootsRemoveParams, RootsUpdateParams,
};
use crate::methods::search::{SearchContentParams, SearchFilesParams, SearchFilter, SearchSort};
use crate::methods::session::{ClientHelloDto, ClientKind, SessionHelloParams};
use crate::methods::settings::{SettingValue, SettingsGetParams, SettingsSetParams};
use crate::methods::system::SystemStatusParams;
use crate::methods::tags::{
    TagsAssignParams, TagsCreateParams, TagsDeleteParams, TagsListParams, TagsUnassignParams,
    TagsUpdateParams,
};
use crate::methods::ui::{
    PinPlacement, UiAppearanceSetParams, UiColor, UiPinsAddParams, UiPinsListParams,
    UiPinsRemoveParams, UiPinsReorderParams, UiRecentListParams, UiRecentTouchParams,
};
use crate::methods::volumes::VolumesListParams;

/// Declares the request enum together with its method names and one sample per method.
///
/// Keeping the enum, [`Request::method_name`], [`Request::ALL_METHOD_NAMES`] and
/// [`Request::sample_requests`] in one declaration means a new method automatically appears in
/// the protocol method list used by the core's table tests.
macro_rules! define_requests {
    (
        $(
            $(#[$meta:meta])*
            $variant:ident => $wire:literal, $params:ty, $sample:expr;
        )+
    ) => {
        /// A protocol request, tagged by its method name.
        ///
        /// Serialized form: `{"method": "system.status", "params": {}}`.
        #[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
        #[serde(tag = "method", content = "params")]
        pub enum Request {
            $(
                $(#[$meta])*
                #[serde(rename = $wire)]
                $variant($params),
            )+
        }

        impl Request {
            /// Returns the wire name of this request's method.
            #[must_use]
            pub fn method_name(&self) -> &'static str {
                match self {
                    $(Self::$variant(_) => $wire,)+
                }
            }

            /// Every method name of protocol v1, without duplicates.
            pub const ALL_METHOD_NAMES: &'static [&'static str] = &[$($wire),+];

            /// Returns one representative request per protocol method.
            ///
            /// Used by contract and permission table tests so no test keeps its own method list.
            #[must_use]
            pub fn sample_requests() -> Vec<Self> {
                vec![$(Self::$variant($sample),)+]
            }
        }
    };
}

define_requests! {
    /// `session.hello`: first message of every connection; the server determines the principal.
    SessionHello => "session.hello", SessionHelloParams, SessionHelloParams {
        protocol_version: "1.0".to_owned(),
        client: ClientHelloDto {
            kind: ClientKind::Desktop,
            name: "nexus-desktop".to_owned(),
            version: "0.1.0".to_owned(),
            display: None,
        },
        agent_profile: None,
    };
    /// `system.status`: server version, uptime, and root status.
    SystemStatus => "system.status", SystemStatusParams, SystemStatusParams {};
    /// `roots.list`: storage roots with their availability.
    RootsList => "roots.list", RootsListParams, RootsListParams {};
    /// `roots.add`: use an existing folder as a storage root.
    RootsAdd => "roots.add", RootsAddParams, RootsAddParams {
        path: r"D:\Projects".to_owned(),
        display_name: Some("Projects".to_owned()),
    };
    /// `roots.create_managed`: create or adopt the NEXUS folder as a managed root.
    RootsCreateManaged => "roots.create_managed", RootsCreateManagedParams, RootsCreateManagedParams {
        path: Some(r"D:\NEXUS".to_owned()),
        display_name: None,
    };
    /// `roots.update`: rename a storage root in NEXUS.
    RootsUpdate => "roots.update", RootsUpdateParams, RootsUpdateParams {
        root_id: sample_root_id(),
        display_name: "Projects".to_owned(),
        ai_cloud_allowed: None,
    };
    /// `roots.remove`: forget a storage root without touching its files.
    RootsRemove => "roots.remove", RootsRemoveParams, RootsRemoveParams {
        root_id: sample_root_id(),
    };
    /// `volumes.list`: available volumes.
    VolumesList => "volumes.list", VolumesListParams, VolumesListParams {};
    /// `files.list`: entries of a folder.
    FilesList => "files.list", FilesListParams, FilesListParams {
        root_id: sample_root_id(),
        rel_path: "docs".to_owned(),
        sort: FileSort::Name,
        order: SortOrder::Asc,
        filter: FileFilter::default(),
        limit: Some(2),
        cursor: None,
    };
    /// `files.get_metadata`: properties of a file or folder.
    FilesGetMetadata => "files.get_metadata", FilesGetMetadataParams, FilesGetMetadataParams {
        target: sample_file_target(),
        include_hash: false,
    };
    /// `files.read`: content of a file.
    FilesRead => "files.read", FilesReadParams, FilesReadParams {
        target: sample_file_target(),
        offset: 0,
        max_bytes: None,
        encoding: ReadEncoding::Auto,
    };
    /// `files.open_external`: open a file with its default program.
    FilesOpenExternal => "files.open_external", FilesOpenExternalParams, FilesOpenExternalParams {
        target: sample_file_target(),
    };
    /// `files.create`: create a file or folder.
    FilesCreate => "files.create", FilesCreateParams, FilesCreateParams {
        target: sample_file_target(),
        reason: Some("Create a greeting file".to_owned()),
        kind: CreateKind::File,
        content: Some("hello".to_owned()),
        conflict: ConflictPolicy::Fail,
        confirm_no_snapshot: false,
        dry_run: false,
    };
    /// `files.edit`: change the text of a file.
    FilesEdit => "files.edit", FilesEditParams, FilesEditParams {
        target: sample_file_target(),
        reason: Some("Fix the wording".to_owned()),
        expected_hash: "blake3:af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f3262".to_owned(),
        edits: vec![TextEdit {
            old_text: "alpha".to_owned(),
            new_text: "omega".to_owned(),
        }],
        replace_all: None,
        confirm_no_snapshot: false,
        dry_run: false,
    };
    /// `files.rename`: give an entry a new name in its folder.
    FilesRename => "files.rename", FilesRenameParams, FilesRenameParams {
        target: sample_file_target(),
        reason: None,
        new_name: "Neu.txt".to_owned(),
        dry_run: false,
    };
    /// `files.move`: move entries into another folder.
    FilesMove => "files.move", FilesMoveParams, FilesMoveParams {
        targets: vec![sample_file_target()],
        reason: None,
        target_dir: sample_folder_target(),
        conflict: ConflictPolicy::Fail,
        confirm_no_snapshot: false,
        dry_run: false,
    };
    /// `files.copy`: copy entries into another folder.
    FilesCopy => "files.copy", FilesCopyParams, FilesCopyParams {
        targets: vec![sample_file_target()],
        reason: None,
        target_dir: sample_folder_target(),
        conflict: ConflictPolicy::Fail,
        confirm_no_snapshot: false,
        dry_run: false,
    };
    /// `files.delete`: move entries into the recycle bin.
    FilesDelete => "files.delete", FilesDeleteParams, FilesDeleteParams {
        targets: vec![sample_file_target()],
        dry_run: false,
    };
    /// `ops.history`: recorded operations, newest first.
    OpsHistory => "ops.history", OpsHistoryParams, OpsHistoryParams::default();
    /// `ops.get`: one operation with its steps.
    OpsGet => "ops.get", OpsGetParams, OpsGetParams {
        op_id: sample_operation_id(),
    };
    /// `ops.undo`: reverse an earlier operation.
    OpsUndo => "ops.undo", OpsUndoParams, OpsUndoParams {
        op_id: sample_operation_id(),
        dry_run: false,
        reason: None,
    };
    /// `projects.list`: virtual collections.
    ProjectsList => "projects.list", ProjectsListParams, ProjectsListParams {};
    /// `projects.get_context`: description, hints and files of a project.
    ProjectsGetContext => "projects.get_context", ProjectsGetContextParams, ProjectsGetContextParams {
        project_id: "01900000-0000-7000-8000-0000000000ff".to_owned(),
        limit: None,
        cursor: None,
    };
    /// `projects.create`: add a project.
    ProjectsCreate => "projects.create", ProjectsCreateParams, ProjectsCreateParams {
        name: "Research".to_owned(),
        description: None,
        ai_context: None,
        primary_root_id: None,
    };
    /// `projects.update`: rename a project or change its description.
    ProjectsUpdate => "projects.update", ProjectsUpdateParams, ProjectsUpdateParams {
        project_id: "01900000-0000-7000-8000-0000000000ff".to_owned(),
        name: None,
        description: None,
        ai_context: None,
    };
    /// `projects.add_files`: add indexed files to a project.
    ProjectsAddFiles => "projects.add_files", ProjectsAddFilesParams, ProjectsAddFilesParams {
        project_id: "01900000-0000-7000-8000-0000000000ff".to_owned(),
        targets: vec![sample_file_target()],
        role: ProjectRole::Member,
    };
    /// `projects.remove_files`: remove files from a project.
    ProjectsRemoveFiles => "projects.remove_files", ProjectsRemoveFilesParams, ProjectsRemoveFilesParams {
        project_id: "01900000-0000-7000-8000-0000000000ff".to_owned(),
        targets: vec![sample_file_target()],
    };
    /// `search.files`: find entries by their name.
    SearchFiles => "search.files", SearchFilesParams, SearchFilesParams {
        query: "alpha".to_owned(),
        root_ids: Vec::new(),
        filter: SearchFilter::default(),
        sort: SearchSort::Relevance,
        order: SortOrder::Asc,
        limit: None,
        cursor: None,
    };
    /// `search.content`: find entries by words in their indexed content.
    SearchContent => "search.content", SearchContentParams, SearchContentParams {
        query: "hello".to_owned(),
        root_ids: Vec::new(),
        filter: SearchFilter::default(),
        limit: None,
        cursor: None,
    };
    /// `tags.list`: all tags.
    TagsList => "tags.list", TagsListParams, TagsListParams {};
    /// `tags.create`: add a tag.
    TagsCreate => "tags.create", TagsCreateParams, TagsCreateParams {
        name: "Work".to_owned(),
        color: Some("#ff0000".to_owned()),
    };
    /// `tags.update`: rename or recolour a tag.
    TagsUpdate => "tags.update", TagsUpdateParams, TagsUpdateParams {
        tag_id: sample_tag_id(),
        name: None,
        color: None,
    };
    /// `tags.delete`: remove a tag and its assignments.
    TagsDelete => "tags.delete", TagsDeleteParams, TagsDeleteParams {
        tag_id: sample_tag_id(),
    };
    /// `tags.assign`: label entries with a tag.
    TagsAssign => "tags.assign", TagsAssignParams, TagsAssignParams {
        tag_id: sample_tag_id(),
        targets: vec![sample_file_target()],
    };
    /// `tags.unassign`: remove a tag from entries.
    TagsUnassign => "tags.unassign", TagsUnassignParams, TagsUnassignParams {
        tag_id: sample_tag_id(),
        targets: vec![sample_file_target()],
    };
    /// `ui.appearance.set`: store the colour of an entry.
    UiAppearanceSet => "ui.appearance.set", UiAppearanceSetParams, UiAppearanceSetParams {
        target: sample_folder_target(),
        color: UiColor::Red,
    };
    /// `ui.pins.list`: pinned entries.
    UiPinsList => "ui.pins.list", UiPinsListParams, UiPinsListParams {};
    /// `ui.pins.add`: pin an entry.
    UiPinsAdd => "ui.pins.add", UiPinsAddParams, UiPinsAddParams {
        target: sample_folder_target(),
        placement: PinPlacement::Both,
    };
    /// `ui.pins.remove`: unpin an entry.
    UiPinsRemove => "ui.pins.remove", UiPinsRemoveParams, UiPinsRemoveParams {
        target: sample_folder_target(),
    };
    /// `ui.pins.reorder`: change the order of the pins.
    UiPinsReorder => "ui.pins.reorder", UiPinsReorderParams, UiPinsReorderParams {
        entry_ids: vec![sample_file_id()],
    };
    /// `ui.recent.list`: recently opened entries.
    UiRecentList => "ui.recent.list", UiRecentListParams, UiRecentListParams {
        limit: None,
    };
    /// `ui.recent.touch`: remember that an entry was opened.
    UiRecentTouch => "ui.recent.touch", UiRecentTouchParams, UiRecentTouchParams {
        target: sample_folder_target(),
    };
    /// `settings.get`: read known settings.
    SettingsGet => "settings.get", SettingsGetParams, SettingsGetParams {
        keys: None,
    };
    /// `settings.set`: change one known setting.
    SettingsSet => "settings.set", SettingsSetParams, SettingsSetParams {
        key: "index.content.enabled".to_owned(),
        value: SettingValue::Bool(false),
    };
    /// `profiles.list`: agent profiles.
    ProfilesList => "profiles.list", ProfilesListParams, ProfilesListParams {};
    /// `profiles.create`: add an agent profile.
    ProfilesCreate => "profiles.create", ProfilesCreateParams, ProfilesCreateParams {
        profile_id: "sample-agent".to_owned(),
        display_name: "Sample agent".to_owned(),
        enabled: None,
        rate_limit_per_min: None,
        max_read_bytes: None,
    };
    /// `profiles.update`: change an agent profile.
    ProfilesUpdate => "profiles.update", ProfilesUpdateParams, ProfilesUpdateParams {
        profile_id: "sample-agent".to_owned(),
        display_name: Some("Changed agent".to_owned()),
        enabled: Some(false),
        rate_limit_per_min: Some(60),
        max_read_bytes: Some(4096),
    };
    /// `profiles.delete`: remove an agent profile and its grants.
    ProfilesDelete => "profiles.delete", ProfilesDeleteParams, ProfilesDeleteParams {
        profile_id: "sample-agent".to_owned(),
    };
    /// `grants.list`: permission grants of agents.
    GrantsList => "grants.list", GrantsListParams, GrantsListParams {
        profile_id: None,
    };
    /// `grants.set`: assign the standard rights of a root or change one permission.
    GrantsSet => "grants.set", GrantsSetParams, GrantsSetParams {
        profile_id: "sample-agent".to_owned(),
        root_id: sample_root_id(),
        assign_root: true,
        permission: None,
        mode: None,
    };
    /// `approvals.list`: pending approval requests.
    ApprovalsList => "approvals.list", ApprovalsListParams, ApprovalsListParams {};
    /// `approvals.decide`: approve or reject a pending request.
    ApprovalsDecide => "approvals.decide", ApprovalsDecideParams, ApprovalsDecideParams {
        approval_id: "01900000-0000-7000-8000-0000000000ee".to_owned(),
        decision: ApprovalDecision::Approve,
        note: Some("Looks good".to_owned()),
    };
    /// `audit.list`: audit events for the desktop audit view.
    AuditList => "audit.list", AuditListParams, AuditListParams {
        principal: Some("agent:sample-agent".to_owned()),
        event_type: Some(AuditEventTypeDto::ToolCall),
        created_after: Some(1_764_832_800_000),
        created_before: Some(1_764_832_900_000),
        limit: Some(2),
        cursor: Some("b3BhcXVl".to_owned()),
    };
    /// `audit.export`: audit events filtered like `audit.list`, one JSON line each.
    AuditExport => "audit.export", AuditExportParams, AuditExportParams {
        target_dir: r"D:\Exports".to_owned(),
        principal: Some("agent:sample-agent".to_owned()),
        event_type: Some(AuditEventTypeDto::ToolCall),
        created_after: Some(1_764_832_800_000),
        created_before: Some(1_764_832_900_000),
        dry_run: false,
    };
    /// `diagnostics.report`: save a local problem report folder without secrets or contents.
    DiagnosticsReport => "diagnostics.report", DiagnosticsReportParams, DiagnosticsReportParams {
        target_dir: r"D:\Exports".to_owned(),
        dry_run: false,
    };
    /// `ai.providers.list`: configured model providers.
    AiProvidersList => "ai.providers.list", AiProvidersListParams, AiProvidersListParams {};
    /// `ai.providers.add`: add a model provider.
    AiProvidersAdd => "ai.providers.add", AiProvidersAddParams, AiProvidersAddParams {
        provider_id: "local-ollama".to_owned(),
        kind: AiProviderKindDto::OpenAiCompatible,
        display_name: "Ollama".to_owned(),
        base_url: "http://127.0.0.1:11434".to_owned(),
        default_model: "llama3".to_owned(),
        locality: AiProviderLocalityDto::Local,
        allow_file_content: Some(false),
        enabled: Some(true),
    };
    /// `ai.providers.update`: change a model provider.
    AiProvidersUpdate => "ai.providers.update", AiProvidersUpdateParams, AiProvidersUpdateParams {
        provider_id: "local-ollama".to_owned(),
        kind: Some(AiProviderKindDto::OpenAiCompatible),
        display_name: Some("Local model".to_owned()),
        base_url: Some("http://127.0.0.1:11434".to_owned()),
        default_model: Some("qwen2.5".to_owned()),
        locality: Some(AiProviderLocalityDto::Local),
        allow_file_content: Some(true),
        enabled: Some(true),
    };
    /// `ai.providers.remove`: remove a model provider and its credential entry.
    AiProvidersRemove => "ai.providers.remove", AiProvidersRemoveParams, AiProvidersRemoveParams {
        provider_id: "local-ollama".to_owned(),
    };
    /// `ai.providers.set_secret`: store an API key in the credential manager.
    AiProvidersSetSecret => "ai.providers.set_secret", AiProvidersSetSecretParams, AiProvidersSetSecretParams {
        provider_id: "local-ollama".to_owned(),
        secret: "test-secret-not-real".to_owned(),
    };
    /// `ai.providers.test`: check that a provider answers and list its models.
    AiProvidersTest => "ai.providers.test", AiProvidersTestParams, AiProvidersTestParams {
        provider_id: "local-ollama".to_owned(),
    };
    /// `ai.prepare_context`: preview which files would be sent and requires which keys.
    AiPrepareContext => "ai.prepare_context", AiPrepareContextParams, AiPrepareContextParams {
        provider_id: "local-ollama".to_owned(),
        files: vec![AiContextFileRef {
            root_id: sample_root_id(),
            path: r"docs\Übersicht.txt".to_owned(),
        }],
    };
    /// `ai.chat`: send a chat request and stream the answer through events.
    AiChat => "ai.chat", AiChatParams, AiChatParams {
        request_id: "req-1".to_owned(),
        provider_id: "local-ollama".to_owned(),
        model: "llama3".to_owned(),
        messages: vec![AiChatMessageDto {
            role: "user".to_owned(),
            content: "Summarize the files".to_owned(),
        }],
        context_id: Some("01900000-0000-7000-8000-0000000000c0".to_owned()),
        confirmed: true,
    };
    /// `ai.cancel`: stop a running chat request.
    AiCancel => "ai.cancel", AiCancelParams, AiCancelParams {
        request_id: "req-1".to_owned(),
    };
}

const SAMPLE_ROOT_ID: &str = "01900000-0000-7000-8000-000000000001";
const SAMPLE_FILE_ID: &str = "01900000-0000-7000-8000-0000000000cc";
const SAMPLE_TAG_ID: &str = "01900000-0000-7000-8000-0000000000aa";
const SAMPLE_OPERATION_ID: &str = "01900000-0000-7000-8000-0000000000dd";

fn sample_root_id() -> RootId {
    serde_json::from_value(serde_json::json!(SAMPLE_ROOT_ID)).expect("valid root id")
}

fn sample_file_id() -> FileId {
    serde_json::from_value(serde_json::json!(SAMPLE_FILE_ID)).expect("valid file id")
}

fn sample_tag_id() -> String {
    SAMPLE_TAG_ID.to_owned()
}

fn sample_operation_id() -> OperationId {
    serde_json::from_value(serde_json::json!(SAMPLE_OPERATION_ID)).expect("valid operation id")
}

fn sample_file_target() -> PathRef {
    PathRef::Root {
        root_id: sample_root_id(),
        rel_path: r"docs\Übersicht.txt".to_owned(),
    }
}

fn sample_folder_target() -> PathRef {
    PathRef::Root {
        root_id: sample_root_id(),
        rel_path: "docs".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_method_has_one_named_sample() {
        let samples = Request::sample_requests();
        assert_eq!(samples.len(), Request::ALL_METHOD_NAMES.len());
        let names: Vec<_> = samples.iter().map(Request::method_name).collect();
        assert_eq!(names, Request::ALL_METHOD_NAMES);
        let unique: std::collections::HashSet<_> = names.iter().copied().collect();
        assert_eq!(unique.len(), names.len(), "method names are unique");
        for sample in samples {
            let value = serde_json::to_value(&sample).expect("serialize sample");
            assert_eq!(value["method"], sample.method_name());
        }
    }
}
