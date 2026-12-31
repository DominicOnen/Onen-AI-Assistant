use anyhow::Result;
use std::path::{Path, PathBuf};
use std::process::Command;
use tracing::{debug, info};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone)]
pub struct Project {
    pub root: PathBuf,
    pub name: String,
    pub language: Language,
    pub project_type: ProjectType,
    pub build_command: Option<String>,
    pub run_command: Option<String>,
    pub test_command: Option<String>,
    pub language_server: LanguageServerConfig,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Language {
    Rust,
    Python,
    TypeScript,
    JavaScript,
    Go,
    Cpp,
    C,
    CSharp,
    Java,
    Unknown,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ProjectType {
    Cargo,
    PyProject,
    PackageJson,
    GoMod,
    CMake,
    Meson,
    Makefile,
    Dotnet,
    Maven,
    Gradle,
    Unknown,
}

#[derive(Debug, Clone)]
pub struct LanguageServerConfig {
    pub command: String,
    pub args: Vec<String>,
    pub extensions: Vec<String>,
}

pub struct ProjectDetector;

impl ProjectDetector {
    pub fn new() -> Self {
        Self
    }

    pub async fn is_project_root(&self, path: &Path) -> bool {
        self.detect_markers(path).await.is_some()
    }

    pub async fn detect(&self, path: &Path) -> Result<Project> {
        let markers = self.detect_markers(path).await;
        let (project_type, language) = markers.unwrap_or((ProjectType::Unknown, Language::Unknown));

        let name = path.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("unknown")
            .to_string();

        let (build_command, run_command, test_command, language_server) = match project_type {
            ProjectType::Cargo => (
                Some("cargo build".to_string()),
                Some("cargo run".to_string()),
                Some("cargo test".to_string()),
                LanguageServerConfig {
                    command: "rust-analyzer".to_string(),
                    args: vec![],
                    extensions: vec!["rs".to_string()],
                },
            ),
            ProjectType::PyProject | ProjectType::PackageJson if language == Language::Python => (
                Some("pip install -e .".to_string()),
                Some("python -m ".to_string()),
                Some("pytest".to_string()),
                LanguageServerConfig {
                    command: "pyright-langserver".to_string(),
                    args: vec!["--stdio".to_string()],
                    extensions: vec!["py".to_string()],
                },
            ),
            ProjectType::PackageJson => (
                Some("npm run build".to_string()),
                Some("npm start".to_string()),
                Some("npm test".to_string()),
                LanguageServerConfig {
                    command: "typescript-language-server".to_string(),
                    args: vec!["--stdio".to_string()],
                    extensions: vec!["ts".to_string(), "tsx".to_string(), "js".to_string(), "jsx".to_string()],
                },
            ),
            ProjectType::GoMod => (
                Some("go build".to_string()),
                Some("go run .".to_string()),
                Some("go test ./...".to_string()),
                LanguageServerConfig {
                    command: "gopls".to_string(),
                    args: vec![],
                    extensions: vec!["go".to_string()],
                },
            ),
            ProjectType::CMake => (
                Some("cmake --build build".to_string()),
                None,
                Some("ctest".to_string()),
                LanguageServerConfig {
                    command: "clangd".to_string(),
                    args: vec!["--background-index".to_string()],
                    extensions: vec!["cpp".to_string(), "cc".to_string(), "cxx".to_string(), "hpp".to_string(), "h".to_string()],
                },
            ),
            ProjectType::Dotnet => (
                Some("dotnet build".to_string()),
                Some("dotnet run".to_string()),
                Some("dotnet test".to_string()),
                LanguageServerConfig {
                    command: "csharp-ls".to_string(),
                    args: vec![],
                    extensions: vec!["cs".to_string()],
                },
            ),
            ProjectType::Maven => (
                Some("mvn compile".to_string()),
                Some("mvn exec:java".to_string()),
                Some("mvn test".to_string()),
                LanguageServerConfig {
                    command: "jdtls".to_string(),
                    args: vec!["-data".to_string(), "{workspace}".to_string()],
                    extensions: vec!["java".to_string()],
                },
            ),
            _ => (None, None, None, LanguageServerConfig {
                command: "".to_string(),
                args: vec![],
                extensions: vec![],
            }),
        };

        Ok(Project {
            root: path.to_path_buf(),
            name,
            language,
            project_type,
            build_command,
            run_command,
            test_command,
            language_server,
        })
    }

    async fn detect_markers(&self, path: &Path) -> Option<(ProjectType, Language)> {
        let entries = tokio::fs::read_dir(path).await.ok()?;
        let mut files = Vec::new();
        for entry in entries {
            if let Ok(entry) = entry {
                if let Some(name) = entry.file_name().to_str() {
                    files.push(name.to_string());
                }
            }
        }

        if files.iter().any(|f| f == "Cargo.toml") {
            return Some((ProjectType::Cargo, Language::Rust));
        }
        if files.iter().any(|f| f == "pyproject.toml" || f == "setup.py" || f == "requirements.txt") {
            return Some((ProjectType::PyProject, Language::Python));
        }
        if files.iter().any(|f| f == "package.json") {
            let is_ts = files.iter().any(|f| f == "tsconfig.json");
            return Some((ProjectType::PackageJson, if is_ts { Language::TypeScript } else { Language::JavaScript }));
        }
        if files.iter().any(|f| f == "go.mod") {
            return Some((ProjectType::GoMod, Language::Go));
        }
        if files.iter().any(|f| f == "CMakeLists.txt") {
            return Some((ProjectType::CMake, Language::Cpp));
        }
        if files.iter().any(|f| f == "meson.build") {
            return Some((ProjectType::Meson, Language::Cpp));
        }
        if files.iter().any(|f| f == "Makefile" || f == "makefile") {
            return Some((ProjectType::Makefile, Language::Cpp));
        }
        if files.iter().any(|f| f.ends_with(".csproj") || f.ends_with(".sln")) {
            return Some((ProjectType::Dotnet, Language::CSharp));
        }
        if files.iter().any(|f| f == "pom.xml") {
            return Some((ProjectType::Maven, Language::Java));
        }
        if files.iter().any(|f| f == "build.gradle" || f == "build.gradle.kts") {
            return Some((ProjectType::Gradle, Language::Java));
        }

        None
    }
}

impl Project {
    pub fn root_uri(&self) -> String {
        format!("file://{}", self.root.display())
    }

    pub fn language_server_command(&self) -> Result<(String, Vec<String>)> {
        if self.language_server.command.is_empty() {
            return Err(anyhow::anyhow!("No language server configured for {:?}", self.language));
        }
        Ok((self.language_server.command.clone(), self.language_server.args.clone()))
    }

    pub async fn build(&self) -> Result<crate::coding::BuildResult> {
        if let Some(cmd) = &self.build_command {
            let start = std::time::Instant::now();
            let output = self.run_shell_command(cmd).await?;
            let duration = start.elapsed();

            Ok(crate::coding::BuildResult {
                success: output.status == 0,
                errors: Vec::new(),
                warnings: Vec::new(),
                duration_ms: duration.as_millis() as u64,
                output: output.stdout,
            })
        } else {
            Err(anyhow::anyhow!("No build command for project type: {:?}", self.project_type))
        }
    }

    pub async fn run(&self) -> Result<crate::coding::RunResult> {
        if let Some(cmd) = &self.run_command {
            let output = self.run_shell_command(cmd).await?;

            Ok(crate::coding::RunResult {
                success: output.status == 0,
                pid: None,
                output: output.stdout,
            })
        } else {
            Err(anyhow::anyhow!("No run command for project type: {:?}", self.project_type))
        }
    }

    pub async fn run_tests(&self) -> Result<crate::coding::TestResult> {
        if let Some(cmd) = &self.test_command {
            let start = std::time::Instant::now();
            let output = self.run_shell_command(cmd).await?;
            let duration = start.elapsed();

            let (passed, failed, skipped) = self.parse_test_output(&output.stdout);

            Ok(crate::coding::TestResult {
                passed,
                failed,
                skipped,
                duration_ms: duration.as_millis() as u64,
                output: output.stdout,
            })
        } else {
            Err(anyhow::anyhow!("No test command for project type: {:?}", self.project_type))
        }
    }

    fn parse_test_output(&self, output: &str) -> (u32, u32, u32) {
        let mut passed = 0;
        let mut failed = 0;
        let mut skipped = 0;

        for line in output.lines() {
            let lower = line.to_lowercase();
            if lower.contains("passed") || lower.contains("ok") {
                if let Some(n) = extract_number(&lower, "passed") {
                    passed = n;
                } else if let Some(n) = extract_number(&lower, "ok") {
                    passed = n;
                }
            }
            if lower.contains("failed") || lower.contains("error") {
                if let Some(n) = extract_number(&lower, "failed") {
                    failed = n;
                } else if let Some(n) = extract_number(&lower, "error") {
                    failed = n;
                }
            }
            if lower.contains("skipped") || lower.contains("ignored") {
                if let Some(n) = extract_number(&lower, "skipped") {
                    skipped = n;
                } else if let Some(n) = extract_number(&lower, "ignored") {
                    skipped = n;
                }
            }
        }

        (passed, failed, skipped)
    }

    fn run_shell_command(&self, cmd: &str) -> Result<CommandOutput> {
        let output = if cfg!(windows) {
            Command::new("powershell")
                .args(["-Command", cmd])
                .current_dir(&self.root)
                .output()?
        } else {
            Command::new("sh")
                .args(["-c", cmd])
                .current_dir(&self.root)
                .output()?
        };

        Ok(CommandOutput {
            stdout: String::from_utf8_lossy(&output.stdout).to_string(),
            stderr: String::from_utf8_lossy(&output.stderr).to_string(),
            status: output.status.code().unwrap_or(-1),
        })
    }
}

#[derive(Debug)]
struct CommandOutput {
    stdout: String,
    stderr: String,
    status: i32,
}

fn extract_number(text: &str, keyword: &str) -> Option<u32> {
    let pattern = format!(r"(\d+)\s*{}", regex::escape(keyword));
    regex::Regex::new(&pattern).ok()?
        .captures(text)?
        .get(1)?
        .as_str()
        .parse()
        .ok()
}

impl Default for ProjectDetector {
    fn default() -> Self {
        Self::new()
    }
}