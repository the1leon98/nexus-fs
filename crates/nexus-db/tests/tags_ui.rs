//! Repositories for tags and interface data (S4-01) and the negative tests of migration 0003.

#![allow(clippy::unwrap_used)]

mod common;

use nexus_db::repo::entries::{self, EntryKind, IndexState};
use nexus_db::repo::roots;
use nexus_db::repo::tags::{self, Tag};
use nexus_db::repo::ui::{self, AppearanceColor, PinPlacement, RECENT_LIMIT};
use nexus_db::repo::volumes;
use nexus_db::{Db, SqliteConnection};
use nexus_protocol::FileId;
use tempfile::TempDir;

const CHECK: &str = "CHECK constraint failed";
const UNIQUE: &str = "UNIQUE constraint failed";
const FOREIGN_KEY: &str = "FOREIGN KEY constraint failed";
const NOT_NULL: &str = "NOT NULL constraint failed";

struct Setup {
    dir: TempDir,
    db: Db,
    /// The three entries: the root folder entry and two files below it.
    entries: Vec<i64>,
}

async fn setup() -> Setup {
    let (dir, db) = common::migrated_db().await;
    let entries = db
        .write(async |conn| {
            volumes::insert(conn, &common::volume()).await?;
            let root = common::root("Projects");
            roots::insert(conn, &root).await?;
            let folder = common::entry(root.root_id, None, "", EntryKind::Dir);
            let folder_id = common::insert_entry(&mut *conn, &folder).await;
            let first = common::entry(root.root_id, Some(folder_id), "first.txt", EntryKind::File);
            let first_id = common::insert_entry(&mut *conn, &first).await;
            let second =
                common::entry(root.root_id, Some(folder_id), "second.txt", EntryKind::File);
            let second_id = common::insert_entry(&mut *conn, &second).await;
            Ok(vec![folder_id, first_id, second_id])
        })
        .await
        .unwrap();
    Setup { dir, db, entries }
}

impl Setup {
    async fn close(self) {
        common::close(self.dir, self.db).await;
    }
}

#[tokio::test]
async fn tags_are_stored_with_assignments() {
    let setup = setup().await;
    let (folder, first, second) = (setup.entries[0], setup.entries[1], setup.entries[2]);
    let (work, private) = setup
        .db
        .write(async |conn| {
            let work = tags::create(conn, "Arbeit", "ARBEIT", Some("#FF8800"), 10).await?;
            let private = tags::create(conn, "Privat", "PRIVAT", None, 11).await?;
            assert!(tags::assign(conn, first, &work, "user:desktop", 20).await?);
            assert!(tags::assign(conn, second, &work, "user:desktop", 21).await?);
            assert!(tags::assign(conn, first, &private, "user:desktop", 22).await?);
            // Assigning the same tag twice changes nothing.
            assert!(!tags::assign(conn, first, &work, "user:desktop", 23).await?);
            Ok((work, private))
        })
        .await
        .unwrap();

    let mut conn = setup.db.read().await.unwrap();
    assert_eq!(
        tags::of_entry(&mut conn, first).await.unwrap(),
        [
            Tag {
                tag_id: work.clone(),
                name: "Arbeit".to_owned(),
                name_key: "ARBEIT".to_owned(),
                color: Some("#FF8800".to_owned()),
                created_at: 10,
            },
            Tag {
                tag_id: private.clone(),
                name: "Privat".to_owned(),
                name_key: "PRIVAT".to_owned(),
                color: None,
                created_at: 11,
            },
        ]
    );
    assert_eq!(
        tags::entries(&mut conn, &work).await.unwrap(),
        [first, second]
    );
    assert!(tags::of_entry(&mut conn, folder).await.unwrap().is_empty());
    drop(conn);

    // Rename, colour and removal.
    setup
        .db
        .write(async |conn| {
            assert!(tags::rename(conn, &private, "Persönlich", "PERSÖNLICH").await?);
            assert!(tags::set_color(conn, &private, Some("#00FF00")).await?);
            assert!(tags::set_color(conn, &private, None).await?);
            assert!(tags::unassign(conn, second, &work).await?);
            assert!(!tags::unassign(conn, second, &work).await?);
            Ok(())
        })
        .await
        .unwrap();
    let mut conn = setup.db.read().await.unwrap();
    assert_eq!(
        tags::get(&mut conn, &private)
            .await
            .unwrap()
            .expect("tag exists")
            .name,
        "Persönlich"
    );
    assert_eq!(tags::entries(&mut conn, &work).await.unwrap(), [first]);
    drop(conn);

    // Deleting the tag removes the assignments, deleting the entry does the same.
    setup
        .db
        .write(async |conn| {
            assert!(tags::delete(conn, &private).await?);
            assert!(tags::assign(conn, second, &work, "user:desktop", 30).await?);
            entries::delete(conn, second).await
        })
        .await
        .unwrap();
    let mut conn = setup.db.read().await.unwrap();
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM file_tags")
        .fetch_one(&mut *conn)
        .await
        .unwrap();
    assert_eq!(count, 1, "only the label of the remaining entry stays");
    assert_eq!(tags::list(&mut conn).await.unwrap().len(), 1);
    drop(conn);

    setup.close().await;
}

