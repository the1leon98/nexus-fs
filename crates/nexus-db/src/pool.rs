//! Connections, PRAGMAs and migrations (DATABASE.md 2 and 8).

use std::path::{Path, PathBuf};
use std::time::Duration;

use sqlx::migrate::Migrator;
use sqlx::pool::PoolConnection;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use sqlx::{Sqlite, SqliteConnection, SqlitePool};

use crate::backup;
use crate::error::{DbError, Result};

static MIGRATOR: Migrator = sqlx::migrate!("./migrations");

const READ_CONNECTIONS: u32 = 4;
const BUSY_TIMEOUT: Duration = Duration::from_secs(5);
/// Rows per transaction while the sort key is recalculated.
const SORT_KEY_BATCH: i64 = 1000;

/// A reading connection borrowed from the pool. Writing through it fails (`query_only`).
pub type ReadConn = PoolConnection<Sqlite>;

/// Handle to the NEXUS database. Clones share the same connections.
#[derive(Debug, Clone)]
pub struct Db {
    writer: SqlitePool,
    readers: SqlitePool,
}

impl Db {
    /// Opens the database file and creates it, including its folder, if it does not exist.
    ///
    /// The schema is not touched; call [`Db::migrate`] before using any repository.
    ///
    /// # Errors
    /// Fails if the folder cannot be created or the file is not a usable SQLite database.
    pub async fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        backup::ensure_parent_dir(path)?;

        // Connect options are applied to every new connection of a pool, not once per file.
        let common = SqliteConnectOptions::new()
            .filename(path)
            .foreign_keys(true)
            .busy_timeout(BUSY_TIMEOUT)
            .pragma("temp_store", "MEMORY");

        // The writer connects first: it creates the file and switches it to WAL.
        let writer = SqlitePoolOptions::new()
            .max_connections(1)
            .idle_timeout(None)
            .max_lifetime(None)
            .connect_with(
                common
                    .clone()
                    .create_if_missing(true)
                    .journal_mode(SqliteJournalMode::Wal)
                    .synchronous(SqliteSynchronous::Full)
                    .pragma("wal_autocheckpoint", "1000"),
            )
            .await?;
        let readers = SqlitePoolOptions::new()
            .max_connections(READ_CONNECTIONS)
            .connect_with(common.pragma("query_only", "ON"))
            .await?;

