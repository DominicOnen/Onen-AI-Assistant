use anyhow::Result;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::RwLock;
use tracing::{debug, info};
use serde::{Deserialize, Serialize};

use crate::coding::project::Project;

pub struct SymbolIndexer {
    indexes: Arc<RwLock<HashMap<PathBuf, ProjectSymbolIndex>>>,
}

#[derive(Debug, Clone)]
pub struct ProjectSymbolIndex {
    pub project_root: PathBuf,
    pub symbols: Vec<SymbolInfo>,
    pub file_symbols: HashMap<PathBuf, Vec<SymbolInfo>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SymbolInfo {
    pub name: String,
    pub kind: SymbolKind,
    pub file: PathBuf,
    pub range: Range,
    pub container_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Range {
    pub start: Position,
    pub end: Position,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Position {
    pub line: u32,
    pub character: u32,
}

impl SymbolIndexer {
    pub fn new() -> Self {
        Self {
            indexes: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    pub async fn index_project(&self, project: &Project) -> Result<()> {
        info!("Indexing symbols for project: {}", project.name);

        let mut index = ProjectSymbolIndex {
            project_root: project.root.clone(),
            symbols: Vec::new(),
            file_symbols: HashMap::new(),
        };

        self.index_directory(&project.root, &mut index).await?;

        let symbol_count = index.symbols.len();
        self.indexes.write().await.insert(project.root.clone(), index);
        info!("Indexed {} symbols for {}", symbol_count, project.name);

        Ok(())
    }

    async fn index_directory(&self, dir: &Path, index: &mut ProjectSymbolIndex) -> Result<()> {
        let mut entries = tokio::fs::read_dir(dir).await?;
        while let Some(entry) = entries.next_entry().await? {
            let path = entry.path();
            if path.is_dir() {
                if !self.should_skip_dir(&path) {
                    Box::pin(self.index_directory(&path, index)).await?;
                }
            } else if self.is_source_file(&path) {
                if let Ok(symbols) = self.extract_symbols(&path).await {
                    if !symbols.is_empty() {
                        index.file_symbols.insert(path.clone(), symbols.clone());
                        index.symbols.extend(symbols);
                    }
                }
            }
        }
        Ok(())
    }

    fn should_skip_dir(&self, path: &Path) -> bool {
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        matches!(name, "target" | "node_modules" | ".git" | "build" | "dist" | "__pycache__" | ".venv" | "venv" | ".idea" | ".vscode")
    }

    fn is_source_file(&self, path: &Path) -> bool {
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        matches!(ext, 
            "rs" | "py" | "ts" | "tsx" | "js" | "jsx" | 
            "go" | "cpp" | "cc" | "cxx" | "hpp" | "h" | "c" |
            "cs" | "java" | "kt" | "swift" | "rb" | "php"
        )
    }

    async fn extract_symbols(&self, path: &Path) -> Result<Vec<SymbolInfo>> {
        let content = tokio::fs::read_to_string(path).await?;
        let mut symbols = Vec::new();

        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        match ext {
            "rs" => symbols.extend(self.extract_rust_symbols(&content, path)),
            "py" => symbols.extend(self.extract_python_symbols(&content, path)),
            "ts" | "tsx" | "js" | "jsx" => symbols.extend(self.extract_js_ts_symbols(&content, path)),
            "go" => symbols.extend(self.extract_go_symbols(&content, path)),
            "cpp" | "cc" | "cxx" | "hpp" | "h" => symbols.extend(self.extract_cpp_symbols(&content, path)),
            _ => {}
        }

        Ok(symbols)
    }

    fn extract_rust_symbols(&self, content: &str, path: &Path) -> Vec<SymbolInfo> {
        let mut symbols = Vec::new();
        let lines: Vec<&str> = content.lines().collect();

        for (i, line) in lines.iter().enumerate() {
            let trimmed = line.trim_start();
            let indent = line.len() - trimmed.len();

            if let Some(name) = self.extract_rust_item(trimmed) {
                symbols.push(SymbolInfo {
                    name,
                    kind: self.classify_rust_item(trimmed),
                    file: path.to_path_buf(),
                    range: Range {
                        start: Position { line: i as u32, character: indent as u32 },
                        end: Position { line: i as u32, character: (indent + trimmed.len()) as u32 },
                    },
                    container_name: self.find_container(&lines, i, indent),
                });
            }
        }

        symbols
    }

    fn extract_rust_item(&self, line: &str) -> Option<String> {
        let patterns = [
            ("fn ", "fn "),
            ("struct ", "struct "),
            ("enum ", "enum "),
            ("trait ", "trait "),
            ("impl ", "impl "),
            ("mod ", "mod "),
            ("const ", "const "),
            ("static ", "static "),
            ("type ", "type "),
            ("macro_rules! ", "macro_rules! "),
        ];

        for (_kw, prefix) in patterns {
            if let Some(rest) = line.strip_prefix(prefix) {
                if let Some(name) = rest.split(|c: char| !c.is_alphanumeric() && c != '_').next() {
                    if !name.is_empty() {
                        return Some(name.to_string());
                    }
                }
            }
        }
        None
    }

    fn classify_rust_item(&self, line: &str) -> SymbolKind {
        if line.starts_with("fn ") { SymbolKind::Function }
        else if line.starts_with("struct ") { SymbolKind::Struct }
        else if line.starts_with("enum ") { SymbolKind::Enum }
        else if line.starts_with("trait ") { SymbolKind::Interface }
        else if line.starts_with("impl ") { SymbolKind::Class }
        else if line.starts_with("mod ") { SymbolKind::Module }
        else if line.starts_with("const ") || line.starts_with("static ") { SymbolKind::Constant }
        else if line.starts_with("type ") { SymbolKind::TypeParameter }
        else if line.starts_with("macro_rules! ") { SymbolKind::Function }
        else { SymbolKind::Variable }
    }

    fn extract_python_symbols(&self, content: &str, path: &Path) -> Vec<SymbolInfo> {
        let mut symbols = Vec::new();
        let lines: Vec<&str> = content.lines().collect();

        for (i, line) in lines.iter().enumerate() {
            let trimmed = line.trim_start();
            let indent = line.len() - trimmed.len();

            if let Some((name, kind)) = self.extract_python_item(trimmed) {
                symbols.push(SymbolInfo {
                    name,
                    kind,
                    file: path.to_path_buf(),
                    range: Range {
                        start: Position { line: i as u32, character: indent as u32 },
                        end: Position { line: i as u32, character: (indent + trimmed.len()) as u32 },
                    },
                    container_name: self.find_container(&lines, i, indent),
                });
            }
        }

        symbols
    }

    fn extract_python_item(&self, line: &str) -> Option<(String, SymbolKind)> {
        if let Some(rest) = line.strip_prefix("def ") {
            if let Some(name) = rest.split('(').next() {
                return Some((name.trim().to_string(), SymbolKind::Function));
            }
        }
        if let Some(rest) = line.strip_prefix("class ") {
            if let Some(name) = rest.split(['(', ':']).next() {
                return Some((name.trim().to_string(), SymbolKind::Class));
            }
        }
        if let Some(rest) = line.strip_prefix("async def ") {
            if let Some(name) = rest.split('(').next() {
                return Some((name.trim().to_string(), SymbolKind::Function));
            }
        }
        None
    }

    fn extract_js_ts_symbols(&self, content: &str, path: &Path) -> Vec<SymbolInfo> {
        let mut symbols = Vec::new();
        let lines: Vec<&str> = content.lines().collect();

        for (i, line) in lines.iter().enumerate() {
            let trimmed = line.trim_start();
            let indent = line.len() - trimmed.len();

            if let Some((name, kind)) = self.extract_js_ts_item(trimmed) {
                symbols.push(SymbolInfo {
                    name,
                    kind,
                    file: path.to_path_buf(),
                    range: Range {
                        start: Position { line: i as u32, character: indent as u32 },
                        end: Position { line: i as u32, character: (indent + trimmed.len()) as u32 },
                    },
                    container_name: self.find_container(&lines, i, indent),
                });
            }
        }

        symbols
    }

    fn extract_js_ts_item(&self, line: &str) -> Option<(String, SymbolKind)> {
        let patterns = [
            ("function ", SymbolKind::Function),
            ("const ", SymbolKind::Variable),
            ("let ", SymbolKind::Variable),
            ("var ", SymbolKind::Variable),
            ("class ", SymbolKind::Class),
            ("interface ", SymbolKind::Interface),
            ("type ", SymbolKind::TypeParameter),
            ("enum ", SymbolKind::Enum),
            ("export ", SymbolKind::Function),
        ];

        for (prefix, kind) in patterns {
            if let Some(rest) = line.strip_prefix(prefix) {
                let name = rest.split(|c: char| !c.is_alphanumeric() && c != '_' && c != '$')
                    .next()
                    .unwrap_or("")
                    .trim();
                if !name.is_empty() && !name.starts_with("=") && !name.starts_with(":") {
                    return Some((name.to_string(), kind));
                }
            }
        }
        None
    }

    fn extract_go_symbols(&self, content: &str, path: &Path) -> Vec<SymbolInfo> {
        let mut symbols = Vec::new();
        let lines: Vec<&str> = content.lines().collect();

        for (i, line) in lines.iter().enumerate() {
            let trimmed = line.trim_start();
            let indent = line.len() - trimmed.len();

            if let Some((name, kind)) = self.extract_go_item(trimmed) {
                symbols.push(SymbolInfo {
                    name,
                    kind,
                    file: path.to_path_buf(),
                    range: Range {
                        start: Position { line: i as u32, character: indent as u32 },
                        end: Position { line: i as u32, character: (indent + trimmed.len()) as u32 },
                    },
                    container_name: self.find_container(&lines, i, indent),
                });
            }
        }

        symbols
    }

    fn extract_go_item(&self, line: &str) -> Option<(String, SymbolKind)> {
        let patterns = [
            ("func ", SymbolKind::Function),
            ("type ", SymbolKind::Struct),
            ("var ", SymbolKind::Variable),
            ("const ", SymbolKind::Constant),
            ("interface ", SymbolKind::Interface),
        ];

        for (prefix, kind) in patterns {
            if let Some(rest) = line.strip_prefix(prefix) {
                let name = rest.split(|c: char| !c.is_alphanumeric() && c != '_')
                    .next()
                    .unwrap_or("")
                    .trim();
                if !name.is_empty() && !name.starts_with("(") {
                    return Some((name.to_string(), kind));
                }
            }
        }
        None
    }

    fn extract_cpp_symbols(&self, content: &str, path: &Path) -> Vec<SymbolInfo> {
        let mut symbols = Vec::new();
        let lines: Vec<&str> = content.lines().collect();

        for (i, line) in lines.iter().enumerate() {
            let trimmed = line.trim_start();
            let indent = line.len() - trimmed.len();

            if let Some((name, kind)) = self.extract_cpp_item(trimmed) {
                symbols.push(SymbolInfo {
                    name,
                    kind,
                    file: path.to_path_buf(),
                    range: Range {
                        start: Position { line: i as u32, character: indent as u32 },
                        end: Position { line: i as u32, character: (indent + trimmed.len()) as u32 },
                    },
                    container_name: self.find_container(&lines, i, indent),
                });
            }
        }

        symbols
    }

    fn extract_cpp_item(&self, line: &str) -> Option<(String, SymbolKind)> {
        let patterns = [
            ("class ", SymbolKind::Class),
            ("struct ", SymbolKind::Struct),
            ("enum ", SymbolKind::Enum),
            ("namespace ", SymbolKind::Namespace),
            ("template ", SymbolKind::TypeParameter),
        ];

        for (prefix, kind) in patterns {
            if let Some(rest) = line.strip_prefix(prefix) {
                let name = rest.split(|c: char| !c.is_alphanumeric() && c != '_' && c != ':')
                    .next()
                    .unwrap_or("")
                    .trim();
                if !name.is_empty() {
                    return Some((name.to_string(), kind));
                }
            }
        }

        if let Some(rest) = line.strip_prefix("virtual ") {
            if let Some(name) = rest.split('(').next() {
                return Some((name.trim().to_string(), SymbolKind::Method));
            }
        }

        None
    }

    fn find_container(&self, lines: &[&str], current_line: usize, current_indent: usize) -> Option<String> {
        for i in (0..current_line).rev() {
            let line = lines[i].trim_start();
            let line_indent = lines[i].len() - line.len();
            if line_indent < current_indent {
                if let Some(name) = self.extract_rust_item(line)
                    .or_else(|| self.extract_python_item(line).map(|(n, _)| n))
                    .or_else(|| self.extract_js_ts_item(line).map(|(n, _)| n))
                    .or_else(|| self.extract_go_item(line).map(|(n, _)| n))
                    .or_else(|| self.extract_cpp_item(line).map(|(n, _)| n)) {
                    return Some(name);
                }
            }
        }
        None
    }

    pub async fn get_symbols(&self, path: &Path) -> Result<Vec<SymbolInfo>> {
        let indexes = self.indexes.read().await;

        for (_, index) in indexes.iter() {
            if path.starts_with(&index.project_root) {
                if let Some(symbols) = index.file_symbols.get(path) {
                    return Ok(symbols.clone());
                }
                return Ok(index.symbols.iter()
                    .filter(|s| s.file == path)
                    .cloned()
                    .collect());
            }
        }

        Ok(Vec::new())
    }

    pub async fn search_symbols(&self, query: &str) -> Result<Vec<SymbolInfo>> {
        let indexes = self.indexes.read().await;
        let mut results = Vec::new();

        for (_, index) in indexes.iter() {
            for symbol in &index.symbols {
                if symbol.name.to_lowercase().contains(&query.to_lowercase()) {
                    results.push(symbol.clone());
                }
            }
        }

        results.sort_by(|a, b| {
            let a_exact = a.name.to_lowercase() == query.to_lowercase();
            let b_exact = b.name.to_lowercase() == query.to_lowercase();
            b_exact.cmp(&a_exact)
        });

        Ok(results.into_iter().take(50).collect())
    }
}