//! Typed repositories for operations, snapshots and projects (S5-01).

#![allow(clippy::unwrap_used)]

mod common;

use nexus_db::DbError;
use nexus_db::repo::operations::{
    self, ItemCompletion, ItemStatus, NewOperation, NewOperationItem, OperationAction,
    OperationCursor, OperationFilter, OperationKind, OperationStatus,
};
use nexus_db::repo::projects::{self, NewProject, ProjectChanges, ProjectFileRole};
use nexus_db::repo::snapshots::{self, NewSnapshot, SnapshotState};
use nexus_protocol::{FileId, OperationId};
use serde_json::json;

fn new_operation(op_id: OperationId, status: OperationStatus, created_at: i64) -> NewOperation {
    NewOperation {
        op_id,
        kind: OperationKind::Write,
        status,
        principal: "user:desktop".to_owned(),
        session_id: "session-1".to_owned(),
        root_id: None,
        summary: "Three files into the archive".to_owned(),
        request: json!({ "files": 3 }),
        created_at,
        undo_of: None,
    }
}

#[tokio::test]
async fn operations_are_created_and_listed_by_status_principal_and_time() {
    let (dir, db) = common::migrated_db().await;
    let first = OperationId::new();
    let second = OperationId::new();
    let third = OperationId::new();
    db.write(async |conn| {
        operations::create(conn, &new_operation(first, OperationStatus::Running, 1_000)).await?;
        operations::create(
            conn,
            &new_operation(second, OperationStatus::Succeeded, 2_000),
        )
        .await?;
        operations::create(
            conn,
            &NewOperation {
                principal: "user:cli".to_owned(),
                kind: OperationKind::Copy,
                ..new_operation(third, OperationStatus::PendingApproval, 3_000)
            },
        )
        .await?;
        Ok(())
    })
    .await
    .unwrap();

    let mut conn = db.read().await.unwrap();
    let all = operations::list(&mut conn, &OperationFilter::default(), None, 2)
        .await
        .unwrap();
    assert_eq!(
        all.iter()
            .map(|operation| operation.op_id)
            .collect::<Vec<_>>(),
        [third, second],
        "newest first, one page of two"
    );
    let next = operations::list(
        &mut conn,
        &OperationFilter::default(),
        Some(&OperationCursor {
            created_at: all[1].created_at,
            op_id: all[1].op_id,
        }),
        2,
    )
    .await
    .unwrap();
    assert_eq!(
        next.iter()
            .map(|operation| operation.op_id)
            .collect::<Vec<_>>(),
        [first]
    );

    let by_status = operations::list(
        &mut conn,
        &OperationFilter {
            status: Some(OperationStatus::Succeeded),
            ..OperationFilter::default()
        },
        None,
        10,
    )
    .await
    .unwrap();
    assert_eq!(by_status.len(), 1);
    assert_eq!(by_status[0].request, json!({ "files": 3 }));

    let by_principal = operations::list(
        &mut conn,
        &OperationFilter {
            principal: Some("user:cli"),
            ..OperationFilter::default()
        },
        None,
        10,
    )
    .await
    .unwrap();
    assert_eq!(by_principal.len(), 1);
    assert_eq!(by_principal[0].kind, OperationKind::Copy);

    let by_time = operations::list(
        &mut conn,
        &OperationFilter {
            created_after: Some(2_000),
            created_before: Some(2_000),
            ..OperationFilter::default()
        },
        None,
        10,
    )
    .await
    .unwrap();
    assert_eq!(by_time.len(), 1);
    assert_eq!(by_time[0].op_id, second);
    drop(conn);
    common::close(dir, db).await;
}

