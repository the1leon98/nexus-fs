//! Repositories and constraints for agent profiles, grants and approvals (migration 0005).

#![allow(clippy::unwrap_used)]

mod common;

use nexus_db::DbError;
use nexus_db::repo::agents::{self, AgentProfile};
use nexus_db::repo::approvals::{self, ApprovalRisk, ApprovalStatus, NewApproval};
use nexus_db::repo::grants::{self, Grant, GrantMode, GrantPermission};
use nexus_db::repo::operations::{self, NewOperation, OperationKind, OperationStatus};
use nexus_db::repo::roots;
use nexus_protocol::{OperationId, RootId};
use serde_json::json;

fn profile(profile_id: &str) -> AgentProfile {
    AgentProfile {
        profile_id: profile_id.to_owned(),
        display_name: "Coding agent".to_owned(),
        enabled: true,
        rate_limit_per_min: 120,
        max_read_bytes: 1_048_576,
        created_at: 1_000,
        updated_at: 1_000,
    }
}

fn grant(principal: &str, root_id: RootId, permission: GrantPermission, mode: GrantMode) -> Grant {
    Grant {
        principal: principal.to_owned(),
        root_id,
        permission,
        mode,
        created_at: 2_000,
    }
}

async fn seeded_root() -> (tempfile::TempDir, nexus_db::Db, RootId) {
    let (dir, db) = common::migrated_db().await;
    db.write(async |conn| {
        nexus_db::repo::volumes::insert(conn, &common::volume()).await?;
        let root = common::root("Projects");
        roots::insert(conn, &root).await?;
        Ok(root.root_id)
    })
    .await
    .map(|root_id| (dir, db, root_id))
    .unwrap()
}

async fn rejects(db: &nexus_db::Db, sql: &'static str, expected: &str) -> String {
    let outcome = db
        .write(async |conn| {
            sqlx::query(sql).execute(&mut *conn).await?;
            Ok(())
        })
        .await;
    let error = outcome.expect_err(sql);
    let message = error.to_string();
    assert!(message.contains(expected), "{sql}\n  -> {message}");
    message
}

#[tokio::test]
async fn profiles_are_stored_listed_updated_and_deleted() {
    let (dir, db) = common::migrated_db().await;
    let first = profile("coding-agent");
    let second = profile("review-bot");
    db.write(async |conn| {
        agents::insert(conn, &first).await?;
        agents::insert(conn, &second).await
    })
    .await
    .unwrap();

    let mut conn = db.read().await.unwrap();
    assert_eq!(
        agents::list(&mut conn).await.unwrap(),
        [first.clone(), second]
    );
    assert_eq!(
        agents::get(&mut conn, "coding-agent").await.unwrap(),
        Some(first.clone())
    );
    assert_eq!(agents::get(&mut conn, "missing").await.unwrap(), None);
    drop(conn);

    let mut changed = first;
    changed.display_name = "Code helper".to_owned();
    changed.enabled = false;
    changed.rate_limit_per_min = 30;
    changed.max_read_bytes = 4096;
    changed.updated_at = 3_000;
    db.write(async |conn| agents::update(conn, &changed).await)
        .await
        .unwrap();
    let mut conn = db.read().await.unwrap();
    assert_eq!(
        agents::get(&mut conn, "coding-agent").await.unwrap(),
        Some(changed)
    );
    drop(conn);

    db.write(async |conn| agents::delete(conn, "review-bot").await)
        .await
        .unwrap();
    let mut conn = db.read().await.unwrap();
    assert!(
        agents::get(&mut conn, "review-bot")
            .await
            .unwrap()
            .is_none()
    );
    drop(conn);
    common::close(dir, db).await;
}

