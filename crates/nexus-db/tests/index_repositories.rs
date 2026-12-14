//! Round trips and pagination of the index repositories of migration 0002.

#![allow(clippy::unwrap_used)]

mod common;

use nexus_db::repo::content::{self, ContentIndex};
use nexus_db::repo::entries::{
    self, ChildCursor, ChildFilter, EntryKind, EntrySort, FileEntry, SortOrder, SortValue,
};
use nexus_db::repo::roots;
use nexus_db::repo::scans::{self, ScanKind, ScanStatus};
use nexus_db::repo::volumes;
use nexus_protocol::RootId;
use serde_json::json;

async fn seeded() -> (tempfile::TempDir, nexus_db::Db, RootId, i64) {
    let (dir, db) = common::migrated_db().await;
    let (root_id, folder_id) = db
        .write(async |conn| {
            volumes::insert(&mut *conn, &common::volume()).await?;
            let root = common::root("Projects");
            roots::insert(&mut *conn, &root).await?;
            let folder = common::entry(root.root_id, None, "", EntryKind::Dir);
            let folder_id = common::insert_entry(&mut *conn, &folder).await;
            Ok((root.root_id, folder_id))
        })
        .await
        .unwrap();
    (dir, db, root_id, folder_id)
}

/// Position of one entry, as `files.list` builds it from a cursor (D-137).
fn cursor(entry: &FileEntry, sort: EntrySort) -> ChildCursor {
    let value = match sort {
        EntrySort::Name => SortValue::Nothing,
        EntrySort::Modified => SortValue::Integer(entry.entry.modified_at),
        EntrySort::Size => SortValue::Integer(entry.entry.size.unwrap_or(0)),
        EntrySort::Kind => SortValue::Text(entry.entry.ext.clone().unwrap_or_default()),
    };
    ChildCursor {
        is_folder: entry.entry.kind == EntryKind::Dir,
        value,
        sort_key: entry.entry.sort_key.clone(),
        name: entry.entry.name.clone(),
    }
}

#[tokio::test]
async fn pages_of_children_start_with_folders_and_lose_no_entry() {
    let (dir, db, root_id, folder_id) = seeded().await;
    db.write(async |conn| {
        for (name, kind) in [
            ("dirA", EntryKind::Dir),
            ("dirB", EntryKind::Dir),
            ("a.txt", EntryKind::File),
            ("b.txt", EntryKind::File),
            ("c.txt", EntryKind::File),
        ] {
            let entry = common::entry(root_id, Some(folder_id), name, kind);
            entries::upsert_batch(&mut *conn, &[entry]).await?;
        }

        // A page that is filled by folders alone must still have a cursor when files follow.
        let first = entries::page_children(
            &mut *conn,
            folder_id,
            EntrySort::Name,
            SortOrder::Asc,
            &ChildFilter::default(),
            None,
            2,
        )
        .await?;
        let names: Vec<&str> = first
            .entries
            .iter()
            .map(|e| e.entry.name.as_str())
            .collect();
        assert_eq!(names, ["dirA", "dirB"]);
        assert!(first.has_more);
        assert_eq!((first.folders, first.files), (2, 3));

        let last = first.entries.last().expect("the page has entries");
        let second = entries::page_children(
            &mut *conn,
            folder_id,
            EntrySort::Name,
            SortOrder::Asc,
            &ChildFilter::default(),
            Some(&cursor(last, EntrySort::Name)),
            2,
        )
        .await?;
        let names: Vec<&str> = second
            .entries
            .iter()
            .map(|e| e.entry.name.as_str())
            .collect();
        assert_eq!(names, ["a.txt", "b.txt"]);
        assert!(second.has_more);

        let last = second.entries.last().expect("the page has entries");
        let third = entries::page_children(
            &mut *conn,
            folder_id,
            EntrySort::Name,
            SortOrder::Asc,
            &ChildFilter::default(),
            Some(&cursor(last, EntrySort::Name)),
            2,
        )
        .await?;
        let names: Vec<&str> = third
            .entries
            .iter()
            .map(|e| e.entry.name.as_str())
            .collect();
        assert_eq!(names, ["c.txt"]);
        assert!(!third.has_more);

        // The extension filter keeps folders and matches only the named extension.
        let filter = ChildFilter {
            kinds: None,
            extensions: vec!["txt".to_owned()],
        };
        let filtered = entries::page_children(
            &mut *conn,
            folder_id,
            EntrySort::Name,
            SortOrder::Asc,
            &filter,
            None,
            10,
        )
        .await?;
        assert_eq!(filtered.entries.len(), 5);
        assert_eq!((filtered.folders, filtered.files), (2, 3));
        Ok(())
    })
    .await
    .unwrap();

    common::close(dir, db).await;
}

