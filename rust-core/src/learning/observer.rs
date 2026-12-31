use anyhow::Result;
use std::sync::Arc;
use tokio::sync::Mutex;
use tracing::{debug, info};

use crate::config::LearningConfig;
use crate::learning::store::LearningStore;

pub struct LearningObserver {
    config: LearningConfig,
    store: Arc<LearningStore>,
    is_running: Arc<Mutex<bool>>,
}

impl LearningObserver {
    pub fn new(config: LearningConfig, store: Arc<LearningStore>) -> Self {
        Self {
            config,
            store,
            is_running: Arc::new(Mutex::new(false)),
        }
    }

    pub async fn start(&self) -> Result<()> {
        let mut running = self.is_running.lock().await;
        if *running {
            return Ok(());
        }
        *running = true;

        if self.config.sources.lsp {
            self.start_lsp_observer().await?;
        }
        if self.config.sources.shell {
            self.start_shell_observer().await?;
        }
        if self.config.sources.git {
            self.start_git_observer().await?;
        }
        if self.config.sources.filesystem {
            self.start_filesystem_observer().await?;
        }

        info!("Learning observers started");
        Ok(())
    }

    pub async fn stop(&self) -> Result<()> {
        let mut running = self.is_running.lock().await;
        *running = false;
        info!("Learning observers stopped");
        Ok(())
    }

    async fn start_lsp_observer(&self) -> Result<()> {
        info!("LSP observer started (integrated with LSP client)");
        Ok(())
    }

    async fn start_shell_observer(&self) -> Result<()> {
        info!("Shell observer started (PowerShell, bash, zsh)");
        Ok(())
    }

    async fn start_git_observer(&self) -> Result<()> {
        info!("Git observer started");
        Ok(())
    }

    async fn start_filesystem_observer(&self) -> Result<()> {
        info!("Filesystem observer started");
        Ok(())
    }

    pub async fn record_event(
        &self,
        source: &str,
        event_type: &str,
        payload: &str,
        project_hash: &str,
    ) -> Result<()> {
        let running = self.is_running.lock().await;
        if !*running {
            return Ok(());
        }

        if !self.is_source_enabled(source) {
            return Ok(());
        }

        let payload_bytes = payload.as_bytes();
        let timestamp = chrono::Utc::now().timestamp_millis();

        self.store.record_observation(source, event_type, payload_bytes, timestamp, project_hash).await?;

        debug!("Recorded learning event: {} -> {}", source, event_type);
        Ok(())
    }

    fn is_source_enabled(&self, source: &str) -> bool {
        match source {
            "lsp" => self.config.sources.lsp,
            "shell" => self.config.sources.shell,
            "git" => self.config.sources.git,
            "filesystem" => self.config.sources.filesystem,
            _ => false,
        }
    }

    pub async fn record_lsp_edit(&self, file: &str, edit_type: &str, content: &str, project_hash: &str) -> Result<()> {
        let payload = serde_json::json!({
            "file": file,
            "edit_type": edit_type,
            "content_preview": content.chars().take(200).collect::<String>(),
        });
        self.record_event("lsp", "edit", &payload.to_string(), project_hash).await
    }

    pub async fn record_lsp_completion(&self, file: &str, completion: &str, accepted: bool, project_hash: &str) -> Result<()> {
        let payload = serde_json::json!({
            "file": file,
            "completion": completion,
            "accepted": accepted,
        });
        self.record_event("lsp", "completion", &payload.to_string(), project_hash).await
    }

    pub async fn record_lsp_navigation(&self, from_file: &str, to_file: &str, symbol: &str, project_hash: &str) -> Result<()> {
        let payload = serde_json::json!({
            "from_file": from_file,
            "to_file": to_file,
            "symbol": symbol,
        });
        self.record_event("lsp", "navigation", &payload.to_string(), project_hash).await
    }

    pub async fn record_shell_command(&self, command: &str, args: &[String], exit_code: i32, duration_ms: u64, project_hash: &str) -> Result<()> {
        let sanitized = self.sanitize_command(command, args);
        let payload = serde_json::json!({
            "command": sanitized.0,
            "args": sanitized.1,
            "exit_code": exit_code,
            "duration_ms": duration_ms,
        });
        self.record_event("shell", "command", &payload.to_string(), project_hash).await
    }

    pub async fn record_git_commit(&self, hash: &str, message: &str, files_changed: usize, project_hash: &str) -> Result<()> {
        let payload = serde_json::json!({
            "hash": hash,
            "message": message,
            "files_changed": files_changed,
        });
        self.record_event("git", "commit", &payload.to_string(), project_hash).await
    }

    pub async fn record_git_checkout(&self, from_branch: &str, to_branch: &str, project_hash: &str) -> Result<()> {
        let payload = serde_json::json!({
            "from_branch": from_branch,
            "to_branch": to_branch,
        });
        self.record_event("git", "checkout", &payload.to_string(), project_hash).await
    }

    fn sanitize_command(&self, command: &str, args: &[String]) -> (String, Vec<String>) {
        let sensitive_patterns = [
            "password", "token", "secret", "key", "api_key", "apikey",
            "auth", "credential", "private", "cert", "pem",
        ];

        let cmd_lower = command.to_lowercase();
        let is_sensitive = sensitive_patterns.iter().any(|p| cmd_lower.contains(p));

        let sanitized_args: Vec<String> = args.iter().map(|arg| {
            let arg_lower = arg.to_lowercase();
            if sensitive_patterns.iter().any(|p| arg_lower.contains(p)) || arg.contains('=') && arg_lower.contains("key") {
                "[REDACTED]".to_string()
            } else {
                arg.clone()
            }
        }).collect();

        if is_sensitive {
            ("[REDACTED]".to_string(), vec!["[REDACTED]".to_string()])
        } else {
            (command.to_string(), sanitized_args)
        }
    }

    pub fn get_project_hash(&self, path: &str) -> String {
        use std::collections::hash_map::DefaultHasher;
        use std::hash::{Hash, Hasher};

        let mut hasher = DefaultHasher::new();
        path.hash(&mut hasher);
        format!("{:x}", hasher.finish())
    }
}