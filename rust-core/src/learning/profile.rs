use anyhow::Result;
use std::sync::Arc;
use tracing::debug;

use crate::learning::store::LearningStore;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct LearningProfile {
    pub profile_type: String,
    pub key: String,
    pub value: serde_json::Value,
    pub confidence: f32,
    pub updated_at: i64,
}

pub struct ProfileManager {
    store: Arc<LearningStore>,
}

impl ProfileManager {
    pub fn new(store: Arc<LearningStore>) -> Self {
        Self { store }
    }

    pub async fn get_profile(&self, profile_type: &str, key: &str) -> Result<Option<LearningProfile>> {
        let full_key = format!("{}.{}", profile_type, key);
        let data = self.store.get_profile(&full_key).await?;

        if let Some(bytes) = data {
            let value: serde_json::Value = serde_json::from_slice(&bytes)?;
            return Ok(Some(LearningProfile {
                profile_type: profile_type.to_string(),
                key: key.to_string(),
                value,
                confidence: 1.0,
                updated_at: chrono::Utc::now().timestamp_millis(),
            }));
        }

        Ok(None)
    }

    pub async fn set_profile(&self, profile_type: &str, key: &str, value: &serde_json::Value) -> Result<()> {
        let full_key = format!("{}.{}", profile_type, key);
        let bytes = serde_json::to_vec(value)?;
        self.store.set_profile(&full_key, &bytes).await
    }

    pub async fn get_code_style(&self) -> Result<CodeStyleProfile> {
        if let Some(profile) = self.get_profile("code_style", "patterns").await? {
            Ok(serde_json::from_value(profile.value)?)
        } else {
            Ok(CodeStyleProfile::default())
        }
    }

    pub async fn get_workflow(&self) -> Result<WorkflowProfile> {
        if let Some(profile) = self.get_profile("workflow", "patterns").await? {
            Ok(serde_json::from_value(profile.value)?)
        } else {
            Ok(WorkflowProfile::default())
        }
    }

    pub async fn get_git_patterns(&self) -> Result<GitPatternsProfile> {
        if let Some(profile) = self.get_profile("git", "patterns").await? {
            Ok(serde_json::from_value(profile.value)?)
        } else {
            Ok(GitPatternsProfile::default())
        }
    }

    pub async fn get_navigation_patterns(&self) -> Result<NavigationPatternsProfile> {
        if let Some(profile) = self.get_profile("navigation", "patterns").await? {
            Ok(serde_json::from_value(profile.value)?)
        } else {
            Ok(NavigationPatternsProfile::default())
        }
    }

    pub async fn get_project_patterns(&self, project_hash: &str) -> Result<ProjectPatternsProfile> {
        if let Some(data) = self.store.get_project_context(project_hash, "patterns").await? {
            Ok(serde_json::from_slice(&data)?)
        } else {
            Ok(ProjectPatternsProfile::default())
        }
    }

    pub async fn update_code_style(&self, patterns: CodeStyleProfile) -> Result<()> {
        let value = serde_json::to_value(patterns)?;
        self.set_profile("code_style", "patterns", &value).await
    }

    pub async fn update_workflow(&self, patterns: WorkflowProfile) -> Result<()> {
        let value = serde_json::to_value(patterns)?;
        self.set_profile("workflow", "patterns", &value).await
    }
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct CodeStyleProfile {
    pub edit_patterns: std::collections::HashMap<String, u32>,
    pub indent_style: Option<String>,
    pub brace_style: Option<String>,
    pub naming_conventions: std::collections::HashMap<String, String>,
    pub extracted_at: Option<i64>,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct WorkflowProfile {
    pub top_commands: Vec<(String, u32)>,
    pub transitions: std::collections::HashMap<String, std::collections::HashMap<String, u32>>,
    pub extracted_at: Option<i64>,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct GitPatternsProfile {
    pub commit_conventions: std::collections::HashMap<String, u32>,
    pub extracted_at: Option<i64>,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct NavigationPatternsProfile {
    pub navigation_graph: std::collections::HashMap<String, std::collections::HashMap<String, u32>>,
    pub extracted_at: Option<i64>,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct ProjectPatternsProfile {
    pub file_activity: std::collections::HashMap<String, u32>,
    pub symbol_usage: std::collections::HashMap<String, u32>,
    pub extracted_at: Option<i64>,
}