pub mod lsp_client;
pub mod git;
pub mod project;
pub mod symbols;
pub mod dap;

use anyhow::Result;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::RwLock;
use tracing::{info, warn};
use serde::{Deserialize, Serialize};

use crate::config::WorkspaceConfig;

pub struct CodingManager {
    workspaces: Arc<RwLock<Vec<PathBuf>>>,
    lsp_manager: Arc<lsp_client::LspManager>,
    git_manager: Arc<git::GitManager>,
    project_detector: Arc<project::ProjectDetector>,
    symbol_indexer: Arc<symbols::SymbolIndexer>,
}

impl CodingManager {
    pub async fn new(config: &WorkspaceConfig) -> Result<Self> {
        let workspaces = Arc::new(RwLock::new(Vec::new()));
        let lsp_manager = Arc::new(lsp_client::LspManager::new());
        let git_manager = Arc::new(git::GitManager::new());
        let project_detector = Arc::new(project::ProjectDetector::new());
        let symbol_indexer = Arc::new(symbols::SymbolIndexer::new());

        let manager = Self {
            workspaces: workspaces.clone(),
            lsp_manager,
            git_manager,
            project_detector,
            symbol_indexer,
        };

        if config.auto_detect {
            manager.auto_detect_workspaces().await?;
        }

        for root in &config.roots {
            manager.add_workspace(PathBuf::from(root)).await?;
        }

        info!("Coding manager initialized with {} workspaces", manager.workspaces.read().await.len());
        Ok(manager)
    }

    async fn auto_detect_workspaces(&self) -> Result<()> {
        let common_paths = vec![
            dirs::home_dir().map(|h| h.join("Code")),
            dirs::home_dir().map(|h| h.join("Projects")),
            dirs::home_dir().map(|h| h.join("Development")),
            dirs::home_dir().map(|h| h.join("repos")),
            dirs::home_dir().map(|h| h.join("src")),
        ];

        for path in common_paths.into_iter().flatten() {
            if path.exists() {
                if let Ok(entries) = std::fs::read_dir(&path) {
                    for entry in entries.flatten() {
                        if entry.file_type().map(|ft| ft.is_dir()).unwrap_or(false) {
                            if self.project_detector.is_project_root(&entry.path()).await {
                                self.add_workspace(entry.path()).await?;
                            }
                        }
                    }
                }
            }
        }

        Ok(())
    }

    pub async fn add_workspace(&self, path: PathBuf) -> Result<()> {
        let mut workspaces = self.workspaces.write().await;
        if !workspaces.contains(&path) {
            workspaces.push(path.clone());
            info!("Added workspace: {}", path.display());

            if let Ok(project) = self.project_detector.detect(&path).await {
                self.lsp_manager.start_server_for_project(&project).await?;
                self.symbol_indexer.index_project(&project).await?;
            }
        }
        Ok(())
    }

    pub async fn remove_workspace(&self, path: &PathBuf) -> Result<()> {
        let mut workspaces = self.workspaces.write().await;
        workspaces.retain(|p| p != path);
        info!("Removed workspace: {}", path.display());
        Ok(())
    }

    pub async fn get_workspaces(&self) -> Vec<PathBuf> {
        self.workspaces.read().await.clone()
    }

    pub async fn read_file(&self, path: &PathBuf) -> Result<String> {
        tokio::fs::read_to_string(path).await.map_err(Into::into)
    }

