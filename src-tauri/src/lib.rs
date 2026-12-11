//! OpenNeural — desktop manager for local neural networks.

pub mod app;
pub mod catalog;
pub mod commands;
pub mod downloader;
pub mod engines;
pub mod error;
pub mod gguf;
pub mod hardware;
pub mod hub;
pub mod library;
pub mod magic_prompt;
pub mod models;
pub mod recommender;
pub mod runtime;
pub mod settings;

use app::AppState;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .setup(|app| {
            let state = AppState::init(app.handle())?;
            app.manage(state);
            // Warm up the hardware cache in the background.
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let st = handle.state::<AppState>();
                st.hw(false).await;
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_bootstrap,
            commands::save_settings,
            commands::set_hf_token,
            commands::save_text_file,
            commands::allow_asset,
            commands::read_image_data_url,
            commands::get_hardware,
            commands::get_live_usage,
            commands::get_catalog,
            commands::hub_search,
            commands::hub_model,
            commands::download_variant,
            commands::download_bundle,
            commands::download_hub_files,
            commands::download_speech,
            commands::list_downloads,
            commands::pause_download,
            commands::resume_download,
            commands::cancel_download,
            commands::clear_downloads,
            commands::list_models,
            commands::import_models,
            commands::scan_models,
            commands::update_model,
            commands::delete_model,
            commands::model_fit,
            commands::engines_status,
            commands::install_engine,
            commands::engine_updates,
            commands::set_engine_path,
            commands::remove_engine,
            commands::llm_load,
            commands::llm_unload,
            commands::llm_status,
            commands::llm_logs,
            commands::list_chats,
            commands::get_messages,
            commands::delete_chat,
            commands::search_chats,
            commands::update_chat,
            commands::truncate_chat,
            commands::chat_send,
            commands::chat_stop,
            commands::generate_media,
            commands::cancel_generation,
            commands::transcribe,
            commands::cancel_transcription,
            commands::render_transcript,
            commands::compare_llms,
            commands::compare_media,
            commands::cancel_compare,
        ])
        .build(tauri::generate_context!())
        .expect("error while building OpenNeural");

    app.run(|handle, event| {
        if let tauri::RunEvent::Exit = event {
            // Stop engine processes so nothing keeps running after the window closes.
            if let Some(state) = handle.try_state::<AppState>() {
                for c in [&state.gen_cancel, &state.stt_cancel, &state.compare_cancel] {
                    if let Some(t) = c.lock().unwrap().take() {
                        t.cancel();
                    }
                }
                tauri::async_runtime::block_on(state.llm.unload());
                std::thread::sleep(std::time::Duration::from_millis(200));
            }
        }
    });
}
