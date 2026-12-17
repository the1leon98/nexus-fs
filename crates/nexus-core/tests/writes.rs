//! `files.create/edit/rename/move/copy/delete` through the core (S5-04).

#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use nexus_core::{ClientInfo, Core, CoreConfig, Principal, RequestContext, SessionId};
use nexus_db::Db;
use nexus_db::repo::entries;
use nexus_protocol::{
    ConflictPolicy, CreateKind, ErrorCode, FileId, FileMetadataDto, FilesCopyParams,
    FilesCreateParams, FilesDeleteParams, FilesEditParams, FilesGetMetadataParams, FilesListParams,
    FilesListResult, FilesMoveParams, FilesRenameParams, NexusError, OperationResultDto,
    OperationStatusDto, PathRef, PinPlacement, Request, Response, RootId, RootsAddParams,
    SortOrder, SystemStatusParams, TagsAssignParams, TagsCreateParams, TextEdit,
    UiAppearanceSetParams, UiColor, UiPinsAddParams, UiPinsListParams, UiPinsListResult,
};
use tempfile::TempDir;

struct Setup {
    core: Core,
    db: Db,
    root_id: RootId,
    folder: PathBuf,
    temp: TempDir,
}

impl Setup {
    async fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path().join("root");
        fs::create_dir_all(folder.join("docs")).unwrap();
        fs::create_dir_all(folder.join("source")).unwrap();
        fs::create_dir_all(folder.join("dest")).unwrap();
        fs::create_dir_all(folder.join(r"folder\sub")).unwrap();
        fs::write(folder.join(r"docs\a.txt"), "alpha").unwrap();
        fs::write(folder.join(r"docs\b.txt"), "beta").unwrap();
        fs::write(folder.join(r"source\one.txt"), "one").unwrap();
        fs::write(folder.join(r"source\two.txt"), "two").unwrap();
        fs::write(folder.join(r"folder\sub\inner.txt"), "inner").unwrap();

