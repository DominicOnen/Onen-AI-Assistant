use anyhow::Result;
use sqlx::{sqlite::SqlitePoolOptions, Row, SqlitePool};
use std::path::PathBuf;
use tracing::{info, warn};

pub struct LearningStore {
    pool: SqlitePool,
}

impl LearningStore {
    pub async fn new(db_path: PathBuf) -> Result<Self> {
        if let Some(parent) = db_path.parent() {
            std::fs::create_dir_all(parent)?;
        }

        let db_url = format!("sqlite://{}?mode=rwc", db_path.display());
        let pool = SqlitePoolOptions::new()
            .max_connections(5)
            .connect(&db_url)
            .await?;

        let store = Self { pool };
        store.init_schema().await?;
        info!("Learning store initialized at: {}", db_path.display());
        Ok(store)
    }

    async fn init_schema(&self) -> Result<()> {
        sqlx::query(
            r#"
            CREATE TABLE IF NOT EXISTS profile (
                key TEXT PRIMARY KEY,
                value BLOB NOT NULL,
                updated_at INTEGER NOT NULL
            )
            "#,
        )
        .execute(&self.pool)
        .await?;

        sqlx::query(
            r#"
            CREATE TABLE IF NOT EXISTS project_context (
                project_hash TEXT NOT NULL,
                key TEXT NOT NULL,
                value BLOB NOT NULL,
                updated_at INTEGER NOT NULL,
                PRIMARY KEY (project_hash, key)
            )
            "#,
        )
        .execute(&self.pool)
        .await?;

        sqlx::query(
            r#"
            CREATE TABLE IF NOT EXISTS observations (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                source TEXT NOT NULL,
                event_type TEXT NOT NULL,
                payload BLOB NOT NULL,
                timestamp_ms INTEGER NOT NULL,
                project_hash TEXT NOT NULL
            )
            "#,
        )
        .execute(&self.pool)
        .await?;

        sqlx::query(
            r#"
            CREATE INDEX IF NOT EXISTS idx_observations_timestamp 
            ON observations(timestamp_ms)
            "#,
        )
        .execute(&self.pool)
        .await?;

        sqlx::query(
            r#"
            CREATE INDEX IF NOT EXISTS idx_observations_project 
            ON observations(project_hash)
            "#,
        )
        .execute(&self.pool)
        .await?;

        Ok(())
    }

