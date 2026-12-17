//! `ops.history`, `ops.get` and `ops.undo` through the core (S5-06).

#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use nexus_core::{ClientInfo, Core, CoreConfig, Principal, RequestContext, SessionId};
use nexus_db::Db;
use nexus_db::repo::operations;
use nexus_protocol::{
    ConflictPolicy, CreateKind, ErrorCode, FilesCopyParams, FilesCreateParams, FilesDeleteParams,
    FilesEditParams, FilesGetMetadataParams, FilesMoveParams, FilesRenameParams, NexusError,
    OperationKindDto, OperationResultDto, OperationStatusDto, OpsGetParams, OpsGetResult,
    OpsHistoryParams, OpsHistoryResult, OpsUndoParams, PathRef, Request, Response, RootId,
    RootsAddParams, TextEdit,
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
        fs::write(folder.join(r"docs\a.txt"), "alpha").unwrap();
        fs::write(folder.join(r"docs\b.txt"), "beta").unwrap();
        fs::write(folder.join(r"source\one.txt"), "one").unwrap();
        fs::write(folder.join(r"source\two.txt"), "two").unwrap();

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
        setup.wait_for_index(4).await;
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
                .handle(
                    &user(),
                    Request::SystemStatus(nexus_protocol::SystemStatusParams {}),
                )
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

    async fn operation(&self, request: Request) -> Result<OperationResultDto, NexusError> {
        let response = self.user(request).await?;
        match response {
            Response::FilesCreate(result)
            | Response::FilesEdit(result)
            | Response::FilesRename(result)
            | Response::FilesMove(result)
            | Response::FilesCopy(result)
            | Response::FilesDelete(result)
            | Response::OpsUndo(result) => Ok(result),
            other => panic!("wrong response: {other:?}"),
        }
    }

    async fn undo(
        &self,
        op_id: nexus_protocol::OperationId,
    ) -> Result<OperationResultDto, NexusError> {
        self.operation(Request::OpsUndo(OpsUndoParams {
            reason: None,
            op_id,
            dry_run: false,
        }))
        .await
    }

    async fn history(&self) -> OpsHistoryResult {
        let response = self
            .user(Request::OpsHistory(OpsHistoryParams::default()))
            .await
            .unwrap();
        let Response::OpsHistory(result) = response else {
            panic!("wrong response: {response:?}");
        };
        result
    }

    async fn get(&self, op_id: nexus_protocol::OperationId) -> OpsGetResult {
        let response = self
            .user(Request::OpsGet(OpsGetParams { op_id }))
            .await
            .unwrap();
        let Response::OpsGet(result) = response else {
            panic!("wrong response: {response:?}");
        };
        result
    }

    async fn metadata(&self, rel_path: &str) -> String {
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
        metadata.content_hash.unwrap()
    }

    fn target(&self, rel_path: &str) -> PathRef {
        PathRef::Root {
            root_id: self.root_id,
            rel_path: rel_path.to_owned(),
        }
    }

    async fn edit(&self, rel_path: &str, old: &str, new: &str) -> OperationResultDto {
        let response = self
            .user(Request::FilesEdit(FilesEditParams {
                reason: None,
                target: self.target(rel_path),
                expected_hash: self.metadata(rel_path).await,
                edits: vec![TextEdit {
                    old_text: old.to_owned(),
                    new_text: new.to_owned(),
                }],
                replace_all: None,
                confirm_no_snapshot: false,
                dry_run: false,
            }))
            .await
            .unwrap();
        let Response::FilesEdit(result) = response else {
            panic!("wrong response: {response:?}");
        };
        result
    }

    async fn create(&self, rel_path: &str, content: &str) -> OperationResultDto {
        let response = self
            .user(Request::FilesCreate(FilesCreateParams {
                reason: None,
                target: self.target(rel_path),
                kind: CreateKind::File,
                content: Some(content.to_owned()),
                conflict: ConflictPolicy::Fail,
                confirm_no_snapshot: false,
                dry_run: false,
            }))
            .await
            .unwrap();
        let Response::FilesCreate(result) = response else {
            panic!("wrong response: {response:?}");
        };
        result
    }

    fn undo_reason(error: &NexusError) -> &str {
        error
            .details
            .as_ref()
            .and_then(|details| details["reason"].as_str())
            .unwrap_or("")
    }
}

