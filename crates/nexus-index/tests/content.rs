//! Content indexing of text files (S3-06).

#![allow(clippy::unwrap_used)]

mod common;

use std::fs;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use common::Fixture;
use nexus_db::repo::content;
use nexus_index::{ContentSummary, Indexer};

fn no_cancel() -> Arc<AtomicBool> {
    Arc::new(AtomicBool::new(false))
}

async fn scan_and_index(fixture: &Fixture, max_bytes: u64) -> ContentSummary {
    Indexer::new(fixture.db.clone())
        .scan_root(&fixture.root, 1, |_| {}, no_cancel())
        .await
        .unwrap();
    Indexer::new(fixture.db.clone())
        .index_content(&fixture.root, max_bytes, no_cancel())
        .await
        .unwrap()
}

async fn fts_count(fixture: &Fixture, query: &str) -> i64 {
    let mut conn = fixture.db.read().await.unwrap();
    sqlx::query_scalar("SELECT count(*) FROM file_content_fts WHERE file_content_fts MATCH ?1")
        .bind(query)
        .fetch_one(&mut *conn)
        .await
        .unwrap()
}

fn utf16(text: &str, little_endian: bool) -> Vec<u8> {
    let mut bytes = if little_endian {
        vec![0xFF, 0xFE]
    } else {
        vec![0xFE, 0xFF]
    };
    if little_endian {
        bytes.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
    } else {
        bytes.extend(text.encode_utf16().flat_map(u16::to_be_bytes));
    }
    bytes
}

#[tokio::test]
async fn text_encodings_are_indexed_and_binary_or_protected_files_are_not() {
    let fixture = common::create(true).await;
    fs::write(fixture.dir.join("utf8.txt"), "hello world").unwrap();
    fs::write(fixture.dir.join("utf16le.txt"), utf16("alpha", true)).unwrap();
    fs::write(fixture.dir.join("utf16be.txt"), utf16("bravo", false)).unwrap();
    fs::write(fixture.dir.join("latin1.txt"), b"charlie gr\xfc\xdfe").unwrap();
    fs::write(
        fixture.dir.join("image.bin"),
        b"\x89PNG\r\n\x1A\n\0secretbinary",
    )
    .unwrap();
    fs::write(
        fixture.dir.join("big.txt"),
        format!("hugeword{}", "x".repeat(2 * 1024 * 1024)),
    )
    .unwrap();
    fs::write(fixture.dir.join(".env"), "envsecret=1").unwrap();

    let summary = scan_and_index(&fixture, 2 * 1024 * 1024).await;
    assert_eq!(summary.failed, 0, "{summary:?}");
    assert!(summary.indexed >= 4, "{summary:?}");

    for word in ["hello", "alpha", "bravo", "charlie"] {
        assert_eq!(fts_count(&fixture, word).await, 1, "{word}");
    }
    for word in ["secretbinary", "hugeword", "envsecret"] {
        assert_eq!(fts_count(&fixture, word).await, 0, "{word}");
    }

    // A binary file is remembered as searched but empty, so a second run does not read it again.
    let binary = common::entry(&fixture, "image.bin").await.unwrap();
    let mut conn = fixture.db.read().await.unwrap();
    let indexed = content::get(&mut conn, binary.entry_id).await.unwrap();
    drop(conn);
    let indexed = indexed.expect("the binary file has a content index row");
    assert_eq!(indexed.char_count, 0);
    assert_eq!(indexed.extractor, nexus_index::EXTRACTOR);

    fixture.close().await;
}

/// SEC-25: search hits must not show the text of a protected file under a second name.
#[tokio::test]
async fn hardlink_aliases_of_protected_files_are_not_indexed() {
    let fixture = common::create(true).await;
    fs::write(fixture.dir.join("plain.txt"), "ordinaryword").unwrap();
    fs::hard_link(
        fixture.dir.join("plain.txt"),
        fixture.dir.join("plain-2.txt"),
    )
    .unwrap();
    fs::write(fixture.dir.join("later.txt"), "laterword").unwrap();
    fs::write(fixture.dir.join(".env"), "envsecret=1").unwrap();
    fs::hard_link(fixture.dir.join(".env"), fixture.dir.join("public.txt")).unwrap();
    scan_and_index(&fixture, 1024 * 1024).await;
    assert_eq!(fts_count(&fixture, "envsecret").await, 0);
    assert_eq!(fts_count(&fixture, "ordinaryword").await, 2);
    assert_eq!(fts_count(&fixture, "laterword").await, 1);

    // Text that is already stored goes away when the file gets a protected name.
    fs::hard_link(fixture.dir.join("later.txt"), fixture.dir.join("later.pem")).unwrap();
    scan_and_index(&fixture, 1024 * 1024).await;
    assert_eq!(fts_count(&fixture, "laterword").await, 0);
    fixture.close().await;
}

#[tokio::test]
async fn a_deleted_file_disappears_from_the_content_search() {
    let fixture = common::create(true).await;
    fs::write(fixture.dir.join("note.txt"), "needle in the haystack").unwrap();
    scan_and_index(&fixture, 2 * 1024 * 1024).await;
    assert_eq!(fts_count(&fixture, "needle").await, 1);

    fs::remove_file(fixture.dir.join("note.txt")).unwrap();
    Indexer::new(fixture.db.clone())
        .reconcile_root(&fixture.root, 2, |_| {}, no_cancel())
        .await
        .unwrap();

    assert_eq!(fts_count(&fixture, "needle").await, 0);
    assert!(common::entry(&fixture, "note.txt").await.is_none());

    fixture.close().await;
}

#[tokio::test]
async fn an_unchanged_file_is_not_read_again() {
    let fixture = common::create(true).await;
    fs::write(fixture.dir.join("note.txt"), "remember me").unwrap();
    let first = scan_and_index(&fixture, 2 * 1024 * 1024).await;
    assert_eq!(first.indexed, 1);

    // If the second run read the file, it would notice that it is gone and clear the text.
    fs::remove_file(fixture.dir.join("note.txt")).unwrap();
    let second = Indexer::new(fixture.db.clone())
        .index_content(&fixture.root, 2 * 1024 * 1024, no_cancel())
        .await
        .unwrap();
    assert_eq!(second.indexed, 0, "{second:?}");
    assert_eq!(second.unchanged, 1, "{second:?}");
    assert_eq!(fts_count(&fixture, "remember").await, 1);

    fixture.close().await;
}

#[tokio::test]
async fn zero_max_bytes_disables_content_indexing() {
    let fixture = common::create(true).await;
    fs::write(fixture.dir.join("note.txt"), "not indexed").unwrap();
    Indexer::new(fixture.db.clone())
        .scan_root(&fixture.root, 1, |_| {}, no_cancel())
        .await
        .unwrap();
    let summary = Indexer::new(fixture.db.clone())
        .index_content(&fixture.root, 0, no_cancel())
        .await
        .unwrap();
    assert_eq!(summary.indexed, 0);
    assert_eq!(fts_count(&fixture, "indexed").await, 0);

    fixture.close().await;
}
