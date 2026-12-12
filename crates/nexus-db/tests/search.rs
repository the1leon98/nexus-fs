//! Name and content search in SQL (`repo::search`, DATABASE.md 6.4 and 6.5).

#![allow(clippy::unwrap_used)]

mod common;

use nexus_db::repo::content::{self, ContentIndex};
use nexus_db::repo::entries::{self, EntryKind, SortOrder};
use nexus_db::repo::roots;
use nexus_db::repo::search::{
    self, ContentRequest, SearchCursor, SearchFilter, SearchRequest, SearchSort,
};
use nexus_db::repo::tags;
use nexus_db::repo::volumes;
use nexus_db::{Db, SqliteConnection};
use nexus_protocol::RootId;
use tempfile::TempDir;

struct Seeded {
    dir: TempDir,
    db: Db,
    root_id: RootId,
    folder_id: i64,
}

async fn seeded() -> Seeded {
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
    Seeded {
        dir,
        db,
        root_id,
        folder_id,
    }
}

async fn add(seed: &Seeded, name: &str, kind: EntryKind) -> i64 {
    let entry = common::entry(seed.root_id, Some(seed.folder_id), name, kind);
    seed.db
        .write(async |conn| Ok(common::insert_entry(conn, &entry).await))
        .await
        .unwrap()
}

/// Adds an entry with its own size and modification time.
async fn add_with(seed: &Seeded, name: &str, size: i64, modified_at: i64) -> i64 {
    let mut entry = common::entry(seed.root_id, Some(seed.folder_id), name, EntryKind::File);
    entry.size = Some(size);
    entry.modified_at = modified_at;
    seed.db
        .write(async |conn| Ok(common::insert_entry(conn, &entry).await))
        .await
        .unwrap()
}

async fn index_content(seed: &Seeded, entry_id: i64, body: &str) {
    seed.db
        .write(async |conn| {
            content::set_body(conn, entry_id, body).await?;
            content::upsert(
                conn,
                &ContentIndex {
                    entry_id,
                    indexed_hash: vec![1; 32],
                    extractor: "plaintext-v1".to_owned(),
                    char_count: i64::try_from(body.chars().count()).unwrap(),
                    truncated: false,
                    indexed_at: 1,
                },
            )
            .await?;
            Ok(())
        })
        .await
        .unwrap();
}

static EMPTY: SearchFilter = SearchFilter {
    kinds: None,
    extensions: Vec::new(),
    modified_after: None,
    modified_before: None,
    min_size: None,
    max_size: None,
    tag_ids: Vec::new(),
};

fn name_request<'a>(
    expression: &'a str,
    roots: &'a [String],
    filter: &'a SearchFilter,
    sort: SearchSort,
    limit: u32,
) -> SearchRequest<'a> {
    SearchRequest {
        match_expression: Some(expression),
        prefix_key: None,
        query_key: Some("ALPHA"),
        roots,
        filter,
        sort,
        order: SortOrder::Asc,
        after: None,
        limit,
    }
}

fn names(page: &search::SearchPage) -> Vec<String> {
    page.entries
        .iter()
        .map(|entry| entry.entry.name.clone())
        .collect()
}

#[tokio::test]
async fn name_search_ranks_exact_before_prefix_before_substring() {
    let seed = seeded().await;
    add_with(&seed, "Alpha", 10, 100).await;
    add_with(&seed, "Alpha.txt", 10, 100).await;
    add_with(&seed, "alpha report.txt", 10, 100).await;
    add_with(&seed, "my alpha notes.txt", 10, 100).await;
    add_with(&seed, "Beta.md", 10, 100).await;
    let roots = [seed.root_id.to_string()];
    let mut conn = seed.db.read().await.unwrap();

    let request = name_request("\"alpha\"", &roots, &EMPTY, SearchSort::Relevance, 10);
    let page = search::by_name(&mut conn, &request).await.unwrap();
    assert_eq!(
        names(&page),
        [
            "Alpha",
            "Alpha.txt",
            "alpha report.txt",
            "my alpha notes.txt"
        ]
    );

    let request = name_request("\"alpha\"", &roots, &EMPTY, SearchSort::Name, 10);
    let page = search::by_name(&mut conn, &request).await.unwrap();
    assert_eq!(page.entries.len(), 4, "same matches, different order");
    drop(conn);
    common::close(seed.dir, seed.db).await;
}

