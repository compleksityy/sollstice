//! Sollstice — local-first desktop AI assistant. Rust core and Tauri shell.

pub mod agent;
pub mod cloud;
pub mod commands;
pub mod context;
pub mod db;
pub mod diagnostics;
pub mod finder;
pub mod logging;
pub mod mcp;
pub mod memory;
pub mod mobile;
pub mod models;
pub mod observation;
pub mod ollama;
pub mod overlay;
pub mod plan;
pub mod plugins;
pub mod rpc;
pub mod secrets;
pub mod settings;
pub mod shortcuts;
pub mod state;
pub mod stt_engine;
pub mod system;
pub mod tools;
pub mod ui;
pub mod voice;

use db::Database;
use settings::Settings;
use state::AppState;
use tauri::Manager;

/// Record every unexpected panic in the diagnostic log. The release profile
/// unwinds, so the panic hook runs before the failing task ends; a panic in a
/// background task no longer takes the whole app down.
fn install_panic_hook() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let location = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| "unknown location".into());
        let message = if let Some(s) = info.payload().downcast_ref::<&str>() {
            (*s).to_string()
        } else if let Some(s) = info.payload().downcast_ref::<String>() {
            s.clone()
        } else {
            "unknown panic payload".to_string()
        };
        let short: String = message.chars().take(300).collect();
        crate::logging::write_panic(&format!("Unexpected panic: {short}"), &location);
        default_hook(info);
    }));
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    install_panic_hook();
    let app = tauri::Builder::default()
        // Registered first: a second launch (for example while the autostart
        // copy is already running) focuses the existing instance instead of
        // starting a second island, hook and database connection.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            overlay::focus_existing(app);
        }))
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ))
        .setup(|app| {
            let data_dir = app
                .path()
                .app_data_dir()
                .map_err(|e| std::io::Error::other(format!("No app data folder: {e}")))?;
            // After the rebrand the data folder has a new name. Move an existing
            // folder from the earlier brand before logging or the database open it.
            let migration = system::migrate_legacy_data(&data_dir);
            std::fs::create_dir_all(&data_dir)?;

            // Structured diagnostics first so every later step can be logged.
            logging::init(&data_dir);
            if let Some(note) = migration.note {
                logging::info("app", note);
            }
            for warning in migration.warnings {
                logging::warn("app", warning);
            }
            logging::info(
                "app",
                format!(
                    "Sollstice {} starting ({} {})",
                    env!("CARGO_PKG_VERSION"),
                    std::env::consts::OS,
                    std::env::consts::ARCH
                ),
            );
            logging::with_detail(
                "info",
                "app",
                "App data folder",
                &data_dir.to_string_lossy(),
            );

            let db_path = data_dir.join(system::DB_FILE);
            let db = match Database::open(&db_path) {
                Ok(db) => db,
                Err(e) => {
                    logging::error("db", format!("Could not open the local database: {e}"));
                    return Err(std::io::Error::other(e).into());
                }
            };
            let settings = Settings::load(&data_dir);
            logging::info(
                "settings",
                format!(
                    "Settings loaded (theme={}, onboarding_complete={}, ai_provider={}, stt_provider={}, tts_provider={})",
                    settings.general.theme,
                    settings.general.onboarding_complete,
                    settings.ai.provider,
                    settings.voice.stt_provider,
                    settings.voice.tts_provider
                ),
            );
            let http = ollama::build_http_client();

            app.manage(AppState::new(db, settings.clone(), data_dir.clone(), http));

            // Start approved plugins and enabled MCP servers in the background.
            // Nothing is polled: connections are refreshed from the Plugins page.
            {
                let handle = app.handle().clone();
                tauri::async_runtime::spawn(async move {
                    let state = handle.state::<AppState>();
                    let settings = state.settings();
                    state.plugins.sync(&settings, false).await;
                });
            }

            // One Windows low-level keyboard hook handles every shortcut,
            // including hold-to-talk and the Ctrl+Win toggle. A failure never
            // stops startup: the shortcut status UI reports it.
            let hook_ok = shortcuts::install(app.handle().clone(), &settings.shortcuts);
            if !hook_ok {
                logging::warn(
                    "shortcut",
                    "Global keyboard hook is not active; shortcuts are unavailable",
                );
            }

            // Island window, tray icon, Windows startup entry and first view.
            // If there is no overlay window (for example a test harness), fall
            // back to showing the main window.
            if let Err(err) = overlay::init(app.handle(), &settings) {
                logging::error("app", format!("Overlay setup issue: {err}"));
                if let Some(main) = app.get_webview_window("main") {
                    let _ = main.show();
                }
            }
            // Mobile Access: forward agent events to paired phones and start
            // the private listener when it is enabled in settings.
            mobile::init(app.handle());
            logging::info("app", "Startup complete");
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                let app = window.app_handle();
                if window.label() == "overlay" {
                    // The island is never closed by Alt+F4 or a stray close.
                    api.prevent_close();
                    return;
                }
                if window.label() == "main" {
                    let complete = app
                        .state::<AppState>()
                        .settings()
                        .general
                        .onboarding_complete;
                    if complete {
                        // Sollstice keeps running in the background (island + tray).
                        api.prevent_close();
                        let _ = window.hide();
                        logging::info("app", "Main window hidden; Sollstice keeps running");
                    } else {
                        // Onboarding is not finished, so there is nothing to
                        // keep running in the background: quit cleanly.
                        api.prevent_close();
                        logging::info("app", "Main window closed before onboarding finished; quitting");
                        app.state::<AppState>().shutdown_blocking();
                        app.exit(0);
                    }
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_settings,
            commands::get_app_info,
            commands::update_settings,
            commands::get_ollama_status,
            commands::get_model_info,
            commands::pull_model,
            commands::delete_model,
            commands::create_conversation,
            commands::list_conversations,
            commands::get_messages,
            commands::delete_conversation,
            commands::delete_all_conversations,
            commands::rename_conversation,
            commands::search_conversations,
            commands::send_chat,
            commands::cancel_chat,
            commands::resolve_approval,
            commands::capture_screen,
            commands::analyze_screen,
            commands::observe_screen,
            commands::forget_observation,
            commands::ui_action,
            commands::list_actions,
            commands::list_memories,
            commands::add_memory,
            commands::update_memory,
            commands::delete_memory,
            commands::get_stats,
            commands::export_data,
            commands::export_data_file,
            commands::clear_all_data,
            commands::get_voice_status,
            commands::list_audio_inputs,
            commands::list_audio_outputs,
            commands::synthesize_speech,
            commands::transcribe_audio,
            commands::transcribe_whisper,
            commands::get_stt_engine_status,
            commands::install_stt_engine,
            commands::set_gemini_api_key,
            commands::get_gemini_key_status,
            commands::clear_gemini_api_key,
            commands::set_openai_api_key,
            commands::get_openai_key_status,
            commands::clear_openai_api_key,
            commands::gemini_speak,
            commands::tts_stop,
            commands::record_tts_error,
            commands::record_tts_success,
            commands::get_shortcut_status,
            commands::test_shortcut,
            commands::set_shortcuts_suspended,
            commands::list_island_monitors,
            commands::overlay_set_view,
            commands::overlay_foreground_fullscreen,
            commands::overlay_apply,
            commands::show_main_window,
            commands::hide_main_window,
            commands::quit_app,
            commands::get_desktop_context,
            commands::run_diagnostics,
            commands::get_diagnostic_logs,
            commands::log_frontend_event,
            commands::get_log_info,
            commands::open_log_folder,
            commands::set_ai_api_key,
            commands::get_ai_key_status,
            commands::clear_ai_api_key,
            commands::get_plugins_status,
            commands::refresh_plugins,
            commands::install_plugin,
            commands::install_example_plugin,
            commands::uninstall_plugin,
            commands::set_plugin_enabled,
            commands::set_plugin_permissions,
            commands::set_plugin_settings,
            commands::set_plugin_tool_enabled,
            commands::run_plugin_command,
            commands::add_mcp_server,
            commands::add_example_mcp_server,
            commands::remove_mcp_server,
            commands::set_mcp_enabled,
            commands::update_mcp_server,
            commands::set_mcp_auth,
            commands::clear_mcp_auth,
            commands::set_mcp_tool_enabled,
            mobile::mobile_status,
            mobile::mobile_pairing_begin,
            mobile::mobile_pairing_cancel,
            mobile::mobile_device_revoke,
            mobile::mobile_disconnect_all,
        ])
        .build(tauri::generate_context!());
    let app = match app {
        Ok(app) => app,
        Err(e) => {
            logging::write(
                "error",
                "app",
                "Sollstice could not start the window shell",
                Some(&e.to_string()),
            );
            eprintln!("[sollstice] could not build the app: {e}");
            std::process::exit(1);
        }
    };
    app.run(|app_handle, event| {
        if let tauri::RunEvent::Exit = event {
            app_handle.state::<AppState>().mobile.stop_blocking();
            logging::info("app", "Sollstice exited");
        }
    });
}
