use anyhow::Result;
use std::sync::Arc;
use tokio::sync::Mutex;
use tokio::time::{interval, Duration};
use tracing::{info, warn};

use crate::learning::store::LearningStore;

pub struct PatternExtractor {
    store: Arc<LearningStore>,
    is_running: Arc<Mutex<bool>>,
}

impl PatternExtractor {
    pub fn new(store: Arc<LearningStore>) -> Self {
        Self {
            store,
            is_running: Arc::new(Mutex::new(false)),
        }
    }

    pub async fn start_periodic_extraction(&self) -> Result<()> {
        let mut running = self.is_running.lock().await;
        if *running {
            return Ok(());
        }
        *running = true;

        let store = self.store.clone();
        let running = self.is_running.clone();

        tokio::spawn(async move {
            let mut interval = interval(Duration::from_secs(300));

            while *running.lock().await {
                interval.tick().await;

                if let Err(e) = Self::extract_patterns(&store).await {
                    warn!("Pattern extraction failed: {}", e);
                }
            }
        });

        info!("Pattern extractor started (runs every 5 minutes)");
        Ok(())
    }

    async fn extract_patterns(store: &Arc<LearningStore>) -> Result<()> {
        info!("Running pattern extraction...");

        let observations = store.get_observations(None, 1000).await?;

        let mut code_edits = Vec::new();
        let mut shell_commands = Vec::new();
        let mut git_commits = Vec::new();
        let mut lsp_navigations = Vec::new();

        for obs in observations {
            match obs.source.as_str() {
                "lsp" => {
                    if obs.event_type == "edit" {
                        code_edits.push(obs);
                    } else if obs.event_type == "navigation" {
                        lsp_navigations.push(obs);
                    }
                }
                "shell" => shell_commands.push(obs),
                "git" => git_commits.push(obs),
                _ => {}
            }
        }

        if !code_edits.is_empty() {
            Self::extract_code_style_patterns(store, &code_edits).await?;
        }

        if !shell_commands.is_empty() {
            Self::extract_workflow_patterns(store, &shell_commands).await?;
        }

        if !git_commits.is_empty() {
            Self::extract_git_patterns(store, &git_commits).await?;
        }

        if !lsp_navigations.is_empty() {
            Self::extract_navigation_patterns(store, &lsp_navigations).await?;
        }

        info!("Pattern extraction completed");
        Ok(())
    }

    async fn extract_code_style_patterns(store: &Arc<LearningStore>, edits: &[crate::learning::store::Observation]) -> Result<()> {
        let mut patterns = std::collections::HashMap::new();

        for obs in edits {
            if let Ok(payload) = serde_json::from_str::<serde_json::Value>(&String::from_utf8_lossy(&obs.payload)) {
                if let Some(edit_type) = payload.get("edit_type").and_then(|v| v.as_str()) {
                    *patterns.entry(edit_type.to_string()).or_insert(0) += 1;
                }
            }
        }

        let style_profile = serde_json::json!({
            "edit_patterns": patterns,
            "extracted_at": chrono::Utc::now().timestamp_millis(),
        });

        store.set_profile("code_style.patterns", &serde_json::to_vec(&style_profile)?).await?;
        Ok(())
    }

    async fn extract_workflow_patterns(store: &Arc<LearningStore>, commands: &[crate::learning::store::Observation]) -> Result<()> {
        let mut command_freq = std::collections::HashMap::new();
        let mut sequences = Vec::new();
        let mut prev_cmd = None;

        for obs in commands {
            if let Ok(payload) = serde_json::from_str::<serde_json::Value>(&String::from_utf8_lossy(&obs.payload)) {
                if let Some(cmd) = payload.get("command").and_then(|v| v.as_str()) {
                    *command_freq.entry(cmd.to_string()).or_insert(0) += 1;

                    if let Some(prev) = prev_cmd {
                        sequences.push((prev, cmd.to_string()));
                    }
                    prev_cmd = Some(cmd.to_string());
                }
            }
        }

        let top_commands: Vec<_> = command_freq.into_iter()
            .collect::<Vec<_>>()
            .into_iter()
            .sorted_by(|a, b| b.1.cmp(&a.1))
            .take(20)
            .collect();

        let mut transitions = std::collections::HashMap::new();
        for (from, to) in sequences {
            *transitions.entry(from).or_insert_with(std::collections::HashMap::new)
                .entry(to).or_insert(0) += 1;
        }

        let workflow_profile = serde_json::json!({
            "top_commands": top_commands,
            "transitions": transitions,
            "extracted_at": chrono::Utc::now().timestamp_millis(),
        });

        store.set_profile("workflow.patterns", &serde_json::to_vec(&workflow_profile)?).await?;
        Ok(())
    }

