//! Filtering, sorting and paging of a folder.
//!
//! A cursor contains the sort key of the last entry of a page. The next page starts behind this
//! key, so entries that are added or removed in between neither repeat nor hide other entries.

use std::cmp::Ordering;

use nexus_db::repo::entries::{ChildCursor, EntryKind as DbEntryKind, SortValue};
use nexus_filesystem::{EntryKind, RawEntry, natural_cmp, natural_sort_key};
use nexus_protocol::{ErrorCode, FileFilter, FileKind, FileSort, NexusError, SortOrder};
use serde::{Deserialize, Serialize};

use crate::base64;
use crate::error::Result;

/// Cursors from before the lower-case extension key are rejected.
const CURSOR_VERSION: u8 = 3;

/// The part of the listing that belongs to one page.
#[derive(Debug)]
pub(super) struct Page {
    pub entries: Vec<RawEntry>,
    pub next_cursor: Option<String>,
    pub folders: u64,
    pub files: u64,
}

/// Position of an entry. The name makes it unique within a folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Key {
    /// Folders come first in both directions.
    is_folder: bool,
    value: KeyValue,
    /// Name exactly as on disk; the natural comparison ignores the case.
    name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
enum KeyValue {
    Nothing,
    Time(i64),
    Size(u64),
    Extension(String),
}

#[derive(Debug, Serialize, Deserialize)]
struct Cursor {
    version: u8,
    sort: FileSort,
    order: SortOrder,
    after: Key,
}

impl Key {
    fn new(entry: &RawEntry, sort: FileSort) -> Self {
        Self::of(
            entry.kind == EntryKind::Dir,
            &entry.name,
            entry.size,
            entry.modified_at,
            sort,
        )
    }

    /// Builds the position of one entry from its raw values.
    fn of(
        is_folder: bool,
        name: &str,
        size: Option<u64>,
        modified_at: i64,
        sort: FileSort,
    ) -> Self {
        let value = match sort {
            FileSort::Name => KeyValue::Nothing,
            FileSort::Modified => KeyValue::Time(modified_at),
            FileSort::Size => KeyValue::Size(size.unwrap_or(0)),
            FileSort::Kind if is_folder => KeyValue::Nothing,
            FileSort::Kind => KeyValue::Extension(extension_key(name)),
        };
        Self {
            is_folder,
            value,
            name: name.to_owned(),
        }
    }

    /// Converts the cursor into the position that the database pages from (D-137).
    ///
    /// The sort key is derived from the name, so the cursor format stays independent of the
    /// stored `sort_key` and works for both the file system and the index.
    pub(super) fn child_cursor(&self) -> ChildCursor {
        let value = match &self.value {
            KeyValue::Nothing => SortValue::Nothing,
            KeyValue::Time(time) => SortValue::Integer(*time),
            KeyValue::Size(size) => SortValue::Integer(i64::try_from(*size).unwrap_or(i64::MAX)),
            KeyValue::Extension(extension) => SortValue::Text(extension.clone()),
        };
        ChildCursor {
            is_folder: self.is_folder,
            value,
            sort_key: natural_sort_key(&self.name),
            name: self.name.clone(),
        }
    }

    fn compare(&self, other: &Self, order: SortOrder) -> Ordering {
        let by_value = self
            .value
            .cmp(&other.value)
            .then_with(|| natural_cmp(&self.name, &other.name))
            // Two names that differ only in case are equal for Windows; the exact spelling keeps
            // the order deterministic.
            .then_with(|| self.name.cmp(&other.name));
        other.is_folder.cmp(&self.is_folder).then(match order {
            SortOrder::Asc => by_value,
            SortOrder::Desc => by_value.reverse(),
        })
    }
}