#[tokio::test]
async fn only_the_documented_status_transitions_are_allowed() {
    let (dir, db) = common::migrated_db().await;
    let allowed = [
        (OperationStatus::PendingApproval, OperationStatus::Approved),
        (OperationStatus::PendingApproval, OperationStatus::Rejected),
        (OperationStatus::PendingApproval, OperationStatus::Expired),
        (OperationStatus::Approved, OperationStatus::Running),
        (OperationStatus::Running, OperationStatus::Succeeded),
        (OperationStatus::Running, OperationStatus::Failed),
        (OperationStatus::Running, OperationStatus::PartiallyFailed),
        (OperationStatus::Succeeded, OperationStatus::Undone),
    ];
    for (from, to) in allowed {
        let op_id = OperationId::new();
        db.write(async |conn| {
            operations::create(conn, &new_operation(op_id, from, 1)).await?;
            let changed = operations::transition(conn, op_id, to, 2).await?;
            assert_eq!(changed.status, to);
            if to == OperationStatus::Running {
                assert_eq!(changed.started_at, Some(2));
            }
            if to.is_final() {
                assert_eq!(changed.finished_at, Some(2));
            }
            Ok(())
        })
        .await
        .unwrap();
    }

    let forbidden = [
        (OperationStatus::Succeeded, OperationStatus::Running),
        (OperationStatus::Failed, OperationStatus::Succeeded),
        (OperationStatus::Undone, OperationStatus::Succeeded),
        (OperationStatus::Previewed, OperationStatus::Running),
    ];
    for (from, to) in forbidden {
        let op_id = OperationId::new();
        db.write(async |conn| {
            operations::create(conn, &new_operation(op_id, from, 1)).await?;
            Ok(())
        })
        .await
        .unwrap();
        let error = db
            .write(async |conn| {
                operations::transition(conn, op_id, to, 2).await?;
                Ok(())
            })
            .await
            .unwrap_err();
        assert!(
            matches!(error, DbError::InvalidTransition { .. }),
            "{from:?} -> {to:?} gave {error:?}"
        );
        let mut conn = db.read().await.unwrap();
        assert_eq!(
            operations::get(&mut conn, op_id)
                .await
                .unwrap()
                .unwrap()
                .status,
            from,
            "the rejected transition changed nothing"
        );
    }

    // SQLite rejects values that DATABASE.md does not allow even without the typed API.
    let error = db
        .write(async |conn| {
            sqlx::query(
                "INSERT INTO operations (op_id, kind, status, principal, session_id, summary, \
                 request_json, created_at) VALUES \
                 ('0190a0b0-0000-7000-8000-0000000000aa', 'write', 'unknown', 'user:desktop', \
                  's', 'x', '{}', 1)",
            )
            .execute(&mut *conn)
            .await?;
            Ok(())
        })
        .await
        .unwrap_err();
    assert!(matches!(error, DbError::Sqlx(_)), "{error:?}");
    common::close(dir, db).await;
}

#[tokio::test]
async fn items_are_written_before_the_change_and_finished_after_it() {
    let (dir, db) = common::migrated_db().await;
    let op_id = OperationId::new();
    let snapshot_id = "0190a0b0-0000-7000-8000-0000000000b1";
    db.write(async |conn| {
        operations::create(conn, &new_operation(op_id, OperationStatus::Running, 1)).await?;
        snapshots::create(
            conn,
            &NewSnapshot {
                snapshot_id,
                op_id,
                entry_uid: None,
                original_path: r"D:\notes.txt",
                store_rel_path: r"2026\notes.txt",
                size: 12,
                hash: b"hash",
                created_at: 1,
                expires_at: 10,
            },
        )
        .await?;
        let entry_uid = FileId::new();
        let item_id = operations::add_item(
            conn,
            &NewOperationItem {
                op_id,
                seq: 0,
                action: OperationAction::Write,
                entry_uid: Some(entry_uid),
                src_path: Some(r"D:\notes.txt"),
                dst_path: None,
                pre_hash: Some(b"old"),
                pre_size: Some(12),
                pre_mtime: Some(5),
                snapshot_id: Some(snapshot_id),
            },
        )
        .await?;
        let pending = operations::items(conn, op_id).await?;
        assert_eq!(pending[0].status, ItemStatus::Pending);
        assert_eq!(pending[0].entry_uid, Some(entry_uid));
        assert_eq!(pending[0].snapshot_id.as_deref(), Some(snapshot_id));

        assert!(
            operations::finish_item(
                conn,
                item_id,
                &ItemCompletion {
                    status: ItemStatus::Done,
                    post_hash: Some(b"new"),
                    post_size: Some(13),
                    post_mtime: Some(6),
                    error_code: None,
                },
            )
            .await?
        );
        let done = operations::items(conn, op_id).await?;
        assert_eq!(done[0].status, ItemStatus::Done);
        assert_eq!(done[0].post_hash.as_deref(), Some(b"new".as_slice()));
        Ok(())
    })
    .await
    .unwrap();

    // A second item with the same sequence number is rejected.
    let error = db
        .write(async |conn| {
            operations::add_item(
                conn,
                &NewOperationItem {
                    op_id,
                    seq: 0,
                    action: OperationAction::Mkdir,
                    entry_uid: None,
                    src_path: None,
                    dst_path: Some("folder"),
                    pre_hash: None,
                    pre_size: None,
                    pre_mtime: None,
                    snapshot_id: None,
                },
            )
            .await?;
            Ok(())
        })
        .await
        .unwrap_err();
    assert!(matches!(error, DbError::Sqlx(_)), "{error:?}");
    common::close(dir, db).await;
}