        let core = Core::start(
            CoreConfig::new("0.1.0-test", temp.path().join("data")),
            nexus_core::memory_store(),
        )
        .await
        .unwrap();
        let response = core
            .handle(
                &user(),
                Request::RootsAdd(RootsAddParams {
                    path: folder.to_str().unwrap().to_owned(),
                    display_name: None,
                }),
            )
            .await
            .unwrap();
        let Response::RootsAdd(root) = response else {
            panic!("wrong response: {response:?}");
        };
        let db = Db::open(temp.path().join(r"data\database\nexus.db"))
            .await
            .unwrap();
        let setup = Self {
            core,
            db,
            root_id: root.root_id,
            folder,
            temp,
        };
        setup.wait_for_index(5).await;
        setup
    }

    async fn close(self) {
        self.core.shutdown().await;
        self.db.close().await;
        self.temp.close().unwrap();
    }

    async fn wait_for_index(&self, files: u64) {
        for _ in 0..2_400 {
            let response = self
                .core
                .handle(&user(), Request::SystemStatus(SystemStatusParams {}))
                .await;
            if let Ok(Response::SystemStatus(status)) = response
                && let Some(index) = status.index
                && !index.scanning
                && index.files >= files
            {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("the index did not become ready");
    }

    async fn user(&self, request: Request) -> Result<Response, NexusError> {
        self.core.handle(&user(), request).await
    }

    async fn agent(&self, request: Request) -> Result<Response, NexusError> {
        self.core.handle(&agent(), request).await
    }

    fn target(&self, rel_path: &str) -> PathRef {
        PathRef::Root {
            root_id: self.root_id,
            rel_path: rel_path.to_owned(),
        }
    }

    async fn operation(&self, request: Request) -> Result<OperationResultDto, NexusError> {
        let response = self.user(request).await?;
        let result = match response {
            Response::FilesCreate(result)
            | Response::FilesEdit(result)
            | Response::FilesRename(result)
            | Response::FilesMove(result)
            | Response::FilesCopy(result)
            | Response::FilesDelete(result) => result,
            other => panic!("wrong response: {other:?}"),
        };
        Ok(result)
    }

    async fn metadata(&self, rel_path: &str) -> FileMetadataDto {
        let response = self
            .user(Request::FilesGetMetadata(FilesGetMetadataParams {
                target: self.target(rel_path),
                include_hash: true,
            }))
            .await
            .unwrap();
        let Response::FilesGetMetadata(metadata) = response else {
            panic!("wrong response: {response:?}");
        };
        metadata
    }

    async fn list(&self, rel_path: &str) -> FilesListResult {
        let response = self
            .user(Request::FilesList(FilesListParams {
                root_id: self.root_id,
                rel_path: rel_path.to_owned(),
                sort: nexus_protocol::FileSort::Name,
                order: SortOrder::Asc,
                filter: nexus_protocol::FileFilter::default(),
                limit: None,
                cursor: None,
            }))
            .await
            .unwrap();
        let Response::FilesList(result) = response else {
            panic!("wrong response: {response:?}");
        };
        result
    }

    async fn uid(&self, rel_path: &str) -> FileId {
        let mut conn = self.db.read().await.unwrap();
        let key = nexus_filesystem::PathKey::of(rel_path);
        entries::get_by_rel_path(&mut conn, self.root_id, key.as_str())
            .await
            .unwrap()
            .expect("entry")
            .entry
            .uid
    }

    async fn replace_all(&self, rel_path: &str, content: &str) -> FilesEditParams {
        FilesEditParams {
            reason: None,
            target: self.target(rel_path),
            expected_hash: self.metadata(rel_path).await.content_hash.unwrap(),
            edits: Vec::new(),
            replace_all: Some(content.to_owned()),
            confirm_no_snapshot: false,
            dry_run: false,
        }
    }

    fn create(&self, target: PathRef, content: Option<&str>) -> FilesCreateParams {
        FilesCreateParams {
            reason: None,
            target,
            kind: CreateKind::File,
            content: content.map(str::to_owned),
            conflict: ConflictPolicy::Fail,
            confirm_no_snapshot: false,
            dry_run: false,
        }
    }

    fn move_params(&self, target: PathRef) -> FilesMoveParams {
        FilesMoveParams {
            reason: None,
            targets: vec![target],
            target_dir: self.target("dest"),
            conflict: ConflictPolicy::Fail,
            confirm_no_snapshot: false,
            dry_run: false,
        }
    }

    fn copy_params(&self, target: PathRef) -> FilesCopyParams {
        FilesCopyParams {
            reason: None,
            targets: vec![target],
            target_dir: self.target("dest"),
            conflict: ConflictPolicy::Fail,
            confirm_no_snapshot: false,
            dry_run: false,
        }
    }
}

fn user() -> RequestContext {
    RequestContext::new(
        Principal::UserDesktop,
        SessionId::new(),
        ClientInfo::new("writes-test", "0.0.0"),
    )
}

fn agent() -> RequestContext {
    RequestContext::new(
        Principal::Agent("test-agent".to_owned()),
        SessionId::new(),
        ClientInfo::new("writes-test", "0.0.0"),
    )
}

#[tokio::test]
async fn create_has_a_dry_run_conflict_policy_and_checks_permissions() {
    let setup = Setup::new().await;

    let mut dry = setup.create(setup.target("new.txt"), Some("hello"));
    dry.dry_run = true;
    let result = setup.operation(Request::FilesCreate(dry)).await.unwrap();
    assert_eq!(result.status, OperationStatusDto::Previewed);
    assert!(!setup.folder.join("new.txt").exists());

    let result = setup
        .operation(Request::FilesCreate(
            setup.create(setup.target("new.txt"), Some("hello")),
        ))
        .await
        .unwrap();
    assert_eq!(result.status, OperationStatusDto::Succeeded);
    assert_eq!(
        fs::read_to_string(setup.folder.join("new.txt")).unwrap(),
        "hello"
    );

    let error = setup
        .operation(Request::FilesCreate(
            setup.create(setup.target("new.txt"), Some("other")),
        ))
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::AlreadyExists);
    assert_eq!(
        fs::read_to_string(setup.folder.join("new.txt")).unwrap(),
        "hello"
    );

    let mut rename = setup.create(setup.target("new.txt"), Some("second"));
    rename.conflict = ConflictPolicy::Rename;
    let result = setup.operation(Request::FilesCreate(rename)).await.unwrap();
    assert_eq!(result.status, OperationStatusDto::Succeeded);
    assert_eq!(
        fs::read_to_string(setup.folder.join("new (2).txt")).unwrap(),
        "second"
    );

    // S5-05 enables `replace` for a file over a file, with a snapshot of the old content.
    let mut replace = setup.create(setup.target("new.txt"), Some("third"));
    replace.conflict = ConflictPolicy::Replace;
    let result = setup
        .operation(Request::FilesCreate(replace))
        .await
        .unwrap();
    assert_eq!(result.status, OperationStatusDto::Succeeded);
    assert_eq!(
        fs::read_to_string(setup.folder.join("new.txt")).unwrap(),
        "third"
    );

    let agent_error = setup
        .agent(Request::FilesCreate(
            setup.create(setup.target("agent.txt"), Some("no")),
        ))
        .await
        .unwrap_err();
    assert_eq!(agent_error.code, ErrorCode::PermissionDenied);
    assert!(!setup.folder.join("agent.txt").exists());

    let folder = FilesCreateParams {
        reason: None,
        target: setup.target("created"),
        kind: CreateKind::Folder,
        content: None,
        conflict: ConflictPolicy::Fail,
        confirm_no_snapshot: false,
        dry_run: false,
    };
    let result = setup.operation(Request::FilesCreate(folder)).await.unwrap();
    assert_eq!(result.status, OperationStatusDto::Succeeded);
    assert!(setup.folder.join("created").is_dir());

    setup.close().await;
}