    async fn extract_git_patterns(store: &Arc<LearningStore>, commits: &[crate::learning::store::Observation]) -> Result<()> {
        let mut conventions = std::collections::HashMap::new();

        for obs in commits {
            if let Ok(payload) = serde_json::from_str::<serde_json::Value>(&String::from_utf8_lossy(&obs.payload)) {
                if let Some(msg) = payload.get("message").and_then(|v| v.as_str()) {
                    if let Some(prefix) = msg.split(':').next() {
                        *conventions.entry(prefix.trim().to_string()).or_insert(0) += 1;
                    }
                }
            }
        }

        let git_profile = serde_json::json!({
            "commit_conventions": conventions,
            "extracted_at": chrono::Utc::now().timestamp_millis(),
        });

        store.set_profile("git.patterns", &serde_json::to_vec(&git_profile)?).await?;
        Ok(())
    }

    async fn extract_navigation_patterns(store: &Arc<LearningStore>, navigations: &[crate::learning::store::Observation]) -> Result<()> {
        let mut nav_graph = std::collections::HashMap::new();

        for obs in navigations {
            if let Ok(payload) = serde_json::from_str::<serde_json::Value>(&String::from_utf8_lossy(&obs.payload)) {
                if let (Some(from), Some(to), Some(_symbol)) = (
                    payload.get("from_file").and_then(|v| v.as_str()),
                    payload.get("to_file").and_then(|v| v.as_str()),
                    payload.get("symbol").and_then(|v| v.as_str()),
                ) {
                    let edge = nav_graph.entry(from.to_string()).or_insert_with(std::collections::HashMap::new);
                    *edge.entry(to.to_string()).or_insert(0) += 1;
                }
            }
        }

        let nav_profile = serde_json::json!({
            "navigation_graph": nav_graph,
            "extracted_at": chrono::Utc::now().timestamp_millis(),
        });

        store.set_profile("navigation.patterns", &serde_json::to_vec(&nav_profile)?).await?;
        Ok(())
    }

    pub async fn extract_for_project(&self, project_hash: &str) -> Result<()> {
        let observations = self.store.get_observations(Some(project_hash), 5000).await?;

        let mut file_patterns = std::collections::HashMap::new();
        let mut symbol_usage = std::collections::HashMap::new();

        for obs in observations {
            if obs.source == "lsp" && obs.event_type == "edit" {
                if let Ok(payload) = serde_json::from_str::<serde_json::Value>(&String::from_utf8_lossy(&obs.payload)) {
                    if let Some(file) = payload.get("file").and_then(|v| v.as_str()) {
                        *file_patterns.entry(file.to_string()).or_insert(0) += 1;
                    }
                }
            } else if obs.source == "lsp" && obs.event_type == "completion" {
                if let Ok(payload) = serde_json::from_str::<serde_json::Value>(&String::from_utf8_lossy(&obs.payload)) {
                    if let Some(completion) = payload.get("completion").and_then(|v| v.as_str()) {
                        if payload.get("accepted").and_then(|v| v.as_bool()).unwrap_or(false) {
                            *symbol_usage.entry(completion.to_string()).or_insert(0) += 1;
                        }
                    }
                }
            }
        }

        let project_profile = serde_json::json!({
            "file_activity": file_patterns,
            "symbol_usage": symbol_usage,
            "extracted_at": chrono::Utc::now().timestamp_millis(),
        });

        self.store.set_project_context(project_hash, "patterns", &serde_json::to_vec(&project_profile)?).await?;
        Ok(())
    }
}

trait SortedExt {
    fn sorted_by<F>(self, f: F) -> Vec<Self::Item>
    where
        Self: Sized,
        F: FnMut(&Self::Item, &Self::Item) -> std::cmp::Ordering;
}

impl<T: IntoIterator> SortedExt for T {
    fn sorted_by<F>(self, f: F) -> Vec<Self::Item>
    where
        F: FnMut(&Self::Item, &Self::Item) -> std::cmp::Ordering,
    {
        let mut vec: Vec<_> = self.into_iter().collect();
        vec.sort_by(f);
        vec
    }
}