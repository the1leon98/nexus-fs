//! Round trips through the typed repository functions and transaction behaviour.

#![allow(clippy::unwrap_used)]

mod common;

use nexus_db::DbError;
use nexus_db::repo::audit::{self, AuditEventType, NewAuditEvent};
use nexus_db::repo::operations::{self, NewOperation, OperationKind, OperationStatus};
use nexus_db::repo::roots::{self, RootKind, RootStatus};
use nexus_db::repo::settings::{self, Setting};
use nexus_db::repo::volumes::{self, FsType};
use nexus_protocol::{OperationId, RootId};
use serde_json::json;

#[tokio::test]
async fn volumes_round_trip_for_every_file_system() {
    let (dir, db) = common::migrated_db().await;
    db.write(async |conn| {
        let mut volume = common::volume();
        volumes::insert(conn, &volume).await?;
        for fs_type in [
            FsType::Ntfs,
            FsType::Refs,
            FsType::ExFat,
            FsType::Fat32,
            FsType::Other,
        ] {
            volume.fs_type = fs_type;
            volume.label = None;
            volume.is_removable = true;
            volume.last_seen_at += 1;
            assert!(volumes::update(conn, &volume).await?);
            assert_eq!(
                volumes::get(conn, common::VOLUME_ID).await?,
                Some(volume.clone())
            );
        }
        volume.volume_id = "missing".to_owned();
        assert!(!volumes::update(conn, &volume).await?);
        assert_eq!(volumes::get(conn, "missing").await?, None);
        assert_eq!(volumes::list(conn).await?.len(), 1);
        Ok(())
    })
    .await
    .unwrap();

    common::close(dir, db).await;
}

#[tokio::test]
async fn roots_round_trip() {
    let (dir, db) = common::migrated_db().await;
    db.write(async |conn| {
        volumes::insert(conn, &common::volume()).await?;
        let mut first = common::root("Projects");
        let mut second = common::root("Grüße");
        second.created_at += 1;
        roots::insert(conn, &second).await?;
        roots::insert(conn, &first).await?;
        assert_eq!(roots::list(conn).await?, [first.clone(), second.clone()]);

        let stored: String = sqlx::query_scalar("SELECT root_id FROM storage_roots LIMIT 1")
            .fetch_one(&mut *conn)
            .await?;
        assert_eq!(stored.len(), 36);
        assert_eq!(stored, stored.to_lowercase());

        for status in [
            RootStatus::Offline,
            RootStatus::Error,
            RootStatus::Scanning,
            RootStatus::Online,
        ] {
            first.status = status;
            first.kind = RootKind::Managed;
            first.ai_cloud_allowed = true;
            first.last_full_scan_at = Some(5_000);
            first.updated_at += 1;
            assert!(roots::update(conn, &first).await?);
            assert_eq!(roots::get(conn, first.root_id).await?, Some(first.clone()));
        }

        assert!(roots::delete(conn, first.root_id).await?);
        assert!(!roots::delete(conn, first.root_id).await?);
        assert!(!roots::update(conn, &first).await?);
        assert_eq!(roots::get(conn, RootId::new()).await?, None);
        assert_eq!(roots::list(conn).await?, [second]);
        Ok(())
    })
    .await
    .unwrap();

    common::close(dir, db).await;
}

#[tokio::test]
async fn invalid_stored_identifier_is_an_error() {
    let (dir, db) = common::migrated_db().await;
    let error = db
        .write(async |conn| {
            volumes::insert(conn, &common::volume()).await?;
            roots::insert(conn, &common::root("Projects")).await?;
            sqlx::query("UPDATE storage_roots SET root_id = 'not-a-uuid'")
                .execute(&mut *conn)
                .await?;
            roots::list(conn).await
        })
        .await
        .unwrap_err();
    assert!(
        matches!(&error, DbError::Sqlx(sqlx::Error::ColumnDecode { index, .. }) if index == "root_id"),
        "{error:?}"
    );

    common::close(dir, db).await;
}

