//! Backups and the integrity check.

#![allow(clippy::unwrap_used)]

mod common;

use std::fs;
use std::io::{Seek, SeekFrom, Write};

use nexus_db::repo::{roots, volumes};
use nexus_db::{Db, DbError};

#[tokio::test]
async fn backup_opens_and_contains_the_same_rows() {
    let (dir, db) = common::migrated_db().await;
    let root = common::root("Projects");
    db.write(async |conn| {
        volumes::insert(conn, &common::volume()).await?;
        roots::insert(conn, &root).await
    })
    .await
    .unwrap();

    let target = dir.path().join("copies").join("Sicherung ä.db");
    db.backup_to(&target).await.unwrap();

    let copy = Db::open(&target).await.unwrap();
    copy.quick_check().await.unwrap();
    assert_eq!(copy.schema_version().await.unwrap(), 6);
    let mut conn = copy.read().await.unwrap();
    assert_eq!(volumes::list(&mut conn).await.unwrap(), [common::volume()]);
    assert_eq!(roots::list(&mut conn).await.unwrap(), [root]);

    drop(conn);
    copy.close().await;
    common::close(dir, db).await;
}

#[tokio::test]
async fn backup_never_overwrites_an_existing_file() {
    let (dir, db) = common::migrated_db().await;
    let target = dir.path().join("copy.db");
    std::fs::write(&target, b"keep me").unwrap();
    db.backup_to(&target).await.unwrap_err();
    assert_eq!(std::fs::read(&target).unwrap(), b"keep me");

    common::close(dir, db).await;
}

#[tokio::test]
async fn daily_backup_runs_once_per_day_and_keeps_seven_copies() {
    let (dir, db) = common::migrated_db().await;
    let backups = dir.path().join("daily");
    let day = 20_000_i64;

    let first = db.daily_backup(&backups, day * 86_400_000).await.unwrap();
    assert!(first.is_some(), "the first call writes today's copy");
    let second = db.daily_backup(&backups, day * 86_400_000).await.unwrap();
    assert!(
        second.is_none(),
        "a second call on the same day does nothing"
    );
    assert_eq!(fs::read_dir(&backups).unwrap().count(), 1);

    for offset in 1..8 {
        db.daily_backup(&backups, (day + offset) * 86_400_000)
            .await
            .unwrap();
    }
    let mut names: Vec<String> = fs::read_dir(&backups)
        .unwrap()
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names.len(), 7);
    assert!(
        !names.contains(&nexus_db::daily_backup_name(day * 86_400_000)),
        "the oldest copy is removed: {names:?}"
    );

    common::close(dir, db).await;
}

#[tokio::test]
async fn open_reports_a_folder_that_cannot_be_created() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("file");
    std::fs::write(&file, b"x").unwrap();
    let error = Db::open(file.join("nexus.db")).await.unwrap_err();
    assert!(matches!(error, DbError::CreateDir { .. }), "{error:?}");
}

#[tokio::test]
async fn quick_check_detects_damage() {
    let (dir, db) = common::migrated_db().await;
    db.quick_check().await.unwrap();
    db.write(async |conn| {
        // Enough data that the end of the file is a data page and not part of the schema, so the
        // database can still be opened and `quick_check` reports the damage.
        for index in 0..4_000 {
            sqlx::query(
                "INSERT INTO settings VALUES ('key.' || ?1, '\"' || hex(zeroblob(100)) || '\"', 1)",
            )
            .bind(index)
            .execute(&mut *conn)
            .await?;
        }
        Ok(())
    })
    .await
    .unwrap();
    let copy = dir.path().join("damaged.db");
    db.backup_to(&copy).await.unwrap();

    // Overwrite one page in the middle of the file; the header and the schema stay readable and
    // the page belongs to the inserted settings rows.
    let mut file = std::fs::OpenOptions::new().write(true).open(&copy).unwrap();
    let length = file.metadata().unwrap().len();
    file.seek(SeekFrom::Start(length / 2)).unwrap();
    file.write_all(&[0xFF; 4096]).unwrap();
    drop(file);

    let damaged = Db::open(&copy).await.unwrap();
    let error = damaged.quick_check().await.unwrap_err();
    assert!(matches!(error, DbError::Corrupt(_)), "{error:?}");

    damaged.close().await;
    common::close(dir, db).await;
}

/// REC-04 on Windows: a SQLite connection that has just been dropped may keep the damaged file
/// open for a moment. Moving it aside waits briefly instead of failing the whole start.
#[cfg(windows)]
#[tokio::test]
async fn recovery_waits_for_a_briefly_held_damaged_file() {
    use std::os::windows::fs::OpenOptionsExt;

    let dir = tempfile::tempdir().unwrap();
    let database = dir.path().join("database").join("nexus.db");
    fs::create_dir_all(database.parent().unwrap()).unwrap();
    fs::write(&database, [0_u8; 4096]).unwrap();

    // Share mode 0: no other handle may rename or delete the file while this one is open.
    let holder = fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(&database)
        .unwrap();
    let release = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(200));
        drop(holder);
    });

    let restored = nexus_db::recover_database(&database, &dir.path().join("backups"), 1)
        .await
        .unwrap();
    release.join().unwrap();

    assert!(restored.is_none());
    assert!(!database.exists());
    assert!(
        dir.path()
            .join("database")
            .join("nexus.db.corrupt-1")
            .exists()
    );
}
