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

/// A recorded Wi-Fi link-quality probe. Cumulative station counters are stored
/// as deltas measured across the probe window, not as absolute counters, so a
/// snapshot can be compared fairly with one taken on another kernel.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WifiHealthSnapshot {
    pub id: String,
    pub timestamp: String,
    pub kernel_release: String,
    pub interface: String,
    pub driver: String,
    pub firmware_version: Option<String>,
    pub connected: bool,
    pub band: Option<String>,
    pub frequency_mhz: Option<u32>,
    pub signal_dbm: Option<i32>,
    pub noise_dbm: Option<i32>,
    pub link_quality_pct: Option<u32>,
    pub tx_bitrate_mbps: Option<f64>,
    pub rx_bitrate_mbps: Option<f64>,
    pub expected_throughput_mbps: Option<f64>,
    pub tx_packets_delta: Option<u64>,
    pub tx_retries_delta: Option<u64>,
    pub tx_failed_delta: Option<u64>,
    pub beacon_loss_delta: Option<u64>,
    pub retry_ratio_pct: Option<f64>,
    pub ping_avg_ms: Option<f64>,
    pub ping_loss_pct: Option<f64>,
    pub probe_seconds: f64,
    pub driver_error_count: u32,
    pub error_signatures_json: String,
    pub health_score: u32,
    pub verdict: String,
    pub summary: String,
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

            CREATE TABLE IF NOT EXISTS repair_locks (
                subsystem TEXT PRIMARY KEY,
                transaction_id TEXT NOT NULL,
                acquired_at TEXT NOT NULL,
                pid INTEGER NOT NULL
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

            CREATE TABLE IF NOT EXISTS wifi_health_snapshots (
                id TEXT PRIMARY KEY,
                timestamp TEXT NOT NULL,
                kernel_release TEXT NOT NULL,
                interface TEXT NOT NULL,
                driver TEXT NOT NULL,
                firmware_version TEXT,
                connected INTEGER NOT NULL,
                band TEXT,
                frequency_mhz INTEGER,
                signal_dbm INTEGER,
                noise_dbm INTEGER,
                link_quality_pct INTEGER,
                tx_bitrate_mbps REAL,
                rx_bitrate_mbps REAL,
                expected_throughput_mbps REAL,
                tx_packets_delta INTEGER,
                tx_retries_delta INTEGER,
                tx_failed_delta INTEGER,
                beacon_loss_delta INTEGER,
                retry_ratio_pct REAL,
                ping_avg_ms REAL,
                ping_loss_pct REAL,
                probe_seconds REAL NOT NULL,
                driver_error_count INTEGER NOT NULL,
                error_signatures_json TEXT NOT NULL,
                health_score INTEGER NOT NULL,
                verdict TEXT NOT NULL,
                summary TEXT NOT NULL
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

    const WIFI_COLUMNS: &'static str = "id, timestamp, kernel_release, interface, driver, \
        firmware_version, connected, band, frequency_mhz, signal_dbm, noise_dbm, \
        link_quality_pct, tx_bitrate_mbps, rx_bitrate_mbps, expected_throughput_mbps, \
        tx_packets_delta, tx_retries_delta, tx_failed_delta, beacon_loss_delta, \
        retry_ratio_pct, ping_avg_ms, ping_loss_pct, probe_seconds, driver_error_count, \
        error_signatures_json, health_score, verdict, summary";

    pub fn save_wifi_health_snapshot(&self, snap: &WifiHealthSnapshot) -> anyhow::Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            r#"INSERT OR REPLACE INTO wifi_health_snapshots
               (id, timestamp, kernel_release, interface, driver, firmware_version, connected, band,
                frequency_mhz, signal_dbm, noise_dbm, link_quality_pct, tx_bitrate_mbps,
                rx_bitrate_mbps, expected_throughput_mbps, tx_packets_delta, tx_retries_delta,
                tx_failed_delta, beacon_loss_delta, retry_ratio_pct, ping_avg_ms, ping_loss_pct,
                probe_seconds, driver_error_count, error_signatures_json, health_score, verdict,
                summary)
               VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15,
                       ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26, ?27, ?28)"#,
            params![
                snap.id,
                snap.timestamp,
                snap.kernel_release,
                snap.interface,
                snap.driver,
                snap.firmware_version,
                snap.connected as i64,
                snap.band,
                snap.frequency_mhz.map(|v| v as i64),
                snap.signal_dbm.map(|v| v as i64),
                snap.noise_dbm.map(|v| v as i64),
                snap.link_quality_pct.map(|v| v as i64),
                snap.tx_bitrate_mbps,
                snap.rx_bitrate_mbps,
                snap.expected_throughput_mbps,
                snap.tx_packets_delta.map(|v| v as i64),
                snap.tx_retries_delta.map(|v| v as i64),
                snap.tx_failed_delta.map(|v| v as i64),
                snap.beacon_loss_delta.map(|v| v as i64),
                snap.retry_ratio_pct,
                snap.ping_avg_ms,
                snap.ping_loss_pct,
                snap.probe_seconds,
                snap.driver_error_count as i64,
                snap.error_signatures_json,
                snap.health_score as i64,
                snap.verdict,
                snap.summary,
            ],
        )?;
        // Keep the local history bounded; Wi-Fi probes are cheap to repeat.
        let _ = conn.execute(
            "DELETE FROM wifi_health_snapshots WHERE id NOT IN (
                SELECT id FROM wifi_health_snapshots ORDER BY timestamp DESC LIMIT 200
             )",
            [],
        );
        Ok(())
    }

    pub fn list_wifi_health_snapshots(
        &self,
        limit: usize,
    ) -> anyhow::Result<Vec<WifiHealthSnapshot>> {
        let conn = self.conn.lock().unwrap();
        let sql = format!(
            "SELECT {} FROM wifi_health_snapshots ORDER BY timestamp DESC LIMIT ?1",
            Self::WIFI_COLUMNS
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt
            .query_map(params![limit as i64], map_wifi_snapshot_row)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn latest_wifi_snapshot_for_kernel(
        &self,
        kernel: &str,
    ) -> anyhow::Result<Option<WifiHealthSnapshot>> {
        let conn = self.conn.lock().unwrap();
        let sql = format!(
            "SELECT {} FROM wifi_health_snapshots WHERE kernel_release = ?1
             ORDER BY timestamp DESC LIMIT 1",
            Self::WIFI_COLUMNS
        );
        let mut stmt = conn.prepare(&sql)?;
        let mut rows = stmt.query_map(params![kernel], map_wifi_snapshot_row)?;
        match rows.next() {
            Some(row) => Ok(Some(row?)),
            None => Ok(None),
        }
    }

    pub fn latest_wifi_snapshot_other_kernel(
        &self,
        kernel: &str,
        driver: Option<&str>,
    ) -> anyhow::Result<Option<WifiHealthSnapshot>> {
        let conn = self.conn.lock().unwrap();
        let sql = format!(
            "SELECT {} FROM wifi_health_snapshots
             WHERE kernel_release != ?1 AND connected = 1
               AND (?2 IS NULL OR driver = ?2)
             ORDER BY timestamp DESC LIMIT 1",
            Self::WIFI_COLUMNS
        );
        let mut stmt = conn.prepare(&sql)?;
        let mut rows = stmt.query_map(params![kernel, driver], map_wifi_snapshot_row)?;
        match rows.next() {
            Some(row) => Ok(Some(row?)),
            None => Ok(None),
        }
    }

    /// Take exclusive ownership of a subsystem for the duration of one repair
    /// transaction. Fails when another live transaction already holds it, so
    /// two repairs can never race on the same hardware stack. Locks left by
    /// dead processes (crash, power loss) are reclaimed automatically.
    pub fn acquire_subsystem_lock(
        &self,
        subsystem: &str,
        transaction_id: &str,
    ) -> anyhow::Result<()> {
        self.reclaim_stale_locks()?;
        let conn = self.conn.lock().unwrap();
        let inserted = conn.execute(
            "INSERT OR IGNORE INTO repair_locks (subsystem, transaction_id, acquired_at, pid)
             VALUES (?1, ?2, ?3, ?4)",
            params![subsystem, transaction_id, Utc::now().to_rfc3339(), std::process::id()],
        )?;
        if inserted == 1 {
            return Ok(());
        }
        let holder: (String, i64) = conn.query_row(
            "SELECT transaction_id, pid FROM repair_locks WHERE subsystem = ?1",
            params![subsystem],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        anyhow::bail!(
            "Subsystem `{}` is locked by transaction `{}` (pid {}). Wait for it to finish or roll it back.",
            subsystem,
            holder.0,
            holder.1
        )
    }

    pub fn release_subsystem_lock(&self, subsystem: &str, transaction_id: &str) -> anyhow::Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "DELETE FROM repair_locks WHERE subsystem = ?1 AND transaction_id = ?2",
            params![subsystem, transaction_id],
        )?;
        Ok(())
    }

    /// Drop locks whose owning process no longer exists (crash recovery).
    /// Locks held by this process or any live process are preserved.
    pub fn reclaim_stale_locks(&self) -> anyhow::Result<usize> {
        let conn = self.conn.lock().unwrap();
        let rows: Vec<(String, i64)> = {
            let mut stmt = conn.prepare("SELECT subsystem, pid FROM repair_locks")?;
            let mapped: Vec<_> = stmt
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<Result<Vec<_>, _>>()?;
            mapped
        };
        let mut reclaimed = 0;
        for (subsystem, pid) in rows {
            if pid != 0 && !pid_alive(pid) {
                conn.execute(
                    "DELETE FROM repair_locks WHERE subsystem = ?1",
                    params![subsystem],
                )?;
                reclaimed += 1;
            }
        }
        Ok(reclaimed)
    }
}