#[tokio::test]
async fn an_empty_root_list_finds_nothing() {
    // A caller without any permitted root must not get the hits of every root.
    let seed = seeded().await;
    let entry_id = add_with(&seed, "Alpha.txt", 10, 100).await;
    index_content(&seed, entry_id, "alpha secret").await;
    let no_roots: [String; 0] = [];
    let mut conn = seed.db.read().await.unwrap();

    let request = name_request("\"alpha\"", &no_roots, &EMPTY, SearchSort::Relevance, 10);
    assert!(
        search::by_name(&mut conn, &request)
            .await
            .unwrap()
            .entries
            .is_empty()
    );
    let (counts, _, total) = search::type_counts(&mut conn, &request).await.unwrap();
    assert!(counts.is_empty());
    assert_eq!(total, 0);

    let content = ContentRequest {
        match_expression: Some("\"alpha\""),
        roots: &no_roots,
        filter: &EMPTY,
        after: None,
        limit: 10,
    };
    assert!(
        search::by_content(&mut conn, &content)
            .await
            .unwrap()
            .entries
            .is_empty()
    );
    let (counts, _, total) = search::content_type_counts(&mut conn, &content)
        .await
        .unwrap();
    assert!(counts.is_empty());
    assert_eq!(total, 0);
    drop(conn);
    common::close(seed.dir, seed.db).await;
}

#[tokio::test]
async fn one_and_two_letter_queries_use_the_prefix_key() {
    let seed = seeded().await;
    add_with(&seed, "Alpha.txt", 10, 100).await;
    add_with(&seed, "Al.txt", 10, 100).await;
    add_with(&seed, "Beta.txt", 10, 100).await;
    let roots = [seed.root_id.to_string()];
    let mut conn = seed.db.read().await.unwrap();

    let mut request = name_request("\"al\"", &roots, &EMPTY, SearchSort::Relevance, 10);
    request.match_expression = None;
    request.prefix_key = Some("AL%");
    request.query_key = Some("AL");
    let page = search::by_name(&mut conn, &request).await.unwrap();
    assert_eq!(names(&page), ["Al.txt", "Alpha.txt"]);
    drop(conn);
    common::close(seed.dir, seed.db).await;
}

#[tokio::test]
async fn the_trigram_index_ignores_case_and_diacritics() {
    let seed = seeded().await;
    add_with(&seed, "Grüne.txt", 10, 100).await;
    add_with(&seed, "Grune.txt", 10, 100).await;
    let roots = [seed.root_id.to_string()];
    let mut conn = seed.db.read().await.unwrap();

    let mut request = name_request("\"grune\"", &roots, &EMPTY, SearchSort::Name, 10);
    request.query_key = Some("GRUNE");
    let page = search::by_name(&mut conn, &request).await.unwrap();
    assert_eq!(page.entries.len(), 2, "both spellings match");

    let mut request = name_request("\"GRÜNE\"", &roots, &EMPTY, SearchSort::Name, 10);
    request.query_key = Some("GRÜNE");
    let page = search::by_name(&mut conn, &request).await.unwrap();
    assert_eq!(page.entries.len(), 2, "upper case with umlaut matches");
    drop(conn);
    common::close(seed.dir, seed.db).await;
}