/// Selects the page behind `cursor`, or the first one.
///
/// # Errors
/// Returns `INVALID_ARGUMENT` if the cursor is damaged or belongs to another order.
pub(super) fn page(
    entries: impl Iterator<Item = RawEntry>,
    filter: &FileFilter,
    (sort, order): (FileSort, SortOrder),
    limit: usize,
    cursor: Option<&str>,
) -> Result<Page> {
    let after = cursor
        .map(|text| parse_cursor(text, sort, order))
        .transpose()?;
    let extensions: Vec<String> = filter
        .ext
        .iter()
        .map(|ext| ext.strip_prefix('.').unwrap_or(ext).to_lowercase())
        .collect();

    let (mut folders, mut files) = (0, 0);
    let mut rest = Vec::new();
    for entry in entries.filter(|entry| matches(entry, filter.kind, &extensions)) {
        if entry.kind == EntryKind::Dir {
            folders += 1;
        } else {
            files += 1;
        }
        let key = Key::new(&entry, sort);
        if after
            .as_ref()
            .is_none_or(|after| key.compare(after, order).is_gt())
        {
            rest.push((key, entry));
        }
    }

    let has_more = rest.len() > limit;
    if has_more {
        // Only the entries of the page have to be sorted completely.
        rest.select_nth_unstable_by(limit, |a, b| a.0.compare(&b.0, order));
        rest.truncate(limit);
    }
    rest.sort_unstable_by(|a, b| a.0.compare(&b.0, order));

    let next_cursor = match rest.last() {
        Some((after, _)) if has_more => Some(write_cursor(Cursor {
            version: CURSOR_VERSION,
            sort,
            order,
            after: after.clone(),
        })?),
        _ => None,
    };
    Ok(Page {
        entries: rest.into_iter().map(|(_, entry)| entry).collect(),
        next_cursor,
        folders,
        files,
    })
}

/// Converts the kind of an entry. All links look the same to clients.
pub(super) const fn file_kind(kind: EntryKind) -> FileKind {
    match kind {
        EntryKind::Dir => FileKind::Folder,
        EntryKind::File => FileKind::File,
        EntryKind::Symlink | EntryKind::Junction | EntryKind::ReparseOther => FileKind::Link,
    }
}

/// Converts the kind of a stored entry. All links look the same to clients.
pub(super) const fn stored_file_kind(kind: DbEntryKind) -> FileKind {
    match kind {
        DbEntryKind::Dir => FileKind::Folder,
        DbEntryKind::File => FileKind::File,
        DbEntryKind::Symlink | DbEntryKind::Junction | DbEntryKind::ReparseOther => FileKind::Link,
    }
}

fn matches(entry: &RawEntry, kind: Option<FileKind>, extensions: &[String]) -> bool {
    kind.is_none_or(|kind| kind == file_kind(entry.kind))
        && (extensions.is_empty()
            || entry.kind == EntryKind::Dir
            || extensions.contains(&extension_key(&entry.name)))
}

/// Extension without the dot and lower case; names like `.gitignore` have none.
fn extension_key(name: &str) -> String {
    match name.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() => extension.to_lowercase(),
        _ => String::new(),
    }
}

#[allow(clippy::needless_pass_by_value)] // Nothing else needs the cursor.
fn write_cursor(cursor: Cursor) -> Result<String> {
    let json = serde_json::to_vec(&cursor).map_err(|error| {
        tracing::error!(%error, "cursor cannot be serialized");
        NexusError::new(ErrorCode::Internal, "Unexpected error")
    })?;
    Ok(base64::encode(&json))
}

/// Reads a cursor of the given order, or fails with `INVALID_ARGUMENT`.
pub(super) fn parse_cursor(text: &str, sort: FileSort, order: SortOrder) -> Result<Key> {
    base64::decode(text)
        .and_then(|json| serde_json::from_slice::<Cursor>(&json).ok())
        .filter(|cursor| {
            (cursor.version, cursor.sort, cursor.order) == (CURSOR_VERSION, sort, order)
        })
        .map(|cursor| cursor.after)
        .ok_or_else(|| {
            NexusError::new(
                ErrorCode::InvalidArgument,
                "The cursor is invalid or belongs to another order",
            )
        })
}