fn pid_alive(pid: i64) -> bool {
    if pid <= 0 {
        return false;
    }
    std::path::Path::new(&format!("/proc/{pid}")).exists()
}

fn map_wifi_snapshot_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<WifiHealthSnapshot> {
    Ok(WifiHealthSnapshot {
        id: r.get(0)?,
        timestamp: r.get(1)?,
        kernel_release: r.get(2)?,
        interface: r.get(3)?,
        driver: r.get(4)?,
        firmware_version: r.get(5)?,
        connected: r.get::<_, i64>(6)? != 0,
        band: r.get(7)?,
        frequency_mhz: r.get::<_, Option<i64>>(8)?.map(|v| v.max(0) as u32),
        signal_dbm: r.get::<_, Option<i64>>(9)?.map(|v| v as i32),
        noise_dbm: r.get::<_, Option<i64>>(10)?.map(|v| v as i32),
        link_quality_pct: r.get::<_, Option<i64>>(11)?.map(|v| v.clamp(0, 100) as u32),
        tx_bitrate_mbps: r.get(12)?,
        rx_bitrate_mbps: r.get(13)?,
        expected_throughput_mbps: r.get(14)?,
        tx_packets_delta: r.get::<_, Option<i64>>(15)?.map(|v| v.max(0) as u64),
        tx_retries_delta: r.get::<_, Option<i64>>(16)?.map(|v| v.max(0) as u64),
        tx_failed_delta: r.get::<_, Option<i64>>(17)?.map(|v| v.max(0) as u64),
        beacon_loss_delta: r.get::<_, Option<i64>>(18)?.map(|v| v.max(0) as u64),
        retry_ratio_pct: r.get(19)?,
        ping_avg_ms: r.get(20)?,
        ping_loss_pct: r.get(21)?,
        probe_seconds: r.get(22)?,
        driver_error_count: r.get::<_, i64>(23)?.max(0) as u32,
        error_signatures_json: r.get(24)?,
        health_score: r.get::<_, i64>(25)?.clamp(0, 100) as u32,
        verdict: r.get(26)?,
        summary: r.get(27)?,
    })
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

        store
            .save_wifi_health_snapshot(&test_wifi_snapshot("6.8.0-1-generic", "iwlwifi"))
            .unwrap();
        store
            .save_wifi_health_snapshot(&test_wifi_snapshot("6.8.0-2-generic", "iwlwifi"))
            .unwrap();

        let wifi = store.list_wifi_health_snapshots(10).unwrap();
        assert_eq!(wifi.len(), 2);
        assert!(wifi.iter().all(|s| s.signal_dbm == Some(-55)));
        assert!(wifi.iter().all(|s| s.connected));

        let current = store
            .latest_wifi_snapshot_for_kernel("6.8.0-2-generic")
            .unwrap()
            .expect("current kernel snapshot");
        assert_eq!(current.driver, "iwlwifi");
        assert_eq!(current.expected_throughput_mbps, Some(144.2));

        let baseline = store
            .latest_wifi_snapshot_other_kernel("6.8.0-2-generic", Some("iwlwifi"))
            .unwrap()
            .expect("baseline from the other kernel");
        assert_eq!(baseline.kernel_release, "6.8.0-1-generic");

        assert!(store
            .latest_wifi_snapshot_other_kernel("6.8.0-2-generic", Some("rtl8xxxu"))
            .unwrap()
            .is_none());

        // Subsystem locks: exclusive while held, reclaimed after a crash.
        store.acquire_subsystem_lock("audio", "tx-a").unwrap();
        assert!(store.acquire_subsystem_lock("audio", "tx-b").is_err());
        store.release_subsystem_lock("audio", "tx-a").unwrap();
        store.acquire_subsystem_lock("audio", "tx-b").unwrap();
        // Simulate a crashed holder: dead PID must be reclaimed.
        {
            let conn = store.conn.lock().unwrap();
            conn.execute(
                "UPDATE repair_locks SET pid = 2147483000 WHERE subsystem = 'audio'",
                [],
            )
            .unwrap();
        }
        assert_eq!(store.reclaim_stale_locks().unwrap(), 1);
        store.acquire_subsystem_lock("audio", "tx-c").unwrap();

        let _ = std::fs::remove_file(&tmp);
    }

    fn test_wifi_snapshot(kernel: &str, driver: &str) -> WifiHealthSnapshot {
        WifiHealthSnapshot {
            id: format!("{kernel}-{driver}"),
            timestamp: "2026-12-12T10:00:00+00:00".to_string(),
            kernel_release: kernel.to_string(),
            interface: "wlan0".to_string(),
            driver: driver.to_string(),
            firmware_version: Some("test-fw".to_string()),
            connected: true,
            band: Some("5 GHz".to_string()),
            frequency_mhz: Some(5180),
            signal_dbm: Some(-55),
            noise_dbm: Some(-95),
            link_quality_pct: Some(90),
            tx_bitrate_mbps: Some(433.3),
            rx_bitrate_mbps: Some(400.0),
            expected_throughput_mbps: Some(144.2),
            tx_packets_delta: Some(500),
            tx_retries_delta: Some(4),
            tx_failed_delta: Some(0),
            beacon_loss_delta: Some(1),
            retry_ratio_pct: Some(0.8),
            ping_avg_ms: Some(4.2),
            ping_loss_pct: Some(0.0),
            probe_seconds: 2.0,
            driver_error_count: 0,
            error_signatures_json: "[]".to_string(),
            health_score: 96,
            verdict: "healthy".to_string(),
            summary: "test".to_string(),
        }
    }
}