#[tokio::test]
async fn profiles_enforce_slug_and_defaults() {
    let (dir, db, _root_id) = seeded_root().await;
    db.write(async |conn| {
        sqlx::query(
            "INSERT INTO agent_profiles (profile_id, display_name, created_at, updated_at) \
             VALUES ('default-bot', 'Bot', 1, 1)",
        )
        .execute(conn)
        .await?;
        Ok(())
    })
    .await
    .unwrap();
    let mut conn = db.read().await.unwrap();
    let stored = agents::get(&mut conn, "default-bot")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        (
            stored.enabled,
            stored.rate_limit_per_min,
            stored.max_read_bytes
        ),
        (true, 120, 1_048_576)
    );
    drop(conn);

    for (profile_id, reason) in [
        ("A", "CHECK"),
        ("Upper-Case", "CHECK"),
        ("bad_slug", "CHECK"),
        ("a-very-long-profile-identifier-over-forty-chars", "CHECK"),
        ("ok", "PRIMARY KEY"),
    ] {
        let sql = format!(
            "INSERT INTO agent_profiles (profile_id, display_name, created_at, updated_at) \
             VALUES ('{profile_id}', 'X', 1, 1)"
        );
        // The slug cases are rejected by the CHECK; the duplicate is rejected by the PK.
        let outcome = db
            .write(async |conn| {
                sqlx::query(sqlx::AssertSqlSafe(sql))
                    .execute(&mut *conn)
                    .await?;
                Ok(())
            })
            .await;
        if profile_id == "ok" {
            // First insert of "ok" succeeds; a second one is checked below.
            continue;
        }
        let message = outcome.unwrap_err().to_string();
        assert!(message.contains(reason), "{profile_id}: {message}");
    }
    // "ok" was inserted by the loop; the duplicate check is explicit.
    let duplicate = db
        .write(async |conn| {
            sqlx::query(
                "INSERT INTO agent_profiles (profile_id, display_name, created_at, updated_at) \
                 VALUES ('ok', 'Again', 1, 1)",
            )
            .execute(&mut *conn)
            .await?;
            Ok(())
        })
        .await
        .unwrap_err();
    assert!(
        duplicate.to_string().contains("UNIQUE constraint failed"),
        "{duplicate}"
    );

    rejects(
        &db,
        "INSERT INTO agent_profiles (profile_id, display_name, enabled, created_at, updated_at) \
         VALUES ('flags', 'X', 2, 1, 1)",
        "CHECK constraint failed",
    )
    .await;
    common::close(dir, db).await;
}

#[tokio::test]
async fn grants_are_per_principal_and_root_and_cascade_with_the_root() {
    let (dir, db, root_id) = seeded_root().await;
    let principal = "agent:coding-agent";
    let read_allow = grant(principal, root_id, GrantPermission::Read, GrantMode::Allow);
    let search_allow = grant(
        principal,
        root_id,
        GrantPermission::Search,
        GrantMode::Allow,
    );
    let create_approval = grant(
        principal,
        root_id,
        GrantPermission::Create,
        GrantMode::ApprovalRequired,
    );
    db.write(async |conn| {
        for row in [&read_allow, &search_allow, &create_approval] {
            grants::set(conn, row).await?;
        }
        Ok(())
    })
    .await
    .unwrap();

    let mut conn = db.read().await.unwrap();
    assert_eq!(
        grants::get(&mut conn, principal, root_id, GrantPermission::Read)
            .await
            .unwrap(),
        Some(read_allow.clone())
    );
    assert_eq!(
        grants::get(&mut conn, principal, root_id, GrantPermission::Modify)
            .await
            .unwrap(),
        None
    );
    assert_eq!(
        grants::list(&mut conn, Some(principal))
            .await
            .unwrap()
            .len(),
        3
    );
    assert_eq!(grants::list(&mut conn, None).await.unwrap().len(), 3);
    assert_eq!(
        grants::for_root(&mut conn, principal, root_id)
            .await
            .unwrap()
            .len(),
        3
    );
    drop(conn);

    // Upsert changes the mode without adding a row.
    let mut changed = create_approval.clone();
    changed.mode = GrantMode::Allow;
    db.write(async |conn| grants::set(conn, &changed).await)
        .await
        .unwrap();
    let mut conn = db.read().await.unwrap();
    assert_eq!(
        grants::get(&mut conn, principal, root_id, GrantPermission::Create)
            .await
            .unwrap()
            .unwrap()
            .mode,
        GrantMode::Allow
    );
    drop(conn);

    db.write(async |conn| {
        assert!(grants::remove(conn, principal, root_id, GrantPermission::Search).await?);
        assert!(!grants::remove(conn, principal, root_id, GrantPermission::Search).await?);
        assert_eq!(grants::clear_root(conn, principal, root_id).await?, 2);
        Ok(())
    })
    .await
    .unwrap();
    let mut conn = db.read().await.unwrap();
    assert!(grants::list(&mut conn, None).await.unwrap().is_empty());
    drop(conn);

    // Deleting the root removes its grants.
    db.write(async |conn| {
        grants::set(conn, &read_allow).await?;
        roots::delete(conn, root_id).await
    })
    .await
    .unwrap();
    let mut conn = db.read().await.unwrap();
    assert!(grants::list(&mut conn, None).await.unwrap().is_empty());
    drop(conn);
    common::close(dir, db).await;
}