fn user() -> RequestContext {
    RequestContext::new(
        Principal::UserDesktop,
        SessionId::new(),
        ClientInfo::new("undo-test", "0.0.0"),
    )
}

#[tokio::test]
async fn edit_then_undo_restores_the_original_content_and_hash() {
    let setup = Setup::new().await;
    let original = setup.metadata(r"docs\a.txt").await;
    let edit = setup.edit(r"docs\a.txt", "alpha", "omega").await;
    assert_eq!(
        fs::read_to_string(setup.folder.join(r"docs\a.txt")).unwrap(),
        "omega"
    );

    let undo = setup.undo(edit.op_id).await.unwrap();
    assert_eq!(undo.status, OperationStatusDto::Succeeded);
    assert_eq!(
        fs::read_to_string(setup.folder.join(r"docs\a.txt")).unwrap(),
        "alpha"
    );
    assert_eq!(setup.metadata(r"docs\a.txt").await, original);

    let stored = setup.get(edit.op_id).await.operation;
    assert_eq!(stored.operation.status, OperationStatusDto::Undone);
    assert_eq!(stored.operation.undone_by, Some(undo.op_id));
    assert_eq!(stored.operation.kind, OperationKindDto::Edit);

    let error = setup.undo(edit.op_id).await.unwrap_err();
    assert_eq!(error.code, ErrorCode::UndoNotPossible);
    assert_eq!(Setup::undo_reason(&error), "already_undone");
    setup.close().await;
}

#[tokio::test]
async fn an_externally_changed_file_blocks_the_undo_without_changing_it() {
    let setup = Setup::new().await;
    let edit = setup.edit(r"docs\a.txt", "alpha", "omega").await;
    fs::write(setup.folder.join(r"docs\a.txt"), "changed outside").unwrap();

    let error = setup.undo(edit.op_id).await.unwrap_err();
    assert_eq!(error.code, ErrorCode::UndoNotPossible);
    assert_eq!(Setup::undo_reason(&error), "changed_since");
    assert_eq!(
        fs::read_to_string(setup.folder.join(r"docs\a.txt")).unwrap(),
        "changed outside"
    );
    setup.close().await;
}

#[tokio::test]
async fn undo_of_rename_and_move_restores_the_old_path() {
    let setup = Setup::new().await;
    let rename = setup
        .operation(Request::FilesRename(FilesRenameParams {
            reason: None,
            target: setup.target(r"docs\a.txt"),
            new_name: "renamed.txt".to_owned(),
            dry_run: false,
        }))
        .await
        .unwrap();
    setup.undo(rename.op_id).await.unwrap();
    assert!(setup.folder.join(r"docs\a.txt").exists());
    assert!(!setup.folder.join(r"docs\renamed.txt").exists());

    let moved = setup
        .operation(Request::FilesMove(FilesMoveParams {
            reason: None,
            targets: vec![setup.target(r"source\one.txt")],
            target_dir: setup.target("dest"),
            conflict: ConflictPolicy::Fail,
            confirm_no_snapshot: false,
            dry_run: false,
        }))
        .await
        .unwrap();
    assert!(setup.folder.join(r"dest\one.txt").exists());
    setup.undo(moved.op_id).await.unwrap();
    assert!(setup.folder.join(r"source\one.txt").exists());
    assert!(!setup.folder.join(r"dest\one.txt").exists());
    setup.close().await;
}