        let db = Self { writer, readers };
        tracing::info!(sqlite_version = %db.sqlite_version().await?, "database opened");
        Ok(db)
    }

    /// Opens an existing database file strictly read-only.
    ///
    /// The file is opened with SQLite `mode=ro` and `query_only`; nothing is created, migrated or
    /// written. A missing file is [`DbError::ReadOnlyMissing`]. WAL databases can be read while a
    /// normal core keeps the same database open.
    ///
    /// # Errors
    /// Fails if the file does not exist or is not a usable SQLite database.
    pub async fn open_readonly(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        if !path.exists() {
            return Err(DbError::ReadOnlyMissing(path.to_path_buf()));
        }
        let options = SqliteConnectOptions::new()
            .filename(path)
            .read_only(true)
            .create_if_missing(false)
            .foreign_keys(true)
            .busy_timeout(BUSY_TIMEOUT)
            .pragma("temp_store", "MEMORY")
            .pragma("query_only", "ON");
        let writer = SqlitePoolOptions::new()
            .max_connections(1)
            .idle_timeout(None)
            .max_lifetime(None)
            .connect_with(options.clone())
            .await?;
        let readers = SqlitePoolOptions::new()
            .max_connections(READ_CONNECTIONS)
            .connect_with(options)
            .await?;
        let db = Self { writer, readers };
        tracing::info!(sqlite_version = %db.sqlite_version().await?, "database opened read-only");
        Ok(db)
    }

    /// Applies all pending migrations and fills `file_entries.sort_key` after migration 3.
    ///
    /// If the database already contains tables, a copy is written to `backup_dir` first.
    ///
    /// The natural sort key lives in `nexus-filesystem`, which `nexus-db` must not depend on
    /// (ARCHITECTURE.md 3.1), so the caller passes the function. It fills every row whose key is
    /// still empty, in blocks of [`SORT_KEY_BATCH`]: the rows that existed before migration 3, and
    /// rows that a backfill interrupted by a crash left behind. A real key is never empty (it ends
    /// with a marker), so the check is cheap and finds exactly the unfinished rows. New rows get
    /// their key from `entries::upsert_batch`.
    ///
    /// # Errors
    /// Returns [`DbError::SchemaTooNew`] without changing anything if the database was created by
    /// a newer version. Any other failure leaves the schema at the last complete migration.
    pub async fn migrate<F>(&self, backup_dir: impl AsRef<Path>, sort_key: F) -> Result<()>
    where
        F: Fn(&str) -> String,
    {
        self.migrate_with(&MIGRATOR, backup_dir.as_ref()).await?;
        self.backfill_sort_keys(sort_key).await
    }

    /// Calculates `sort_key` for every entry whose key is empty, in blocks of [`SORT_KEY_BATCH`].
    async fn backfill_sort_keys<F>(&self, sort_key: F) -> Result<()>
    where
        F: Fn(&str) -> String,
    {
        let mut last = 0_i64;
        loop {
            let from = last;
            let next = self
                .write(async |conn| {
                    let rows: Vec<(i64, String)> = sqlx::query_as(
                        "SELECT entry_id, name FROM file_entries \
                         WHERE entry_id > ?1 AND sort_key = '' ORDER BY entry_id LIMIT ?2",
                    )
                    .bind(from)
                    .bind(SORT_KEY_BATCH)
                    .fetch_all(&mut *conn)
                    .await?;
                    for (entry_id, name) in &rows {
                        sqlx::query("UPDATE file_entries SET sort_key = ?2 WHERE entry_id = ?1")
                            .bind(entry_id)
                            .bind(sort_key(name))
                            .execute(&mut *conn)
                            .await?;
                    }
                    Ok(rows.last().map(|(entry_id, _)| *entry_id))
                })
                .await?;
            match next {
                Some(entry_id) => last = entry_id,
                None => return Ok(()),
            }
        }
    }

    async fn migrate_with(&self, migrator: &Migrator, backup_dir: &Path) -> Result<()> {
        let supported = migrator.iter().map(|m| m.version).max().unwrap_or(0);
        let current = self.schema_version().await?;
        if current > supported {
            return Err(DbError::SchemaTooNew {
                found: current,
                supported,
            });
        }
        if current < supported && self.has_tables().await? {
            let target = backup_dir.join(backup::pre_migration_name(supported, backup_dir));
            self.backup_to(&target).await?;
            tracing::info!(
                from = current,
                to = supported,
                "pre-migration backup written"
            );
        }
        migrator.run(&self.writer).await?;
        Ok(())
    }

    /// Returns the highest applied migration, or 0 for an empty database.
    ///
    /// # Errors
    /// Fails if the database cannot be read.
    pub async fn schema_version(&self) -> Result<i64> {
        let mut conn = self.writer.acquire().await?;
        let tracked: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = '_sqlx_migrations')",
        )
        .fetch_one(&mut *conn)
        .await?;
        if !tracked {
            return Ok(0);
        }
        Ok(
            sqlx::query_scalar("SELECT COALESCE(MAX(version), 0) FROM _sqlx_migrations")
                .fetch_one(&mut *conn)
                .await?,
        )
    }

    async fn has_tables(&self) -> Result<bool> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite\\_%' ESCAPE '\\')",
        )
        .fetch_one(&self.writer)
        .await?)
    }

    /// Borrows a reading connection.
    ///
    /// # Errors
    /// Fails if no connection becomes available in time.
    pub async fn read(&self) -> Result<ReadConn> {
        Ok(self.readers.acquire().await?)
    }

    /// Runs `work` in a transaction on the writing connection.
    ///
    /// The transaction is committed if `work` returns `Ok` and rolled back otherwise. There is
    /// only one writing connection, so calling `write` again from inside `work` would wait for
    /// itself.
    ///
    /// # Errors
    /// Returns the error of `work`, or a database error if the transaction cannot be completed.
    pub async fn write<T, F>(&self, work: F) -> Result<T>
    where
        F: AsyncFnOnce(&mut SqliteConnection) -> Result<T>,
    {
        // `IMMEDIATE` takes the write lock before the first statement. A deferred transaction that
        // starts with a read would fail with `SQLITE_BUSY_SNAPSHOT` when another connection (the
        // indexer) commits in between.
        let mut tx = self.writer.begin_with("BEGIN IMMEDIATE").await?;
        let value = work(&mut tx).await?;
        tx.commit().await?;
        Ok(value)
    }

    /// Writes a consistent copy of the database to `path`. Existing files are not overwritten.
    ///
    /// # Errors
    /// Fails if the target already exists, is not valid UTF-8, or cannot be written.
    pub async fn backup_to(&self, path: impl AsRef<Path>) -> Result<()> {
        let mut conn = self.writer.acquire().await?;
        backup::vacuum_into(&mut conn, path.as_ref()).await
    }

    /// Writes at most one daily copy (DATABASE.md 10, REC-04).
    ///
    /// The file is named `daily-<day>.db`, so a second call on the same day finds it and does
    /// nothing. Older daily copies are removed so that [`backup::DAILY_BACKUPS`] remain.
    ///
    /// # Errors
    /// Fails if the copy cannot be written or an old copy cannot be listed.
    pub async fn daily_backup(
        &self,
        backup_dir: impl AsRef<Path>,
        now_ms: i64,
    ) -> Result<Option<PathBuf>> {
        let dir = backup_dir.as_ref();
        std::fs::create_dir_all(dir).map_err(|source| DbError::CreateDir {
            path: dir.to_path_buf(),
            source,
        })?;
        let target = dir.join(backup::daily_backup_name(now_ms));
        if target.exists() {
            return Ok(None);
        }
        self.backup_to(&target).await?;
        backup::prune_daily_backups(dir)?;
        Ok(Some(target))
    }

    /// Runs `PRAGMA quick_check`, the first step of crash recovery (DATABASE.md 10).
    ///
    /// # Errors
    /// Returns [`DbError::Corrupt`] with the reported problems if the file is damaged.
    pub async fn quick_check(&self) -> Result<()> {
        let report: Vec<String> = match sqlx::query_scalar("PRAGMA quick_check")
            .fetch_all(&self.writer)
            .await
        {
            Ok(report) => report,
            // A damaged page can stop the check itself with SQLITE_CORRUPT (11) or SQLITE_NOTADB
            // (26) instead of a report. That is the same finding, not an unrelated failure.
            Err(sqlx::Error::Database(error))
                if matches!(error.code().as_deref(), Some("11" | "26")) =>
            {
                return Err(DbError::Corrupt(error.message().to_owned()));
            }
            Err(error) => return Err(error.into()),
        };
        if report.len() == 1 && report[0] == "ok" {
            Ok(())
        } else {
            Err(DbError::Corrupt(report.join("; ")))
        }
    }

    /// Returns the version of the bundled SQLite library.
    ///
    /// # Errors
    /// Fails if the query cannot be executed.
    pub async fn sqlite_version(&self) -> Result<String> {
        Ok(sqlx::query_scalar("SELECT sqlite_version()")
            .fetch_one(&self.writer)
            .await?)
    }

    /// Closes all connections and waits until they are released.
    pub async fn close(&self) {
        self.readers.close().await;
        self.writer.close().await;
    }
}