#[tokio::test]
async fn trigger_rejects_filesystem_delete_for_agents_and_users_cannot_have_rows() {
    let (dir, db, root_id) = seeded_root().await;
    db.write(async |conn| {
        grants::set(
            conn,
            &grant(
                "agent:bot",
                root_id,
                GrantPermission::Move,
                GrantMode::ApprovalRequired,
            ),
        )
        .await
    })
    .await
    .unwrap();

    // The trigger fires on INSERT ...
    let insert = db
        .write(async |conn| {
            sqlx::query(
                "INSERT INTO permission_grants (principal, root_id, permission, mode, created_at) \
                 VALUES ('agent:bot', ?1, 'filesystem.delete', 'allow', 1)",
            )
            .bind(root_id.to_string())
            .execute(conn)
            .await?;
            Ok(())
        })
        .await
        .unwrap_err();
    assert!(
        insert
            .to_string()
            .contains("agents cannot hold filesystem.delete"),
        "{insert}"
    );

    // ... and on UPDATE.
    let update = db
        .write(async |conn| {
            sqlx::query(
                "UPDATE permission_grants SET permission = 'filesystem.delete' \
                 WHERE principal = 'agent:bot'",
            )
            .execute(conn)
            .await?;
            Ok(())
        })
        .await
        .unwrap_err();
    assert!(
        update
            .to_string()
            .contains("agents cannot hold filesystem.delete"),
        "{update}"
    );

    // Humans get no grant rows (D-145).
    for principal in ["user:desktop", "user:cli", "ai:workspace", "agent:"] {
        let sql = format!(
            "INSERT INTO permission_grants (principal, root_id, permission, mode, created_at) \
             VALUES ('{principal}', '{}', 'filesystem.read', 'allow', 1)",
            root_id
        );
        let outcome = db
            .write(async |conn| {
                sqlx::query(sqlx::AssertSqlSafe(sql))
                    .execute(&mut *conn)
                    .await?;
                Ok(())
            })
            .await
            .unwrap_err();
        assert!(
            outcome.to_string().contains("CHECK constraint failed"),
            "{principal}: {outcome}"
        );
    }

    // A missing root is rejected by the foreign key.
    let missing = db
        .write(async |conn| {
            grants::set(
                conn,
                &grant(
                    "agent:bot",
                    RootId::new(),
                    GrantPermission::Read,
                    GrantMode::Allow,
                ),
            )
            .await
        })
        .await
        .unwrap_err();
    assert!(matches!(missing, DbError::Sqlx(_)), "{missing:?}");

    let mut conn = db.read().await.unwrap();
    assert_eq!(grants::list(&mut conn, None).await.unwrap().len(), 1);
    drop(conn);
    common::close(dir, db).await;
}

#[tokio::test]
async fn approvals_are_stored_and_decided_once() {
    let (dir, db, _root_id) = seeded_root().await;
    let op_id = OperationId::new();
    db.write(async |conn| {
        operations::create(
            conn,
            &NewOperation {
                op_id,
                kind: OperationKind::Edit,
                status: OperationStatus::PendingApproval,
                principal: "agent:bot".to_owned(),
                session_id: "session-1".to_owned(),
                root_id: None,
                summary: "Edit a.txt".to_owned(),
                request: json!({}),
                created_at: 1_000,
                undo_of: None,
            },
        )
        .await?;
        approvals::insert(
            conn,
            &NewApproval {
                approval_id: "approval-1".to_owned(),
                op_id,
                requested_by: "agent:bot".to_owned(),
                risk: ApprovalRisk::Medium,
                preview: json!({ "files": 1 }),
                expires_at: 2_000,
                created_at: 1_000,
            },
        )
        .await
    })
    .await
    .unwrap();

    let mut conn = db.read().await.unwrap();
    let stored = approvals::get(&mut conn, "approval-1")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stored.status, ApprovalStatus::Pending);
    assert_eq!(stored.risk, ApprovalRisk::Medium);
    assert_eq!(stored.preview, json!({ "files": 1 }));
    assert_eq!(
        approvals::get_by_op(&mut conn, op_id).await.unwrap(),
        Some(stored)
    );
    drop(conn);

    db.write(async |conn| {
        assert!(
            approvals::decide(
                conn,
                "approval-1",
                ApprovalStatus::Approved,
                "user:desktop",
                1_500,
            )
            .await?
        );
        assert!(
            !approvals::decide(
                conn,
                "approval-1",
                ApprovalStatus::Rejected,
                "user:desktop",
                1_600,
            )
            .await?
        );
        Ok(())
    })
    .await
    .unwrap();
    let mut conn = db.read().await.unwrap();
    let decided = approvals::get(&mut conn, "approval-1")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(decided.status, ApprovalStatus::Approved);
    assert_eq!(decided.decided_by.as_deref(), Some("user:desktop"));
    assert_eq!(decided.decided_at, Some(1_500));
    drop(conn);

    rejects(
        &db,
        "INSERT INTO approvals (approval_id, op_id, requested_by, risk, preview_json, status, \
         expires_at, created_at) VALUES ('a2', 'missing', 'agent:x', 'low', '{}', 'pending', 1, 1)",
        "FOREIGN KEY constraint failed",
    )
    .await;
    rejects(
        &db,
        "UPDATE approvals SET risk = 'extreme' WHERE approval_id = 'approval-1'",
        "CHECK constraint failed",
    )
    .await;
    rejects(
        &db,
        "UPDATE approvals SET decided_by = 'agent:bot' WHERE approval_id = 'approval-1'",
        "CHECK constraint failed",
    )
    .await;
    common::close(dir, db).await;
}