    pub async fn write_file(&self, path: &PathBuf, content: &str) -> Result<()> {
        if let Some(parent) = path.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }
        tokio::fs::write(path, content).await.map_err(Into::into)
    }

    pub async fn search_code(&self, pattern: &str, path: Option<&PathBuf>) -> Result<Vec<SearchResult>> {
        let workspaces = self.workspaces.read().await;
        let search_paths: Vec<PathBuf> = path.map(|p| vec![p.clone()]).unwrap_or_else(|| workspaces.clone());

        let mut results = Vec::new();
        for ws in search_paths {
            results.extend(self.search_in_path(&ws, pattern).await?);
        }

        Ok(results)
    }

    async fn search_in_path(&self, path: &PathBuf, pattern: &str) -> Result<Vec<SearchResult>> {
        let mut cmd = tokio::process::Command::new("rg");
        cmd.args(["--json", "--line-number", "--no-heading", pattern, &path.to_string_lossy()]);

        let output = cmd.output().await?;
        let stdout = String::from_utf8_lossy(&output.stdout);

        let mut results = Vec::new();
        for line in stdout.lines() {
            if let Ok(rg_result) = serde_json::from_str::<RgMatch>(line) {
                if rg_result.type_ == "match" {
                    if let Some(data) = rg_result.data {
                        results.push(SearchResult {
                            file: path.join(data.path.text),
                            line: data.line_number,
                            column: data.columns.start,
                            match_text: data.lines.text,
                        });
                    }
                }
            }
        }

        Ok(results)
    }

    pub async fn get_diagnostics(&self, path: &PathBuf) -> Result<Vec<Diagnostic>> {
        self.lsp_manager.get_diagnostics(path).await
    }

    pub async fn get_hover(&self, path: &PathBuf, line: u32, character: u32) -> Result<Option<HoverInfo>> {
        self.lsp_manager.get_hover(path, line, character).await
    }

    pub async fn goto_definition(&self, path: &PathBuf, line: u32, character: u32) -> Result<Vec<Location>> {
        self.lsp_manager.goto_definition(path, line, character).await
    }

    pub async fn find_references(&self, path: &PathBuf, line: u32, character: u32) -> Result<Vec<Location>> {
        self.lsp_manager.find_references(path, line, character).await
    }

    pub async fn get_symbols(&self, path: &PathBuf) -> Result<Vec<SymbolInfo>> {
        self.symbol_indexer.get_symbols(path).await
    }

    pub async fn run_tests(&self, path: &PathBuf) -> Result<TestResult> {
        let project = self.project_detector.detect(path).await?;
        project.run_tests().await
    }

    pub async fn build_project(&self, path: &PathBuf) -> Result<BuildResult> {
        let project = self.project_detector.detect(path).await?;
        project.build().await
    }

    pub async fn run_project(&self, path: &PathBuf) -> Result<RunResult> {
        let project = self.project_detector.detect(path).await?;
        project.run().await
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SearchResult {
    pub file: PathBuf,
    pub line: u32,
    pub column: u32,
    pub match_text: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Diagnostic {
    pub file: PathBuf,
    pub line: u32,
    pub column: u32,
    pub severity: DiagnosticSeverity,
    pub message: String,
    pub source: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub enum DiagnosticSeverity {
    Error,
    Warning,
    Info,
    Hint,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct HoverInfo {
    pub contents: String,
    pub range: Option<Range>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Location {
    pub file: PathBuf,
    pub range: Range,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Range {
    pub start: Position,
    pub end: Position,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Position {
    pub line: u32,
    pub character: u32,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SymbolInfo {
    pub name: String,
    pub kind: SymbolKind,
    pub file: PathBuf,
    pub range: Range,
    pub container_name: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub enum SymbolKind {
    File,
    Module,
    Namespace,
    Package,
    Class,
    Method,
    Property,
    Field,
    Constructor,
    Enum,
    Interface,
    Function,
    Variable,
    Constant,
    String,
    Number,
    Boolean,
    Array,
    Object,
    Key,
    Null,
    EnumMember,
    Struct,
    Event,
    Operator,
    TypeParameter,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct TestResult {
    pub passed: u32,
    pub failed: u32,
    pub skipped: u32,
    pub duration_ms: u64,
    pub output: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct BuildResult {
    pub success: bool,
    pub errors: Vec<Diagnostic>,
    pub warnings: Vec<Diagnostic>,
    pub duration_ms: u64,
    pub output: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct RunResult {
    pub success: bool,
    pub pid: Option<u32>,
    pub output: String,
}

#[derive(Debug, serde::Deserialize)]
struct RgMatch {
    #[serde(rename = "type")]
    type_: String,
    data: Option<RgMatchData>,
}

#[derive(Debug, serde::Deserialize)]
struct RgMatchData {
    path: RgPath,
    line_number: u32,
    columns: RgColumns,
    lines: RgLines,
}

#[derive(Debug, serde::Deserialize)]
struct RgPath {
    text: String,
}

#[derive(Debug, serde::Deserialize)]
struct RgColumns {
    start: u32,
    end: u32,
}

#[derive(Debug, serde::Deserialize)]
struct RgLines {
    text: String,
}