#[cfg(test)]
mod tests {
    use std::borrow::Cow;

    use sqlx::migrate::{Migration, MigrationType};
    use sqlx::{AssertSqlSafe, SqlSafeStr};

    use super::*;
    use crate::repo::settings::{self, Setting};

    /// The real migrations plus one test-only migration that follows them.
    fn with_extra_migration(sql: &str) -> Migrator {
        let version = MIGRATOR.iter().map(|m| m.version).max().unwrap_or(0) + 1;
        let mut migrations: Vec<Migration> = MIGRATOR.iter().cloned().collect();
        migrations.push(Migration::new(
            version,
            Cow::Borrowed("test"),
            MigrationType::Simple,
            AssertSqlSafe(sql.to_owned()).into_sql_str(),
            false,
        ));
        Migrator::with_migrations(migrations)
    }

    fn next_version() -> i64 {
        MIGRATOR.iter().map(|m| m.version).max().unwrap_or(0) + 1
    }

    /// Stand-in for `nexus_filesystem::natural_sort_key`: the test database has no entries when it
    /// is migrated, so the backfill is never called with a name.
    fn test_sort_key(name: &str) -> String {
        name.to_owned()
    }

    async fn database_with_one_setting(dir: &Path) -> (Db, Setting) {
        let db = Db::open(dir.join("nexus.db")).await.unwrap();
        db.migrate(dir.join("backups"), test_sort_key)
            .await
            .unwrap();
        let setting = Setting {
            key: "a.b".to_owned(),
            value: serde_json::json!(42),
            updated_at: 1,
        };
        db.write(async |conn| settings::insert(conn, &setting).await)
            .await
            .unwrap();
        (db, setting)
    }

