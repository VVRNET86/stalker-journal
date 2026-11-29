use rusqlite::{Connection, Result, params};
use s2_save::Snapshot;
use serde::Serialize;
use std::path::Path;

pub const CATALOG: &str = include_str!("../../../data/simulation/catalog.json");
pub struct Journal(Connection);
#[derive(Serialize)]
pub struct View {
    pub runs: Vec<String>,
    pub run: String,
    pub finds: Vec<Find>,
    pub saves: u32,
}
#[derive(Serialize)]
pub struct Find {
    pub id: String,
    pub first: i64,
    pub file: String,
    pub context: String,
    pub current: Option<String>,
}
impl Journal {
    pub fn open(path: &Path) -> Result<Self> {
        Self::init(Connection::open(path)?)
    }
    fn init(c: Connection) -> Result<Self> {
        c.execute_batch("PRAGMA foreign_keys=ON;
CREATE TABLE IF NOT EXISTS saves(id INTEGER PRIMARY KEY,run TEXT NOT NULL, file TEXT NOT NULL,stamp INTEGER NOT NULL,digest TEXT NOT NULL, UNIQUE(run,file,stamp,digest));
CREATE TABLE IF NOT EXISTS items(save INTEGER REFERENCES saves(id),artifact TEXT,context TEXT,PRIMARY KEY(save,artifact,context));
CREATE INDEX IF NOT EXISTS chronological ON saves(run,stamp,file,digest);
CREATE TABLE IF NOT EXISTS inspections(digest TEXT PRIMARY KEY,adapter INTEGER NOT NULL,report TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS settings(key TEXT PRIMARY KEY,value TEXT NOT NULL);")?;
        Ok(Self(c))
    }
    pub fn remember_inspection(&self, digest: &str, report: &str) -> Result<()> {
        self.0.execute(
            "INSERT OR REPLACE INTO inspections VALUES(?,1,?)",
            (digest, report),
        )?;
        Ok(())
    }
    pub fn inspection(&self, digest: &str) -> Result<Option<String>> {
        use rusqlite::OptionalExtension;
        self.0
            .query_row(
                "SELECT report FROM inspections WHERE digest=? AND adapter=1",
                [digest],
                |r| r.get(0),
            )
            .optional()
    }
    pub fn set(&self, k: &str, v: &str) -> Result<()> {
        self.0
            .execute("INSERT OR REPLACE INTO settings VALUES(?,?)", (k, v))?;
        Ok(())
    }
    pub fn get(&self, k: &str) -> Result<Option<String>> {
        use rusqlite::OptionalExtension;
        self.0
            .query_row("SELECT value FROM settings WHERE key=?", [k], |r| r.get(0))
            .optional()
    }
    pub fn ingest(&mut self, s: &Snapshot, file: &str, stamp: i64, digest: &str) -> Result<bool> {
        let tx = self.0.transaction()?;
        let fresh = tx.execute(
            "INSERT OR IGNORE INTO saves(run,file,stamp,digest) VALUES(?,?,?,?)",
            params![s.playthrough, file, stamp, digest],
        )? > 0;
        if fresh {
            let id = tx.last_insert_rowid();
            for item in &s.items {
                tx.execute(
                    "INSERT OR IGNORE INTO items VALUES(?,?,?)",
                    params![id, item.id, item.context.name()],
                )?;
            }
        }
        tx.commit()?;
        Ok(fresh)
    }
    pub fn view(&self, requested: &str) -> Result<View> {
        let runs = self
            .0
            .prepare("SELECT DISTINCT run FROM saves ORDER BY run")?
            .query_map([], |r| r.get::<_, String>(0))?
            .collect::<Result<Vec<_>>>()?;
        let run = runs
            .iter()
            .find(|s| s.as_str() == requested)
            .or_else(|| runs.first())
            .cloned()
            .unwrap_or_default();
        let saves = self
            .0
            .query_row("SELECT COUNT(*) FROM saves WHERE run=?", [&run], |r| {
                r.get(0)
            })?;
        let mut q=self.0.prepare("WITH history AS (
SELECT artifact,stamp,file,context,ROW_NUMBER() OVER(PARTITION BY artifact ORDER BY stamp,file,digest,context) AS seq
FROM saves JOIN items ON saves.id=items.save WHERE run=?1),
latest AS (SELECT id FROM saves WHERE run=?1 ORDER BY stamp DESC,file DESC,digest DESC LIMIT 1)
SELECT artifact,stamp,file,context,(SELECT context FROM items JOIN latest ON latest.id=items.save WHERE items.artifact=history.artifact ORDER BY CASE context WHEN 'inventory' THEN 0 WHEN 'equipped' THEN 1 ELSE 2 END LIMIT 1)
FROM history WHERE seq=1 ORDER BY stamp DESC,file,artifact")?;
        let finds = q
            .query_map([&run], |r| {
                Ok(Find {
                    id: r.get(0)?,
                    first: r.get(1)?,
                    file: r.get(2)?,
                    context: r.get(3)?,
                    current: r.get(4)?,
                })
            })?
            .collect::<Result<Vec<_>>>()?;
        Ok(View {
            runs,
            run,
            saves,
            finds,
        })
    }
    pub fn backup(&self, path: &Path) -> Result<()> {
        self.0
            .backup("main", path, None::<fn(rusqlite::backup::Progress)>)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn history_and_replay() -> Result<(), Box<dyn std::error::Error>> {
        let mut db = Journal::init(Connection::open_in_memory()?)?;
        let a: Snapshot = serde_json::from_str(include_str!("../../../data/simulation/1.json"))?;
        let b: Snapshot = serde_json::from_str(include_str!("../../../data/simulation/3.json"))?;
        db.ingest(&b, "same", 20, "b")?;
        db.ingest(&a, "same", 10, "a")?;
        assert!(!db.ingest(&a, "same", 10, "a")?);
        let v = db.view("Alpha")?;
        assert_eq!(v.saves, 2);
        assert_eq!(v.finds.len(), 3);
        assert!(
            v.finds
                .iter()
                .any(|f| f.id == "sim-01" && f.first == 10 && f.current.is_none())
        );
        Ok(())
    }
}

#[cfg(test)]
mod backup_tests {
    use super::*;
    #[test]
    fn backup_retains_source_and_cached_inspection() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let db = Journal::open(&dir.path().join("original.sqlite"))?;
        db.set("folder", "example")?;
        db.remember_inspection("test-digest", "{}")?;
        let backup = dir.path().join("backup.sqlite");
        db.backup(&backup)?;
        let reopened = Journal::open(&backup)?;
        assert_eq!(reopened.get("folder")?.as_deref(), Some("example"));
        assert_eq!(reopened.inspection("test-digest")?.as_deref(), Some("{}"));
        Ok(())
    }
}