#[tokio::test]
async fn undo_of_create_and_copy_moves_the_new_entry_to_the_recycle_bin() {
    let setup = Setup::new().await;
    let created = setup.create("new.txt", "new").await;
    assert!(setup.folder.join("new.txt").exists());
    setup.undo(created.op_id).await.unwrap();
    assert!(!setup.folder.join("new.txt").exists());

    let copied = setup
        .operation(Request::FilesCopy(FilesCopyParams {
            reason: None,
            targets: vec![setup.target(r"source\two.txt")],
            target_dir: setup.target("dest"),
            conflict: ConflictPolicy::Fail,
            confirm_no_snapshot: false,
            dry_run: false,
        }))
        .await
        .unwrap();
    assert!(setup.folder.join(r"dest\two.txt").exists());
    setup.undo(copied.op_id).await.unwrap();
    assert!(!setup.folder.join(r"dest\two.txt").exists());
    assert!(setup.folder.join(r"source\two.txt").exists());
    setup.close().await;
}

#[tokio::test]
async fn undo_of_a_deletion_explains_the_recycle_bin() {
    let setup = Setup::new().await;
    let deleted = setup
        .operation(Request::FilesDelete(FilesDeleteParams {
            targets: vec![setup.target(r"docs\b.txt")],
            dry_run: false,
        }))
        .await
        .unwrap();
    let error = setup.undo(deleted.op_id).await.unwrap_err();
    assert_eq!(error.code, ErrorCode::UndoNotPossible);
    assert_eq!(Setup::undo_reason(&error), "restore_from_recycle_bin");
    setup.close().await;
}

#[tokio::test]
async fn a_taken_old_path_blocks_the_undo() {
    let setup = Setup::new().await;
    let rename = setup
        .operation(Request::FilesRename(FilesRenameParams {
            reason: None,
            target: setup.target(r"docs\a.txt"),
            new_name: "renamed.txt".to_owned(),
            dry_run: false,
        }))
        .await
        .unwrap();
    fs::write(setup.folder.join(r"docs\a.txt"), "taken again").unwrap();
    let error = setup.undo(rename.op_id).await.unwrap_err();
    assert_eq!(error.code, ErrorCode::UndoNotPossible);
    assert_eq!(Setup::undo_reason(&error), "target_exists");
    assert!(setup.folder.join(r"docs\renamed.txt").exists());
    setup.close().await;
}

#[tokio::test]
async fn a_missing_snapshot_blocks_the_restore() {
    let setup = Setup::new().await;
    let edit = setup.edit(r"docs\a.txt", "alpha", "omega").await;
    let item = {
        let mut conn = setup.db.read().await.unwrap();
        operations::items(&mut conn, edit.op_id)
            .await
            .unwrap()
            .into_iter()
            .next()
            .unwrap()
    };
    let snapshot_id = item.snapshot_id.expect("the edit has a snapshot");
    setup
        .db
        .write(async |conn| {
            sqlx::query("UPDATE snapshots SET state = 'missing' WHERE snapshot_id = ?1")
                .bind(&snapshot_id)
                .execute(conn)
                .await?;
            Ok(())
        })
        .await
        .unwrap();
    let error = setup.undo(edit.op_id).await.unwrap_err();
    assert_eq!(error.code, ErrorCode::UndoNotPossible);
    assert_eq!(Setup::undo_reason(&error), "snapshot_missing");
    assert_eq!(
        fs::read_to_string(setup.folder.join(r"docs\a.txt")).unwrap(),
        "omega"
    );
    setup.close().await;
}

