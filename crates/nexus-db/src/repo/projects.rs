//! Tables `projects` and `project_files`: virtual collections of entries (DATABASE.md 6.16).
//!
//! A project is not a folder. It references entries that stay where they are on disk.

use nexus_protocol::{FileId, RootId};
use sqlx::sqlite::SqliteRow;
use sqlx::{FromRow, Row, SqliteConnection};

use super::{entries::EntryKind, parse_uuid};
use crate::error::Result;

/// Role of an entry inside a project.
#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
#[sqlx(rename_all = "snake_case")]
pub enum ProjectFileRole {
    /// An ordinary member.
    Member,
    /// A key file that the interface shows first.
    KeyFile,
}

/// A new project.
#[derive(Debug, Clone)]
pub struct NewProject<'a> {
    /// Identifier.
    pub project_id: &'a str,
    /// Display name.
    pub name: &'a str,
    /// Comparison key of `name`; unique, so two projects never differ only in case.
    pub name_key: &'a str,
    /// Optional description.
    pub description: Option<&'a str>,
    /// Hints for agents, at most 20,000 characters.
    pub ai_context: Option<&'a str>,
    /// Main storage area of the project.
    pub primary_root_id: Option<RootId>,
    /// Creation time.
    pub created_at: i64,
    /// Time of the last change.
    pub updated_at: i64,
}

/// Values that can be changed on a project.
#[derive(Debug, Clone, Default)]
pub struct ProjectChanges<'a> {
    /// New display name.
    pub name: Option<&'a str>,
    /// New comparison key, required together with `name`.
    pub name_key: Option<&'a str>,
    /// New description; `Some(None)` removes it.
    pub description: Option<Option<&'a str>>,
    /// New hints for agents; `Some(None)` removes them.
    pub ai_context: Option<Option<&'a str>>,
    /// New main storage area; `Some(None)` removes it.
    pub primary_root_id: Option<Option<RootId>>,
    /// Time of the change.
    pub updated_at: i64,
}

/// A row of `projects`.
#[derive(Debug, Clone)]
pub struct Project {
    /// Identifier.
    pub project_id: String,
    /// Display name.
    pub name: String,
    /// Comparison key.
    pub name_key: String,
    /// Optional description.
    pub description: Option<String>,
    /// Hints for agents.
    pub ai_context: Option<String>,
    /// Main storage area.
    pub primary_root_id: Option<RootId>,
    /// Creation time.
    pub created_at: i64,
    /// Time of the last change.
    pub updated_at: i64,
}

impl<'r> FromRow<'r, SqliteRow> for Project {
    fn from_row(row: &'r SqliteRow) -> sqlx::Result<Self> {
        let primary_root_id = row
            .try_get::<Option<&str>, _>("primary_root_id")?
            .map(|text| parse_uuid("primary_root_id", text).map(RootId::from_uuid))
            .transpose()?;
        Ok(Self {
            project_id: row.try_get("project_id")?,
            name: row.try_get("name")?,
            name_key: row.try_get("name_key")?,
            description: row.try_get("description")?,
            ai_context: row.try_get("ai_context")?,
            primary_root_id,
            created_at: row.try_get("created_at")?,
            updated_at: row.try_get("updated_at")?,
        })
    }
}

/// One file of a project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectFile {
    /// Internal identifier of the entry.
    pub entry_id: i64,
    /// Role inside the project.
    pub role: ProjectFileRole,
    /// Time the file was added.
    pub added_at: i64,
}

impl<'r> FromRow<'r, SqliteRow> for ProjectFile {
    fn from_row(row: &'r SqliteRow) -> sqlx::Result<Self> {
        Ok(Self {
            entry_id: row.try_get("entry_id")?,
            role: row.try_get("role")?,
            added_at: row.try_get("added_at")?,
        })
    }
}

/// One file of a project together with the properties of its index entry.
#[derive(Debug, Clone)]
pub struct ProjectFileEntry {
    /// Internal identifier of the entry.
    pub entry_id: i64,
    /// Role inside the project.
    pub role: ProjectFileRole,
    /// Time the file was added.
    pub added_at: i64,
    /// Public identifier of the entry.
    pub uid: FileId,
    /// The storage root that contains the entry.
    pub root_id: RootId,
    /// Path below the storage root.
    pub rel_path: String,
    /// Name exactly as stored on disk.
    pub name: String,
    /// File, folder or link.
    pub kind: EntryKind,
}

impl<'r> FromRow<'r, SqliteRow> for ProjectFileEntry {
    fn from_row(row: &'r SqliteRow) -> sqlx::Result<Self> {
        Ok(Self {
            entry_id: row.try_get("entry_id")?,
            role: row.try_get("role")?,
            added_at: row.try_get("added_at")?,
            uid: FileId::from_uuid(parse_uuid("uid", row.try_get("uid")?)?),
            root_id: RootId::from_uuid(parse_uuid("root_id", row.try_get("root_id")?)?),
            rel_path: row.try_get("rel_path")?,
            name: row.try_get("name")?,
            kind: row.try_get("kind")?,
        })
    }
}

/// Stores a project.
///
/// # Errors
/// Fails if `name_key` is already used or a constraint is violated.
pub async fn create(conn: &mut SqliteConnection, project: &NewProject<'_>) -> Result<()> {
    sqlx::query(
        "INSERT INTO projects (project_id, name, name_key, description, ai_context, \
         primary_root_id, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
    )
    .bind(project.project_id)
    .bind(project.name)
    .bind(project.name_key)
    .bind(project.description)
    .bind(project.ai_context)
    .bind(project.primary_root_id.map(|id| id.to_string()))
    .bind(project.created_at)
    .bind(project.updated_at)
    .execute(conn)
    .await?;
    Ok(())
}