/// Builds the cursor behind the last entry of an index page (D-137).
pub(super) fn cursor_from_entry(
    entry: &nexus_db::repo::entries::FileEntry,
    sort: FileSort,
    order: SortOrder,
) -> Result<String> {
    write_cursor(Cursor {
        version: CURSOR_VERSION,
        sort,
        order,
        after: Key::of(
            entry.entry.kind == DbEntryKind::Dir,
            &entry.entry.name,
            entry.entry.size.and_then(|size| u64::try_from(size).ok()),
            entry.entry.modified_at,
            sort,
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SORTS: [FileSort; 4] = [
        FileSort::Name,
        FileSort::Modified,
        FileSort::Size,
        FileSort::Kind,
    ];

    fn entry(name: &str, kind: EntryKind, size: u64, modified_at: i64) -> RawEntry {
        RawEntry {
            name: name.to_owned(),
            kind,
            size: (kind == EntryKind::File).then_some(size),
            created_at: 0,
            modified_at,
            attributes: 0,
            reparse_tag: None,
        }
    }

    fn sample() -> Vec<RawEntry> {
        vec![
            entry("b.txt", EntryKind::File, 10, 3),
            entry("A.md", EntryKind::File, 30, 1),
            entry("z", EntryKind::Dir, 0, 1),
            entry("link", EntryKind::Symlink, 0, 9),
            entry("Y", EntryKind::Dir, 0, 2),
            entry(".gitignore", EntryKind::File, 20, 2),
            entry("c.TXT", EntryKind::File, 10, 3),
        ]
    }

    fn names(filter: &FileFilter, sort: FileSort, order: SortOrder) -> Vec<String> {
        let page = page(sample().into_iter(), filter, (sort, order), 100, None).unwrap();
        page.entries.into_iter().map(|entry| entry.name).collect()
    }

    #[test]
    fn folders_come_first_in_every_order() {
        let all = FileFilter::default();
        let sorted = |sort, order| names(&all, sort, order).join(" ");
        assert_eq!(
            sorted(FileSort::Name, SortOrder::Asc),
            "Y z .gitignore A.md b.txt c.TXT link"
        );
        assert_eq!(
            sorted(FileSort::Name, SortOrder::Desc),
            "z Y link c.TXT b.txt A.md .gitignore"
        );
        assert_eq!(
            sorted(FileSort::Modified, SortOrder::Desc),
            "Y z link c.TXT b.txt .gitignore A.md"
        );
        assert_eq!(
            sorted(FileSort::Size, SortOrder::Asc),
            "Y z link b.txt c.TXT .gitignore A.md"
        );
        assert_eq!(
            sorted(FileSort::Kind, SortOrder::Asc),
            "Y z .gitignore link A.md b.txt c.TXT"
        );
    }

    #[test]
    fn filters_can_be_combined() {
        let filter = |kind, ext: &[&str]| FileFilter {
            kind,
            ext: ext.iter().map(ToString::to_string).collect(),
        };
        let filtered = |filter| names(&filter, FileSort::Name, SortOrder::Asc).join(" ");
        assert_eq!(filtered(filter(Some(FileKind::Folder), &[])), "Y z");
        assert_eq!(filtered(filter(Some(FileKind::Link), &[])), "link");
        assert_eq!(filtered(filter(None, &["txt"])), "Y z b.txt c.TXT");
        assert_eq!(
            filtered(filter(Some(FileKind::File), &[".TXT", "md"])),
            "A.md b.txt c.TXT"
        );
    }

    #[test]
    fn changes_between_pages_do_not_repeat_or_hide_entries() {
        let file = |index: i32| entry(&format!("{index:02}"), EntryKind::File, 0, 0);
        let order = (FileSort::Name, SortOrder::Asc);
        let list = |entries: Vec<RawEntry>, cursor: Option<&str>| {
            page(
                entries.into_iter(),
                &FileFilter::default(),
                order,
                5,
                cursor,
            )
            .unwrap()
        };
        let first = list((10..20).map(file).collect(), None);
        assert_eq!(first.entries.last().unwrap().name, "14");

        // New entries in front, the last entry of the page and one of the next page are gone.
        let changed = (5..20).filter(|index| ![14, 16].contains(index));
        let second = list(changed.map(file).collect(), first.next_cursor.as_deref());
        let names: Vec<_> = second.entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["15", "17", "18", "19"]);
        assert_eq!(second.next_cursor, None);
    }

    #[test]
    fn exact_last_page_has_no_cursor() {
        for sort in SORTS {
            let order = (sort, SortOrder::Desc);
            let all = FileFilter::default();
            let page = page(sample().into_iter(), &all, order, 7, None).unwrap();
            assert_eq!((page.entries.len(), page.next_cursor), (7, None));
            assert_eq!((page.folders, page.files), (2, 5));
        }
    }

    #[test]
    fn foreign_cursors_are_rejected() {
        let all = FileFilter::default();
        let list = |sort, cursor: Option<&str>| {
            let order = (sort, SortOrder::Asc);
            page(sample().into_iter(), &all, order, 2, cursor)
        };
        let cursor = list(FileSort::Name, None).unwrap().next_cursor.unwrap();
        assert!(list(FileSort::Name, Some(&cursor)).is_ok());
        let empty_object = base64::encode(b"{}");
        for (sort, cursor) in [
            (FileSort::Size, cursor.as_str()),
            (FileSort::Name, ""),
            (FileSort::Name, "x"),
            (FileSort::Name, &empty_object),
        ] {
            let error = list(sort, Some(cursor)).unwrap_err();
            assert_eq!(error.code, ErrorCode::InvalidArgument, "{cursor}");
        }
    }
}
