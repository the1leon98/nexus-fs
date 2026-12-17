//! `search.files` and `search.content` through the core (S4-03, S4-04).

#![allow(clippy::unwrap_used)]

use std::fs;

use nexus_core::{ClientInfo, Core, CoreConfig, Principal, RequestContext, SessionId};
use nexus_db::Db;
use nexus_db::repo::content::{self, ContentIndex};
use nexus_db::repo::entries::{self, EntryKind, IndexState, NewEntry};
use nexus_filesystem::{PathKey, natural_sort_key};
use nexus_protocol::{
    ErrorCode, FileId, FileKind, NexusError, PathRef, Request, Response, RootId, RootsAddParams,
    SearchContentParams, SearchFilesParams, SearchFilesResult, SearchFilter, SearchMatch,
    SearchSort, SortOrder, SystemStatusParams, TagsAssignParams, TagsCreateParams,
    TagsCreateResult,
};
use tempfile::TempDir;

struct Setup {
    core: Core,
    db: Db,
    root_id: RootId,
    root_entry: i64,
    temp: TempDir,
}

impl Setup {
    async fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path().join("root");
        fs::create_dir(&folder).unwrap();
        let core = Core::start(
            CoreConfig::new("0.1.0-test", temp.path().join("data")),
            nexus_core::memory_store(),
        )
        .await
        .unwrap();
        let response = core
            .handle(
                &context(Principal::UserDesktop),
                Request::RootsAdd(RootsAddParams {
                    path: folder.to_str().unwrap().to_owned(),
                    display_name: None,
                }),
            )
            .await
            .unwrap();
        let Response::RootsAdd(root) = response else {
            panic!("wrong response");
        };
        // The root entry is written by the first scan; wait for it before opening the database.
        let setup = Self {
            core,
            db: Db::open(temp.path().join(r"data\database\nexus.db"))
                .await
                .unwrap(),
            root_id: root.root_id,
            root_entry: 0,
            temp,
        };
        setup.wait_for_index(0).await;
        let root_entry = {
            let mut conn = setup.db.read().await.unwrap();
            entries::get_by_rel_path(&mut conn, root.root_id, "")
                .await
                .unwrap()
                .expect("the root entry is indexed")
                .entry_id
        };
        Self {
            root_entry,
            ..setup
        }
    }
    async fn close(self) {
        self.core.shutdown().await;
        self.db.close().await;
        self.temp.close().unwrap();
    }

    async fn wait_for_index(&self, files: u64) {
        for _ in 0..2_400 {
            let status = self
                .core
                .handle(
                    &context(Principal::UserDesktop),
                    Request::SystemStatus(SystemStatusParams {}),
                )
                .await;
            if let Ok(Response::SystemStatus(status)) = status
                && let Some(index) = status.index
                && !index.scanning
                && index.files >= files
            {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(25)).await;
        }
        panic!("the index did not become ready");
    }

    async fn insert(&self, name: &str, kind: EntryKind, size: i64, modified_at: i64) -> i64 {
        let entry = NewEntry {
            uid: FileId::new(),
            root_id: self.root_id,
            parent_id: Some(self.root_entry),
            name: name.to_owned(),
            name_key: PathKey::of(name).as_str().to_owned(),
            rel_path: name.to_owned(),
            rel_path_key: PathKey::of(name).as_str().to_owned(),
            kind,
            ext: (kind == EntryKind::File)
                .then(|| name.rsplit_once('.').map(|(_, ext)| ext.to_lowercase()))
                .flatten(),
            size: (kind == EntryKind::File).then_some(size),
            created_at: 1,
            modified_at,
            attributes: 0,
            link_count: 1,
            fs_file_id: None,
            reparse_tag: None,
            reparse_target: None,
            dir_case_sensitive: false,
            content_hash: None,
            hash_mtime: None,
            index_state: IndexState::Ok,
            index_error: None,
            scan_generation: 1,
            indexed_at: 1,
            sort_key: natural_sort_key(name),
        };
        let root_id = self.root_id;
        self.db
            .write(async |conn| {
                entries::upsert_batch(conn, std::slice::from_ref(&entry)).await?;
                Ok(entries::get_by_rel_path(conn, root_id, &entry.rel_path_key)
                    .await?
                    .expect("inserted entry")
                    .entry_id)
            })
            .await
            .unwrap()
    }

    async fn content(&self, entry_id: i64, body: &str) {
        self.db
            .write(async |conn| {
                content::set_body(conn, entry_id, body).await?;
                content::upsert(
                    conn,
                    &ContentIndex {
                        entry_id,
                        indexed_hash: vec![7; 32],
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

    async fn search(&self, params: SearchFilesParams) -> Result<SearchFilesResult, NexusError> {
        let response = self
            .core
            .handle(
                &context(Principal::UserDesktop),
                Request::SearchFiles(params),
            )
            .await?;
        let Response::SearchFiles(result) = response else {
            panic!("wrong response: {response:?}");
        };
        Ok(result)
    }

    fn params(&self, query: &str) -> SearchFilesParams {
        SearchFilesParams {
            query: query.to_owned(),
            root_ids: Vec::new(),
            filter: SearchFilter::default(),
            sort: SearchSort::Relevance,
            order: SortOrder::Asc,
            limit: None,
            cursor: None,
        }
    }
}

fn context(principal: Principal) -> RequestContext {
    RequestContext::new(
        principal,
        SessionId::new(),
        ClientInfo::new("search-test", "0.0.0"),
    )
}

fn names(result: &SearchFilesResult) -> Vec<String> {
    result.items.iter().map(|item| item.name.clone()).collect()
}

#[tokio::test]
async fn names_are_found_with_ranks_and_prefixes() {
    let setup = Setup::new().await;
    setup.insert("Alpha", EntryKind::File, 10, 100).await;
    setup.insert("Alpha.txt", EntryKind::File, 10, 100).await;
    setup
        .insert("alpha report.txt", EntryKind::File, 10, 100)
        .await;
    setup
        .insert("my alpha notes.txt", EntryKind::File, 10, 100)
        .await;
    setup.insert("Beta.md", EntryKind::File, 10, 100).await;

    let result = setup.search(setup.params("alpha")).await.unwrap();
    assert_eq!(
        names(&result),
        [
            "Alpha",
            "Alpha.txt",
            "alpha report.txt",
            "my alpha notes.txt"
        ]
    );
    assert_eq!(result.items[0].match_type, SearchMatch::Name);
    assert_eq!(result.items[0].kind, FileKind::File);
    assert!(result.index_fresh_at.is_some());
    assert_eq!(result.type_counts.get("txt"), Some(&3));
    assert_eq!(result.total, 4, "total counts every hit, not only the page");
    assert!(!result.total_capped);

    // One-letter and two-letter prefixes both use the case-folded name key.
    let result = setup.search(setup.params("A")).await.unwrap();
    assert_eq!(names(&result), ["Alpha", "Alpha.txt", "alpha report.txt"]);
    let result = setup.search(setup.params("AL")).await.unwrap();
    assert_eq!(names(&result), ["Alpha", "Alpha.txt", "alpha report.txt"]);

    // Accents are ignored by the trigram index.
    setup.insert("Grüne.txt", EntryKind::File, 10, 100).await;
    let result = setup.search(setup.params("grune")).await.unwrap();
    assert_eq!(names(&result), ["Grüne.txt"]);

    setup.close().await;
}

#[tokio::test]
async fn filters_tags_and_sorts_apply() {
    let setup = Setup::new().await;
    let small = setup
        .insert("Alpha small.txt", EntryKind::File, 10, 100)
        .await;
    setup
        .insert("Alpha big.md", EntryKind::File, 500, 200)
        .await;
    setup.insert("Alpha folder", EntryKind::Dir, 0, 300).await;

    let mut params = setup.params("alpha");
    params.filter.kind = Some(FileKind::File);
    params.filter.ext = vec!["md".to_owned()];
    let result = setup.search(params).await.unwrap();
    assert_eq!(names(&result), ["Alpha big.md"]);

    let mut params = setup.params("alpha");
    params.filter.min_size = Some(100);
    let result = setup.search(params).await.unwrap();
    assert_eq!(names(&result), ["Alpha big.md"]);

    let mut params = setup.params("alpha");
    params.filter.modified_after = Some(150);
    params.filter.kind = Some(FileKind::File);
    let result = setup.search(params).await.unwrap();
    assert_eq!(names(&result), ["Alpha big.md"]);

    // Tags restrict a search; an empty query lists everything with the tag.
    let response = setup
        .core
        .handle(
            &context(Principal::UserDesktop),
            Request::TagsCreate(TagsCreateParams {
                name: "Work".to_owned(),
                color: None,
            }),
        )
        .await
        .unwrap();
    let Response::TagsCreate(TagsCreateResult { tag }) = response else {
        panic!("wrong response");
    };
    setup
        .core
        .handle(
            &context(Principal::UserDesktop),
            Request::TagsAssign(TagsAssignParams {
                tag_id: tag.tag_id.clone(),
                targets: vec![PathRef::FileId {
                    file_id: files_uid(&setup.db, small).await,
                }],
            }),
        )
        .await
        .unwrap();
    let mut params = setup.params("");
    params.filter.tag_ids = vec![tag.tag_id.clone()];
    let result = setup.search(params).await.unwrap();
    assert_eq!(names(&result), ["Alpha small.txt"]);

    let mut params = setup.params("alpha");
    params.filter.tag_ids = vec![tag.tag_id];
    let result = setup.search(params).await.unwrap();
    assert_eq!(names(&result), ["Alpha small.txt"]);

    // Sorts and paging.
    let mut params = setup.params("alpha");
    params.sort = SearchSort::Size;
    params.order = SortOrder::Desc;
    params.filter.kind = Some(FileKind::File);
    let result = setup.search(params).await.unwrap();
    assert_eq!(names(&result), ["Alpha big.md", "Alpha small.txt"]);

    for sort in [
        SearchSort::Relevance,
        SearchSort::Name,
        SearchSort::Modified,
        SearchSort::Size,
    ] {
        let mut params = setup.params("alpha");
        params.sort = sort;
        params.limit = Some(1);
        let mut seen = Vec::new();
        loop {
            let result = setup.search(params.clone()).await.unwrap();
            seen.extend(names(&result));
            let Some(cursor) = result.next_cursor else {
                break;
            };
            params.cursor = Some(cursor);
        }
        assert_eq!(seen.len(), 3, "{sort:?} pages every hit once: {seen:?}");
        let mut unique = seen.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), 3, "{sort:?} has no duplicates: {seen:?}");
    }

    setup.close().await;
}

#[tokio::test]
async fn hostile_queries_never_cause_sql_errors() {
    let setup = Setup::new().await;
    setup.insert("Alpha.txt", EntryKind::File, 10, 100).await;
    let hostile = [
        "\"",
        "*",
        "NEAR(",
        "OR",
        "-",
        "^",
        ":",
        "(",
        ")",
        "a\" OR \"b",
        "/*",
        "*/",
        "'; DROP TABLE file_entries; --",
        "a\u{0}b",
        "Grüße\"*",
        "",
    ];
    for query in hostile {
        let result = setup.search(setup.params(query)).await;
        // An empty query is only rejected for the documented reason, never by SQLite.
        if query.is_empty() {
            assert_eq!(result.unwrap_err().code, ErrorCode::InvalidArgument);
        } else {
            assert!(result.is_ok(), "query {query:?}: {result:?}");
        }
    }
    let long = "a".repeat(200);
    assert!(setup.search(setup.params(&long)).await.is_ok());
    let too_long = "a".repeat(201);
    assert_eq!(
        setup
            .search(setup.params(&too_long))
            .await
            .unwrap_err()
            .code,
        ErrorCode::InvalidArgument
    );
    setup.close().await;
}

#[tokio::test]
async fn agents_get_nothing_and_unknown_roots_stay_empty() {
    let setup = Setup::new().await;
    setup.insert("Alpha.txt", EntryKind::File, 10, 100).await;

    let response = setup
        .core
        .handle(
            &context(Principal::Agent("test".to_owned())),
            Request::SearchFiles(setup.params("alpha")),
        )
        .await;
    let Err(error) = response else {
        panic!("an agent must not search: {response:?}");
    };
    assert_eq!(error.code, ErrorCode::PermissionDenied);

    let mut params = setup.params("alpha");
    params.root_ids = vec![RootId::new()];
    let result = setup.search(params).await.unwrap();
    assert!(result.items.is_empty(), "an unknown root yields no hits");
    assert_eq!(result.index_fresh_at, None);

    setup.close().await;
}

#[tokio::test]
async fn content_search_finds_words_phrases_and_prefixes() {
    let setup = Setup::new().await;
    let hello = setup.insert("hello.txt", EntryKind::File, 10, 100).await;
    let both = setup.insert("both.txt", EntryKind::File, 10, 100).await;
    setup.content(hello, "Hello there").await;
    setup.content(both, "Hello wonderful world").await;

    let search = |query: &str| {
        let request = Request::SearchContent(SearchContentParams {
            query: query.to_owned(),
            root_ids: Vec::new(),
            filter: SearchFilter::default(),
            limit: None,
            cursor: None,
        });
        let core = &setup.core;
        async move {
            let response = core
                .handle(&context(Principal::UserDesktop), request)
                .await?;
            let Response::SearchContent(result) = response else {
                panic!("wrong response");
            };
            Ok::<_, NexusError>(result)
        }
    };

    let result = search("hello").await.unwrap();
    assert_eq!(result.items.len(), 2);
    assert_eq!(result.items[0].match_type, SearchMatch::Content);

    let result = search("hello world").await.unwrap();
    assert_eq!(names(&result), ["both.txt"]);

    let result = search("hello wonderful").await.unwrap();
    assert_eq!(names(&result), ["both.txt"]);

    let result = search("hel*").await.unwrap();
    assert_eq!(result.items.len(), 2);

    // Umlauts and their plain spelling match the same text.
    let umlaut = setup.insert("wiese.txt", EntryKind::File, 10, 100).await;
    setup.content(umlaut, "Grüne Wiese").await;
    assert_eq!(names(&search("grune").await.unwrap()), ["wiese.txt"]);
    assert_eq!(names(&search("GRÜNE").await.unwrap()), ["wiese.txt"]);

    // Malicious input is translated, never passed on as syntax.
    for query in [
        "\"",
        "*",
        "NEAR(",
        "OR",
        "-",
        "^",
        ":",
        "(",
        ")",
        "a\" OR \"b",
    ] {
        let result = search(query).await;
        assert!(result.is_ok(), "query {query:?}: {result:?}");
    }

    let response = setup
        .core
        .handle(
            &context(Principal::Agent("test".to_owned())),
            Request::SearchContent(SearchContentParams {
                query: "hello".to_owned(),
                root_ids: Vec::new(),
                filter: SearchFilter::default(),
                limit: None,
                cursor: None,
            }),
        )
        .await;
    assert!(response.is_err(), "an agent must not search content");

    setup.close().await;
}

async fn files_uid(db: &Db, entry_id: i64) -> FileId {
    let mut conn = db.read().await.unwrap();
    entries::get(&mut conn, entry_id)
        .await
        .unwrap()
        .expect("entry")
        .entry
        .uid
}