    #[tokio::test]
    async fn existing_data_is_backed_up_before_a_migration() {
        let dir = tempfile::tempdir().unwrap();
        let backups = dir.path().join("backups");
        let (db, setting) = database_with_one_setting(dir.path()).await;

        let migrator = with_extra_migration("CREATE TABLE extra (id INTEGER PRIMARY KEY) STRICT");
        db.migrate_with(&migrator, &backups).await.unwrap();
        assert_eq!(db.schema_version().await.unwrap(), next_version());

        let copy = Db::open(backups.join(format!("pre-migration-{}.db", next_version())))
            .await
            .unwrap();
        assert_eq!(copy.schema_version().await.unwrap(), next_version() - 1);
        let mut conn = copy.read().await.unwrap();
        assert_eq!(settings::list(&mut conn).await.unwrap(), [setting]);

        drop(conn);
        copy.close().await;
        db.close().await;
        dir.close().unwrap();
    }

    #[tokio::test]
    async fn failed_migration_is_rolled_back_and_can_be_retried() {
        let dir = tempfile::tempdir().unwrap();
        let backups = dir.path().join("backups");
        let (db, setting) = database_with_one_setting(dir.path()).await;

        let broken = with_extra_migration("DELETE FROM settings; CREATE TABLE settings (x);");
        let error = db.migrate_with(&broken, &backups).await.unwrap_err();
        assert!(matches!(error, DbError::Migration(_)), "{error:?}");
        assert_eq!(db.schema_version().await.unwrap(), next_version() - 1);
        let mut conn = db.read().await.unwrap();
        assert_eq!(settings::list(&mut conn).await.unwrap(), [setting]);

        let fixed = with_extra_migration("CREATE TABLE extra (id INTEGER PRIMARY KEY) STRICT");
        db.migrate_with(&fixed, &backups).await.unwrap();
        assert_eq!(db.schema_version().await.unwrap(), next_version());
        // The copy of the first attempt is kept next to the new one.
        assert_eq!(std::fs::read_dir(&backups).unwrap().count(), 2);

        drop(conn);
        db.close().await;
        dir.close().unwrap();
    }
}
