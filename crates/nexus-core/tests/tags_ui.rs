//! `tags.*` and `ui.*` through the core (S4-05).

#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use nexus_core::{ClientInfo, Core, CoreConfig, Principal, RequestContext, SessionId};
use nexus_db::Db;
use nexus_db::repo::entries;
use nexus_protocol::{
    ErrorCode, FileId, FileKind, FileMetadataDto, FilesGetMetadataParams, FilesListParams,
    FilesListResult, NexusError, PathRef, PinPlacement, Request, Response, RootId, RootsAddParams,
    SortOrder, SystemStatusParams, TagsAssignParams, TagsCreateParams, TagsCreateResult,
    TagsDeleteParams, TagsListParams, TagsListResult, TagsUnassignParams, TagsUpdateParams,
    UiAppearanceSetParams, UiColor, UiPinsAddParams, UiPinsListParams, UiPinsListResult,
    UiPinsRemoveParams, UiPinsReorderParams, UiRecentListParams, UiRecentListResult,
    UiRecentTouchParams,
};
use tempfile::TempDir;

struct Setup {
    core: Core,
    db: Db,
    root_id: RootId,
    temp: TempDir,
    folder: PathBuf,
}

impl Setup {
    async fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path().join("root");
        fs::create_dir(&folder).unwrap();
        fs::create_dir(folder.join("folder")).unwrap();
        fs::write(folder.join("a.txt"), "alpha").unwrap();
        fs::write(folder.join(r"folder\inner.txt"), "inner").unwrap();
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
            panic!("wrong response");
        };
        let db = Db::open(temp.path().join(r"data\database\nexus.db"))
            .await
            .unwrap();
        let setup = Self {
            core,
            db,
            root_id: root.root_id,
            temp,
            folder,
        };
        setup.wait_for_index(2).await;
        setup
    }

    async fn wait_for_index(&self, files: u64) {
        for _ in 0..600 {
            let response = self
                .core
                .handle(&user(), Request::SystemStatus(SystemStatusParams {}))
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

    async fn close(self) {
        self.core.shutdown().await;
        self.db.close().await;
        self.temp.close().unwrap();
    }

    async fn user(&self, request: Request) -> Result<Response, NexusError> {
        self.core.handle(&user(), request).await
    }

    async fn tag(&self, name: &str, color: Option<&str>) -> TagsCreateResult {
        let response = self
            .user(Request::TagsCreate(TagsCreateParams {
                name: name.to_owned(),
                color: color.map(str::to_owned),
            }))
            .await
            .unwrap();
        let Response::TagsCreate(result) = response else {
            panic!("wrong response");
        };
        result
    }

    fn target(&self, rel_path: &str) -> PathRef {
        PathRef::Root {
            root_id: self.root_id,
            rel_path: rel_path.to_owned(),
        }
    }

    async fn metadata(&self, rel_path: &str) -> FileMetadataDto {
        let response = self
            .user(Request::FilesGetMetadata(FilesGetMetadataParams {
                target: self.target(rel_path),
                include_hash: false,
            }))
            .await
            .unwrap();
        let Response::FilesGetMetadata(metadata) = response else {
            panic!("wrong response");
        };
        metadata
    }

    async fn list(&self, rel_path: &str) -> FilesListResult {
        let response = self
            .user(Request::FilesList(FilesListParams {
                root_id: self.root_id,
                rel_path: rel_path.to_owned(),
                sort: nexus_protocol::FileSort::Name,
                order: SortOrder::Asc,
                filter: nexus_protocol::FileFilter::default(),
                limit: None,
                cursor: None,
            }))
            .await
            .unwrap();
        let Response::FilesList(result) = response else {
            panic!("wrong response");
        };
        result
    }

    async fn uid(&self, rel_path: &str) -> FileId {
        let mut conn = self.db.read().await.unwrap();
        let key = nexus_filesystem::PathKey::of(rel_path);
        entries::get_by_rel_path(&mut conn, self.root_id, key.as_str())
            .await
            .unwrap()
            .expect("entry")
            .entry
            .uid
    }
}

fn user() -> RequestContext {
    RequestContext::new(
        Principal::UserDesktop,
        SessionId::new(),
        ClientInfo::new("tags-test", "0.0.0"),
    )
}

fn agent() -> RequestContext {
    RequestContext::new(
        Principal::Agent("test".to_owned()),
        SessionId::new(),
        ClientInfo::new("tags-test", "0.0.0"),
    )
}

fn reason(error: &NexusError) -> Option<String> {
    let details = error.details.as_ref()?;
    details.get("reason")?.as_str().map(str::to_owned)
}

#[tokio::test]
async fn tags_are_created_checked_changed_and_deleted() {
    let setup = Setup::new().await;
    let work = setup.tag("Work", Some("#FF0000")).await;
    assert_eq!(work.tag.name, "Work");
    assert_eq!(work.tag.color.as_deref(), Some("#ff0000"));

    let duplicate = setup
        .user(Request::TagsCreate(TagsCreateParams {
            name: "work".to_owned(),
            color: None,
        }))
        .await
        .unwrap_err();
    assert_eq!(duplicate.code, ErrorCode::InvalidArgument);
    assert_eq!(reason(&duplicate).as_deref(), Some("duplicate_name"));

    for name in ["", "   ", &"x".repeat(41)] {
        let error = setup
            .user(Request::TagsCreate(TagsCreateParams {
                name: name.to_owned(),
                color: None,
            }))
            .await
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidArgument, "{name:?}");
    }
    let error = setup
        .user(Request::TagsCreate(TagsCreateParams {
            name: "Bad".to_owned(),
            color: Some("red".to_owned()),
        }))
        .await
        .unwrap_err();
    assert_eq!(reason(&error).as_deref(), Some("invalid_color"));

    let response = setup
        .user(Request::TagsUpdate(TagsUpdateParams {
            tag_id: work.tag.tag_id.clone(),
            name: Some("Job".to_owned()),
            color: Some(String::new()),
        }))
        .await
        .unwrap();
    let Response::TagsUpdate(updated) = response else {
        panic!("wrong response");
    };
    assert_eq!(updated.tag.name, "Job");
    assert_eq!(updated.tag.color, None);

    let response = setup
        .user(Request::TagsList(TagsListParams {}))
        .await
        .unwrap();
    let Response::TagsList(TagsListResult { tags }) = response else {
        panic!("wrong response");
    };
    assert_eq!(tags.len(), 1);
    assert_eq!(tags[0].name, "Job");

    setup
        .user(Request::TagsDelete(TagsDeleteParams {
            tag_id: work.tag.tag_id.clone(),
        }))
        .await
        .unwrap();
    let error = setup
        .user(Request::TagsDelete(TagsDeleteParams {
            tag_id: work.tag.tag_id,
        }))
        .await
        .unwrap_err();
    assert_eq!(reason(&error).as_deref(), Some("unknown_tag"));
    setup.close().await;
}

