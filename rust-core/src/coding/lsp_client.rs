use anyhow::Result;
use lsp_types::*;
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::{Mutex, RwLock};
use tracing::{debug, info, warn};

use crate::coding::project::Project;

pub struct LspManager {
    servers: Arc<RwLock<HashMap<String, Arc<Mutex<LspServer>>>>>,
    client_capabilities: ClientCapabilities,
}

struct LspServer {
    process: Child,
    reader: BufReader<tokio::process::ChildStdout>,
    writer: tokio::process::ChildStdin,
    request_id: u64,
    pending_requests: HashMap<u64, tokio::sync::oneshot::Sender<Result<serde_json::Value>>>,
    initialized: bool,
    root_uri: String,
}

impl LspManager {
    pub fn new() -> Self {
        Self {
            servers: Arc::new(RwLock::new(HashMap::new())),
            client_capabilities: ClientCapabilities::default(),
        }
    }

    pub async fn start_server_for_project(&self, project: &Project) -> Result<()> {
        let server_key = format!("{}:{}", project.language, project.root.display());

        if self.servers.read().await.contains_key(&server_key) {
            return Ok(());
        }

        let (command, args) = project.language_server_command()?;
        info!("Starting LSP server for {}: {} {:?}", project.language, command, args);

        let mut process = Command::new(&command)
            .args(&args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .current_dir(&project.root)
            .spawn()?;

        let stdout = process.stdout.take().ok_or_else(|| anyhow::anyhow!("Failed to get stdout"))?;
        let stdin = process.stdin.take().ok_or_else(|| anyhow::anyhow!("Failed to get stdin"))?;
        let stderr = process.stderr.take().ok_or_else(|| anyhow::anyhow!("Failed to get stderr"))?;

        tokio::spawn(async move {
            let mut reader = BufReader::new(stderr).lines();
            while let Ok(Some(line)) = reader.next_line().await {
                debug!("[LSP {} stderr] {}", project.language, line);
            }
        });

        let reader = BufReader::new(stdout);
        let writer = stdin;

        let server = Arc::new(Mutex::new(LspServer {
            process,
            reader,
            writer,
            request_id: 0,
            pending_requests: HashMap::new(),
            initialized: false,
            root_uri: format!("file://{}", project.root.display()),
        }));

        self.initialize_server(&server, project).await?;

        self.servers.write().await.insert(server_key, server);
        info!("LSP server started for {}", project.language);

        Ok(())
    }

    async fn initialize_server(&self, server: &Arc<Mutex<LspServer>>, project: &Project) -> Result<()> {
        let init_params = InitializeParams {
            capabilities: self.client_capabilities.clone(),
            root_uri: Some(project.root_uri()),
            initialization_options: None,
            trace: Some(TraceValue::Off),
            workspace_folders: Some(vec![WorkspaceFolder {
                uri: project.root_uri(),
                name: project.name.clone(),
            }]),
            client_info: Some(ClientInfo {
                name: "Onen".to_string(),
                version: Some("0.1.0".to_string()),
            }),
            locale: None,
        };

        let response: InitializeResult = self.send_request(server, "initialize", init_params).await?;
        info!("LSP initialized: {:?}", response.capabilities);

        let initialized_params = InitializedParams {};
        self.send_notification(server, "initialized", initialized_params).await?;

        let mut server_guard = server.lock().await;
        server_guard.initialized = true;

        Ok(())
    }

    pub async fn get_diagnostics(&self, path: &PathBuf) -> Result<Vec<crate::coding::Diagnostic>> {
        let server = self.get_server_for_path(path).await?;
        let server_guard = server.lock().await;

        if !server_guard.initialized {
            return Ok(Vec::new());
        }

        let uri = format!("file://{}", path.display());
        let params = DocumentDiagnosticParams {
            identifier: TextDocumentIdentifier { uri: uri.into() },
            previous_result_id: None,
            work_done_progress_params: Default::default(),
            partial_result_params: Default::default(),
        };

        let result: DocumentDiagnosticReport = self.send_request(&server, "textDocument/diagnostic", params).await?;
        Ok(Self::convert_diagnostics(result))
    }

    fn convert_diagnostics(report: DocumentDiagnosticReport) -> Vec<crate::coding::Diagnostic> {
        match report {
            DocumentDiagnosticReport::Full(full) => full.items.into_iter().map(|d| crate::coding::Diagnostic {
                file: PathBuf::from(d.range.start.line.to_string()),
                line: d.range.start.line,
                column: d.range.start.character,
                severity: match d.severity {
                    Some(DiagnosticSeverity::ERROR) => crate::coding::DiagnosticSeverity::Error,
                    Some(DiagnosticSeverity::WARNING) => crate::coding::DiagnosticSeverity::Warning,
                    Some(DiagnosticSeverity::INFORMATION) => crate::coding::DiagnosticSeverity::Info,
                    Some(DiagnosticSeverity::HINT) => crate::coding::DiagnosticSeverity::Hint,
                    _ => crate::coding::DiagnosticSeverity::Info,
                },
                message: d.message,
                source: d.source.unwrap_or_default(),
            }).collect(),
            _ => Vec::new(),
        }
    }

    pub async fn get_hover(&self, path: &PathBuf, line: u32, character: u32) -> Result<Option<crate::coding::HoverInfo>> {
        let server = self.get_server_for_path(path).await?;
        let server_guard = server.lock().await;

        if !server_guard.initialized {
            return Ok(None);
        }

        let params = HoverParams {
            text_document_position_params: TextDocumentPositionParams {
                text_document: TextDocumentIdentifier {
                    uri: format!("file://{}", path.display()).into(),
                },
                position: Position { line, character },
            },
            work_done_progress_params: Default::default(),
        };

        let result: Option<Hover> = self.send_request(&server, "textDocument/hover", params).await?;
        Ok(result.map(|h| crate::coding::HoverInfo {
            contents: match h.contents {
                HoverContents::Scalar(marked) => marked.value,
                HoverContents::Array(arr) => arr.into_iter().map(|m| m.value).collect::<Vec<_>>().join("\n\n"),
                HoverContents::Markup(markup) => markup.value,
            },
            range: h.range.map(|r| crate::coding::Range {
                start: crate::coding::Position { line: r.start.line, character: r.start.character },
                end: crate::coding::Position { line: r.end.line, character: r.end.character },
            }),
        }))
    }

    pub async fn goto_definition(&self, path: &PathBuf, line: u32, character: u32) -> Result<Vec<crate::coding::Location>> {
        let server = self.get_server_for_path(path).await?;
        let server_guard = server.lock().await;

        if !server_guard.initialized {
            return Ok(Vec::new());
        }

        let params = GotoDefinitionParams {
            text_document_position_params: TextDocumentPositionParams {
                text_document: TextDocumentIdentifier {
                    uri: format!("file://{}", path.display()).into(),
                },
                position: Position { line, character },
            },
            work_done_progress_params: Default::default(),
            partial_result_params: Default::default(),
        };

        let result: Option<GotoDefinitionResponse> = self.send_request(&server, "textDocument/definition", params).await?;
        Ok(result.into_iter().flat_map(|r| {
            match r {
                GotoDefinitionResponse::Scalar(loc) => vec![Self::convert_location(loc)],
                GotoDefinitionResponse::Array(arr) => arr.into_iter().map(Self::convert_location).collect(),
                GotoDefinitionResponse::Link(arr) => arr.into_iter().map(Self::convert_location_link).collect(),
            }
        }).collect())
    }

    fn convert_location(loc: Location) -> crate::coding::Location {
        crate::coding::Location {
            file: PathBuf::from(loc.uri.path()),
            range: crate::coding::Range {
                start: crate::coding::Position { line: loc.range.start.line, character: loc.range.start.character },
                end: crate::coding::Position { line: loc.range.end.line, character: loc.range.end.character },
            },
        }
    }

    fn convert_location_link(link: LocationLink) -> crate::coding::Location {
        crate::coding::Location {
            file: PathBuf::from(link.target_uri.path()),
            range: crate::coding::Range {
                start: crate::coding::Position { line: link.target_selection_range.start.line, character: link.target_selection_range.start.character },
                end: crate::coding::Position { line: link.target_selection_range.end.line, character: link.target_selection_range.end.character },
            },
        }
    }

    pub async fn find_references(&self, path: &PathBuf, line: u32, character: u32) -> Result<Vec<crate::coding::Location>> {
        let server = self.get_server_for_path(path).await?;
        let server_guard = server.lock().await;

        if !server_guard.initialized {
            return Ok(Vec::new());
        }

        let params = ReferenceParams {
            text_document_position: TextDocumentPositionParams {
                text_document: TextDocumentIdentifier {
                    uri: format!("file://{}", path.display()).into(),
                },
                position: Position { line, character },
            },
            context: ReferenceContext { include_declaration: true },
            work_done_progress_params: Default::default(),
            partial_result_params: Default::default(),
        };

        let result: Option<Vec<Location>> = self.send_request(&server, "textDocument/references", params).await?;
        Ok(result.into_iter().flatten().map(Self::convert_location).collect())
    }

    async fn get_server_for_path(&self, path: &PathBuf) -> Result<Arc<Mutex<LspServer>>> {
        let servers = self.servers.read().await;

        for (key, server) in servers.iter() {
            if let Ok(server_guard) = server.try_lock() {
                if path.starts_with(&server_guard.root_uri.trim_start_matches("file://")) {
                    return Ok(server.clone());
                }
            }
        }

        Err(anyhow::anyhow!("No LSP server found for path: {}", path.display()))
    }

    async fn send_request<T: serde::Serialize, R: serde::de::DeserializeOwned>(
        &self,
        server: &Arc<Mutex<LspServer>>,
        method: &str,
        params: T,
    ) -> Result<R> {
        let (tx, rx) = tokio::sync::oneshot::channel();

        {
            let mut server_guard = server.lock().await;
            let id = server_guard.request_id;
            server_guard.request_id += 1;
            server_guard.pending_requests.insert(id, tx);

            let request = jsonrpc::Request::new(id, method.to_string(), params);
            let json = serde_json::to_string(&request)?;
            server_guard.writer.write_all(json.as_bytes()).await?;
            server_guard.writer.write_all(b"\r\n").await?;
            server_guard.writer.flush().await?;
        }

        let response = rx.await??;
        let result: R = serde_json::from_value(response)?;
        Ok(result)
    }

    async fn send_notification<T: serde::Serialize>(
        &self,
        server: &Arc<Mutex<LspServer>>,
        method: &str,
        params: T,
    ) -> Result<()> {
        let mut server_guard = server.lock().await;
        let notification = jsonrpc::Notification::new(method.to_string(), params);
        let json = serde_json::to_string(&notification)?;
        server_guard.writer.write_all(json.as_bytes()).await?;
        server_guard.writer.write_all(b"\r\n").await?;
        server_guard.writer.flush().await?;
        Ok(())
    }
}

impl LspServer {
    async fn handle_response(&mut self, response: jsonrpc::Response) {
        if let Some(tx) = self.pending_requests.remove(&response.id) {
            let _ = tx.send(Ok(response.result));
        }
    }