#[tokio::test]
async fn upsert_batch_keeps_identity_and_content_hash_rules() {
    let (dir, db, root_id, folder_id) = seeded().await;
    db.write(async |conn| {
        let mut first = common::entry(root_id, Some(folder_id), "a.txt", EntryKind::File);
        first.size = Some(3);
        first.content_hash = Some(vec![7; 32]);
        first.hash_mtime = Some(first.modified_at);
        entries::upsert_batch(&mut *conn, &[first.clone()]).await?;
        let stored = entries::get_by_rel_path(&mut *conn, root_id, "A.TXT")
            .await?
            .unwrap();
        assert_eq!(stored.entry.uid, first.uid);
        assert_eq!(stored.entry.content_hash, Some(vec![7; 32]));

        // The same path is the same entry. A fresh uid from the scanner is ignored.
        let mut updated = common::entry(root_id, Some(folder_id), "a.txt", EntryKind::File);
        updated.name = "renamed.txt".to_owned();
        updated.name_key = "RENAMED.TXT".to_owned();
        updated.size = Some(9);
        updated.scan_generation = 2;
        entries::upsert_batch(&mut *conn, &[updated]).await?;

        let stored = entries::get(&mut *conn, stored.entry_id).await?.unwrap();
        assert_eq!(stored.entry.uid, first.uid);
        assert_eq!(stored.entry.name, "renamed.txt");
        assert_eq!(stored.entry.size, Some(9));
        assert_eq!(stored.entry.scan_generation, 2);
        // Unchanged mtime keeps the content hash.
        assert_eq!(stored.entry.content_hash, Some(vec![7; 32]));
        assert_eq!(stored.entry.hash_mtime, Some(first.modified_at));

        // A new mtime invalidates the old hash.
        let mut changed = common::entry(root_id, Some(folder_id), "a.txt", EntryKind::File);
        changed.name = "renamed.txt".to_owned();
        changed.name_key = "RENAMED.TXT".to_owned();
        changed.modified_at += 1;
        entries::upsert_batch(&mut *conn, &[changed]).await?;
        let stored = entries::get(&mut *conn, stored.entry_id).await?.unwrap();
        assert_eq!(stored.entry.content_hash, None);
        assert_eq!(stored.entry.hash_mtime, None);
        Ok(())
    })
    .await
    .unwrap();

    common::close(dir, db).await;
}

#[tokio::test]
async fn children_are_sorted_and_paged() {
    let (dir, db, root_id, folder_id) = seeded().await;
    db.write(async |conn| {
        for (name, size, modified_at) in [("b.txt", 3, 300), ("a.txt", 1, 200), ("c.txt", 2, 100)] {
            let mut entry = common::entry(
                root_id,
                Some(folder_id),
                &format!("children\\{name}"),
                EntryKind::File,
            );
            entry.size = Some(size);
            entry.modified_at = modified_at;
            entries::upsert_batch(&mut *conn, &[entry]).await?;
        }

        assert_eq!(entries::count_children(&mut *conn, folder_id).await?, 3);

        let first =
            entries::children(&mut *conn, folder_id, EntrySort::Name, SortOrder::Asc, 0, 2).await?;
        let second =
            entries::children(&mut *conn, folder_id, EntrySort::Name, SortOrder::Asc, 2, 2).await?;
        let names: Vec<_> = first
            .into_iter()
            .chain(second)
            .map(|entry| entry.entry.name)
            .collect();
        assert_eq!(names, ["a.txt", "b.txt", "c.txt"]);

        let newest = entries::children(
            &mut *conn,
            folder_id,
            EntrySort::Modified,
            SortOrder::Desc,
            0,
            3,
        )
        .await?;
        let mtimes: Vec<_> = newest
            .into_iter()
            .map(|entry| entry.entry.modified_at)
            .collect();
        assert_eq!(mtimes, [300, 200, 100]);

        let largest = entries::children(
            &mut *conn,
            folder_id,
            EntrySort::Size,
            SortOrder::Desc,
            0,
            1,
        )
        .await?;
        assert_eq!(largest[0].entry.size, Some(3));
        Ok(())
    })
    .await
    .unwrap();

    common::close(dir, db).await;
}