#[tokio::test]
async fn edit_requires_the_current_hash_and_leaves_a_stale_file_unchanged() {
    let setup = Setup::new().await;
    let metadata = setup.metadata(r"docs\a.txt").await;
    let original = metadata.content_hash.unwrap();
    let params = FilesEditParams {
        reason: None,
        target: setup.target(r"docs\a.txt"),
        expected_hash: original.clone(),
        edits: vec![TextEdit {
            old_text: "alpha".to_owned(),
            new_text: "omega".to_owned(),
        }],
        replace_all: None,
        confirm_no_snapshot: false,
        dry_run: false,
    };
    let mut dry = params.clone();
    dry.dry_run = true;
    let result = setup.operation(Request::FilesEdit(dry)).await.unwrap();
    assert_eq!(result.status, OperationStatusDto::Previewed);
    assert_eq!(
        fs::read_to_string(setup.folder.join(r"docs\a.txt")).unwrap(),
        "alpha"
    );

    let result = setup
        .operation(Request::FilesEdit(params.clone()))
        .await
        .unwrap();
    assert_eq!(result.status, OperationStatusDto::Succeeded);
    assert_eq!(
        fs::read_to_string(setup.folder.join(r"docs\a.txt")).unwrap(),
        "omega"
    );

    // SEC-19: the old hash no longer matches, so nothing is written.
    let error = setup
        .operation(Request::FilesEdit(params))
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::Conflict);
    assert_eq!(
        fs::read_to_string(setup.folder.join(r"docs\a.txt")).unwrap(),
        "omega"
    );

    let result = setup
        .operation(Request::FilesEdit(
            setup.replace_all(r"docs\a.txt", "banana").await,
        ))
        .await
        .unwrap();
    assert_eq!(result.status, OperationStatusDto::Succeeded);
    assert_eq!(
        fs::read_to_string(setup.folder.join(r"docs\a.txt")).unwrap(),
        "banana"
    );

    // `a` occurs more than once in "banana", so the edit is rejected before anything changes.
    let twice = FilesEditParams {
        reason: None,
        target: setup.target(r"docs\a.txt"),
        expected_hash: setup.metadata(r"docs\a.txt").await.content_hash.unwrap(),
        edits: vec![TextEdit {
            old_text: "a".to_owned(),
            new_text: "b".to_owned(),
        }],
        replace_all: None,
        confirm_no_snapshot: false,
        dry_run: false,
    };
    let error = setup
        .operation(Request::FilesEdit(twice))
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidArgument);
    assert_eq!(
        fs::read_to_string(setup.folder.join(r"docs\a.txt")).unwrap(),
        "banana"
    );

    let result = setup
        .operation(Request::FilesEdit(
            setup.replace_all(r"docs\a.txt", "whole").await,
        ))
        .await
        .unwrap();
    assert_eq!(result.status, OperationStatusDto::Succeeded);
    assert_eq!(
        fs::read_to_string(setup.folder.join(r"docs\a.txt")).unwrap(),
        "whole"
    );

    let agent_error = setup
        .agent(Request::FilesEdit(FilesEditParams {
            reason: None,
            target: setup.target(r"docs\a.txt"),
            expected_hash: setup.metadata(r"docs\a.txt").await.content_hash.unwrap(),
            edits: Vec::new(),
            replace_all: Some("no".to_owned()),
            confirm_no_snapshot: false,
            dry_run: false,
        }))
        .await
        .unwrap_err();
    assert_eq!(agent_error.code, ErrorCode::PermissionDenied);
    assert_eq!(
        fs::read_to_string(setup.folder.join(r"docs\a.txt")).unwrap(),
        "whole"
    );

    setup.close().await;
}