    async fn handle_notification(&mut self, _notification: jsonrpc::Notification) {
    }
}

mod jsonrpc {
    use serde::{Deserialize, Serialize};
    use serde_json::Value;

    #[derive(Debug, Serialize, Deserialize)]
    pub struct Request {
        pub jsonrpc: String,
        pub id: u64,
        pub method: String,
        pub params: Value,
    }

    impl Request {
        pub fn new<T: Serialize>(id: u64, method: String, params: T) -> Self {
            Self {
                jsonrpc: "2.0".to_string(),
                id,
                method,
                params: serde_json::to_value(params).unwrap_or(Value::Null),
            }
        }
    }

    #[derive(Debug, Serialize, Deserialize)]
    pub struct Notification {
        pub jsonrpc: String,
        pub method: String,
        pub params: Value,
    }

    impl Notification {
        pub fn new<T: Serialize>(method: String, params: T) -> Self {
            Self {
                jsonrpc: "2.0".to_string(),
                method,
                params: serde_json::to_value(params).unwrap_or(Value::Null),
            }
        }
    }

    #[derive(Debug, Serialize, Deserialize)]
    pub struct Response {
        pub jsonrpc: String,
        pub id: u64,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub result: Option<Value>,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub error: Option<ResponseError>,
    }

    #[derive(Debug, Serialize, Deserialize)]
    pub struct ResponseError {
        pub code: i32,
        pub message: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub data: Option<Value>,
    }
}