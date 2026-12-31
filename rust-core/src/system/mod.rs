use anyhow::Result;
use std::process::Command;
use tracing::{info, warn};
use windows::Win32::{
    Media::Audio::{
        Endpoints::{IAudioEndpointVolume},
        IMMDeviceEnumerator, MMDeviceEnumerator, EDataFlow, ERole,
    },
    System::{
        Com::{CoCreateInstance, CoInitializeEx, COINIT_APARTMENTTHREADED},
    },
};
use windows::core::Interface;
use serde::{Deserialize, Serialize};

pub struct SystemManager;

impl SystemManager {
    pub fn new() -> Self {
        Self
    }

    async fn spawn_blocking<F, R>(f: F) -> Result<R>
    where
        F: FnOnce() -> Result<R> + Send + 'static,
        R: Send + 'static,
    {
        tokio::task::spawn_blocking(f).await?
    }

    pub async fn get_volume(&self) -> Result<f32> {
        Self::spawn_blocking(|| {
            unsafe {
                CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
                let enumerator: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, windows::Win32::System::Com::CLSCTX_ALL)?;
                let device = enumerator.GetDefaultAudioEndpoint(EDataFlow(0), ERole(1))?;
                let endpoint_volume: IAudioEndpointVolume = device.cast()?;
                let volume = endpoint_volume.GetMasterVolumeLevelScalar()?;
                Ok(volume)
            }
        }).await
    }

    pub async fn set_volume(&self, volume: f32) -> Result<()> {
        let volume = volume.clamp(0.0, 1.0);
        Self::spawn_blocking(move || {
            unsafe {
                CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
                let enumerator: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, windows::Win32::System::Com::CLSCTX_ALL)?;
                let device = enumerator.GetDefaultAudioEndpoint(EDataFlow(0), ERole(1))?;
                let endpoint_volume: IAudioEndpointVolume = device.cast()?;
                endpoint_volume.SetMasterVolumeLevelScalar(volume, std::ptr::null())?;
                Ok(())
            }
        }).await
    }

    pub async fn get_brightness(&self) -> Result<u32> {
        Self::spawn_blocking(|| {
            let output = Command::new("powershell")
                .args(["-Command", "(Get-WmiObject -Namespace root/WMI -Class WmiMonitorBrightness).CurrentBrightness"])
                .output()?;

            let brightness = String::from_utf8_lossy(&output.stdout).trim().parse::<u32>()?;
            Ok(brightness)
        }).await
    }

    pub async fn set_brightness(&self, brightness: u32) -> Result<()> {
        let brightness = brightness.clamp(0, 100);
        Self::spawn_blocking(move || {
            Command::new("powershell")
                .args(["-Command", &format!("(Get-WmiObject -Namespace root/WMI -Class WmiMonitorBrightnessMethods).WmiSetBrightness(1,{})", brightness)])
                .output()?;
            Ok(())
        }).await
    }

    pub async fn launch_app(&self, app_path: &str, args: Option<&str>) -> Result<u32> {
        let app_path = app_path.to_string();
        let args = args.map(|s| s.to_string());
        Self::spawn_blocking(move || {
            let mut cmd = Command::new(&app_path);
            if let Some(args) = args {
                cmd.args(args.split_whitespace());
            }
            let child = cmd.spawn()?;
            Ok(child.id())
        }).await
    }

    pub async fn close_app(&self, process_name: &str) -> Result<()> {
        let process_name = process_name.to_string();
        Self::spawn_blocking(move || {
            Command::new("taskkill")
                .args(["/IM", &process_name, "/F"])
                .output()?;
            Ok(())
        }).await
    }

    pub async fn list_audio_devices(&self) -> Result<Vec<AudioDeviceInfo>> {
        // Audio is disabled (cpal not available)
        Ok(vec![])
    }

    pub async fn run_command(&self, command: &str, args: &[&str]) -> Result<CommandOutput> {
        let command = command.to_string();
        let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        Self::spawn_blocking(move || {
            let output = Command::new(&command)
                .args(&args)
                .output()?;

            Ok(CommandOutput {
                stdout: String::from_utf8_lossy(&output.stdout).to_string(),
                stderr: String::from_utf8_lossy(&output.stderr).to_string(),
                status: output.status.code().unwrap_or(-1),
            })
        }).await
    }

    pub async fn get_processes(&self) -> Result<Vec<ProcessInfo>> {
        Self::spawn_blocking(|| {
            let output = Command::new("powershell")
                .args(["-Command", "Get-Process | Select-Object Id,ProcessName,CPU,WorkingSet | ConvertTo-Json"])
                .output()?;

            let json = String::from_utf8_lossy(&output.stdout);
            let processes: Vec<ProcessInfo> = serde_json::from_str(&json)?;
            Ok(processes)
        }).await
    }

    pub async fn kill_process(&self, pid: u32) -> Result<()> {
        Self::spawn_blocking(move || {
            Command::new("taskkill")
                .args(["/PID", &pid.to_string(), "/F"])
                .output()?;
            Ok(())
        }).await
    }

    pub async fn get_clipboard(&self) -> Result<String> {
        Self::spawn_blocking(|| {
            let output = Command::new("powershell")
                .args(["-Command", "Get-Clipboard"])
                .output()?;

            Ok(String::from_utf8_lossy(&output.stdout).to_string())
        }).await
    }

    pub async fn set_clipboard(&self, text: &str) -> Result<()> {
        let text = text.to_string();
        Self::spawn_blocking(move || {
            Command::new("powershell")
                .args(["-Command", &format!("Set-Clipboard -Value '{}'", text.replace("'", "''"))])
                .output()?;
            Ok(())
        }).await
    }

    pub async fn sleep(&self) -> Result<()> {
        Self::spawn_blocking(|| {
            Command::new("rundll32.exe")
                .args(["powrprof.dll,SetSuspendState", "0,1,0"])
                .output()?;
            Ok(())
        }).await
    }

    pub async fn shutdown(&self) -> Result<()> {
        Self::spawn_blocking(|| {
            Command::new("shutdown")
                .args(["/s", "/t", "0"])
                .output()?;
            Ok(())
        }).await
    }

    pub async fn restart(&self) -> Result<()> {
        Self::spawn_blocking(|| {
            Command::new("shutdown")
                .args(["/r", "/t", "0"])
                .output()?;
            Ok(())
        }).await
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct AudioDeviceInfo {
    pub name: String,
    pub is_input: bool,
    pub is_default: bool,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct CommandOutput {
    pub stdout: String,
    pub stderr: String,
    pub status: i32,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ProcessInfo {
    pub id: u32,
    #[serde(rename = "ProcessName")]
    pub process_name: String,
    #[serde(rename = "CPU")]
    pub cpu: Option<f64>,
    #[serde(rename = "WorkingSet")]
    pub working_set: Option<u64>,
}

#[tauri::command]
pub async fn get_volume(state: tauri::State<'_, crate::AppState>) -> Result<f32, String> {
    state.system.get_volume().await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn set_volume(state: tauri::State<'_, crate::AppState>, volume: f32) -> Result<(), String> {
    state.system.set_volume(volume).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_brightness(state: tauri::State<'_, crate::AppState>) -> Result<u32, String> {
    state.system.get_brightness().await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn set_brightness(state: tauri::State<'_, crate::AppState>, brightness: u32) -> Result<(), String> {
    state.system.set_brightness(brightness).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn launch_app(state: tauri::State<'_, crate::AppState>, path: String, args: Option<String>) -> Result<u32, String> {
    state.system.launch_app(&path, args.as_deref()).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn close_app(state: tauri::State<'_, crate::AppState>, process_name: String) -> Result<(), String> {
    state.system.close_app(&process_name).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn list_audio_devices(state: tauri::State<'_, crate::AppState>) -> Result<Vec<AudioDeviceInfo>, String> {
    state.system.list_audio_devices().await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn run_command(state: tauri::State<'_, crate::AppState>, command: String, args: Vec<String>) -> Result<CommandOutput, String> {
    let args_ref: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
    state.system.run_command(&command, &args_ref).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_processes(state: tauri::State<'_, crate::AppState>) -> Result<Vec<ProcessInfo>, String> {
    state.system.get_processes().await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn kill_process(state: tauri::State<'_, crate::AppState>, pid: u32) -> Result<(), String> {
    state.system.kill_process(pid).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_clipboard(state: tauri::State<'_, crate::AppState>) -> Result<String, String> {
    state.system.get_clipboard().await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn set_clipboard(state: tauri::State<'_, crate::AppState>, text: String) -> Result<(), String> {
    state.system.set_clipboard(&text).await.map_err(|e| e.to_string())
}