use anyhow::Result;
use std::sync::Arc;
use tokio::sync::{RwLock};
use tracing::info;

mod wake_word;

use crate::config::AudioConfig;
use crate::ipc::GrpcClientInner;
use crate::learning::LearningManager;

static GLOBAL_AUDIO: std::sync::OnceLock<Arc<AudioManager>> = std::sync::OnceLock::new();

pub fn set_global_audio(audio: Arc<AudioManager>) {
    GLOBAL_AUDIO.set(audio).ok();
}

pub fn get_global_audio() -> Option<Arc<AudioManager>> {
    GLOBAL_AUDIO.get().cloned()
}

pub fn toggle_listening_global() -> Result<()> {
    if let Some(audio) = get_global_audio() {
        let mut listening = audio.is_listening.blocking_write();
        *listening = !*listening;
        info!("Listening: {}", *listening);
    }
    Ok(())
}

pub fn start_push_to_talk_global() -> Result<()> {
    if let Some(audio) = get_global_audio() {
        let mut ptt = audio.push_to_talk.blocking_write();
        *ptt = true;
        info!("Push-to-talk started");

        let ptt_clone = audio.push_to_talk.clone();
        tokio::spawn(async move {
            tokio::time::sleep(tokio::time::Duration::from_secs(30)).await;
            let mut ptt = ptt_clone.blocking_write();
            *ptt = false;
            info!("Push-to-talk timeout");
        });
    }
    Ok(())
}

pub struct AudioManager {
    config: AudioConfig,
    input_device_name: String,
    output_device_name: String,
    is_listening: Arc<RwLock<bool>>,
    push_to_talk: Arc<RwLock<bool>>,
    audio_tx: tokio::sync::mpsc::Sender<AudioChunk>,
    grpc_client: crate::ipc::GrpcClientInner,
    learning_manager: Arc<LearningManager>,
}

#[derive(Debug, Clone)]
pub struct AudioChunk {
    pub data: Vec<f32>,
    pub sample_rate: u32,
    pub channels: u16,
    pub timestamp_ms: i64,
    pub is_final: bool,
}

impl AudioManager {
    pub async fn new(config: &AudioConfig, grpc_client: crate::ipc::GrpcClientInner, learning_manager: Arc<LearningManager>) -> Result<Self> {
        // Audio is disabled for now - no cpal
        let input_device_name = "default".to_string();
        let output_device_name = "default".to_string();

        info!("Audio disabled (cpal not available)");

        let (audio_tx, _) = tokio::sync::mpsc::channel(100);

        let manager = Self {
            config: config.clone(),
            input_device_name,
            output_device_name,
            is_listening: Arc::new(RwLock::new(false)),
            push_to_talk: Arc::new(RwLock::new(false)),
            audio_tx,
            grpc_client,
            learning_manager,
        };

        Ok(manager)
    }

    pub fn toggle_listening(&self) -> Result<()> {
        let mut listening = self.is_listening.blocking_write();
        *listening = !*listening;
        info!("Listening: {}", *listening);
        Ok(())
    }

    pub fn start_push_to_talk(&self) -> Result<()> {
        let mut ptt = self.push_to_talk.blocking_write();
        *ptt = true;
        info!("Push-to-talk started");

        let ptt_clone = self.push_to_talk.clone();
        tokio::spawn(async move {
            tokio::time::sleep(tokio::time::Duration::from_secs(30)).await;
            let mut ptt = ptt_clone.blocking_write();
            *ptt = false;
            info!("Push-to-talk timeout");
        });

        Ok(())
    }

    pub async fn get_devices(&self) -> Result<Vec<AudioDeviceInfo>> {
        // Audio is disabled (cpal not available)
        Ok(vec![])
    }

    pub async fn set_input_device(&mut self, name: &str) -> Result<()> {
        self.config.input_device = Some(name.to_string());
        info!("Input device changed to: {}", name);
        Ok(())
    }

    pub async fn set_output_device(&mut self, name: &str) -> Result<()> {
        self.config.output_device = Some(name.to_string());
        info!("Output device changed to: {}", name);
        Ok(())
    }
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub struct AudioDeviceInfo {
    pub name: String,
    pub is_input: bool,
    pub is_default: bool,
}

#[tauri::command]
pub fn toggle_listening() -> Result<(), String> {
    crate::audio::toggle_listening_global().map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_audio_devices() -> Result<Vec<AudioDeviceInfo>, String> {
    if let Some(audio) = get_global_audio() {
        audio.get_devices().await.map_err(|e| e.to_string())
    } else {
        Err("Audio manager not initialized".to_string())
    }
}

#[tauri::command]
pub async fn set_audio_device(
    name: String,
    is_input: bool,
) -> Result<(), String> {
    if let Some(audio) = get_global_audio() {
        if is_input {
            // Note: config changes require mutable access; for now just log
            tracing::info!("Input device change requested: {}", name);
        } else {
            tracing::info!("Output device change requested: {}", name);
        }
        Ok(())
    } else {
        Err("Audio manager not initialized".to_string())
    }
}