use anyhow::Result;
use directories::ProjectDirs;
use figment::{providers::{Format, Toml, Env}, Figment};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub audio: AudioConfig,
    pub stt: SttConfig,
    pub llm: LlmConfig,
    pub tts: TtsConfig,
    pub smart_home: SmartHomeConfig,
    pub workspaces: WorkspaceConfig,
    pub learning: LearningConfig,
    pub skills: SkillsConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioConfig {
    pub input_device: Option<String>,
    pub output_device: Option<String>,
    pub sample_rate: u32,
    pub wake_word_sensitivity: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SttConfig {
    pub provider: String,
    pub model: String,
    pub deepgram_api_key: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LlmConfig {
    pub cloud_provider: String,
    pub cloud_model: String,
    pub local_provider: String,
    pub local_model: String,
    pub router_threshold: f32,
    pub openai_api_key: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TtsConfig {
    pub provider: String,
    pub voice_id: String,
    pub elevenlabs_api_key: Option<String>,
    pub piper_voice: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SmartHomeConfig {
    pub ha_url: String,
    pub ha_token: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceConfig {
    pub roots: Vec<String>,
    pub auto_detect: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct LearningConfig {
    pub enabled: bool,
    pub storage_path: String,
    pub sources: LearningSources,
    pub shells: LearningShells,
    pub bootstrap: LearningBootstrap,
    pub suggestions: LearningSuggestions,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct LearningSources {
    pub lsp: bool,
    pub shell: bool,
    pub git: bool,
    pub filesystem: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct LearningShells {
    pub powershell: bool,
    pub pwsh: bool,
    pub bash: bool,
    pub zsh: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct LearningBootstrap {
    pub git_history_limit: usize,
    pub scan_workspaces: bool,
    pub import_shell_history: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct LearningSuggestions {
    pub proactive: bool,
    pub min_confidence: f32,
    pub show_reasoning: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillsConfig {
    pub enabled: Vec<String>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            audio: AudioConfig {
                input_device: None,
                output_device: None,
                sample_rate: 16000,
                wake_word_sensitivity: 0.7,
            },
            stt: SttConfig {
                provider: "faster-whisper".to_string(),
                model: "base".to_string(),
                deepgram_api_key: None,
            },
            llm: LlmConfig {
                cloud_provider: "openai".to_string(),
                cloud_model: "gpt-4o-mini".to_string(),
                local_provider: "ollama".to_string(),
                local_model: "deepseek-coder:6b".to_string(),
                router_threshold: 0.7,
                openai_api_key: None,
            },
            tts: TtsConfig {
                provider: "elevenlabs".to_string(),
                voice_id: "21m00Tcm4TlvDq8ikWAM".to_string(),
                elevenlabs_api_key: None,
                piper_voice: "en_US-lessac-medium".to_string(),
            },
            smart_home: SmartHomeConfig {
                ha_url: "http://homeassistant.local:8123".to_string(),
                ha_token: None,
            },
            workspaces: WorkspaceConfig {
                roots: vec![],
                auto_detect: true,
            },
            learning: LearningConfig {
                enabled: true,
                storage_path: "~/.onen/learning.db".to_string(),
                sources: LearningSources {
                    lsp: true,
                    shell: true,
                    git: true,
                    filesystem: false,
                },
                shells: LearningShells {
                    powershell: true,
                    pwsh: true,
                    bash: true,
                    zsh: true,
                },
                bootstrap: LearningBootstrap {
                    git_history_limit: 1000,
                    scan_workspaces: true,
                    import_shell_history: true,
                },
                suggestions: LearningSuggestions {
                    proactive: true,
                    min_confidence: 0.7,
                    show_reasoning: true,
                },
            },
            skills: SkillsConfig {
                enabled: vec!["coding".to_string(), "system".to_string(), "smart_home".to_string(), "web".to_string()],
            },
        }
    }
}

impl AppConfig {
    pub fn load() -> Result<Self> {
        let config_dir = Self::config_dir()?;
        let config_path = config_dir.join("config.toml");

        let mut figment = Figment::new()
            .merge(Figment::default())
            .merge(Toml::file(&config_path).nested())
            .merge(Env::prefixed("ONEN_").split("_"));

        if config_path.exists() {
            figment = figment.merge(Toml::file(&config_path));
        }

        let config: AppConfig = figment.extract()?;

        if let Some(proj_dirs) = ProjectDirs::from("com", "onen", "Onen") {
            std::fs::create_dir_all(proj_dirs.config_dir())?;
        }

        Ok(config)
    }

    pub fn save(&self) -> Result<()> {
        let config_dir = Self::config_dir()?;
        let config_path = config_dir.join("config.toml");
        std::fs::create_dir_all(&config_dir)?;
        let toml = toml::to_string_pretty(self)?;
        std::fs::write(&config_path, toml)?;
        Ok(())
    }

    fn config_dir() -> Result<PathBuf> {
        Ok(ProjectDirs::from("com", "onen", "Onen")
            .map(|d| d.config_dir().to_path_buf())
            .unwrap_or_else(|| dirs::config_dir().unwrap_or_default().join("onen")))
    }

    pub fn learning_db_path(&self) -> PathBuf {
        shellexpand::tilde(&self.learning.storage_path).to_string().into()
    }
}

static GLOBAL_CONFIG: std::sync::OnceLock<Arc<AppConfig>> = std::sync::OnceLock::new();

pub fn set_global_config(config: Arc<AppConfig>) {
    GLOBAL_CONFIG.set(config).ok();
}

pub fn get_global_config() -> Option<Arc<AppConfig>> {
    GLOBAL_CONFIG.get().cloned()
}

#[tauri::command]
pub async fn get_config() -> Result<AppConfig, String> {
    if let Some(config) = get_global_config() {
        Ok(config.as_ref().clone())
    } else {
        Err("Config not initialized".to_string())
    }
}

#[tauri::command]
pub async fn update_config(new_config: AppConfig) -> Result<(), String> {
    tokio::task::spawn_blocking(move || new_config.save())
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;
    Ok(())
}