/// Returns one project.
///
/// # Errors
/// Fails if the query cannot be executed.
pub async fn get(conn: &mut SqliteConnection, project_id: &str) -> Result<Option<Project>> {
    Ok(
        sqlx::query_as("SELECT * FROM projects WHERE project_id = ?1")
            .bind(project_id)
            .fetch_optional(conn)
            .await?,
    )
}

/// Returns all projects in a stable order.
///
/// # Errors
/// Fails if the query cannot be executed.
pub async fn list(conn: &mut SqliteConnection) -> Result<Vec<Project>> {
    Ok(
        sqlx::query_as("SELECT * FROM projects ORDER BY name_key, project_id")
            .fetch_all(conn)
            .await?,
    )
}

/// Changes the given fields of a project. Returns `false` if it does not exist.
///
/// # Errors
/// Fails if `name_key` is already used or a constraint is violated.
pub async fn update(
    conn: &mut SqliteConnection,
    project_id: &str,
    changes: &ProjectChanges<'_>,
) -> Result<bool> {
    let mut assignments = Vec::new();
    let mut binds = Vec::new();
    if let Some(name) = changes.name {
        assignments.push("name = ?");
        binds.push(Bind::Text(Some(name.to_owned())));
    }
    if let Some(name_key) = changes.name_key {
        assignments.push("name_key = ?");
        binds.push(Bind::Text(Some(name_key.to_owned())));
    }
    if let Some(description) = changes.description {
        assignments.push("description = ?");
        binds.push(Bind::Text(description.map(str::to_owned)));
    }
    if let Some(ai_context) = changes.ai_context {
        assignments.push("ai_context = ?");
        binds.push(Bind::Text(ai_context.map(str::to_owned)));
    }
    if let Some(primary_root_id) = changes.primary_root_id {
        assignments.push("primary_root_id = ?");
        binds.push(Bind::Text(primary_root_id.map(|id| id.to_string())));
    }
    assignments.push("updated_at = ?");
    binds.push(Bind::Integer(changes.updated_at));
    let sql = format!(
        "UPDATE projects SET {} WHERE project_id = ?",
        assignments.join(", ")
    );
    let mut query = sqlx::query(sqlx::AssertSqlSafe(sql));
    for bind in binds {
        query = match bind {
            Bind::Text(text) => query.bind(text),
            Bind::Integer(value) => query.bind(value),
        };
    }
    let result = query.bind(project_id).execute(conn).await?;
    Ok(result.rows_affected() > 0)
}

/// Deletes a project; its file links disappear with it.
///
/// # Errors
/// Fails if the statement cannot be executed.
pub async fn delete(conn: &mut SqliteConnection, project_id: &str) -> Result<bool> {
    let result = sqlx::query("DELETE FROM projects WHERE project_id = ?1")
        .bind(project_id)
        .execute(conn)
        .await?;
    Ok(result.rows_affected() > 0)
}

/// Adds an entry to a project. Adding it again only changes the role.
///
/// # Errors
/// Fails if the project or the entry does not exist.
pub async fn add_file(
    conn: &mut SqliteConnection,
    project_id: &str,
    entry_id: i64,
    role: ProjectFileRole,
    added_at: i64,
) -> Result<()> {
    sqlx::query(
        "INSERT INTO project_files (project_id, entry_id, role, added_at) VALUES (?1, ?2, ?3, ?4) \
         ON CONFLICT (project_id, entry_id) DO UPDATE SET role = excluded.role",
    )
    .bind(project_id)
    .bind(entry_id)
    .bind(role)
    .bind(added_at)
    .execute(conn)
    .await?;
    Ok(())
}

/// Removes an entry from a project. Returns `false` if it was not in the project.
///
/// # Errors
/// Fails if the statement cannot be executed.
pub async fn unlink_file(
    conn: &mut SqliteConnection,
    project_id: &str,
    entry_id: i64,
) -> Result<bool> {
    let result = sqlx::query("DELETE FROM project_files WHERE project_id = ?1 AND entry_id = ?2")
        .bind(project_id)
        .bind(entry_id)
        .execute(conn)
        .await?;
    Ok(result.rows_affected() > 0)
}

/// Returns the files of a project, key files first.
///
/// # Errors
/// Fails if the query cannot be executed.
pub async fn files(conn: &mut SqliteConnection, project_id: &str) -> Result<Vec<ProjectFile>> {
    Ok(sqlx::query_as(
        "SELECT entry_id, role, added_at FROM project_files WHERE project_id = ?1 \
         ORDER BY CASE role WHEN 'key_file' THEN 0 ELSE 1 END, added_at, entry_id",
    )
    .bind(project_id)
    .fetch_all(conn)
    .await?)
}

/// Returns the files of a project with their index entries, key files first.
///
/// # Errors
/// Fails if the query cannot be executed.
pub async fn files_with_entries(
    conn: &mut SqliteConnection,
    project_id: &str,
) -> Result<Vec<ProjectFileEntry>> {
    Ok(sqlx::query_as(
        "SELECT pf.entry_id, pf.role, pf.added_at, fe.uid, fe.root_id, fe.rel_path, fe.name, fe.kind \
         FROM project_files pf JOIN file_entries fe ON fe.entry_id = pf.entry_id \
         WHERE pf.project_id = ?1 \
         ORDER BY CASE pf.role WHEN 'key_file' THEN 0 ELSE 1 END, pf.added_at, pf.entry_id",
    )
    .bind(project_id)
    .fetch_all(conn)
    .await?)
}

/// A value for the SQLite arguments of [`update`].
enum Bind {
    Text(Option<String>),
    Integer(i64),
}