#[tokio::test]
async fn entries_are_found_by_path_and_file_id() {
    let (dir, db, root_id, folder_id) = seeded().await;
    db.write(async |conn| {
        let mut entry = common::entry(root_id, Some(folder_id), "id.bin", EntryKind::File);
        entry.fs_file_id = Some(vec![1; 16]);
        entries::upsert_batch(&mut *conn, &[entry.clone()]).await?;

        assert_eq!(
            entries::get_by_rel_path(&mut *conn, root_id, "ID.BIN")
                .await?
                .unwrap()
                .entry
                .uid,
            entry.uid
        );
        assert_eq!(
            entries::get_by_file_id(&mut *conn, root_id, &[1; 16])
                .await?
                .unwrap()
                .entry
                .uid,
            entry.uid
        );
        assert!(
            entries::get_by_file_id(&mut *conn, root_id, &[2; 16])
                .await?
                .is_none()
        );
        assert!(
            entries::get_by_rel_path(&mut *conn, root_id, "MISSING")
                .await?
                .is_none()
        );
        Ok(())
    })
    .await
    .unwrap();

    common::close(dir, db).await;
}

#[tokio::test]
async fn move_subtree_changes_descendants_and_escapes_wildcards() {
    let (dir, db, root_id, folder_id) = seeded().await;
    db.write(async |conn| {
        let moved = common::entry(root_id, Some(folder_id), "100%_ready", EntryKind::Dir);
        let moved_id = common::insert_entry(&mut *conn, &moved).await;
        common::insert_entry(
            &mut *conn,
            &common::entry(
                root_id,
                Some(moved_id),
                "100%_ready\\inside.txt",
                EntryKind::File,
            ),
        )
        .await;
        let sub = common::entry(root_id, Some(moved_id), "100%_ready\\sub", EntryKind::Dir);
        let sub_id = common::insert_entry(&mut *conn, &sub).await;
        common::insert_entry(
            &mut *conn,
            &common::entry(
                root_id,
                Some(sub_id),
                "100%_ready\\sub\\deep.txt",
                EntryKind::File,
            ),
        )
        .await;

        let percent_sibling =
            common::entry(root_id, Some(folder_id), "100ZZ_READY", EntryKind::Dir);
        let percent_sibling_id = common::insert_entry(&mut *conn, &percent_sibling).await;
        common::insert_entry(
            &mut *conn,
            &common::entry(
                root_id,
                Some(percent_sibling_id),
                "100ZZ_READY\\keep.txt",
                EntryKind::File,
            ),
        )
        .await;
        let underscore_sibling =
            common::entry(root_id, Some(folder_id), "100%XREADY", EntryKind::Dir);
        let underscore_sibling_id = common::insert_entry(&mut *conn, &underscore_sibling).await;
        common::insert_entry(
            &mut *conn,
            &common::entry(
                root_id,
                Some(underscore_sibling_id),
                "100%XREADY\\keep.txt",
                EntryKind::File,
            ),
        )
        .await;

        let changed = entries::move_subtree(
            &mut *conn,
            root_id,
            "100%_ready",
            "100%_READY",
            "archive\\100%_ready",
            "ARCHIVE\\100%_READY",
        )
        .await?;
        assert_eq!(changed, 4);

        for (old, new) in [
            ("100%_READY", "ARCHIVE\\100%_READY"),
            ("100%_READY\\INSIDE.TXT", "ARCHIVE\\100%_READY\\INSIDE.TXT"),
            ("100%_READY\\SUB", "ARCHIVE\\100%_READY\\SUB"),
            (
                "100%_READY\\SUB\\DEEP.TXT",
                "ARCHIVE\\100%_READY\\SUB\\DEEP.TXT",
            ),
        ] {
            assert!(
                entries::get_by_rel_path(&mut *conn, root_id, old)
                    .await?
                    .is_none(),
                "{old} still exists"
            );
            assert!(
                entries::get_by_rel_path(&mut *conn, root_id, new)
                    .await?
                    .is_some(),
                "{new} is missing"
            );
        }
        assert!(
            entries::get_by_rel_path(&mut *conn, root_id, "100ZZ_READY\\KEEP.TXT")
                .await?
                .is_some()
        );
        assert!(
            entries::get_by_rel_path(&mut *conn, root_id, "100%XREADY\\KEEP.TXT")
                .await?
                .is_some()
        );
        Ok(())
    })
    .await
    .unwrap();

    common::close(dir, db).await;
}

