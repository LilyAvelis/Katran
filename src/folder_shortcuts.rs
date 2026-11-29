use crate::{ApiError, Result};
use rusqlite::{OptionalExtension, TransactionBehavior};
use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Serialize)]
pub(crate) struct Binding {
    key: String,
    path: PathBuf,
}

fn database(root: &Path) -> Result<rusqlite::Connection> {
    let db = rusqlite::Connection::open(root.join("folder-shortcuts.sqlite3"))?;
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS bindings (key TEXT PRIMARY KEY, path TEXT NOT NULL)",
    )?;
    Ok(db)
}
fn validate_key(key: &str) -> Result<()> {
    if key.len() == 1 && key.as_bytes()[0].is_ascii_uppercase() {
        Ok(())
    } else {
        Err(ApiError::new("folder_shortcut", "Choose a letter A–Z"))
    }
}
pub(crate) fn list(root: &Path) -> Result<Vec<Binding>> {
    let db = database(root)?;
    let mut query = db.prepare("SELECT key,path FROM bindings ORDER BY key")?;
    let items = query
        .query_map([], |row| {
            Ok(Binding {
                key: row.get(0)?,
                path: PathBuf::from(row.get::<_, String>(1)?),
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(items)
}
pub(crate) fn set(root: &Path, key: &str, path: &Path) -> Result<()> {
    validate_key(key)?;
    if !path.is_absolute() || !path.is_dir() {
        return Err(ApiError::new(
            "folder_shortcut",
            "Folder is missing or unavailable",
        ));
    }
    let path = path.canonicalize()?;
    let path = path
        .to_str()
        .ok_or_else(|| ApiError::new("folder_shortcut", "Invalid folder path"))?;
    let mut db = database(root)?;
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let existing: Option<String> = tx
        .query_row("SELECT path FROM bindings WHERE key=?1", [key], |r| {
            r.get(0)
        })
        .optional()?;
    if let Some(existing) = existing {
        if existing != path {
            return Err(ApiError::new(
                "folder_shortcut",
                "Letter is already assigned; remove it from the G list first",
            ));
        }
        tx.commit()?;
        return Ok(());
    }
    tx.execute(
        "INSERT INTO bindings(key,path) VALUES (?1,?2)",
        rusqlite::params![key, path],
    )?;
    tx.commit()?;
    Ok(())
}
pub(crate) fn remove(root: &Path, key: &str) -> Result<()> {
    validate_key(key)?;
    database(root)?.execute("DELETE FROM bindings WHERE key=?1", [key])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bindings_persist_conflicts_do_not_replace_and_removal_allows_reassignment() {
        let profile = tempfile::tempdir().unwrap();
        let first = tempfile::tempdir().unwrap();
        let second = tempfile::tempdir().unwrap();
        set(profile.path(), "G", first.path()).unwrap();
        assert!(set(profile.path(), "G", second.path()).is_err());
        assert_eq!(
            list(profile.path()).unwrap()[0].path,
            first.path().canonicalize().unwrap()
        );
        assert!(set(profile.path(), "g", second.path()).is_err());
        remove(profile.path(), "G").unwrap();
        set(profile.path(), "G", second.path()).unwrap();
        assert_eq!(
            list(profile.path()).unwrap()[0].path,
            second.path().canonicalize().unwrap()
        );
    }

    #[test]
    fn missing_target_is_rejected_but_existing_binding_is_retained() {
        let profile = tempfile::tempdir().unwrap();
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().to_path_buf();
        let canonical = path.canonicalize().unwrap();
        set(profile.path(), "S", &path).unwrap();
        drop(folder);
        assert!(set(profile.path(), "T", &path).is_err());
        assert_eq!(list(profile.path()).unwrap()[0].path, canonical);
    }
}