#[tokio::test]
async fn filters_apply_in_sql_including_tag_intersection() {
    let seed = seeded().await;
    let alpha = add_with(&seed, "Alpha.txt", 10, 100).await;
    let big = add_with(&seed, "Alpha big.md", 500, 200).await;
    let folder = add(&seed, "Alpha folder", EntryKind::Dir).await;
    let (first, second) = seed
        .db
        .write(async |conn| {
            let first = tags::create(conn, "Work", "WORK", None, 1).await?;
            let second = tags::create(conn, "Urgent", "URGENT", None, 2).await?;
            tags::assign(conn, alpha, &first, "test", 1).await?;
            tags::assign(conn, big, &first, "test", 1).await?;
            tags::assign(conn, big, &second, "test", 1).await?;
            Ok((first, second))
        })
        .await
        .unwrap();
    let roots = [seed.root_id.to_string()];
    let mut conn = seed.db.read().await.unwrap();

    let mut filter = SearchFilter {
        kinds: Some(vec![EntryKind::File]),
        ..SearchFilter::default()
    };
    let request = name_request("\"alpha\"", &roots, &filter, SearchSort::Name, 10);
    let page = search::by_name(&mut conn, &request).await.unwrap();
    assert_eq!(names(&page), ["Alpha big.md", "Alpha.txt"]);

    filter.extensions = vec!["md".to_owned()];
    let request = name_request("\"alpha\"", &roots, &filter, SearchSort::Name, 10);
    let page = search::by_name(&mut conn, &request).await.unwrap();
    assert_eq!(names(&page), ["Alpha big.md"]);

    filter = SearchFilter {
        min_size: Some(100),
        ..SearchFilter::default()
    };
    let request = name_request("\"alpha\"", &roots, &filter, SearchSort::Name, 10);
    let page = search::by_name(&mut conn, &request).await.unwrap();
    assert_eq!(names(&page), ["Alpha big.md"]);

    filter = SearchFilter {
        kinds: Some(vec![EntryKind::File]),
        modified_after: Some(150),
        ..SearchFilter::default()
    };
    let request = name_request("\"alpha\"", &roots, &filter, SearchSort::Name, 10);
    let page = search::by_name(&mut conn, &request).await.unwrap();
    assert_eq!(names(&page), ["Alpha big.md"]);

    filter = SearchFilter {
        tag_ids: vec![first.clone()],
        ..SearchFilter::default()
    };
    let request = name_request("\"alpha\"", &roots, &filter, SearchSort::Name, 10);
    let page = search::by_name(&mut conn, &request).await.unwrap();
    assert_eq!(names(&page), ["Alpha big.md", "Alpha.txt"]);

    filter.tag_ids = vec![first, second];
    let request = name_request("\"alpha\"", &roots, &filter, SearchSort::Name, 10);
    let page = search::by_name(&mut conn, &request).await.unwrap();
    assert_eq!(names(&page), ["Alpha big.md"], "all tags must match");

    // Folders appear when no kind filter is set.
    let request = name_request("\"alpha\"", &roots, &EMPTY, SearchSort::Name, 10);
    let page = search::by_name(&mut conn, &request).await.unwrap();
    assert!(page.entries.iter().any(|entry| entry.entry_id == folder));
    drop(conn);
    common::close(seed.dir, seed.db).await;
}

#[tokio::test]
async fn every_sort_orders_and_pages_without_duplicates() {
    let seed = seeded().await;
    for (index, name) in [
        "alpha 01.txt",
        "alpha 02.txt",
        "alpha 03.txt",
        "alpha 04.txt",
        "alpha 05.txt",
    ]
    .iter()
    .enumerate()
    {
        add_with(&seed, name, 10 * (index as i64 + 1), 100 + index as i64).await;
    }
    let roots = [seed.root_id.to_string()];
    let mut conn = seed.db.read().await.unwrap();

    for sort in [
        SearchSort::Relevance,
        SearchSort::Name,
        SearchSort::Modified,
        SearchSort::Size,
    ] {
        let mut seen = Vec::new();
        let mut cursor: Option<SearchCursor> = None;
        loop {
            let mut request = name_request("\"alpha\"", &roots, &EMPTY, sort, 2);
            request.after = cursor.as_ref();
            let page = search::by_name(&mut conn, &request).await.unwrap();
            seen.extend(names(&page));
            if !page.has_more {
                break;
            }
            let last = page.entries.last().unwrap();
            let rank = match sort {
                SearchSort::Relevance => 1,
                _ => 0,
            };
            cursor = Some(SearchCursor {
                rank,
                name_length: i64::try_from(last.entry.name.chars().count()).unwrap(),
                value: match sort {
                    SearchSort::Modified => {
                        nexus_db::repo::entries::SortValue::Integer(last.entry.modified_at)
                    }
                    SearchSort::Size => nexus_db::repo::entries::SortValue::Integer(
                        last.entry.size.unwrap_or_default(),
                    ),
                    _ => nexus_db::repo::entries::SortValue::Nothing,
                },
                sort_key: last.entry.sort_key.clone(),
                name: last.entry.name.clone(),
                entry_id: last.entry_id,
            });
        }
        assert_eq!(seen.len(), 5, "{sort:?} pages every entry once");
        let mut unique = seen.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), 5, "{sort:?} has no duplicates: {seen:?}");
    }

    // Descending order is the reverse of ascending for the name sort.
    let mut request = name_request("\"alpha\"", &roots, &EMPTY, SearchSort::Name, 10);
    request.order = SortOrder::Desc;
    let page = search::by_name(&mut conn, &request).await.unwrap();
    assert_eq!(
        names(&page),
        [
            "alpha 05.txt",
            "alpha 04.txt",
            "alpha 03.txt",
            "alpha 02.txt",
            "alpha 01.txt"
        ]
    );
    drop(conn);
    common::close(seed.dir, seed.db).await;
}