#[tokio::test]
async fn replacing_a_file_takes_a_snapshot_and_can_be_undone() {
    let setup = Setup::new().await;
    let original = setup.metadata(r"docs\a.txt").await;
    let replaced = setup
        .operation(Request::FilesCreate(FilesCreateParams {
            reason: None,
            target: setup.target(r"docs\a.txt"),
            kind: CreateKind::File,
            content: Some("new content".to_owned()),
            conflict: ConflictPolicy::Replace,
            confirm_no_snapshot: false,
            dry_run: false,
        }))
        .await
        .unwrap();
    assert_eq!(
        fs::read_to_string(setup.folder.join(r"docs\a.txt")).unwrap(),
        "new content"
    );
    setup.undo(replaced.op_id).await.unwrap();
    assert_eq!(
        fs::read_to_string(setup.folder.join(r"docs\a.txt")).unwrap(),
        "alpha"
    );
    assert_eq!(setup.metadata(r"docs\a.txt").await, original);

    // A copy over an existing file keeps the old content in a snapshot as well.
    fs::write(setup.folder.join(r"dest\two.txt"), "old copy").unwrap();
    let copied = setup
        .operation(Request::FilesCopy(FilesCopyParams {
            reason: None,
            targets: vec![setup.target(r"source\two.txt")],
            target_dir: setup.target("dest"),
            conflict: ConflictPolicy::Replace,
            confirm_no_snapshot: false,
            dry_run: false,
        }))
        .await
        .unwrap();
    assert_eq!(
        fs::read_to_string(setup.folder.join(r"dest\two.txt")).unwrap(),
        "two"
    );
    setup.undo(copied.op_id).await.unwrap();
    assert_eq!(
        fs::read_to_string(setup.folder.join(r"dest\two.txt")).unwrap(),
        "old copy"
    );

    // A move over an existing file restores both the source and the replaced target.
    fs::write(setup.folder.join(r"dest\one.txt"), "old move").unwrap();
    let moved = setup
        .operation(Request::FilesMove(FilesMoveParams {
            reason: None,
            targets: vec![setup.target(r"source\one.txt")],
            target_dir: setup.target("dest"),
            conflict: ConflictPolicy::Replace,
            confirm_no_snapshot: false,
            dry_run: false,
        }))
        .await
        .unwrap();
    assert_eq!(
        fs::read_to_string(setup.folder.join(r"dest\one.txt")).unwrap(),
        "one"
    );
    setup.undo(moved.op_id).await.unwrap();
    assert_eq!(
        fs::read_to_string(setup.folder.join(r"source\one.txt")).unwrap(),
        "one"
    );
    assert_eq!(
        fs::read_to_string(setup.folder.join(r"dest\one.txt")).unwrap(),
        "old move"
    );

    // A folder can never be replaced.
    let error = setup
        .operation(Request::FilesCreate(FilesCreateParams {
            reason: None,
            target: setup.target("docs"),
            kind: CreateKind::File,
            content: Some("no".to_owned()),
            conflict: ConflictPolicy::Replace,
            confirm_no_snapshot: false,
            dry_run: false,
        }))
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::NotSupported);
    assert!(setup.folder.join("docs").is_dir());
    setup.close().await;
}

#[tokio::test]
async fn history_and_get_show_the_recorded_operations() {
    let setup = Setup::new().await;
    let created = setup.create("history.txt", "content").await;
    let history = setup.history().await;
    assert!(
        history
            .operations
            .iter()
            .any(|operation| operation.op_id == created.op_id)
    );
    let detail = setup.get(created.op_id).await.operation;
    assert_eq!(detail.items.len(), 1);
    assert_eq!(
        detail.items[0].status,
        nexus_protocol::OperationItemStatusDto::Done
    );
    assert_eq!(detail.operation.kind, OperationKindDto::CreateFile);
    setup.close().await;
}

#[tokio::test]
async fn agents_may_not_undo() {
    let setup = Setup::new().await;
    let created = setup.create("agent.txt", "content").await;
    let agent = RequestContext::new(
        Principal::Agent("test-agent".to_owned()),
        SessionId::new(),
        ClientInfo::new("undo-test", "0.0.0"),
    );
    let error = setup
        .core
        .handle(
            &agent,
            Request::OpsUndo(OpsUndoParams {
                reason: None,
                op_id: created.op_id,
                dry_run: false,
            }),
        )
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::PermissionDenied);
    assert!(setup.folder.join("agent.txt").exists());
    setup.close().await;
}