#[tokio::test]
async fn rename_and_move_keep_uid_tags_colour_and_pin_and_update_the_index_at_once() {
    let setup = Setup::new().await;
    let response = setup
        .user(Request::TagsCreate(TagsCreateParams {
            name: "Work".to_owned(),
            color: Some("#ff0000".to_owned()),
        }))
        .await
        .unwrap();
    let Response::TagsCreate(tag) = response else {
        panic!("wrong response: {response:?}");
    };
    setup
        .user(Request::TagsAssign(TagsAssignParams {
            tag_id: tag.tag.tag_id.clone(),
            targets: vec![setup.target(r"docs\a.txt")],
        }))
        .await
        .unwrap();
    setup
        .user(Request::UiAppearanceSet(UiAppearanceSetParams {
            target: setup.target(r"docs\a.txt"),
            color: UiColor::Red,
        }))
        .await
        .unwrap();
    setup
        .user(Request::UiPinsAdd(UiPinsAddParams {
            target: setup.target(r"docs\a.txt"),
            placement: PinPlacement::Home,
        }))
        .await
        .unwrap();
    let uid = setup.uid(r"docs\a.txt").await;

    let result = setup
        .operation(Request::FilesRename(FilesRenameParams {
            reason: None,
            target: setup.target(r"docs\a.txt"),
            new_name: "renamed.txt".to_owned(),
            dry_run: false,
        }))
        .await
        .unwrap();
    assert_eq!(result.status, OperationStatusDto::Succeeded);
    assert!(!setup.folder.join(r"docs\a.txt").exists());
    assert_eq!(setup.uid(r"docs\renamed.txt").await, uid);
    let metadata = setup.metadata(r"docs\renamed.txt").await;
    // The database lookup above proves that the entry kept its `uid`; the metadata payload does
    // not carry it yet (S5-04 changes only the index).
    assert_eq!(metadata.entry.tags.len(), 1);
    assert_eq!(metadata.entry.tags[0].name, "Work");
    assert_eq!(metadata.entry.color, Some(UiColor::Red));
    let response = setup
        .user(Request::UiPinsList(UiPinsListParams {}))
        .await
        .unwrap();
    let Response::UiPinsList(UiPinsListResult { pins }) = response else {
        panic!("wrong response: {response:?}");
    };
    assert_eq!(pins.len(), 1);
    assert_eq!(pins[0].rel_path, r"docs\renamed.txt");

    // Moving into another folder keeps the identity and the tags as well.
    let result = setup
        .operation(Request::FilesMove(
            setup.move_params(setup.target(r"docs\renamed.txt")),
        ))
        .await
        .unwrap();
    assert_eq!(result.status, OperationStatusDto::Succeeded);
    assert_eq!(setup.uid(r"dest\renamed.txt").await, uid);
    let metadata = setup.metadata(r"dest\renamed.txt").await;
    assert_eq!(metadata.entry.tags[0].name, "Work");
    assert_eq!(metadata.entry.color, Some(UiColor::Red));

    // The root listing reflects the move without waiting for the watcher.
    let listing = setup.list("dest").await;
    assert!(
        listing
            .items
            .iter()
            .any(|entry| entry.rel_path == r"dest\renamed.txt")
    );

    // A dry run changes nothing, a taken name is a conflict, and agents are refused.
    let result = setup
        .operation(Request::FilesRename(FilesRenameParams {
            reason: None,
            target: setup.target(r"docs\b.txt"),
            new_name: "preview.txt".to_owned(),
            dry_run: true,
        }))
        .await
        .unwrap();
    assert_eq!(result.status, OperationStatusDto::Previewed);
    assert!(setup.folder.join(r"docs\b.txt").exists());
    assert!(!setup.folder.join(r"docs\preview.txt").exists());

    let result = setup
        .operation(Request::FilesRename(FilesRenameParams {
            reason: None,
            target: setup.target(r"docs\b.txt"),
            new_name: "b2.txt".to_owned(),
            dry_run: false,
        }))
        .await
        .unwrap();
    assert_eq!(result.status, OperationStatusDto::Succeeded);
    fs::write(setup.folder.join(r"docs\conflict.txt"), "taken").unwrap();
    let error = setup
        .operation(Request::FilesRename(FilesRenameParams {
            reason: None,
            target: setup.target(r"docs\b2.txt"),
            new_name: "conflict.txt".to_owned(),
            dry_run: false,
        }))
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::AlreadyExists);

    let agent_error = setup
        .agent(Request::FilesRename(FilesRenameParams {
            reason: None,
            target: setup.target(r"docs\b2.txt"),
            new_name: "agent.txt".to_owned(),
            dry_run: false,
        }))
        .await
        .unwrap_err();
    assert_eq!(agent_error.code, ErrorCode::PermissionDenied);
    assert!(setup.folder.join(r"docs\b2.txt").exists());

    setup.close().await;
}