#[tokio::test]
async fn move_subtree_respects_case_in_case_sensitive_folders() {
    let (dir, db, root_id, folder_id) = seeded().await;
    db.write(async |conn| {
        // In a case-sensitive folder, keys are the exact names, so `A` and `a` are different folders.
        let exact = |parent, rel_path: &str, kind| {
            let mut entry = common::entry(root_id, parent, rel_path, kind);
            entry.name_key.clone_from(&entry.name);
            entry.rel_path_key = rel_path.to_owned();
            entry
        };
        let upper =
            common::insert_entry(&mut *conn, &exact(Some(folder_id), "A", EntryKind::Dir)).await;
        common::insert_entry(&mut *conn, &exact(Some(upper), "A\\x.txt", EntryKind::File)).await;
        let lower =
            common::insert_entry(&mut *conn, &exact(Some(folder_id), "a", EntryKind::Dir)).await;
        common::insert_entry(&mut *conn, &exact(Some(lower), "a\\y.txt", EntryKind::File)).await;

        let changed = entries::move_subtree(&mut *conn, root_id, "A", "A", "B", "B").await?;
        assert_eq!(changed, 2);
        for kept in ["a", "a\\y.txt", "B", "B\\x.txt"] {
            let found = entries::get_by_rel_path(&mut *conn, root_id, kept).await?;
            assert!(found.is_some(), "{kept} is missing");
        }
        Ok(())
    })
    .await
    .unwrap();

    common::close(dir, db).await;
}

#[tokio::test]
async fn move_subtree_moves_children_whose_name_starts_with_the_last_code_point() {
    // BUG-005 review: the key range must cover every descendant, also a name that begins with
    // U+10FFFF (NTFS allows it), and must not touch a sibling whose name only shares the prefix.
    let (dir, db, root_id, folder_id) = seeded().await;
    db.write(async |conn| {
        let exact = |parent, rel_path: &str, kind| {
            let mut entry = common::entry(root_id, parent, rel_path, kind);
            entry.name_key.clone_from(&entry.name);
            entry.rel_path_key = rel_path.to_owned();
            entry
        };
        let folder =
            common::insert_entry(&mut *conn, &exact(Some(folder_id), "A", EntryKind::Dir)).await;
        common::insert_entry(
            &mut *conn,
            &exact(Some(folder), "A\\\u{10FFFF}x.txt", EntryKind::File),
        )
        .await;
        common::insert_entry(&mut *conn, &exact(Some(folder_id), "A]", EntryKind::File)).await;

        let changed = entries::move_subtree(&mut *conn, root_id, "A", "A", "B", "B").await?;
        assert_eq!(changed, 2);
        for kept in ["A]", "B", "B\\\u{10FFFF}x.txt"] {
            let found = entries::get_by_rel_path(&mut *conn, root_id, kept).await?;
            assert!(found.is_some(), "{kept} is missing");
        }
        Ok(())
    })
    .await
    .unwrap();

    common::close(dir, db).await;
}