#[tokio::test]
async fn assigning_tags_needs_an_known_tag_and_an_indexed_target() {
    let setup = Setup::new().await;
    let work = setup.tag("Work", None).await;

    let error = setup
        .user(Request::TagsAssign(TagsAssignParams {
            tag_id: "01900000-0000-7000-8000-000000000000".to_owned(),
            targets: vec![setup.target("a.txt")],
        }))
        .await
        .unwrap_err();
    assert_eq!(reason(&error).as_deref(), Some("unknown_tag"));

    let error = setup
        .user(Request::TagsAssign(TagsAssignParams {
            tag_id: work.tag.tag_id.clone(),
            targets: vec![setup.target("missing.txt")],
        }))
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::NotFound);
    assert_eq!(reason(&error).as_deref(), Some("not_indexed"));

    let response = setup
        .user(Request::TagsAssign(TagsAssignParams {
            tag_id: work.tag.tag_id.clone(),
            targets: vec![setup.target("a.txt"), setup.target("folder")],
        }))
        .await
        .unwrap();
    let Response::TagsAssign(assigned) = response else {
        panic!("wrong response");
    };
    assert_eq!(assigned.assigned, 2);

    let metadata = setup.metadata("a.txt").await;
    assert_eq!(metadata.entry.tags.len(), 1);
    assert_eq!(metadata.entry.tags[0].name, "Work");
    assert_eq!(metadata.entry.tags[0].color, None);

    let listing = setup.list("").await;
    let file = listing
        .items
        .iter()
        .find(|item| item.name == "a.txt")
        .unwrap();
    assert_eq!(file.tags.len(), 1);
    assert_eq!(file.kind, FileKind::File);

    let response = setup
        .user(Request::TagsUnassign(TagsUnassignParams {
            tag_id: work.tag.tag_id.clone(),
            targets: vec![setup.target("a.txt")],
        }))
        .await
        .unwrap();
    let Response::TagsUnassign(removed) = response else {
        panic!("wrong response");
    };
    assert_eq!(removed.removed, 1);
    assert!(setup.metadata("a.txt").await.entry.tags.is_empty());
    setup.close().await;
}

