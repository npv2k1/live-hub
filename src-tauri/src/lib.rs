mod audio;
mod commands;
mod config;
mod credentials;
mod error;
mod events;
mod live;
mod notes;
mod output_policy;
mod overlay;
mod playback;
mod providers;
mod recording;
mod request_log;
mod session;

use std::sync::Arc;
use tauri::{Manager, Wry};
use tauri_specta::{collect_commands, collect_events, Builder};

fn bindings() -> Builder<Wry> {
    use commands::{credentials::*, logs::*, notes::*, session::*, settings::*};
    Builder::new()
        .commands(collect_commands![
            start_session,
            stop_session,
            get_status,
            set_session_gain,
            reconnect_session,
            get_settings,
            set_settings,
            list_output_devices,
            list_capturable_apps,
            has_capture_permission,
            open_capture_settings,
            credential_status,
            save_credential,
            remove_credential,
            list_notes,
            read_note,
            delete_note,
            open_recording,
            provider_catalog,
            get_request_logs,
            clear_request_logs,
            export_request_logs
        ])
        .events(collect_events![
            events::SessionStatus,
            events::Caption,
            events::SessionError,
            events::AudioMetrics,
            notes::NoteRef,
            request_log::RequestLogEntry
        ])
}

#[cfg(feature = "export-bindings")]
pub fn export() -> Result<(), Box<dyn std::error::Error>> {
    let dest = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/bindings.ts");
    bindings().export(specta_typescript::Typescript::default(), dest)?;
    Ok(())
}

pub fn run() {
    let _ = tracing_subscriber::fmt().with_target(false).try_init();
    let ipc = bindings();
    if let Err(e) = tauri::Builder::default()
        .plugin(tauri_plugin_store::Builder::new().build())
        .manage(session::Sessions::default())
        .manage(Arc::new(request_log::RequestLogs::default()))
        .invoke_handler(ipc.invoke_handler())
        .setup(move |app| {
            ipc.mount_events(app);
            crate::overlay::initialize(app.handle());
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == "main" && matches!(event, tauri::WindowEvent::Destroyed) {
                crate::overlay::close(window.app_handle());
            }
        })
        .run(tauri::generate_context!())
    {
        eprintln!("LiveHub failed: {e}");
    }
}
