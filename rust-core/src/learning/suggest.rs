use anyhow::Result;
use std::sync::Arc;
use tracing::debug;

use crate::learning::profile::{ProfileManager, CodeStyleProfile, WorkflowProfile, GitPatternsProfile, ProjectPatternsProfile};
use crate::learning::store::LearningStore;
use crate::config::LearningConfig;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Suggestion {
    pub suggestion: String,
    pub type_: String,
    pub confidence: f32,
    pub reasoning: String,
    pub metadata: std::collections::HashMap<String, String>,
}

pub struct SuggestionEngine {
    profile_manager: Arc<ProfileManager>,
    config: LearningConfig,
}

impl SuggestionEngine {
    pub fn new(profile_manager: Arc<ProfileManager>, config: LearningConfig) -> Self {
        Self {
            profile_manager,
            config,
        }
    }

    pub async fn get_suggestions(&self, context: &str, trigger: &str) -> Result<Vec<Suggestion>> {
        if !self.config.suggestions.proactive {
            return Ok(Vec::new());
        }

        let mut suggestions = Vec::new();

        match trigger {
            "new_file" => suggestions.extend(self.suggest_for_new_file(context).await?),
            "git_commit" => suggestions.extend(self.suggest_for_git_commit(context).await?),
            "command" => suggestions.extend(self.suggest_for_command(context).await?),
            "code_edit" => suggestions.extend(self.suggest_for_code_edit(context).await?),
            "debug" => suggestions.extend(self.suggest_for_debug(context).await?),
            _ => {}
        }

        suggestions.retain(|s| s.confidence >= self.config.suggestions.min_confidence);
        suggestions.sort_by(|a, b| b.confidence.partial_cmp(&a.confidence).unwrap());

        Ok(suggestions.into_iter().take(5).collect())
    }

    async fn suggest_for_new_file(&self, _context: &str) -> Result<Vec<Suggestion>> {
        let mut suggestions = Vec::new();
        let code_style = self.profile_manager.get_code_style().await?;

        if let Some(indent) = &code_style.indent_style {
            suggestions.push(Suggestion {
                suggestion: format!("Use {} indentation", indent),
                type_: "code".to_string(),
                confidence: 0.8,
                reasoning: "Based on your code style patterns".to_string(),
                metadata: [("type".to_string(), "indentation".to_string())].into(),
            });
        }

        if let Some(brace) = &code_style.brace_style {
            suggestions.push(Suggestion {
                suggestion: format!("Use {} brace style", brace),
                type_: "code".to_string(),
                confidence: 0.75,
                reasoning: "Based on your code style patterns".to_string(),
                metadata: [("type".to_string(), "braces".to_string())].into(),
            });
        }

        for (lang, convention) in &code_style.naming_conventions {
            suggestions.push(Suggestion {
                suggestion: format!("Follow {} naming convention: {}", lang, convention),
                type_: "code".to_string(),
                confidence: 0.7,
                reasoning: "Based on your naming patterns".to_string(),
                metadata: [("type".to_string(), "naming".to_string()), ("language".to_string(), lang.clone())].into(),
            });
        }

        Ok(suggestions)
    }

    async fn suggest_for_git_commit(&self, _context: &str) -> Result<Vec<Suggestion>> {
        let mut suggestions = Vec::new();
        let git_patterns = self.profile_manager.get_git_patterns().await?;

        let top_conventions: Vec<_> = git_patterns.commit_conventions.iter()
            .collect::<Vec<_>>()
            .into_iter()
            .sorted_by(|a, b| b.1.cmp(a.1))
            .take(3)
            .collect();

        for (convention, count) in top_conventions {
            suggestions.push(Suggestion {
                suggestion: format!("Use '{}' prefix for commit messages (used {} times)", convention, count),
                type_: "workflow".to_string(),
                confidence: 0.85,
                reasoning: format!("You've used '{}' prefix {} times in recent commits", convention, count),
                metadata: [("type".to_string(), "git_convention".to_string()), ("convention".to_string(), convention.clone())].into(),
            });
        }

        Ok(suggestions)
    }

    async fn suggest_for_command(&self, _context: &str) -> Result<Vec<Suggestion>> {
        let mut suggestions = Vec::new();
        let workflow = self.profile_manager.get_workflow().await?;

        for (cmd, count) in workflow.top_commands.iter().take(3) {
            suggestions.push(Suggestion {
                suggestion: format!("Run '{}' (used {} times recently)", cmd, count),
                type_: "workflow".to_string(),
                confidence: 0.75,
                reasoning: format!("You frequently run this command after similar operations", count),
                metadata: [("type".to_string(), "command".to_string()), ("command".to_string(), cmd.clone())].into(),
            });
        }

        Ok(suggestions)
    }

    async fn suggest_for_code_edit(&self, _context: &str) -> Result<Vec<Suggestion>> {
        let mut suggestions = Vec::new();
        let code_style = self.profile_manager.get_code_style().await?;

        for (pattern, count) in code_style.edit_patterns.iter().take(3) {
            suggestions.push(Suggestion {
                suggestion: format!("Consider {} pattern (used {} times)", pattern, count),
                type_: "code".to_string(),
                confidence: 0.7,
                reasoning: format!("You frequently use this editing pattern", count),
                metadata: [("type".to_string(), "edit_pattern".to_string()), ("pattern".to_string(), pattern.clone())].into(),
            });
        }

        Ok(suggestions)
    }

    async fn suggest_for_debug(&self, _context: &str) -> Result<Vec<Suggestion>> {
        let mut suggestions = Vec::new();
        let workflow = self.profile_manager.get_workflow().await?;

        let debug_commands: Vec<_> = workflow.top_commands.iter()
            .filter(|(cmd, _)| cmd.contains("test") || cmd.contains("debug") || cmd.contains("build") || cmd.contains("run"))
            .take(3)
            .collect();

        for (cmd, count) in debug_commands {
            suggestions.push(Suggestion {
                suggestion: format!("Try '{}' (worked {} times before)", cmd, count),
                type_: "workflow".to_string(),
                confidence: 0.8,
                reasoning: format!("You've successfully used this when debugging similar issues", count),
                metadata: [("type".to_string(), "debug".to_string()), ("command".to_string(), cmd.clone())].into(),
            });
        }

        Ok(suggestions)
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