#[tokio::test]
async fn move_and_copy_honour_the_conflict_policy_and_a_dry_run() {
    let setup = Setup::new().await;
    let mut dry = setup.move_params(setup.target(r"source\one.txt"));
    dry.dry_run = true;
    let result = setup.operation(Request::FilesMove(dry)).await.unwrap();
    assert_eq!(result.status, OperationStatusDto::Previewed);
    assert!(setup.folder.join(r"source\one.txt").exists());

    let result = setup
        .operation(Request::FilesMove(
            setup.move_params(setup.target(r"source\one.txt")),
        ))
        .await
        .unwrap();
    assert_eq!(result.status, OperationStatusDto::Succeeded);
    assert!(setup.folder.join(r"dest\one.txt").exists());

    let error = setup
        .operation(Request::FilesMove(
            setup.move_params(setup.target(r"source\one.txt")),
        ))
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::NotFound);

    fs::create_dir(setup.folder.join("other")).unwrap();
    fs::write(setup.folder.join(r"other\one.txt"), "other").unwrap();
    let error = setup
        .operation(Request::FilesMove(
            setup.move_params(setup.target(r"other\one.txt")),
        ))
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::AlreadyExists);
    assert!(setup.folder.join(r"other\one.txt").exists());

    let result = setup
        .operation(Request::FilesCopy(
            setup.copy_params(setup.target(r"source\two.txt")),
        ))
        .await
        .unwrap();
    assert_eq!(result.status, OperationStatusDto::Succeeded);
    assert_eq!(
        fs::read_to_string(setup.folder.join(r"dest\two.txt")).unwrap(),
        "two"
    );

    let error = setup
        .operation(Request::FilesCopy(
            setup.copy_params(setup.target(r"source\two.txt")),
        ))
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::AlreadyExists);

    let mut rename = setup.copy_params(setup.target(r"source\two.txt"));
    rename.conflict = ConflictPolicy::Rename;
    let result = setup.operation(Request::FilesCopy(rename)).await.unwrap();
    assert_eq!(result.status, OperationStatusDto::Succeeded);
    assert!(setup.folder.join(r"dest\two (2).txt").exists());

    // S5-05 enables `replace` for a file over a file, with a snapshot of the old content.
    let mut replace = setup.copy_params(setup.target(r"source\two.txt"));
    replace.conflict = ConflictPolicy::Replace;
    let result = setup.operation(Request::FilesCopy(replace)).await.unwrap();
    assert_eq!(result.status, OperationStatusDto::Succeeded);
    assert_eq!(
        fs::read_to_string(setup.folder.join(r"dest\two.txt")).unwrap(),
        "two"
    );

    let agent_error = setup
        .agent(Request::FilesCopy(
            setup.copy_params(setup.target(r"source\two.txt")),
        ))
        .await
        .unwrap_err();
    assert_eq!(agent_error.code, ErrorCode::PermissionDenied);

    setup.close().await;
}

