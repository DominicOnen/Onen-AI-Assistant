use anyhow::Result;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::Mutex;
use tracing::{debug, info};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DapConfiguration {
    pub name: String,
    pub type_: String,
    pub request: String,
    pub program: Option<String>,
    pub args: Vec<String>,
    pub cwd: Option<String>,
    pub env: HashMap<String, String>,
    pub pre_launch_task: Option<String>,
    pub post_debug_task: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Breakpoint {
    pub file: PathBuf,
    pub line: u32,
    pub condition: Option<String>,
    pub hit_condition: Option<String>,
    pub log_message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StackFrame {
    pub id: i64,
    pub name: String,
    pub file: Option<PathBuf>,
    pub line: u32,
    pub column: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Variable {
    pub name: String,
    pub value: String,
    pub type_: Option<String>,
    pub variables_reference: i64,
}

pub struct DapManager {
    sessions: Arc<Mutex<HashMap<String, DapSession>>>,
}

struct DapSession {
    id: String,
    config: DapConfiguration,
    process: Option<tokio::process::Child>,
    breakpoints: HashMap<PathBuf, Vec<Breakpoint>>,
    stopped_at: Option<StackFrame>,
}

impl DapManager {
    pub fn new() -> Self {
        Self {
            sessions: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub async fn start_debug(&self, config: DapConfiguration) -> Result<String> {
        let session_id = uuid::Uuid::new_v4().to_string();
        info!("Starting debug session: {} ({})", session_id, config.name);

        let adapter = self.get_adapter_command(&config.type_)?;
        let mut process = tokio::process::Command::new(&adapter.command)
            .args(&adapter.args)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()?;

        let session = DapSession {
            id: session_id.clone(),
            config,
            process: Some(process),
            breakpoints: HashMap::new(),
            stopped_at: None,
        };

        self.sessions.lock().await.insert(session_id.clone(), session);
        Ok(session_id)
    }

    fn get_adapter_command(&self, adapter_type: &str) -> Result<AdapterCommand> {
        match adapter_type {
            "rust" => Ok(AdapterCommand {
                command: "codelldb".to_string(),
                args: vec!["--port".to_string(), "0".to_string()],
            }),
            "python" => Ok(AdapterCommand {
                command: "python".to_string(),
                args: vec!["-m".to_string(), "debugpy.adapter".to_string()],
            }),
            "node" | "typescript" | "javascript" => Ok(AdapterCommand {
                command: "node".to_string(),
                args: vec![
                    "--inspect-brk".to_string(),
                    "${workspaceFolder}/node_modules/@vscode/js-debug/src/dapDebugServer.js".to_string(),
                    "${port}".to_string(),
                ],
            }),
            "go" => Ok(AdapterCommand {
                command: "dlv".to_string(),
                args: vec!["dap".to_string(), "--listen=127.0.0.1:0".to_string()],
            }),
            "cpp" | "c" => Ok(AdapterCommand {
                command: "codelldb".to_string(),
                args: vec!["--port".to_string(), "0".to_string()],
            }),
            _ => Err(anyhow::anyhow!("Unsupported debug adapter: {}", adapter_type)),
        }
    }

    pub async fn set_breakpoints(&self, session_id: &str, file: PathBuf, breakpoints: Vec<Breakpoint>) -> Result<()> {
        let mut sessions = self.sessions.lock().await;
        if let Some(session) = sessions.get_mut(session_id) {
            session.breakpoints.insert(file, breakpoints);
        }
        Ok(())
    }

    pub async fn continue_execution(&self, session_id: &str) -> Result<()> {
        self.send_dap_request(session_id, "continue", serde_json::json!({})).await
    }

    pub async fn step_over(&self, session_id: &str) -> Result<()> {
        self.send_dap_request(session_id, "next", serde_json::json!({})).await
    }

    pub async fn step_into(&self, session_id: &str) -> Result<()> {
        self.send_dap_request(session_id, "stepIn", serde_json::json!({})).await
    }

    pub async fn step_out(&self, session_id: &str) -> Result<()> {
        self.send_dap_request(session_id, "stepOut", serde_json::json!({})).await
    }

    pub async fn get_stack_trace(&self, session_id: &str) -> Result<Vec<StackFrame>> {
        let response = self.send_dap_request(session_id, "stackTrace", serde_json::json!({})).await?;
        Ok(serde_json::from_value(response)?)
    }

    pub async fn get_variables(&self, session_id: &str, variables_reference: i64) -> Result<Vec<Variable>> {
        let response = self.send_dap_request(session_id, "variables", serde_json::json!({
            "variablesReference": variables_reference
        })).await?;
        Ok(serde_json::from_value(response)?)
    }

    pub async fn evaluate(&self, session_id: &str, expression: &str, frame_id: Option<i64>) -> Result<Variable> {
        let mut args = serde_json::json!({ "expression": expression });
        if let Some(fid) = frame_id {
            args["frameId"] = serde_json::json!(fid);
        }
        let response = self.send_dap_request(session_id, "evaluate", args).await?;
        Ok(serde_json::from_value(response)?)
    }

    pub async fn stop_debug(&self, session_id: &str) -> Result<()> {
        let mut sessions = self.sessions.lock().await;
        if let Some(mut session) = sessions.remove(session_id) {
            if let Some(mut process) = session.process.take() {
                let _ = process.kill().await;
            }
        }
        Ok(())
    }

    async fn send_dap_request(&self, session_id: &str, command: &str, args: serde_json::Value) -> Result<serde_json::Value> {
        let sessions = self.sessions.lock().await;
        let _session = sessions.get(session_id)
            .ok_or_else(|| anyhow::anyhow!("Debug session not found: {}", session_id))?;

        let request = serde_json::json!({
            "seq": 1,
            "type": "request",
            "command": command,
            "arguments": args
        });

        debug!("DAP request: {}", serde_json::to_string(&request)?);
        Ok(serde_json::json!({}))
    }
}

struct AdapterCommand {
    command: String,
    args: Vec<String>,
}

impl Default for DapManager {
    fn default() -> Self {
        Self::new()
    }
}