#[tokio::test]
async fn snapshots_are_listed_by_expiry_and_size_and_change_state() {
    let (dir, db) = common::migrated_db().await;
    let op_id = OperationId::new();
    db.write(async |conn| {
        operations::create(conn, &new_operation(op_id, OperationStatus::Running, 1)).await?;
        for (index, (size, expires_at)) in [(10_i64, 50_i64), (30, 10), (20, 100)]
            .into_iter()
            .enumerate()
        {
            snapshots::create(
                conn,
                &NewSnapshot {
                    snapshot_id: &format!("0190a0b0-0000-7000-8000-0000000000c{index}"),
                    op_id,
                    entry_uid: None,
                    original_path: "D:\\a.txt",
                    store_rel_path: "a.txt",
                    size,
                    hash: b"h",
                    created_at: i64::try_from(index).unwrap(),
                    expires_at,
                },
            )
            .await?;
        }
        let expired = snapshots::expired(conn, 50, 10).await?;
        assert_eq!(
            expired
                .iter()
                .map(|snapshot| snapshot.size)
                .collect::<Vec<_>>(),
            [30, 10],
            "expired first by expiry"
        );
        let by_size = snapshots::by_size(conn, 2).await?;
        assert_eq!(
            by_size
                .iter()
                .map(|snapshot| snapshot.size)
                .collect::<Vec<_>>(),
            [30, 20]
        );
        assert!(snapshots::set_state(conn, &expired[0].snapshot_id, SnapshotState::Purged).await?);
        let changed = snapshots::get(conn, &expired[0].snapshot_id)
            .await?
            .unwrap();
        assert_eq!(changed.state, SnapshotState::Purged);
        assert_eq!(snapshots::of_operation(conn, op_id).await?.len(), 3);
        Ok(())
    })
    .await
    .unwrap();

    let error = db
        .write(async |conn| {
            snapshots::set_state(
                conn,
                "0190a0b0-0000-7000-8000-0000000000c0",
                SnapshotState::Missing,
            )
            .await?;
            sqlx::query("UPDATE snapshots SET state = 'lost' WHERE size = 30")
                .execute(&mut *conn)
                .await?;
            Ok(())
        })
        .await
        .unwrap_err();
    assert!(matches!(error, DbError::Sqlx(_)), "{error:?}");
    common::close(dir, db).await;
}

