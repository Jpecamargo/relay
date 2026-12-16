//! dono: WA1
//! Casco do app Windows: bandeja com o painel `panel`, janela `main` (mesmo front do Mac), instância
//! única, início com o Windows e comandos `agent_*` contra o `AgentBackend` real (`core::AgentCore`).

pub mod backend;
pub mod commands;
pub mod core;
pub mod events;
pub mod logging;
pub mod state;
pub mod tray;

use std::sync::Arc;

use tauri::{Manager, WindowEvent};
use tauri_plugin_autostart::MacosLauncher;

use crate::core::{AgentCore, ResilientBackend, ReverseDeps, real};
use crate::events::TauriEvents;
use crate::state::AgentState;

pub fn run() {
    let _ = logging::init();
    // Antes de qualquer janela: per-monitor v2 para que as coordenadas sejam pixels físicos.
    relay_platform_windows::dpi::set_dpi_awareness();
    tauri::Builder::default()
        // Segunda execução só traz a janela da instância existente à frente.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            tray::show_main_window(app);
        }))
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            None,
        ))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .invoke_handler(tauri::generate_handler![
            commands::status::get_status,
            commands::status::get_service_status,
            commands::status::list_discovered,
            commands::config::get_config,
            commands::config::save_config,
            commands::config::set_clipboard_sync,
            commands::config::set_manual_address,
            commands::controls::send_command,
            commands::controls::set_cursor_lock,
            commands::controls::set_sharing_paused,
            commands::controls::jump_to,
            commands::controls::clipboard_send_now,
            commands::controls::receive_remote_files,
            commands::controls::wake_peer,
            commands::controls::reconnect,
            commands::audio::list_audio_devices,
            commands::audio::set_audio_streams,
            commands::audio::set_audio_devices,
            commands::layout::get_displays,
            commands::layout::get_layout,
            commands::layout::get_layout_book,
            commands::layout::save_layout,
            commands::layout::set_layout_profiles,
            commands::layout::set_layout_host,
            commands::system::check_permissions,
            commands::system::open_permission_settings,
            commands::system::set_launch_at_login,
            commands::system::open_window,
            commands::system::quit_app,
            commands::system::set_update_available,
            commands::system::get_keep_active,
            commands::system::set_keep_active,
            commands::system::repair_service,
            commands::pairing::new_pairing_code,
            commands::pairing::pair_with_code,
            commands::pairing::unpair,
        ])
        .setup(|app| {
            let config = relay_core::config::load_or_default(&relay_core::config::config_path())
                .unwrap_or_default();
            let events = Arc::new(TauriEvents(app.handle().clone()));
            let (start_events, start_config) = (events, config.clone());
            // Falha ao subir (porta ocupada, Credential Manager) não derruba o app: bandeja em
            // estado de erro, nova tentativa a cada 5 s e a cada pedido de pareamento.
            let backend = ResilientBackend::new(
                Box::new(move || {
                    AgentCore::start_with_reverse(
                        real::real_deps(),
                        start_config.clone(),
                        start_events.clone(),
                        Some(ReverseDeps::real()),
                    )
                }),
                config,
                Box::new(|| {}),
                true,
            );
            app.manage(AgentState::new(backend));
            tray::setup(app.handle())?;
            Ok(())
        })
        .on_window_event(|window, event| match (window.label(), event) {
            // O painel fecha ao perder o foco.
            ("panel", WindowEvent::Focused(false)) => tray::panel_blurred(window.app_handle()),
            ("panel", WindowEvent::Resized(_)) => tray::panel_resized(window.app_handle()),
            // Fechar uma janela só a esconde: o app continua na bandeja.
            (_, WindowEvent::CloseRequested { api, .. }) => {
                api.prevent_close();
                let _ = window.hide();
            }
            _ => {}
        })
        .run(tauri::generate_context!())
        .expect("erro ao executar o app Tauri");
}

#[cfg(test)]
mod tests {
    /// D48: o que amarra a instalação da 0.2 não muda (o NSIS deriva pasta, chave de desinstalação e
    /// atalho do `productName`); só os textos das janelas mostram "Relay".
    #[test]
    fn conf_keeps_the_install_identity_and_declares_panel_and_main() {
        let conf: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        assert_eq!(conf["productName"], "Relay Agent");
        assert_eq!(conf["identifier"], "com.joaocamargo.relay.agent");
        assert_eq!(conf["bundle"]["externalBin"][0], "binaries/relay-service");
        assert_eq!(conf["build"]["frontendDist"], "../../mac/dist");
        let windows = conf["app"]["windows"].as_array().unwrap();
        let labels: Vec<_> = windows
            .iter()
            .map(|w| w["label"].as_str().unwrap())
            .collect();
        assert_eq!(labels, ["panel", "main"]);
        assert!(windows.iter().all(|w| w["title"] == "Relay"));
        assert_eq!(windows[0]["decorations"], false);
        assert_eq!(windows[0]["skipTaskbar"], true);
    }
}