    pub async fn set_profile(&self, key: &str, value: &[u8]) -> Result<()> {
        let timestamp = chrono::Utc::now().timestamp_millis();
        sqlx::query(
            r#"
            INSERT INTO profile (key, value, updated_at)
            VALUES (?, ?, ?)
            ON CONFLICT(key) DO UPDATE SET value = ?, updated_at = ?
            "#,
        )
        .bind(key)
        .bind(value)
        .bind(timestamp)
        .bind(value)
        .bind(timestamp)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn get_profile(&self, key: &str) -> Result<Option<Vec<u8>>> {
        let row = sqlx::query("SELECT value FROM profile WHERE key = ?")
            .bind(key)
            .fetch_optional(&self.pool)
            .await?;

        Ok(row.map(|r| r.get::<Vec<u8>, _>("value")))
    }

    pub async fn set_project_context(&self, project_hash: &str, key: &str, value: &[u8]) -> Result<()> {
        let timestamp = chrono::Utc::now().timestamp_millis();
        sqlx::query(
            r#"
            INSERT INTO project_context (project_hash, key, value, updated_at)
            VALUES (?, ?, ?, ?)
            ON CONFLICT(project_hash, key) DO UPDATE SET value = ?, updated_at = ?
            "#,
        )
        .bind(project_hash)
        .bind(key)
        .bind(value)
        .bind(timestamp)
        .bind(value)
        .bind(timestamp)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn get_project_context(&self, project_hash: &str, key: &str) -> Result<Option<Vec<u8>>> {
        let row = sqlx::query("SELECT value FROM project_context WHERE project_hash = ? AND key = ?")
            .bind(project_hash)
            .bind(key)
            .fetch_optional(&self.pool)
            .await?;

        Ok(row.map(|r| r.get::<Vec<u8>, _>("value")))
    }

    pub async fn record_observation(
        &self,
        source: &str,
        event_type: &str,
        payload: &[u8],
        timestamp_ms: i64,
        project_hash: &str,
    ) -> Result<()> {
        sqlx::query(
            r#"
            INSERT INTO observations (source, event_type, payload, timestamp_ms, project_hash)
            VALUES (?, ?, ?, ?, ?)
            "#,
        )
        .bind(source)
        .bind(event_type)
        .bind(payload)
        .bind(timestamp_ms)
        .bind(project_hash)
        .execute(&self.pool)
        .await?;

        self.cleanup_old_observations().await?;
        Ok(())
    }

    async fn cleanup_old_observations(&self) -> Result<()> {
        let cutoff = chrono::Utc::now().timestamp_millis() - 30 * 24 * 60 * 60 * 1000;
        sqlx::query("DELETE FROM observations WHERE timestamp_ms < ?")
            .bind(cutoff)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    pub async fn get_observations(
        &self,
        project_hash: Option<&str>,
        limit: usize,
    ) -> Result<Vec<Observation>> {
        let query = if project_hash.is_some() {
            "SELECT source, event_type, payload, timestamp_ms, project_hash FROM observations WHERE project_hash = ? ORDER BY timestamp_ms DESC LIMIT ?"
        } else {
            "SELECT source, event_type, payload, timestamp_ms, project_hash FROM observations ORDER BY timestamp_ms DESC LIMIT ?"
        };

        let mut query_builder = sqlx::query(query);
        if let Some(ph) = project_hash {
            query_builder = query_builder.bind(ph);
        }
        query_builder = query_builder.bind(limit as i64);

        let rows = query_builder.fetch_all(&self.pool).await?;
        Ok(rows.into_iter().map(|r| Observation {
            source: r.get("source"),
            event_type: r.get("event_type"),
            payload: r.get("payload"),
            timestamp_ms: r.get("timestamp_ms"),
            project_hash: r.get("project_hash"),
        }).collect())
    }

    pub async fn export_json(&self) -> Result<String> {
        let profiles = sqlx::query("SELECT key, value FROM profile")
            .fetch_all(&self.pool)
            .await?;

        let projects = sqlx::query("SELECT project_hash, key, value FROM project_context")
            .fetch_all(&self.pool)
            .await?;

        let observations = sqlx::query("SELECT source, event_type, payload, timestamp_ms, project_hash FROM observations ORDER BY timestamp_ms DESC LIMIT 1000")
            .fetch_all(&self.pool)
            .await?;

        let export = ExportData {
            profiles: profiles.into_iter().map(|r| ProfileExport {
                key: r.get("key"),
                value: String::from_utf8_lossy(&r.get::<Vec<u8>, _>("value")).to_string(),
            }).collect(),
            project_contexts: projects.into_iter().map(|r| ProjectContextExport {
                project_hash: r.get("project_hash"),
                key: r.get("key"),
                value: String::from_utf8_lossy(&r.get::<Vec<u8>, _>("value")).to_string(),
            }).collect(),
            recent_observations: observations.into_iter().map(|r| ObservationExport {
                source: r.get("source"),
                event_type: r.get("event_type"),
                payload: String::from_utf8_lossy(&r.get::<Vec<u8>, _>("payload")).to_string(),
                timestamp_ms: r.get("timestamp_ms"),
                project_hash: r.get("project_hash"),
            }).collect(),
        };

        Ok(serde_json::to_string_pretty(&export)?)
    }

    pub async fn clear(&self) -> Result<()> {
        sqlx::query("DELETE FROM profile").execute(&self.pool).await?;
        sqlx::query("DELETE FROM project_context").execute(&self.pool).await?;
        sqlx::query("DELETE FROM observations").execute(&self.pool).await?;
        warn!("Learning data cleared");
        Ok(())
    }
}

#[derive(Debug)]
pub struct Observation {
    pub source: String,
    pub event_type: String,
    pub payload: Vec<u8>,
    pub timestamp_ms: i64,
    pub project_hash: String,
}

#[derive(Debug, serde::Serialize)]
struct ExportData {
    profiles: Vec<ProfileExport>,
    project_contexts: Vec<ProjectContextExport>,
    recent_observations: Vec<ObservationExport>,
}

#[derive(Debug, serde::Serialize)]
struct ProfileExport {
    key: String,
    value: String,
}

#[derive(Debug, serde::Serialize)]
struct ProjectContextExport {
    project_hash: String,
    key: String,
    value: String,
}

#[derive(Debug, serde::Serialize)]
struct ObservationExport {
    source: String,
    event_type: String,
    payload: String,
    timestamp_ms: i64,
    project_hash: String,
}