#[tokio::test]
async fn colours_pins_and_recent_entries_are_stored() {
    let setup = Setup::new().await;

    let response = setup
        .user(Request::UiAppearanceSet(UiAppearanceSetParams {
            target: setup.target("folder"),
            color: UiColor::Red,
        }))
        .await
        .unwrap();
    let Response::UiAppearanceSet(result) = response else {
        panic!("wrong response");
    };
    assert_eq!(result.color, UiColor::Red);
    let metadata = setup.metadata("folder").await;
    assert_eq!(metadata.entry.color, Some(UiColor::Red));
    let listing = setup.list("").await;
    let folder = listing
        .items
        .iter()
        .find(|item| item.name == "folder")
        .unwrap();
    assert_eq!(folder.color, Some(UiColor::Red));

    // Grey removes the stored row.
    setup
        .user(Request::UiAppearanceSet(UiAppearanceSetParams {
            target: setup.target("folder"),
            color: UiColor::Grey,
        }))
        .await
        .unwrap();
    assert_eq!(setup.metadata("folder").await.entry.color, None);

    let error = setup
        .user(Request::UiAppearanceSet(UiAppearanceSetParams {
            target: setup.target("missing"),
            color: UiColor::Blue,
        }))
        .await
        .unwrap_err();
    assert_eq!(reason(&error).as_deref(), Some("not_indexed"));

    setup
        .user(Request::UiPinsAdd(UiPinsAddParams {
            target: setup.target("folder"),
            placement: PinPlacement::Sidebar,
        }))
        .await
        .unwrap();
    setup
        .user(Request::UiPinsAdd(UiPinsAddParams {
            target: setup.target("a.txt"),
            placement: PinPlacement::Home,
        }))
        .await
        .unwrap();
    let response = setup
        .user(Request::UiPinsList(UiPinsListParams {}))
        .await
        .unwrap();
    let Response::UiPinsList(UiPinsListResult { pins }) = response else {
        panic!("wrong response");
    };
    assert_eq!(pins.len(), 2);
    assert_eq!(pins[0].name, "folder");
    assert_eq!(pins[0].placement, PinPlacement::Sidebar);
    assert_eq!(pins[1].placement, PinPlacement::Home);

    // Reorder: a.txt first.
    let file_uid = setup.uid("a.txt").await;
    let folder_uid = setup.uid("folder").await;
    let response = setup
        .user(Request::UiPinsReorder(UiPinsReorderParams {
            entry_ids: vec![file_uid, folder_uid],
        }))
        .await
        .unwrap();
    let Response::UiPinsReorder(reordered) = response else {
        panic!("wrong response");
    };
    assert_eq!(reordered.pins[0].name, "a.txt");

    setup
        .user(Request::UiPinsRemove(UiPinsRemoveParams {
            target: setup.target("a.txt"),
        }))
        .await
        .unwrap();
    let response = setup
        .user(Request::UiPinsList(UiPinsListParams {}))
        .await
        .unwrap();
    let Response::UiPinsList(UiPinsListResult { pins }) = response else {
        panic!("wrong response");
    };
    assert_eq!(pins.len(), 1);

    setup
        .user(Request::UiRecentTouch(UiRecentTouchParams {
            target: setup.target("folder"),
        }))
        .await
        .unwrap();
    let response = setup
        .user(Request::UiRecentList(UiRecentListParams { limit: Some(5) }))
        .await
        .unwrap();
    let Response::UiRecentList(UiRecentListResult { entries }) = response else {
        panic!("wrong response");
    };
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].name, "folder");
    let error = setup
        .user(Request::UiRecentList(UiRecentListParams {
            limit: Some(201),
        }))
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidArgument);

    // Agents get nothing from the UI namespace or from writing tags.
    for request in [
        Request::UiPinsList(UiPinsListParams {}),
        Request::UiRecentList(UiRecentListParams::default()),
        Request::TagsAssign(TagsAssignParams {
            tag_id: "x".to_owned(),
            targets: vec![setup.target("a.txt")],
        }),
        Request::TagsCreate(TagsCreateParams {
            name: "Nope".to_owned(),
            color: None,
        }),
    ] {
        let error = setup.core.handle(&agent(), request).await.unwrap_err();
        assert_eq!(error.code, ErrorCode::PermissionDenied);
    }

    setup.close().await;
}