#[tokio::test]
async fn delete_older_generation_removes_descendants_too() {
    let (dir, db, root_id, folder_id) = seeded().await;
    db.write(async |conn| {
        let mut current = common::entry(root_id, Some(folder_id), "current.txt", EntryKind::File);
        current.scan_generation = 2;
        common::insert_entry(&mut *conn, &current).await;

        let mut stale = common::entry(root_id, Some(folder_id), "stale", EntryKind::Dir);
        stale.scan_generation = 1;
        let stale_id = common::insert_entry(&mut *conn, &stale).await;
        let mut grandchild =
            common::entry(root_id, Some(stale_id), "stale\\gone.txt", EntryKind::File);
        grandchild.scan_generation = 1;
        common::insert_entry(&mut *conn, &grandchild).await;

        let deleted = entries::delete_older_generation(&mut *conn, folder_id, 2).await?;
        assert_eq!(deleted, 1);
        assert_eq!(entries::count_children(&mut *conn, folder_id).await?, 1);
        assert!(
            entries::get_by_rel_path(&mut *conn, root_id, "STALE\\GONE.TXT")
                .await?
                .is_none()
        );
        assert!(
            entries::get_by_rel_path(&mut *conn, root_id, "CURRENT.TXT")
                .await?
                .is_some()
        );
        Ok(())
    })
    .await
    .unwrap();

    common::close(dir, db).await;
}

#[tokio::test]
async fn scan_run_lifecycle() {
    let (dir, db, root_id, _folder_id) = seeded().await;
    db.write(async |conn| {
        let scan_id = scans::start(&mut *conn, root_id, 7, ScanKind::Full, 100).await?;
        let running = scans::get(&mut *conn, &scan_id).await?.unwrap();
        assert_eq!(running.status, ScanStatus::Running);
        assert_eq!(running.kind, ScanKind::Full);
        assert_eq!(running.generation, 7);
        assert_eq!(running.started_at, Some(100));
        assert_eq!(running.stats, None);

        let stats = json!({ "files": 3, "folders": 1 });
        assert!(
            scans::finish(
                &mut *conn,
                &scan_id,
                ScanStatus::Succeeded,
                200,
                Some(&stats)
            )
            .await?
        );
        let finished = scans::get(&mut *conn, &scan_id).await?.unwrap();
        assert_eq!(finished.status, ScanStatus::Succeeded);
        assert_eq!(finished.finished_at, Some(200));
        assert_eq!(finished.stats, Some(stats));

        assert!(
            !scans::finish(
                &mut *conn,
                "0190a0b0-0000-7000-8000-000000000099",
                ScanStatus::Cancelled,
                300,
                None
            )
            .await?
        );
        Ok(())
    })
    .await
    .unwrap();

    common::close(dir, db).await;
}

#[tokio::test]
async fn content_index_round_trip() {
    let (dir, db, root_id, folder_id) = seeded().await;
    db.write(async |conn| {
        let entry = common::entry(root_id, Some(folder_id), "notes.txt", EntryKind::File);
        let entry_id = common::insert_entry(&mut *conn, &entry).await;
        let mut content = ContentIndex {
            entry_id,
            indexed_hash: vec![1; 32],
            extractor: "plaintext-v1".to_owned(),
            char_count: 12,
            truncated: false,
            indexed_at: 10,
        };
        content::upsert(&mut *conn, &content).await?;
        assert_eq!(
            content::get(&mut *conn, entry_id).await?,
            Some(content.clone())
        );

        content.indexed_hash = vec![2; 32];
        content.char_count = 20;
        content.truncated = true;
        content.indexed_at = 20;
        content::upsert(&mut *conn, &content).await?;
        assert_eq!(content::get(&mut *conn, entry_id).await?, Some(content));

        assert!(content::delete(&mut *conn, entry_id).await?);
        assert_eq!(content::get(&mut *conn, entry_id).await?, None);
        assert!(!content::delete(&mut *conn, entry_id).await?);
        Ok(())
    })
    .await
    .unwrap();

    common::close(dir, db).await;
}