#[tokio::test]
async fn settings_round_trip() {
    let (dir, db) = common::migrated_db().await;
    db.write(async |conn| {
        let mut setting = Setting {
            key: "ui.columns".to_owned(),
            value: json!({ "name": true, "width": [1, 2.5, null] }),
            updated_at: 1,
        };
        settings::insert(conn, &setting).await?;
        assert_eq!(
            settings::get(conn, "ui.columns").await?,
            Some(setting.clone())
        );
        setting.value = json!(null);
        setting.updated_at = 2;
        assert!(settings::update(conn, &setting).await?);
        assert_eq!(settings::list(conn).await?, [setting.clone()]);
        setting.key = "missing".to_owned();
        assert!(!settings::update(conn, &setting).await?);
        assert_eq!(settings::get(conn, "missing").await?, None);
        Ok(())
    })
    .await
    .unwrap();

    common::close(dir, db).await;
}

#[tokio::test]
async fn audit_events_are_listed_newest_first_in_pages() {
    let (dir, db) = common::migrated_db().await;
    let types = [
        AuditEventType::ToolCall,
        AuditEventType::OpExecuted,
        AuditEventType::OpFailed,
        AuditEventType::PermissionDenied,
        AuditEventType::ApprovalDecided,
        AuditEventType::SettingsChanged,
        AuditEventType::TagsChanged,
        AuditEventType::UiChanged,
        AuditEventType::GrantChanged,
        AuditEventType::ProviderUsed,
        AuditEventType::CloudTransfer,
        AuditEventType::RootChanged,
        AuditEventType::Recovery,
    ];
    let operation_id = OperationId::new();
    db.write(async |conn| {
        operations::create(
            conn,
            &NewOperation {
                op_id: operation_id,
                kind: OperationKind::Write,
                status: OperationStatus::Running,
                principal: "user:desktop".to_owned(),
                session_id: "session-1".to_owned(),
                root_id: None,
                summary: "audit fixture".to_owned(),
                request: json!({}),
                created_at: 1_000,
                undo_of: None,
            },
        )
        .await?;
        let mut expected = Vec::new();
        for (index, event_type) in types.into_iter().enumerate() {
            let event = NewAuditEvent {
                ts: 1_000,
                principal: "user:desktop".to_owned(),
                event_type,
                op_id: (index % 2 == 0).then_some(operation_id),
                target: Some(r"D:\Projects".to_owned()),
                details: (index % 3 == 0).then(|| json!({ "index": index })),
            };
            expected.push((audit::insert(conn, &event).await?, event));
        }
        expected.reverse();

        let first = audit::list(conn, None, 6).await?;
        let second = audit::list(conn, Some(first[5].event_id), 100).await?;
        let listed: Vec<_> = first
            .into_iter()
            .chain(second)
            .map(|row| (row.event_id, row.event))
            .collect();
        assert_eq!(listed, expected);
        Ok(())
    })
    .await
    .unwrap();

    common::close(dir, db).await;
}

#[tokio::test]
async fn failed_transaction_is_rolled_back_and_the_writer_stays_usable() {
    let (dir, db) = common::migrated_db().await;
    let error = db
        .write(async |conn| {
            volumes::insert(conn, &common::volume()).await?;
            volumes::insert(conn, &common::volume()).await
        })
        .await
        .unwrap_err();
    assert!(error.to_string().contains("UNIQUE"), "{error}");
    let mut reader = db.read().await.unwrap();
    assert!(volumes::list(&mut reader).await.unwrap().is_empty());

    db.write(async |conn| volumes::insert(conn, &common::volume()).await)
        .await
        .unwrap();
    assert_eq!(volumes::list(&mut reader).await.unwrap().len(), 1);

    drop(reader);
    common::close(dir, db).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn concurrent_writers_are_serialized() {
    let (_dir, db) = common::migrated_db().await;
    // `tokio::spawn` also proves that `write` can be used from `Send` futures.
    let tasks: Vec<_> = (0..20)
        .map(|index| {
            let db = db.clone();
            tokio::spawn(async move {
                let setting = Setting {
                    key: format!("key.{index}"),
                    value: json!(index),
                    updated_at: 1,
                };
                db.write(async |conn| settings::insert(conn, &setting).await)
                    .await
            })
        })
        .collect();
    for task in tasks {
        task.await.unwrap().unwrap();
    }
    let mut reader = db.read().await.unwrap();
    assert_eq!(settings::list(&mut reader).await.unwrap().len(), 20);
}
