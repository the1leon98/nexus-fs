//! `files.list`, `files.get_metadata`, `files.read` and `files.open_external` on real folders.

#![allow(clippy::unwrap_used)]

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use nexus_core::{ClientInfo, Core, CoreConfig, Principal, RequestContext, SessionId};
use nexus_db::Db;
use nexus_db::repo::{roots, volumes};
use nexus_protocol::{
    ContentEncoding, ErrorCode, FileFilter, FileId, FileKind, FileMetadataDto, FileSort,
    FilesGetMetadataParams, FilesListParams, FilesListResult, FilesOpenExternalParams,
    FilesReadParams, FilesReadResult, NexusError, PathRef, ReadEncoding, Request, Response, RootId,
    RootsAddParams, SortOrder, SystemStatusParams,
};
use tempfile::TempDir;

struct Setup {
    core: Core,
    root_id: RootId,
    /// The folder that is the storage root.
    folder: PathBuf,
    temp: TempDir,
}

impl Setup {
    async fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path().join("root");
        fs::create_dir(&folder).unwrap();
        let config = CoreConfig::new("0.1.0-test", temp.path().join("data"));
        let core = Core::start(config, nexus_core::memory_store())
            .await
            .unwrap();
        let request = Request::RootsAdd(RootsAddParams {
            path: folder.to_str().unwrap().to_owned(),
            display_name: None,
        });
        let response = core.handle(&context(Principal::UserDesktop), request).await;
        let Ok(Response::RootsAdd(root)) = response else {
            panic!("wrong response: {response:?}");
        };
        Self {
            core,
            root_id: root.root_id,
            folder: root.path.into(),
            temp,
        }
    }

    async fn close(self) {
        self.core.shutdown().await;
        self.temp.close().unwrap();
    }

    fn write(&self, name: &str, content: impl AsRef<[u8]>) {
        fs::write(self.folder.join(name), content).unwrap();
    }

    fn target(&self, rel_path: &str) -> PathRef {
        PathRef::Root {
            root_id: self.root_id,
            rel_path: rel_path.to_owned(),
        }
    }

    fn list_params(&self, rel_path: &str) -> FilesListParams {
        FilesListParams {
            root_id: self.root_id,
            rel_path: rel_path.to_owned(),
            sort: FileSort::Name,
            order: SortOrder::Asc,
            filter: FileFilter::default(),
            limit: None,
            cursor: None,
        }
    }

    async fn user(&self, request: Request) -> Result<Response, NexusError> {
        self.core
            .handle(&context(Principal::UserDesktop), request)
            .await
    }

    async fn list(&self, params: FilesListParams) -> Result<FilesListResult, NexusError> {
        let response = self.user(Request::FilesList(params)).await?;
        let Response::FilesList(result) = response else {
            panic!("wrong response: {response:?}");
        };
        Ok(result)
    }

    /// Waits until the background index has seen at least `files` files and has a watcher.
    async fn wait_for_index(&self, files: u64) {
        for _ in 0..2_400 {
            let status = self
                .user(Request::SystemStatus(SystemStatusParams {}))
                .await;
            if let Ok(Response::SystemStatus(status)) = status
                && let Some(index) = status.index
                && !index.scanning
                && index.files >= files
            {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        panic!("the index did not become ready");
    }

    /// Deletes the history of finished scans so that `files.list` reads from disk again.
    ///
    /// This is the only way to get the file system path of `files.list` after the background index
    /// has seen the folder; the test compares both paths with the same data.
    async fn forget_scans(&self) {
        let db = Db::open(self.temp.path().join(r"data\database\nexus.db"))
            .await
            .unwrap();
        db.write(async |conn| {
            sqlx::query("DELETE FROM scan_runs").execute(conn).await?;
            Ok(())
        })
        .await
        .unwrap();
        db.close().await;
    }

    async fn metadata(
        &self,
        target: PathRef,
        include_hash: bool,
    ) -> Result<FileMetadataDto, NexusError> {
        let params = FilesGetMetadataParams {
            target,
            include_hash,
        };
        let response = self.user(Request::FilesGetMetadata(params)).await?;
        let Response::FilesGetMetadata(metadata) = response else {
            panic!("wrong response: {response:?}");
        };
        Ok(metadata)
    }

    async fn read(
        &self,
        rel_path: &str,
        offset: u64,
        max_bytes: Option<u64>,
        encoding: ReadEncoding,
    ) -> Result<FilesReadResult, NexusError> {
        let params = FilesReadParams {
            target: self.target(rel_path),
            offset,
            max_bytes,
            encoding,
        };
        let response = self.user(Request::FilesRead(params)).await?;
        let Response::FilesRead(result) = response else {
            panic!("wrong response: {response:?}");
        };
        Ok(result)
    }
}

fn context(principal: Principal) -> RequestContext {
    RequestContext::new(
        principal,
        SessionId::new(),
        ClientInfo::new("core-test", "0.0.0"),
    )
}

fn path_ref(path: &Path) -> PathRef {
    PathRef::Path {
        path: path.to_str().unwrap().to_owned(),
    }
}

#[tokio::test]
async fn folder_is_listed_with_properties() {
    let setup = Setup::new().await;
    fs::create_dir_all(setup.folder.join(r"Docs\img")).unwrap();
    setup.write(r"Docs\Übersicht.txt", "hello");
    let mut permissions = fs::metadata(setup.folder.join(r"Docs\Übersicht.txt"))
        .unwrap()
        .permissions();
    permissions.set_readonly(true);
    fs::set_permissions(
        setup.folder.join(r"Docs\Übersicht.txt"),
        permissions.clone(),
    )
    .unwrap();

    // The result uses the spelling on disk, not the one of the request.
    let result = setup.list(setup.list_params("docs")).await.unwrap();
    assert_eq!((result.folders, result.files, result.skipped), (1, 1, 0));
    assert_eq!(result.next_cursor, None);
    let [folder, file] = result.items.as_slice() else {
        panic!("wrong number of entries: {:?}", result.items);
    };
    assert_eq!((folder.kind, folder.size), (FileKind::Folder, None));
    assert_eq!(folder.rel_path, r"Docs\img");
    assert_eq!((file.kind, file.size), (FileKind::File, Some(5)));
    assert_eq!(file.rel_path, r"Docs\Übersicht.txt");
    assert!(file.read_only && !file.hidden && !folder.read_only);
    assert!(file.modified_at > 1_700_000_000_000);

    let top = setup.list(setup.list_params("")).await.unwrap();
    assert_eq!(top.items[0].rel_path, "Docs");

    #[allow(clippy::permissions_set_readonly_false)] // Windows only has this one flag.
    permissions.set_readonly(false);
    fs::set_permissions(setup.folder.join(r"Docs\Übersicht.txt"), permissions).unwrap();
    setup.close().await;
}

#[tokio::test]
async fn pages_contain_every_entry_exactly_once() {
    let setup = Setup::new().await;
    for index in 0..1234_usize {
        // Many files have the same size.
        setup.write(&format!("{index}.txt"), vec![b'x'; index % 7]);
    }
    for sort in [
        FileSort::Name,
        FileSort::Modified,
        FileSort::Size,
        FileSort::Kind,
    ] {
        for order in [SortOrder::Asc, SortOrder::Desc] {
            let mut params = setup.list_params("");
            (params.sort, params.order, params.limit) = (sort, order, Some(500));
            let (mut sizes, mut names) = (Vec::new(), Vec::new());
            loop {
                let page = setup.list(params.clone()).await.unwrap();
                assert_eq!(page.files, 1234);
                sizes.push(page.items.len());
                names.extend(page.items.into_iter().map(|item| (item.size, item.name)));
                params.cursor = page.next_cursor;
                if params.cursor.is_none() {
                    break;
                }
            }
            assert_eq!(sizes, [500, 500, 234], "{sort:?} {order:?}");
            assert_eq!(names.iter().collect::<HashSet<_>>().len(), 1234);
            if sort == FileSort::Size {
                let is_sorted = match order {
                    SortOrder::Asc => names.is_sorted_by_key(|(size, _)| *size),
                    SortOrder::Desc => names.iter().rev().is_sorted_by_key(|(size, _)| *size),
                };
                assert!(is_sorted, "{order:?}");
            }
        }
    }
    setup.close().await;
}

#[tokio::test]
async fn index_and_file_system_return_the_same_entries() {
    let setup = Setup::new().await;
    for name in [
        "1.txt", "2.txt", "10.txt", "010.txt", "a2.txt", "a10.txt", "B1.txt",
    ] {
        setup.write(name, name);
    }
    fs::create_dir(setup.folder.join("Dir2")).unwrap();
    fs::create_dir(setup.folder.join("Dir10")).unwrap();
    setup.write(r"Dir2\inner.txt", "x");

    let before = setup.list(setup.list_params("")).await.unwrap();
    setup.wait_for_index(8).await;
    let after = setup.list(setup.list_params("")).await.unwrap();
    assert!(after.index_fresh_at.is_some());
    assert_eq!((after.folders, after.files), (before.folders, before.files));
    let identity = |result: &FilesListResult| {
        result
            .items
            .iter()
            .map(|item| {
                (
                    item.name.clone(),
                    item.rel_path.clone(),
                    item.kind,
                    item.size,
                    item.hidden,
                    item.read_only,
                )
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(identity(&after), identity(&before));
    let names: Vec<_> = after.items.iter().map(|item| item.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "Dir2", "Dir10", "1.txt", "2.txt", "010.txt", "10.txt", "a2.txt", "a10.txt", "B1.txt"
        ]
    );
    setup.close().await;
}

#[tokio::test]
async fn pages_from_the_index_contain_every_entry_exactly_once() {
    let setup = Setup::new().await;
    for index in 0..1234_usize {
        setup.write(&format!("{index}.txt"), vec![b'x'; index % 7]);
    }
    setup.wait_for_index(1234).await;
    for sort in [
        FileSort::Name,
        FileSort::Modified,
        FileSort::Size,
        FileSort::Kind,
    ] {
        for order in [SortOrder::Asc, SortOrder::Desc] {
            let mut params = setup.list_params("");
            (params.sort, params.order, params.limit) = (sort, order, Some(500));
            let (mut sizes, mut names) = (Vec::new(), Vec::new());
            loop {
                let page = setup.list(params.clone()).await.unwrap();
                assert!(page.index_fresh_at.is_some(), "{sort:?} {order:?}");
                assert_eq!(page.files, 1234);
                sizes.push(page.items.len());
                names.extend(page.items.into_iter().map(|item| (item.size, item.name)));
                params.cursor = page.next_cursor;
                if params.cursor.is_none() {
                    break;
                }
            }
            assert_eq!(sizes, [500, 500, 234], "{sort:?} {order:?}");
            assert_eq!(names.iter().collect::<HashSet<_>>().len(), 1234);
            if sort == FileSort::Size {
                let is_sorted = match order {
                    SortOrder::Asc => names.is_sorted_by_key(|(size, _)| *size),
                    SortOrder::Desc => names.iter().rev().is_sorted_by_key(|(size, _)| *size),
                };
                assert!(is_sorted, "{order:?}");
            }
        }
    }
    setup.close().await;
}

/// A folder with 20,000 entries is sorted and paged exactly like the file system in every order.
#[tokio::test]
async fn a_large_folder_is_sorted_and_paged_like_the_file_system() {
    let setup = Setup::new().await;
    for index in 0..20_000_usize {
        let name = match index % 5 {
            0 => format!("{index:05}.txt"),
            1 => format!("File{index}.txt"),
            2 => format!("file{index:04}.log"),
            3 => format!("a{}b{index}.json", index % 100),
            _ => format!("Z{index:03}.TXT"),
        };
        setup.write(&name, vec![b'x'; index % 5]);
    }
    for name in ["dir2", "dir10", "Dir1"] {
        fs::create_dir(setup.folder.join(name)).unwrap();
    }
    setup.wait_for_index(20_000).await;

    let sorts = [
        FileSort::Name,
        FileSort::Modified,
        FileSort::Size,
        FileSort::Kind,
    ];
    let filter = FileFilter {
        kind: None,
        ext: vec![".TXT".to_owned()],
    };
    let mut indexed = Vec::new();
    for sort in sorts {
        for order in [SortOrder::Asc, SortOrder::Desc] {
            indexed.push(walk_pages(&setup, sort, order, FileFilter::default(), true).await);
        }
    }
    let filtered = walk_pages(&setup, FileSort::Name, SortOrder::Asc, filter.clone(), true).await;

    // Without a finished scan `files.list` reads the folder from the disk. Both paths must return
    // the same pages in the same order.
    setup.forget_scans().await;
    let mut from_disk = Vec::new();
    for sort in sorts {
        for order in [SortOrder::Asc, SortOrder::Desc] {
            from_disk.push(walk_pages(&setup, sort, order, FileFilter::default(), false).await);
        }
    }
    let filtered_disk = walk_pages(&setup, FileSort::Name, SortOrder::Asc, filter, false).await;

    assert_eq!(
        indexed, from_disk,
        "the index must order like the file system"
    );
    assert_eq!(indexed.len(), 8);
    assert_eq!(
        indexed[0].1.len(),
        20_003,
        "every entry appears exactly once"
    );
    assert_eq!(filtered, filtered_disk);
    assert_eq!(
        filtered.1.len(),
        12_000 + 3,
        "txt files plus the three folders"
    );
    setup.close().await;
}

/// Pages once through a folder and returns the page sizes and the entries in order.
async fn walk_pages(
    setup: &Setup,
    sort: FileSort,
    order: SortOrder,
    filter: FileFilter,
    from_index: bool,
) -> (Vec<usize>, Vec<(String, String, FileKind, Option<u64>)>) {
    let mut params = setup.list_params("");
    (params.sort, params.order, params.filter, params.limit) = (sort, order, filter, Some(500));
    let (mut sizes, mut items) = (Vec::new(), Vec::new());
    loop {
        let page = setup.list(params.clone()).await.unwrap();
        assert_eq!(
            page.index_fresh_at.is_some(),
            from_index,
            "the page comes from the expected source"
        );
        sizes.push(page.items.len());
        items.extend(
            page.items
                .into_iter()
                .map(|item| (item.rel_path, item.name, item.kind, item.size)),
        );
        params.cursor = page.next_cursor;
        if params.cursor.is_none() {
            break;
        }
    }
    (sizes, items)
}

#[tokio::test]
async fn limits_are_checked() {
    let setup = Setup::new().await;
    setup.write("a.txt", "a");
    for (limit, valid) in [(0, false), (1, true), (1000, true), (1001, false)] {
        let mut params = setup.list_params("");
        params.limit = Some(limit);
        let result = setup.list(params).await;
        assert_eq!(result.is_ok(), valid, "{limit}");
    }
    let auto = ReadEncoding::Auto;
    let code = async |max_bytes| {
        let result = setup.read("a.txt", 0, Some(max_bytes), auto).await;
        result.err().map(|error| error.code)
    };
    assert_eq!(code(3).await, Some(ErrorCode::InvalidArgument));
    assert_eq!(code(4).await, None);
    assert_eq!(code(8 * 1024 * 1024).await, None);
    assert_eq!(code(8 * 1024 * 1024 + 1).await, Some(ErrorCode::TooLarge));
    setup.close().await;
}

#[tokio::test]
async fn metadata_is_found_by_both_references() {
    let setup = Setup::new().await;
    setup.write("a.txt", "");
    let by_root = setup.metadata(setup.target("A.TXT"), true).await.unwrap();
    let path = setup.folder.join("a.txt");
    let by_path = setup.metadata(path_ref(&path), true).await.unwrap();
    assert_eq!(by_root, by_path);
    assert_eq!(by_root.root_id, setup.root_id);
    assert_eq!(Path::new(&by_root.path), path);
    assert_eq!(
        (by_root.entry.name.as_str(), by_root.link_count),
        ("a.txt", 1)
    );
    // The published hash of empty input.
    assert_eq!(
        by_root.content_hash.as_deref(),
        Some("blake3:af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f3262")
    );
    let without = setup.metadata(setup.target("a.txt"), false).await.unwrap();
    assert_eq!(without.content_hash, None);

    let root = setup.metadata(path_ref(&setup.folder), true).await.unwrap();
    assert_eq!(
        (root.entry.name.as_str(), root.entry.rel_path.as_str()),
        ("root", "")
    );
    assert_eq!(
        (root.entry.kind, root.content_hash),
        (FileKind::Folder, None)
    );
    setup.close().await;
}

#[tokio::test]
async fn text_is_read_completely_and_in_parts() {
    let setup = Setup::new().await;
    let text = "äöü€😀".repeat(100);
    setup.write("a.txt", &text);
    let auto = ReadEncoding::Auto;

    let whole = setup.read("a.txt", 0, None, auto).await.unwrap();
    assert_eq!(
        (whole.content.as_str(), whole.truncated),
        (text.as_str(), false)
    );
    assert_eq!(whole.encoding, ContentEncoding::Utf8);
    assert_eq!(whole.next_offset, whole.total_size);
    let metadata = setup.metadata(setup.target("a.txt"), true).await.unwrap();
    assert_eq!(whole.hash, metadata.content_hash);

    let (mut offset, mut content) = (0, String::new());
    loop {
        let part = setup.read("a.txt", offset, Some(10), auto).await.unwrap();
        assert_eq!(part.hash, None);
        content += &part.content;
        offset = part.next_offset;
        if !part.truncated {
            break;
        }
    }
    assert_eq!(content, text);

    let behind = setup.read("a.txt", 1_000_000, None, auto).await.unwrap();
    assert_eq!((behind.content.as_str(), behind.truncated), ("", false));
    setup.close().await;
}

#[tokio::test]
async fn utf_16_and_binary_files_are_recognized() {
    let setup = Setup::new().await;
    let utf16: Vec<u8> = "\u{FEFF}Grüße 😀"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    setup.write("utf16.txt", &utf16);
    setup.write("image.png", b"\x89PNG\r\n\x1A\n\0");

    let first = setup
        .read("utf16.txt", 0, Some(8), ReadEncoding::Auto)
        .await;
    let first = first.unwrap();
    assert_eq!(
        (first.content.as_str(), first.encoding),
        ("Grü", ContentEncoding::Utf16le)
    );
    // The byte order mark is only at the beginning of the file.
    let rest = setup.read("utf16.txt", 8, None, ReadEncoding::Auto).await;
    let rest = rest.unwrap();
    assert_eq!(
        (rest.content.as_str(), rest.encoding),
        ("ße 😀", ContentEncoding::Utf16le)
    );

    let error = setup.read("image.png", 0, None, ReadEncoding::Auto).await;
    assert_eq!(error.unwrap_err().code, ErrorCode::BinaryContent);
    let data = setup.read("image.png", 0, None, ReadEncoding::Base64).await;
    let data = data.unwrap();
    assert_eq!(data.content, "iVBORw0KGgoA");
    assert_eq!(data.encoding, ContentEncoding::Base64);
    setup.close().await;
}

#[tokio::test]
async fn errors_have_the_documented_codes() {
    let setup = Setup::new().await;
    setup.write("a.txt", "a");
    fs::create_dir(setup.folder.join("dir")).unwrap();
    let outside = setup.temp.path().join("outside.txt");
    fs::write(&outside, "secret").unwrap();

    for (target, expected) in [
        (setup.target("missing"), ErrorCode::NotFound),
        (setup.target(r"..\outside.txt"), ErrorCode::PathOutsideRoot),
        (setup.target("a.txt:stream"), ErrorCode::PathInvalid),
        (setup.target(r"C:\Windows"), ErrorCode::PathInvalid),
        (path_ref(&outside), ErrorCode::PathOutsideRoot),
        (path_ref(Path::new("a.txt")), ErrorCode::PathInvalid),
        (
            PathRef::Root {
                root_id: RootId::new(),
                rel_path: String::new(),
            },
            ErrorCode::NotFound,
        ),
        (
            PathRef::FileId {
                file_id: FileId::new(),
            },
            ErrorCode::InvalidArgument,
        ),
    ] {
        let error = setup.metadata(target.clone(), false).await.unwrap_err();
        assert_eq!(error.code, expected, "{target:?}");
    }
    let error = setup.list(setup.list_params("a.txt")).await.unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidArgument);
    let error = setup.read("dir", 0, None, ReadEncoding::Auto).await;
    assert_eq!(error.unwrap_err().code, ErrorCode::InvalidArgument);
    setup.close().await;
}

#[tokio::test]
async fn links_are_listed_but_not_followed() {
    let setup = Setup::new().await;
    let outside = setup.temp.path().join("outside");
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("secret.txt"), "secret").unwrap();
    let link = setup.folder.join("link");
    let output = Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .arg(&link)
        .arg(&outside)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");

    let result = setup.list(setup.list_params("")).await.unwrap();
    assert_eq!(result.items[0].kind, FileKind::Link);
    let error = setup.list(setup.list_params("link")).await.unwrap_err();
    assert_eq!(error.code, ErrorCode::ReparsePointDenied);
    let auto = ReadEncoding::Auto;
    let error = setup.read(r"link\secret.txt", 0, None, auto).await;
    assert_eq!(error.unwrap_err().code, ErrorCode::ReparsePointDenied);

    fs::remove_dir(link).unwrap();
    setup.close().await;
}

#[tokio::test]
async fn agents_are_denied_without_learning_anything() {
    let setup = Setup::new().await;
    setup.write("a.txt", "a");
    let unknown_root = PathRef::Root {
        root_id: RootId::new(),
        rel_path: String::new(),
    };
    for principal in [Principal::Agent("x".to_owned()), Principal::AiWorkspace] {
        let mut requests = vec![Request::FilesList(setup.list_params(""))];
        for target in [
            setup.target("a.txt"),
            setup.target("missing"),
            unknown_root.clone(),
            path_ref(&setup.folder.join("a.txt")),
            path_ref(Path::new(r"C:\Windows")),
        ] {
            requests.extend([
                Request::FilesGetMetadata(FilesGetMetadataParams {
                    target: target.clone(),
                    include_hash: false,
                }),
                Request::FilesRead(FilesReadParams {
                    target: target.clone(),
                    offset: 0,
                    max_bytes: None,
                    encoding: ReadEncoding::Auto,
                }),
                Request::FilesOpenExternal(FilesOpenExternalParams { target }),
            ]);
        }
        for request in requests {
            let context = context(principal.clone());
            let result = setup.core.handle(&context, request.clone()).await;
            let error = result.unwrap_err();
            assert_eq!(error.code, ErrorCode::PermissionDenied, "{request:?}");
        }
    }
    setup.close().await;
}

#[tokio::test]
async fn programs_and_folders_are_not_opened() {
    let setup = Setup::new().await;
    setup.write("tool.exe", "");
    fs::create_dir(setup.folder.join("dir")).unwrap();
    let open = |rel_path| {
        let target = setup.target(rel_path);
        setup.user(Request::FilesOpenExternal(FilesOpenExternalParams {
            target,
        }))
    };
    let error = open("tool.exe").await.unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidArgument);
    assert_eq!(error.details.unwrap()["reason"], "blocked_type");
    let error = open("dir").await.unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidArgument);
    setup.close().await;
}

#[tokio::test]
async fn missing_drive_is_reported_as_offline() {
    let setup = Setup::new().await;
    let db = Db::open(setup.temp.path().join(r"data\database\nexus.db"))
        .await
        .unwrap();
    db.write(async |conn| {
        let mut volume = volumes::list(conn).await?.remove(0);
        volume.volume_id = r"\\?\Volume{00000000-0000-0000-0000-000000000000}\".to_owned();
        volumes::insert(conn, &volume).await?;
        let mut root = roots::list(conn).await?.remove(0);
        root.volume_id = volume.volume_id;
        roots::update(conn, &root).await
    })
    .await
    .unwrap();
    db.close().await;

    let error = setup.list(setup.list_params("")).await.unwrap_err();
    assert_eq!(error.code, ErrorCode::RootOffline);
    assert!(error.retryable);
    setup.close().await;
}