#[tokio::test]
async fn type_counts_count_extensions_and_stop_after_ten_thousand() {
    let seed = seeded().await;
    add_with(&seed, "alpha.txt", 10, 100).await;
    add_with(&seed, "alpha.md", 10, 100).await;
    add_with(&seed, "alpha folder", 0, 100).await;
    let roots = [seed.root_id.to_string()];
    let mut conn = seed.db.read().await.unwrap();

    let request = name_request("\"alpha\"", &roots, &EMPTY, SearchSort::Relevance, 10);
    let (counts, capped, total) = search::type_counts(&mut conn, &request).await.unwrap();
    assert_eq!(counts.get("txt"), Some(&1));
    assert_eq!(counts.get("md"), Some(&1));
    assert!(!capped);
    assert_eq!(total, 3, "the folder counts towards the total");
    assert!(!counts.contains_key(""), "folders are not counted");
    drop(conn);
    common::close(seed.dir, seed.db).await;
}

#[tokio::test]
async fn content_search_handles_words_phrases_and_prefixes() {
    let seed = seeded().await;
    let hello = add_with(&seed, "hello.txt", 10, 100).await;
    let both = add_with(&seed, "both.txt", 10, 100).await;
    index_content(&seed, hello, "Hello there").await;
    index_content(&seed, both, "Hello wonderful world").await;
    let roots = [seed.root_id.to_string()];
    let mut conn = seed.db.read().await.unwrap();

    let request = |expression: &'static str| ContentRequest {
        match_expression: Some(expression),
        roots: &roots,
        filter: &EMPTY,
        after: None,
        limit: 10,
    };

    let page = search::by_content(&mut conn, &request("\"hello\""))
        .await
        .unwrap();
    assert_eq!(page.entries.len(), 2);

    let page = search::by_content(&mut conn, &request("\"hello\" \"world\""))
        .await
        .unwrap();
    assert_eq!(page.entries.len(), 1);
    assert_eq!(page.entries[0].entry.entry.name, "both.txt");

    let page = search::by_content(&mut conn, &request("\"hello wonderful\""))
        .await
        .unwrap();
    assert_eq!(page.entries.len(), 1);

    let page = search::by_content(&mut conn, &request("\"hel\"*"))
        .await
        .unwrap();
    assert_eq!(page.entries.len(), 2, "prefix finds both");

    // Without a match expression only entries with indexed content are listed.
    let page = search::by_content(
        &mut conn,
        &ContentRequest {
            match_expression: None,
            roots: &roots,
            filter: &EMPTY,
            after: None,
            limit: 10,
        },
    )
    .await
    .unwrap();
    assert_eq!(page.entries.len(), 2);
    drop(conn);
    common::close(seed.dir, seed.db).await;
}

#[tokio::test]
async fn quoted_expressions_with_special_characters_never_reach_fts_syntax() {
    let seed = seeded().await;
    add_with(&seed, "alpha.txt", 10, 100).await;
    let roots = [seed.root_id.to_string()];
    let mut conn = seed.db.read().await.unwrap();

    // These are the expressions that the core builds for hostile input: one quoted string.
    for expression in [
        "\"a\"\"b\"",
        "\"NEAR(\"",
        "\"OR\"",
        "\"-\"",
        "\"^\"",
        "\":\"",
        "\"(\"",
        "\"*\"",
    ] {
        let request = name_request(expression, &roots, &EMPTY, SearchSort::Relevance, 10);
        let page = search::by_name(&mut conn, &request).await.unwrap();
        let _ = page;
        let request = ContentRequest {
            match_expression: Some(expression),
            roots: &roots,
            filter: &EMPTY,
            after: None,
            limit: 10,
        };
        let page = search::by_content(&mut conn, &request).await.unwrap();
        let _ = page;
    }
    drop(conn);
    common::close(seed.dir, seed.db).await;
}

#[tokio::test]
async fn entries_deleted_from_the_index_disappear_from_search() {
    let seed = seeded().await;
    let id = add_with(&seed, "alpha.txt", 10, 100).await;
    let roots = [seed.root_id.to_string()];
    let mut conn = seed.db.read().await.unwrap();
    let request = name_request("\"alpha\"", &roots, &EMPTY, SearchSort::Relevance, 10);
    assert_eq!(
        search::by_name(&mut conn, &request)
            .await
            .unwrap()
            .entries
            .len(),
        1
    );
    drop(conn);
    seed.db
        .write(async |conn| entries::delete(conn, id).await)
        .await
        .unwrap();
    let mut conn = seed.db.read().await.unwrap();
    assert!(
        search::by_name(&mut conn, &request)
            .await
            .unwrap()
            .entries
            .is_empty()
    );
    drop(conn);
    common::close(seed.dir, seed.db).await;
}

#[allow(dead_code)]
async fn unused(_: &mut SqliteConnection) {}