#[tokio::test]
async fn a_rename_outside_keeps_tags_colour_and_pin() {
    let setup = Setup::new().await;
    let work = setup.tag("Work", None).await;
    setup
        .user(Request::TagsAssign(TagsAssignParams {
            tag_id: work.tag.tag_id.clone(),
            targets: vec![setup.target("a.txt")],
        }))
        .await
        .unwrap();
    setup
        .user(Request::UiAppearanceSet(UiAppearanceSetParams {
            target: setup.target("a.txt"),
            color: UiColor::Green,
        }))
        .await
        .unwrap();
    setup
        .user(Request::UiPinsAdd(UiPinsAddParams {
            target: setup.target("a.txt"),
            placement: PinPlacement::Both,
        }))
        .await
        .unwrap();
    let before = setup.uid("a.txt").await;

    fs::rename(setup.folder.join("a.txt"), setup.folder.join("b.txt")).unwrap();
    for _ in 0..600 {
        if setup
            .list("")
            .await
            .items
            .iter()
            .any(|item| item.name == "b.txt")
        {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }

    let metadata = setup.metadata("b.txt").await;
    assert_eq!(metadata.entry.name, "b.txt");
    assert_eq!(metadata.entry.tags.len(), 1);
    assert_eq!(metadata.entry.tags[0].name, "Work");
    assert_eq!(metadata.entry.color, Some(UiColor::Green));
    assert_eq!(setup.uid("b.txt").await, before, "the entry keeps its uid");

    let response = setup
        .user(Request::UiPinsList(UiPinsListParams {}))
        .await
        .unwrap();
    let Response::UiPinsList(UiPinsListResult { pins }) = response else {
        panic!("wrong response");
    };
    assert_eq!(pins.len(), 1);
    assert_eq!(pins[0].name, "b.txt");

    // The tag still labels the same entry.
    let mut conn = setup.db.read().await.unwrap();
    let entry = entries::get_by_rel_path(
        &mut conn,
        setup.root_id,
        nexus_filesystem::PathKey::of("b.txt").as_str(),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(
        nexus_db::repo::tags::of_entry(&mut conn, entry.entry_id)
            .await
            .unwrap()
            .len(),
        1
    );
    drop(conn);
    setup.close().await;
}

#[tokio::test]
async fn tag_and_ui_changes_have_their_own_audit_types() {
    let setup = Setup::new().await;
    setup.tag("Work", None).await;
    setup
        .user(Request::UiAppearanceSet(UiAppearanceSetParams {
            target: setup.target("a.txt"),
            color: UiColor::Red,
        }))
        .await
        .unwrap();

    let mut conn = setup.db.read().await.unwrap();
    let events = nexus_db::repo::audit::list(&mut conn, None, 100)
        .await
        .unwrap();
    assert!(
        events.iter().any(|event| {
            event.event.event_type == nexus_db::repo::audit::AuditEventType::TagsChanged
                && event.event.target.as_deref() == Some("tags.create")
        }),
        "{events:?}"
    );
    assert!(
        events.iter().any(|event| {
            event.event.event_type == nexus_db::repo::audit::AuditEventType::UiChanged
                && event.event.target.as_deref() == Some("ui.appearance.set")
        }),
        "{events:?}"
    );
    drop(conn);
    setup.close().await;
}