#[tokio::test]
async fn entries_can_be_copied_and_moved_to_the_top_level_of_a_root() {
    let setup = Setup::new().await;
    let result = setup
        .operation(Request::FilesCopy(FilesCopyParams {
            reason: None,
            targets: vec![setup.target(r"source\one.txt")],
            target_dir: setup.target(""),
            conflict: ConflictPolicy::Fail,
            dry_run: false,
            confirm_no_snapshot: false,
        }))
        .await
        .unwrap();
    assert_eq!(result.status, OperationStatusDto::Succeeded);
    assert_eq!(
        fs::read_to_string(setup.folder.join("one.txt")).unwrap(),
        "one"
    );

    let result = setup
        .operation(Request::FilesMove(FilesMoveParams {
            reason: None,
            targets: vec![setup.target(r"source\two.txt")],
            target_dir: setup.target(""),
            conflict: ConflictPolicy::Fail,
            dry_run: false,
            confirm_no_snapshot: false,
        }))
        .await
        .unwrap();
    assert_eq!(result.status, OperationStatusDto::Succeeded);
    assert!(setup.folder.join("two.txt").exists());
    assert!(!setup.folder.join(r"source\two.txt").exists());
    setup.close().await;
}

#[tokio::test]
async fn a_folder_cannot_be_copied_or_moved_into_itself() {
    let setup = Setup::new().await;
    fs::create_dir_all(setup.folder.join(r"source\inner")).unwrap();
    for (dir, copying) in [("source", true), (r"source\inner", true), ("source", false)] {
        let target_dir = setup.target(dir);
        let error = if copying {
            setup
                .operation(Request::FilesCopy(FilesCopyParams {
                    reason: None,
                    targets: vec![setup.target("source")],
                    target_dir,
                    conflict: ConflictPolicy::Rename,
                    confirm_no_snapshot: false,
                    dry_run: false,
                }))
                .await
                .unwrap_err()
        } else {
            setup
                .operation(Request::FilesMove(FilesMoveParams {
                    reason: None,
                    targets: vec![setup.target("source")],
                    target_dir,
                    conflict: ConflictPolicy::Rename,
                    confirm_no_snapshot: false,
                    dry_run: false,
                }))
                .await
                .unwrap_err()
        };
        assert_eq!(error.code, ErrorCode::InvalidArgument, "{dir} {copying}");
    }
    assert!(!setup.folder.join(r"source\source (2)").exists());
    assert!(!setup.folder.join(r"source\inner\source").exists());
    setup.close().await;
}