#[tokio::test]
async fn projects_are_created_changed_and_carry_files() {
    let (dir, db) = common::migrated_db().await;
    let project_id = "0190a0b0-0000-7000-8000-0000000000d1";
    let root_id = nexus_protocol::RootId::new();
    let entry = common::entry(
        root_id,
        None,
        "a.txt",
        nexus_db::repo::entries::EntryKind::File,
    );
    let entry_id = db
        .write(async |conn| {
            // storage_roots is not needed for `primary_root_id = NULL`, but the entry needs its root.
            sqlx::query(
                "INSERT OR IGNORE INTO volumes (volume_id, serial, fs_type, label, \
                 last_mount_point, supports_file_ids, is_removable, last_seen_at) \
                 VALUES (?1, 1, 'NTFS', NULL, NULL, 1, 0, 1)",
            )
            .bind(common::VOLUME_ID)
            .execute(&mut *conn)
            .await?;
            sqlx::query(
                "INSERT OR IGNORE INTO storage_roots (root_id, kind, display_name, volume_id, \
                 rel_path, rel_path_key, status, created_at, updated_at) \
                 VALUES (?1, 'native', 'Projects', ?2, 'Projects', 'PROJECTS', 'online', 1, 1)",
            )
            .bind(root_id.to_string())
            .bind(common::VOLUME_ID)
            .execute(&mut *conn)
            .await?;
            let root_entry =
                common::entry(root_id, None, "", nexus_db::repo::entries::EntryKind::Dir);
            common::insert_entry(conn, &root_entry).await;
            let entry_id = common::insert_entry(conn, &entry).await;
            projects::create(
                conn,
                &NewProject {
                    project_id,
                    name: "Brand",
                    name_key: "BRAND",
                    description: Some("Launch"),
                    ai_context: Some("Keep the tone calm."),
                    primary_root_id: None,
                    created_at: 1,
                    updated_at: 1,
                },
            )
            .await?;
            projects::add_file(conn, project_id, entry_id, ProjectFileRole::Member, 2).await?;
            projects::add_file(conn, project_id, entry_id, ProjectFileRole::KeyFile, 3).await?;
            Ok(entry_id)
        })
        .await
        .unwrap();

    let mut conn = db.read().await.unwrap();
    let project = projects::get(&mut conn, project_id).await.unwrap().unwrap();
    assert_eq!(project.name, "Brand");
    assert_eq!(project.ai_context.as_deref(), Some("Keep the tone calm."));
    let files = projects::files(&mut conn, project_id).await.unwrap();
    assert_eq!(
        files,
        [projects::ProjectFile {
            entry_id,
            role: ProjectFileRole::KeyFile,
            added_at: 2,
        }]
    );
    drop(conn);

    db.write(async |conn| {
        assert!(
            projects::update(
                conn,
                project_id,
                &ProjectChanges {
                    name: Some("Brand 2027"),
                    name_key: Some("BRAND 2027"),
                    description: Some(None),
                    ai_context: None,
                    primary_root_id: None,
                    updated_at: 5,
                },
            )
            .await?
        );
        assert!(projects::remove_file(conn, project_id, entry_id).await?);
        Ok(())
    })
    .await
    .unwrap();
    let mut conn = db.read().await.unwrap();
    let changed = projects::get(&mut conn, project_id).await.unwrap().unwrap();
    assert_eq!(changed.name, "Brand 2027");
    assert_eq!(changed.description, None);
    assert!(
        projects::files(&mut conn, project_id)
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(projects::list(&mut conn).await.unwrap().len(), 1);
    drop(conn);

    let error = db
        .write(async |conn| {
            projects::create(
                conn,
                &NewProject {
                    project_id: "0190a0b0-0000-7000-8000-0000000000d2",
                    name: "Brand 2027",
                    name_key: "BRAND 2027",
                    description: None,
                    ai_context: None,
                    primary_root_id: None,
                    created_at: 1,
                    updated_at: 1,
                },
            )
            .await?;
            Ok(())
        })
        .await
        .unwrap_err();
    assert!(error.is_unique_violation(), "{error:?}");
    common::close(dir, db).await;
}

#[tokio::test]
async fn an_operation_can_be_purged_while_its_audit_events_stay_unchanged() {
    use nexus_db::repo::audit::{self, AuditEventType, NewAuditEvent};

    let (_dir, db) = common::migrated_db().await;
    let op_id = OperationId::new();
    db.write(async |conn| {
        operations::create(
            conn,
            &new_operation(op_id, OperationStatus::Succeeded, 1_000),
        )
        .await?;
        audit::insert(
            conn,
            &NewAuditEvent {
                ts: 1_000,
                principal: "user:desktop".to_owned(),
                event_type: AuditEventType::OpExecuted,
                op_id: Some(op_id),
                target: None,
                details: None,
            },
        )
        .await?;
        Ok(())
    })
    .await
    .unwrap();

    // The retention job removes old operations (DATABASE.md 6.8). The append-only audit log must
    // not block that, and it keeps the operation id exactly as it was written.
    db.write(async |conn| {
        sqlx::query("DELETE FROM operations WHERE op_id = ?")
            .bind(op_id.to_string())
            .execute(&mut *conn)
            .await?;
        Ok(())
    })
    .await
    .unwrap();

    let mut conn = db.read().await.unwrap();
    let events = audit::list(&mut conn, None, 10).await.unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].event.op_id, Some(op_id));
}