#[tokio::test]
async fn appearance_pins_and_recent_survive_and_are_ordered() {
    let setup = setup().await;
    let entries = setup.entries.clone();
    setup
        .db
        .write(async |conn| {
            ui::set_color(conn, entries[1], AppearanceColor::Blue, 10).await?;
            assert_eq!(
                ui::color(conn, entries[1]).await?,
                Some(AppearanceColor::Blue)
            );
            assert_eq!(ui::color(conn, entries[2]).await?, None);
            assert!(!ui::clear_color(conn, entries[2]).await?);
            assert!(ui::clear_color(conn, entries[1]).await?);
            assert!(!ui::clear_color(conn, entries[1]).await?);

            ui::pin(conn, entries[1], PinPlacement::Both, 11).await?;
            ui::pin(conn, entries[2], PinPlacement::Home, 12).await?;
            ui::pin(conn, entries[0], PinPlacement::Sidebar, 13).await?;
            ui::set_pin_order(conn, &[entries[0], entries[2], entries[1]]).await?;
            ui::touch_recent(conn, entries[1], 100).await?;
            ui::touch_recent(conn, entries[2], 200).await?;
            ui::touch_recent(conn, entries[1], 300).await?;
            Ok(())
        })
        .await
        .unwrap();

    let mut conn = setup.db.read().await.unwrap();
    assert_eq!(
        ui::pins(&mut conn, None).await.unwrap(),
        [entries[0], entries[2], entries[1]]
    );
    assert_eq!(
        ui::pins(&mut conn, Some(PinPlacement::Home)).await.unwrap(),
        [entries[2], entries[1]],
        "a pin for both places is listed with home"
    );
    assert_eq!(
        ui::pins(&mut conn, Some(PinPlacement::Sidebar))
            .await
            .unwrap(),
        [entries[0], entries[1]]
    );
    assert_eq!(
        ui::recent(&mut conn, 10).await.unwrap(),
        [entries[1], entries[2]]
    );
    let count: i64 =
        sqlx::query_scalar("SELECT open_count FROM recent_entries WHERE entry_id = ?1")
            .bind(entries[1])
            .fetch_one(&mut *conn)
            .await
            .unwrap();
    assert_eq!(count, 2);
    drop(conn);

    setup
        .db
        .write(async |conn| {
            assert!(ui::unpin(conn, entries[0]).await?);
            assert!(!ui::unpin(conn, entries[0]).await?);
            entries::delete(conn, entries[1]).await
        })
        .await
        .unwrap();
    let mut conn = setup.db.read().await.unwrap();
    assert_eq!(
        ui::pins(&mut conn, None).await.unwrap(),
        [entries[2]],
        "deleting the entry removes its pin"
    );
    assert_eq!(
        ui::recent(&mut conn, 10).await.unwrap(),
        [entries[2]],
        "deleting the entry removes its recent row"
    );
    drop(conn);

    setup.close().await;
}

#[tokio::test]
async fn recent_entries_keep_the_newest_200() {
    let setup = setup().await;
    setup
        .db
        .write(async |conn| {
            let root = roots::list(conn).await?.remove(0);
            let folder = entries::get(conn, setup.entries[0])
                .await?
                .expect("folder exists");
            let mut many = Vec::new();
            for index in 0..RECENT_LIMIT + 5 {
                let mut entry = common::entry(
                    root.root_id,
                    Some(folder.entry_id),
                    &format!("file_{index:03}.txt"),
                    EntryKind::File,
                );
                entry.uid = FileId::new();
                many.push(entry);
            }
            entries::upsert_batch(conn, &many).await
        })
        .await
        .unwrap();

    let ids: Vec<i64> = setup
        .db
        .write(async |conn| {
            let children: Vec<i64> = sqlx::query_scalar(
                "SELECT entry_id FROM file_entries WHERE parent_id = ?1 ORDER BY entry_id",
            )
            .bind(setup.entries[0])
            .fetch_all(&mut *conn)
            .await?;
            let mut ids = Vec::new();
            for (index, entry_id) in children.iter().enumerate() {
                ui::touch_recent(conn, *entry_id, 1_000 + i64::try_from(index).unwrap()).await?;
                ids.push(*entry_id);
            }
            Ok(ids)
        })
        .await
        .unwrap();

    let mut conn = setup.db.read().await.unwrap();
    let kept = ui::recent(&mut conn, 1_000).await.unwrap();
    assert_eq!(kept.len(), usize::try_from(RECENT_LIMIT).unwrap());
    assert_eq!(
        kept[0],
        *ids.last().unwrap(),
        "the newest entry comes first"
    );
    assert_eq!(
        kept.last(),
        Some(&ids[ids.len() - usize::try_from(RECENT_LIMIT).unwrap()]),
        "only the oldest five are dropped"
    );
    drop(conn);

    setup.close().await;
}

