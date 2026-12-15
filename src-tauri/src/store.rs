//! Script library and settings, kept in one SQLite file in the user's data dir.

use anyhow::{Context, Result};
use parking_lot::Mutex;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

pub struct Store {
    db: Mutex<Connection>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ScriptMeta {
    pub id: String,
    pub title: String,
    pub preview: String,
    pub words: usize,
    pub updated: i64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Script {
    pub id: String,
    pub title: String,
    pub body: String,
    pub created: i64,
    pub updated: i64,
}

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

pub fn data_dir() -> PathBuf {
    dirs::data_dir().unwrap_or_else(std::env::temp_dir).join("reko")
}

const WELCOME: &str = include_str!("welcome.md");

impl Store {
    pub fn open() -> Result<Self> {
        let dir = data_dir();
        std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
        Self::open_at(dir.join("reko.db"))
    }

    pub fn open_at(path: PathBuf) -> Result<Self> {
        let db = Connection::open(&path).with_context(|| format!("opening {}", path.display()))?;
        db.execute_batch(
            "PRAGMA journal_mode=WAL;
             CREATE TABLE IF NOT EXISTS scripts (
                 id TEXT PRIMARY KEY,
                 title TEXT NOT NULL,
                 body TEXT NOT NULL,
                 created INTEGER NOT NULL,
                 updated INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS kv (key TEXT PRIMARY KEY, value TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS rehearsals (
                 id TEXT PRIMARY KEY,
                 script_id TEXT NOT NULL,
                 started INTEGER NOT NULL,
                 data TEXT NOT NULL
             );
             CREATE INDEX IF NOT EXISTS rehearsals_script ON rehearsals(script_id, started);",
        )?;
        let store = Store { db: Mutex::new(db) };
        let seeded: Option<String> = store.get_kv("seeded")?;
        if seeded.is_none() {
            store.create("Welcome to Reko", WELCOME)?;
            store.set_kv("seeded", "1")?;
        }
        Ok(store)
    }

    pub fn list(&self) -> Result<Vec<ScriptMeta>> {
        let db = self.db.lock();
        let mut stmt = db.prepare("SELECT id, title, body, updated FROM scripts ORDER BY updated DESC")?;
        let rows = stmt.query_map([], |r| {
            let body: String = r.get(2)?;
            Ok(ScriptMeta {
                id: r.get(0)?,
                title: r.get(1)?,
                preview: preview(&body),
                words: spoken_words(&body),
                updated: r.get(3)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn get(&self, id: &str) -> Result<Option<Script>> {
        let db = self.db.lock();
        Ok(db
            .query_row("SELECT id, title, body, created, updated FROM scripts WHERE id = ?1", [id], |r| {
                Ok(Script { id: r.get(0)?, title: r.get(1)?, body: r.get(2)?, created: r.get(3)?, updated: r.get(4)? })
            })
            .optional()?)
    }

    pub fn create(&self, title: &str, body: &str) -> Result<Script> {
        let t = now();
        let s = Script { id: uuid::Uuid::new_v4().to_string(), title: title.into(), body: body.into(), created: t, updated: t };
        self.db.lock().execute(
            "INSERT INTO scripts (id, title, body, created, updated) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![s.id, s.title, s.body, s.created, s.updated],
        )?;
        Ok(s)
    }

    pub fn update(&self, id: &str, title: &str, body: &str) -> Result<i64> {
        let t = now();
        let n = self
            .db
            .lock()
            .execute("UPDATE scripts SET title = ?2, body = ?3, updated = ?4 WHERE id = ?1", params![id, title, body, t])?;
        anyhow::ensure!(n == 1, "script not found");
        Ok(t)
    }

    pub fn delete(&self, id: &str) -> Result<()> {
        let db = self.db.lock();
        db.execute("DELETE FROM scripts WHERE id = ?1", [id])?;
        db.execute("DELETE FROM rehearsals WHERE script_id = ?1", [id])?;
        Ok(())
    }

    /// Save (or update) one rehearsal take. `data` is the prompter's summary, kept as JSON
    /// so new stats can be added without migrations.
    pub fn save_rehearsal(&self, id: &str, script_id: &str, started: i64, data: &serde_json::Value) -> Result<()> {
        let db = self.db.lock();
        db.execute(
            "INSERT OR REPLACE INTO rehearsals (id, script_id, started, data) VALUES (?1, ?2, ?3, ?4)",
            params![id, script_id, started, data.to_string()],
        )?;
        // Keep the 50 most recent takes per script.
        db.execute(
            "DELETE FROM rehearsals WHERE script_id = ?1 AND id NOT IN
               (SELECT id FROM rehearsals WHERE script_id = ?1 ORDER BY started DESC LIMIT 50)",
            params![script_id],
        )?;
        Ok(())
    }

    pub fn list_rehearsals(&self, script_id: &str) -> Result<Vec<serde_json::Value>> {
        let db = self.db.lock();
        let mut stmt = db.prepare("SELECT id, started, data FROM rehearsals WHERE script_id = ?1 ORDER BY started DESC")?;
        let rows = stmt.query_map(params![script_id], |r| {
            let id: String = r.get(0)?;
            let started: i64 = r.get(1)?;
            let data: String = r.get(2)?;
            Ok((id, started, data))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (id, started, data) = row?;
            let mut v: serde_json::Value = serde_json::from_str(&data).unwrap_or(serde_json::json!({}));
            if let Some(obj) = v.as_object_mut() {
                obj.insert("id".into(), id.into());
                obj.insert("started".into(), started.into());
            }
            out.push(v);
        }
        Ok(out)
    }

    pub fn delete_rehearsal(&self, id: &str) -> Result<()> {
        self.db.lock().execute("DELETE FROM rehearsals WHERE id = ?1", params![id])?;
        Ok(())
    }

    /// A number that changes whenever another program writes to the library
    /// (the `reko script` commands do). Writes made through this `Store`
    /// don't change it.
    pub fn data_version(&self) -> Result<i64> {
        Ok(self.db.lock().query_row("PRAGMA data_version", [], |r| r.get(0))?)
    }

    /// When each script was last changed, by id.
    pub fn stamps(&self) -> Result<std::collections::HashMap<String, i64>> {
        let db = self.db.lock();
        let mut stmt = db.prepare("SELECT id, updated FROM scripts")?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn get_kv(&self, key: &str) -> Result<Option<String>> {
        Ok(self.db.lock().query_row("SELECT value FROM kv WHERE key = ?1", [key], |r| r.get(0)).optional()?)
    }

    pub fn set_kv(&self, key: &str, value: &str) -> Result<()> {
        self.db.lock().execute(
            "INSERT INTO kv (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }
}

/// Words a reader will say: headings, dividers and [notes] are left out
/// (matches the editor's count in src/lib/script.ts).
pub fn spoken_words(body: &str) -> usize {
    body.lines()
        .map(str::trim)
        .filter(|l| !l.starts_with('#') && !(l.len() >= 3 && l.chars().all(|c| c == '-' || c == '*' || c == '_')))
        .map(|l| {
            let mut out = String::new();
            let mut depth = 0;
            for c in l.chars() {
                match c {
                    '[' => depth += 1,
                    ']' if depth > 0 => {
                        depth -= 1;
                        out.push(' ');
                    }
                    _ if depth == 0 => out.push(c),
                    _ => {}
                }
            }
            out.replace("**", " ").split_whitespace().count()
        })
        .sum()
}

fn preview(body: &str) -> String {
    let flat: String = body
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#') && *l != "---")
        .filter(|l| {
            let low = l.to_ascii_lowercase();
            !(low.ends_with(']') && (low.starts_with("[picture:") || low.starts_with("[image:")))
        })
        .collect::<Vec<_>>()
        .join(" ");
    flat.chars().take(120).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crud_roundtrip() {
        let dir = std::env::temp_dir().join(format!("reko-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let store = Store::open_at(dir.join("t.db")).unwrap();
        assert_eq!(store.list().unwrap().len(), 1, "welcome script seeded");
        let s = store.create("Hi", "# Intro\nhello world").unwrap();
        store.update(&s.id, "Hi 2", "hello there world").unwrap();
        let got = store.get(&s.id).unwrap().unwrap();
        assert_eq!(got.title, "Hi 2");
        let meta = store.list().unwrap();
        // By id, not position: scripts made in the same millisecond tie on order.
        assert_eq!(meta.iter().find(|m| m.id == s.id).unwrap().words, 3);
        assert_eq!(spoken_words("# Head\nsay **this** [not this] now\n---\n[pause]"), 3);
        store.delete(&s.id).unwrap();
        assert!(store.get(&s.id).unwrap().is_none());
        store.set_kv("a", "1").unwrap();
        store.set_kv("a", "2").unwrap();
        assert_eq!(store.get_kv("a").unwrap().as_deref(), Some("2"));
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn sees_writes_from_another_program() {
        let dir = std::env::temp_dir().join(format!("reko-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let app = Store::open_at(dir.join("t.db")).unwrap();
        let cli = Store::open_at(dir.join("t.db")).unwrap();
        let v0 = app.data_version().unwrap();
        let own = app.create("Mine", "written in the app").unwrap();
        assert_eq!(app.data_version().unwrap(), v0, "own writes don't count");
        let before = app.stamps().unwrap();
        let theirs = cli.create("Theirs", "written in the terminal").unwrap();
        cli.update(&own.id, "Mine", "changed in the terminal").unwrap();
        assert_ne!(app.data_version().unwrap(), v0);
        let after = app.stamps().unwrap();
        assert!(!before.contains_key(&theirs.id) && after.contains_key(&theirs.id));
        assert!(after[&own.id] >= before[&own.id]);
        assert_eq!(app.get(&own.id).unwrap().unwrap().body, "changed in the terminal");
        std::fs::remove_dir_all(dir).ok();
    }
}
