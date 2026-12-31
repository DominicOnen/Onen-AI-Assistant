mod audio;
mod config;
mod ipc;
mod system;
mod learning;
mod tray;

use anyhow::Result;
use std::sync::Arc;
use tauri::{Manager, State};
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};
use tauri_plugin_global_shortcut::GlobalShortcutExt;

use crate::{
    config::AppConfig,
    ipc::{GrpcClientInner, create_grpc_client_inner},
    learning::LearningManager,
    system::SystemManager,
    tray::TrayManager,
    audio::AudioManager,
};

#[derive(Clone)]
struct AppState {
    grpc: crate::ipc::GrpcClientInner,
    system: Arc<SystemManager>,
    learning: Arc<LearningManager>,
    config: Arc<AppConfig>,
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::registry()
        .with(tracing_subscriber::EnvFilter::new(
            std::env::var("RUST_LOG").unwrap_or_else(|_| "info,onen_core=debug".into()),
        ))
        .with(tracing_subscriber::fmt::layer())
        .init();

    let config = Arc::new(AppConfig::load()?);
    tracing::info!("Loaded configuration");

    let grpc = create_grpc_client_inner()?;
    tracing::info!("gRPC client connected");

    let system = Arc::new(SystemManager::new());
    tracing::info!("System manager initialized");

    let learning = Arc::new(LearningManager::new().await?);
    tracing::info!("Learning manager initialized");

    let state = AppState {
        grpc: grpc.clone(),
        system: system.clone(),
        learning: learning.clone(),
        config: config.clone(),
    };

    let audio = Arc::new(AudioManager::new(&config.audio, grpc.clone(), learning.clone()).await?);
    tracing::info!("Audio manager initialized");

    crate::audio::set_global_audio(audio.clone());
    crate::learning::set_global_learning(learning);

    tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_http::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_process::init())
        .manage(state)
        .setup(|app| {
            let handle = app.handle().clone();
            let state = handle.state::<AppState>();

            TrayManager::init(&handle, state.inner().clone().into())?;

            let global_shortcut = handle.global_shortcut();
            global_shortcut.on_shortcut("toggle-onen", move |_, _, _| {
                let _ = crate::audio::toggle_listening_global();
            })?;

            global_shortcut.on_shortcut("push-to-talk", move |_, _, _| {
                let _ = crate::audio::start_push_to_talk_global();
            })?;

            let learning_clone = state.learning.clone();
            tauri::async_runtime::spawn(async move {
                if let Err(e) = learning_clone.start_observing().await {
                    tracing::error!("Learning observer error: {}", e);
                }
            });

            if let Some(window) = handle.get_webview_window("main") {
                window.show()?;
            }

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            audio::toggle_listening,
            audio::get_audio_devices,
            audio::set_audio_device,
            system::get_volume,
            system::set_volume,
            system::get_brightness,
            system::set_brightness,
            system::launch_app,
            system::close_app,
            system::list_audio_devices,
            system::run_command,
            system::get_processes,
            system::kill_process,
            system::get_clipboard,
            system::set_clipboard,
            learning::get_profile,
            learning::get_suggestions,
            learning::export_learning_data,
            learning::clear_learning_data,
            config::get_config,
            config::update_config,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");

    Ok(())
}