#[tokio::test]
async fn sort_key_is_stored_and_updated() {
    let setup = setup().await;
    let entry = setup
        .db
        .write(async |conn| {
            let mut entry = entries::get(conn, setup.entries[1])
                .await?
                .expect("entry exists");
            assert_eq!(
                entry.entry.sort_key,
                common::test_sort_key(&entry.entry.name)
            );
            entry.entry.sort_key = "changed".to_owned();
            entry.entry.index_state = IndexState::Stale;
            entries::upsert_batch(conn, std::slice::from_ref(&entry.entry)).await?;
            entries::get(conn, entry.entry_id).await
        })
        .await
        .unwrap()
        .expect("entry still exists");
    assert_eq!(entry.entry.sort_key, "changed");
    setup.close().await;
}

async fn run(conn: &mut SqliteConnection, sql: &'static str) -> Result<(), String> {
    sqlx::query(sql)
        .execute(conn)
        .await
        .map(|_| ())
        .map_err(|error| error.to_string())
}

async fn assert_rejected(db: &Db, cases: &[(&'static str, &str)]) {
    for &(sql, expected) in cases {
        let outcome = db
            .write(async |conn| Ok(run(conn, sql).await))
            .await
            .unwrap();
        let message = outcome.expect_err(sql);
        assert!(message.contains(expected), "{sql}\n  -> {message}");
    }
}

#[tokio::test]
async fn new_tables_reject_invalid_rows() {
    let setup = setup().await;
    setup
        .db
        .write(async |conn| {
            let tag = tags::create(conn, "Arbeit", "ARBEIT", None, 1).await?;
            tags::assign(conn, setup.entries[1], &tag, "user:desktop", 2).await?;
            Ok(())
        })
        .await
        .unwrap();

    assert_rejected(
        &setup.db,
        &[
            (
                "INSERT INTO tags (tag_id, name, name_key, color, created_at) \
                 VALUES ('t1', 'A', 'A', 'red', 1)",
                CHECK,
            ),
            (
                "INSERT INTO tags (tag_id, name, name_key, color, created_at) \
                 VALUES ('t2', 'B', 'B', '#00112', 1)",
                CHECK,
            ),
            (
                "INSERT INTO tags (tag_id, name, name_key, color, created_at) \
                 VALUES ('t3', 'C', 'ARBEIT', NULL, 1)",
                UNIQUE,
            ),
            (
                "INSERT INTO tags (tag_id, name, name_key, color, created_at) \
                 VALUES ('t4', NULL, 'D', NULL, 1)",
                NOT_NULL,
            ),
            (
                "INSERT INTO file_tags (entry_id, tag_id, added_by, added_at) \
                 VALUES (999999, 'missing', 'user:desktop', 1)",
                FOREIGN_KEY,
            ),
            ("INSERT INTO file_tags SELECT * FROM file_tags", UNIQUE),
            (
                "INSERT INTO entry_appearance (entry_id, color, updated_at) \
                 VALUES (999999, 'red', 1)",
                FOREIGN_KEY,
            ),
            (
                "INSERT INTO entry_appearance (entry_id, color, updated_at) \
                 SELECT entry_id, 'pink', 1 FROM file_entries LIMIT 1",
                CHECK,
            ),
            (
                "INSERT INTO entry_appearance (entry_id, color, updated_at) \
                 SELECT entry_id, 'red', NULL FROM file_entries LIMIT 1",
                NOT_NULL,
            ),
            (
                "INSERT INTO pinned_entries (entry_id, position, pinned_at, placement) \
                 SELECT entry_id, 1, 1, 'desktop' FROM file_entries LIMIT 1",
                CHECK,
            ),
            (
                "INSERT INTO pinned_entries (entry_id, position, pinned_at, placement) \
                 VALUES (999999, 1, 1, 'both')",
                FOREIGN_KEY,
            ),
            (
                "INSERT INTO recent_entries (entry_id, opened_at, open_count) \
                 SELECT entry_id, 1, 0 FROM file_entries LIMIT 1",
                CHECK,
            ),
            (
                "INSERT INTO recent_entries (entry_id, opened_at, open_count) \
                 VALUES (999999, 1, 1)",
                FOREIGN_KEY,
            ),
        ],
    )
    .await;

    setup.close().await;
}
