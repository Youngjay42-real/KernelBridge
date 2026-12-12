use anyhow::Context;
use chrono::Utc;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RepairTransactionRecord {
    pub id: String,
    pub timestamp: String,
    pub category: String,
    pub strategy_id: String,
    pub strategy_title: String,
    pub status: String, // "applied" | "verified" | "rolled_back" | "failed"
    pub operations_json: String,
    pub backup_dir: String,
    pub verification_json: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KeyProfileRecord {
    pub id: String,
    pub name: String,
    pub active: bool,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KeyMappingRecord {
    pub id: String,
    pub profile_id: String,
    pub button_label: String,
    pub source_device_match: String,
    pub source_scancode: Option<String>,
    pub source_keycode: String,
    pub trigger_mode: String, // "single_press" | "long_press" | "double_press" | "chord"
    pub hold_ms: u32,
    pub action_kind: String, // "restore_key" | "emit_key" | "launch_app" | "system_action" | "de_shortcut"
    pub action_value: String,
    pub enabled: bool,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KernelSnapshot {
    pub id: String,
    pub kernel_release: String,
    pub timestamp: String,
    pub modules_json: String,
    pub audio_codecs_json: String,
    pub input_devices_json: String,
    pub working_categories_json: String,
}

pub struct KnowledgeStore {
    conn: Mutex<Connection>,
    pub db_path: PathBuf,
}

impl KnowledgeStore {
    pub fn open_default() -> anyhow::Result<Self> {
        let base = dirs::data_local_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("kernelbridge");
        std::fs::create_dir_all(&base)?;
        Self::open_at(base.join("kernelbridge.db"))
    }

    pub fn open_at(path: impl AsRef<Path>) -> anyhow::Result<Self> {
        let db_path = path.as_ref().to_path_buf();
        if let Some(parent) = db_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(&db_path)
            .with_context(|| format!("Opening SQLite DB at {}", db_path.display()))?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        let store = Self {
            conn: Mutex::new(conn),
            db_path,
        };
        store.migrate()?;
        Ok(store)
    }

    fn migrate(&self) -> anyhow::Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute_batch(
            r#"
            CREATE TABLE IF NOT EXISTS repair_transactions (
                id TEXT PRIMARY KEY,
                timestamp TEXT NOT NULL,
                category TEXT NOT NULL,
                strategy_id TEXT NOT NULL,
                strategy_title TEXT NOT NULL,
                status TEXT NOT NULL,
                operations_json TEXT NOT NULL,
                backup_dir TEXT NOT NULL,
                verification_json TEXT
            );

            CREATE TABLE IF NOT EXISTS key_profiles (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL UNIQUE,
                active INTEGER NOT NULL DEFAULT 0,
                created_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS key_mappings (
                id TEXT PRIMARY KEY,
                profile_id TEXT NOT NULL,
                button_label TEXT NOT NULL,
                source_device_match TEXT NOT NULL,
                source_scancode TEXT,
                source_keycode TEXT NOT NULL,
                trigger_mode TEXT NOT NULL,
                hold_ms INTEGER NOT NULL DEFAULT 500,
                action_kind TEXT NOT NULL,
                action_value TEXT NOT NULL,
                enabled INTEGER NOT NULL DEFAULT 1,
                updated_at TEXT NOT NULL,
                FOREIGN KEY(profile_id) REFERENCES key_profiles(id) ON DELETE CASCADE
            );

            CREATE TABLE IF NOT EXISTS kernel_snapshots (
                id TEXT PRIMARY KEY,
                kernel_release TEXT NOT NULL,
                timestamp TEXT NOT NULL,
                modules_json TEXT NOT NULL,
                audio_codecs_json TEXT NOT NULL,
                input_devices_json TEXT NOT NULL,
                working_categories_json TEXT NOT NULL
            );
            "#,
        )?;

        // Ensure a default key profile exists
        let count: i64 =
            conn.query_row("SELECT COUNT(*) FROM key_profiles", [], |r| r.get(0))?;
        if count == 0 {
            conn.execute(
                "INSERT INTO key_profiles (id, name, active, created_at) VALUES (?1, ?2, 1, ?3)",
                params!["default", "Default Workshop Profile", Utc::now().to_rfc3339()],
            )?;
        }
        Ok(())
    }

    pub fn record_transaction(&self, rec: &RepairTransactionRecord) -> anyhow::Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            r#"INSERT OR REPLACE INTO repair_transactions
               (id, timestamp, category, strategy_id, strategy_title, status, operations_json, backup_dir, verification_json)
               VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)"#,
            params![
                rec.id,
                rec.timestamp,
                rec.category,
                rec.strategy_id,
                rec.strategy_title,
                rec.status,
                rec.operations_json,
                rec.backup_dir,
                rec.verification_json,
            ],
        )?;
        Ok(())
    }

    pub fn update_transaction_status(
        &self,
        id: &str,
        status: &str,
        verification_json: Option<&str>,
    ) -> anyhow::Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE repair_transactions SET status = ?1, verification_json = COALESCE(?2, verification_json) WHERE id = ?3",
            params![status, verification_json, id],
        )?;
        Ok(())
    }

    pub fn list_transactions(&self, limit: usize) -> anyhow::Result<Vec<RepairTransactionRecord>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, timestamp, category, strategy_id, strategy_title, status, operations_json, backup_dir, verification_json
             FROM repair_transactions ORDER BY timestamp DESC LIMIT ?1",
        )?;
        let rows = stmt
            .query_map(params![limit as i64], |r| {
                Ok(RepairTransactionRecord {
                    id: r.get(0)?,
                    timestamp: r.get(1)?,
                    category: r.get(2)?,
                    strategy_id: r.get(3)?,
                    strategy_title: r.get(4)?,
                    status: r.get(5)?,
                    operations_json: r.get(6)?,
                    backup_dir: r.get(7)?,
                    verification_json: r.get(8)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn get_transaction(&self, id: &str) -> anyhow::Result<Option<RepairTransactionRecord>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, timestamp, category, strategy_id, strategy_title, status, operations_json, backup_dir, verification_json
             FROM repair_transactions WHERE id = ?1",
        )?;
        let mut rows = stmt.query_map(params![id], |r| {
            Ok(RepairTransactionRecord {
                id: r.get(0)?,
                timestamp: r.get(1)?,
                category: r.get(2)?,
                strategy_id: r.get(3)?,
                strategy_title: r.get(4)?,
                status: r.get(5)?,
                operations_json: r.get(6)?,
                backup_dir: r.get(7)?,
                verification_json: r.get(8)?,
            })
        })?;
        Ok(rows.next().transpose()?)
    }

    pub fn list_key_profiles(&self) -> anyhow::Result<Vec<KeyProfileRecord>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, name, active, created_at FROM key_profiles ORDER BY active DESC, created_at ASC",
        )?;
        let rows = stmt
            .query_map([], |r| {
                Ok(KeyProfileRecord {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    active: r.get::<_, i64>(2)? != 0,
                    created_at: r.get(3)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn upsert_key_profile(&self, id: &str, name: &str, active: bool) -> anyhow::Result<()> {
        let conn = self.conn.lock().unwrap();
        if active {
            conn.execute("UPDATE key_profiles SET active = 0", [])?;
        }
        conn.execute(
            "INSERT OR REPLACE INTO key_profiles (id, name, active, created_at) VALUES (?1, ?2, ?3, ?4)",
            params![id, name, if active { 1 } else { 0 }, Utc::now().to_rfc3339()],
        )?;
        Ok(())
    }

    pub fn upsert_key_mapping(&self, m: &KeyMappingRecord) -> anyhow::Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            r#"INSERT OR REPLACE INTO key_mappings
               (id, profile_id, button_label, source_device_match, source_scancode, source_keycode, trigger_mode, hold_ms, action_kind, action_value, enabled, updated_at)
               VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)"#,
            params![
                m.id,
                m.profile_id,
                m.button_label,
                m.source_device_match,
                m.source_scancode,
                m.source_keycode,
                m.trigger_mode,
                m.hold_ms,
                m.action_kind,
                m.action_value,
                if m.enabled { 1 } else { 0 },
                m.updated_at,
            ],
        )?;
        Ok(())
    }

    pub fn delete_key_mapping(&self, id: &str) -> anyhow::Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM key_mappings WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn list_key_mappings(&self, profile_id: Option<&str>) -> anyhow::Result<Vec<KeyMappingRecord>> {
        let conn = self.conn.lock().unwrap();
        let sql = if profile_id.is_some() {
            "SELECT id, profile_id, button_label, source_device_match, source_scancode, source_keycode, trigger_mode, hold_ms, action_kind, action_value, enabled, updated_at
             FROM key_mappings WHERE profile_id = ?1 ORDER BY updated_at DESC"
        } else {
            "SELECT id, profile_id, button_label, source_device_match, source_scancode, source_keycode, trigger_mode, hold_ms, action_kind, action_value, enabled, updated_at
             FROM key_mappings ORDER BY updated_at DESC"
        };
        let mut stmt = conn.prepare(sql)?;
        let map_row = |r: &rusqlite::Row<'_>| -> rusqlite::Result<KeyMappingRecord> {
            Ok(KeyMappingRecord {
                id: r.get(0)?,
                profile_id: r.get(1)?,
                button_label: r.get(2)?,
                source_device_match: r.get(3)?,
                source_scancode: r.get(4)?,
                source_keycode: r.get(5)?,
                trigger_mode: r.get(6)?,
                hold_ms: r.get(7)?,
                action_kind: r.get(8)?,
                action_value: r.get(9)?,
                enabled: r.get::<_, i64>(10)? != 0,
                updated_at: r.get(11)?,
            })
        };
        let rows = if let Some(pid) = profile_id {
            stmt.query_map(params![pid], map_row)?
                .collect::<Result<Vec<_>, _>>()?
        } else {
            stmt.query_map([], map_row)?
                .collect::<Result<Vec<_>, _>>()?
        };
        Ok(rows)
    }

    pub fn save_kernel_snapshot(&self, snap: &KernelSnapshot) -> anyhow::Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            r#"INSERT OR REPLACE INTO kernel_snapshots
               (id, kernel_release, timestamp, modules_json, audio_codecs_json, input_devices_json, working_categories_json)
               VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)"#,
            params![
                snap.id,
                snap.kernel_release,
                snap.timestamp,
                snap.modules_json,
                snap.audio_codecs_json,
                snap.input_devices_json,
                snap.working_categories_json,
            ],
        )?;
        Ok(())
    }

    pub fn list_kernel_snapshots(&self) -> anyhow::Result<Vec<KernelSnapshot>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, kernel_release, timestamp, modules_json, audio_codecs_json, input_devices_json, working_categories_json
             FROM kernel_snapshots ORDER BY timestamp DESC LIMIT 20",
        )?;
        let rows = stmt
            .query_map([], |r| {
                Ok(KernelSnapshot {
                    id: r.get(0)?,
                    kernel_release: r.get(1)?,
                    timestamp: r.get(2)?,
                    modules_json: r.get(3)?,
                    audio_codecs_json: r.get(4)?,
                    input_devices_json: r.get(5)?,
                    working_categories_json: r.get(6)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sqlite_roundtrip_transactions_and_mappings() {
        let tmp = std::env::temp_dir().join(format!("kb-test-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&tmp);
        let store = KnowledgeStore::open_at(&tmp).unwrap();

        let profiles = store.list_key_profiles().unwrap();
        assert!(!profiles.is_empty());

        store
            .record_transaction(&RepairTransactionRecord {
                id: "tx-1".to_string(),
                timestamp: Utc::now().to_rfc3339(),
                category: "SpecialKeys".to_string(),
                strategy_id: "enable_intel_hid_5_button_array".to_string(),
                strategy_title: "Enable 5 button array".to_string(),
                status: "verified".to_string(),
                operations_json: "[]".to_string(),
                backup_dir: "/tmp/bak".to_string(),
                verification_json: None,
            })
            .unwrap();
        let hist = store.list_transactions(10).unwrap();
        assert_eq!(hist.len(), 1);
        assert_eq!(hist[0].status, "verified");

        store
            .upsert_key_mapping(&KeyMappingRecord {
                id: "map-1".to_string(),
                profile_id: "default".to_string(),
                button_label: "Calendar".to_string(),
                source_device_match: "AT Translated".to_string(),
                source_scancode: Some("0x81".to_string()),
                source_keycode: "KEY_CALENDAR".to_string(),
                trigger_mode: "single_press".to_string(),
                hold_ms: 500,
                action_kind: "system_action".to_string(),
                action_value: "open_calendar".to_string(),
                enabled: true,
                updated_at: Utc::now().to_rfc3339(),
            })
            .unwrap();
        let maps = store.list_key_mappings(Some("default")).unwrap();
        assert_eq!(maps.len(), 1);
        assert_eq!(maps[0].action_value, "open_calendar");

        let _ = std::fs::remove_file(&tmp);
    }
}