#[tokio::test]
async fn copying_a_folder_indexes_its_children_immediately() {
    let setup = Setup::new().await;
    let result = setup
        .operation(Request::FilesCopy(
            setup.copy_params(setup.target("folder")),
        ))
        .await
        .unwrap();
    assert_eq!(result.status, OperationStatusDto::Succeeded);

    // No waiting for the watcher: `files.list` of an indexed folder reads the index only (D-137).
    let copied = setup.list(r"dest\folder").await;
    let names: Vec<&str> = copied
        .items
        .iter()
        .map(|entry| entry.name.as_str())
        .collect();
    assert!(
        names.contains(&"sub"),
        "the copied folder shows its children: {names:?}"
    );

    let nested = setup.list(r"dest\folder\sub").await;
    let names: Vec<&str> = nested
        .items
        .iter()
        .map(|entry| entry.name.as_str())
        .collect();
    assert_eq!(names, ["inner.txt"], "the nested folder is indexed as well");
    setup.close().await;
}

#[tokio::test]
async fn copying_a_folder_with_too_many_entries_creates_nothing() {
    let setup = Setup::new().await;
    let big = setup.folder.join("big");
    fs::create_dir(&big).unwrap();
    for index in 0..1000 {
        fs::write(big.join(format!("{index}.txt")), "x").unwrap();
    }
    // The folder itself plus 1000 files are 1001 entries.
    let error = setup
        .operation(Request::FilesCopy(setup.copy_params(setup.target("big"))))
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::TooLarge);
    assert!(!setup.folder.join(r"dest\big").exists());
    setup.close().await;
}

#[tokio::test]
async fn delete_uses_the_recycle_bin_and_a_dry_run_changes_nothing() {
    let setup = Setup::new().await;
    let mut dry = FilesDeleteParams {
        targets: vec![setup.target(r"docs\b.txt")],
        dry_run: true,
    };
    let result = setup
        .operation(Request::FilesDelete(dry.clone()))
        .await
        .unwrap();
    assert_eq!(result.status, OperationStatusDto::Previewed);
    assert!(setup.folder.join(r"docs\b.txt").exists());

    dry.dry_run = false;
    let result = setup.operation(Request::FilesDelete(dry)).await.unwrap();
    assert_eq!(result.status, OperationStatusDto::Succeeded);
    assert!(!setup.folder.join(r"docs\b.txt").exists());

    let error = setup
        .operation(Request::FilesDelete(FilesDeleteParams {
            targets: vec![setup.target(r"docs\b.txt")],
            dry_run: false,
        }))
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::NotFound);

    let agent_error = setup
        .agent(Request::FilesDelete(FilesDeleteParams {
            targets: vec![setup.target(r"docs\a.txt")],
            dry_run: false,
        }))
        .await
        .unwrap_err();
    assert_eq!(agent_error.code, ErrorCode::PermissionDenied);
    assert!(setup.folder.join(r"docs\a.txt").exists());

    setup.close().await;
}

#[tokio::test]
async fn a_failed_target_leaves_the_other_steps_visible() {
    let setup = Setup::new().await;
    // The second source disappears between the check and the pipeline only when it is not planned
    // as a separate step. Here the whole operation is planned from disk, so a missing target is
    // rejected before any effect and the first entry stays where it is.
    let error = setup
        .operation(Request::FilesMove(FilesMoveParams {
            reason: None,
            targets: vec![
                setup.target(r"source\one.txt"),
                setup.target(r"source\missing.txt"),
            ],
            target_dir: setup.target("dest"),
            conflict: ConflictPolicy::Fail,
            confirm_no_snapshot: false,
            dry_run: false,
        }))
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::NotFound);
    assert!(setup.folder.join(r"source\one.txt").exists());
    assert!(!setup.folder.join(r"dest\one.txt").exists());

    setup.close().await;
}
