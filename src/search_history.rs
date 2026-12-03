use crate::{ApiError, Result, interaction::ShelfTab};
use rusqlite::{Connection, TransactionBehavior, params};
use std::path::Path;

const LIMIT: usize = 10;

pub(crate) fn update(root: &Path, tab: ShelfTab, query: Option<String>) -> Result<Vec<String>> {
    let tab = serde_json::to_value(tab).expect("shelf tab is serializable");
    let tab = tab.as_str().expect("shelf tab serializes as a string");
    let mut db = Connection::open(root.join("search-history.sqlite3"))?;
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS queries (
            id INTEGER PRIMARY KEY,
            tab TEXT NOT NULL,
            query TEXT NOT NULL,
            UNIQUE(tab, query)
        )",
    )?;
    if let Some(query) = query.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        if query.len() > 4096 {
            return Err(ApiError::new(
                "invalid_argument",
                "Search query exceeds 4096 bytes",
            ));
        }
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute(
            "INSERT OR REPLACE INTO queries(tab, query) VALUES (?1, ?2)",
            params![tab, query],
        )?;
        tx.execute(
            "DELETE FROM queries WHERE tab=?1 AND id NOT IN
             (SELECT id FROM queries WHERE tab=?1 ORDER BY id DESC LIMIT ?2)",
            params![tab, LIMIT],
        )?;
        tx.commit()?;
    }
    let mut statement =
        db.prepare("SELECT query FROM queries WHERE tab=?1 ORDER BY id DESC LIMIT ?2")?;
    Ok(statement
        .query_map(params![tab, LIMIT], |row| row.get(0))?
        .collect::<std::result::Result<_, _>>()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retains_ten_distinct_queries_per_tab_in_recency_order() {
        let root = tempfile::tempdir().unwrap();
        for n in 0..11 {
            update(root.path(), ShelfTab::Text, Some(n.to_string())).unwrap();
        }
        let history = update(root.path(), ShelfTab::Text, Some("5".into())).unwrap();
        assert_eq!(history, ["5", "10", "9", "8", "7", "6", "4", "3", "2", "1"]);
        assert!(
            update(root.path(), ShelfTab::Links, None)
                .unwrap()
                .is_empty()
        );
        assert_eq!(update(root.path(), ShelfTab::Text, None).unwrap(), history);
    }
}
