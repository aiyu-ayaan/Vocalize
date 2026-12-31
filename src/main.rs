use crossbeam_channel::RecvTimeoutError;
use tracing_subscriber::EnvFilter;
use vocalize::config::{AppConfig, AppPaths};
use vocalize::controller::BackgroundController;
use vocalize::ui::VocalizeApp;

fn main() -> eframe::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("info,ort=warn,transcribe_rs=warn")),
        )
        .init();

    let paths = AppPaths::resolve().expect("failed to resolve XDG project directories");
    if let Err(err) = paths.ensure_dirs() {
        tracing::warn!("could not ensure application directories: {err:#}");
    }

    let config = match AppConfig::load_from(&paths.config_file()) {
        Ok(cfg) => cfg,
        Err(err) => {
            tracing::warn!("failed to load config, using defaults: {err:#}");
            AppConfig::default()
        }
    };

    let background_only = std::env::args().any(|a| a == "--background" || a == "--daemon");
    if background_only {
        tracing::info!(
            "Vocalize running in headless background mode (shortcut: {}, model: {})",
            config.shortcut.display_label(),
            config.active_model_id
        );
        let config_file = paths.config_file();
        let modified = || std::fs::metadata(&config_file).and_then(|m| m.modified()).ok();
        let mut seen = modified();
        let controller = BackgroundController::start(paths, config);
        if let Some(warn) = &controller.hotkey_warning {
            tracing::warn!("Global hotkey warning: {warn}");
        }
        // Block forever receiving events so the process stays alive for global voice typing
        // The window only writes the config file, so reload it here when it changes.
        loop {
            match controller.event_rx.recv_timeout(std::time::Duration::from_secs(1)) {
                Ok(ev) => tracing::debug!("controller event: {ev:?}"),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            let now = modified();
            if now != seen {
                seen = now;
                match AppConfig::load_from(&config_file) {
                    Ok(cfg) => controller.update_config(cfg),
                    Err(err) => tracing::warn!("failed to reload config: {err:#}"),
                }
            }
        }
        return Ok(());
    }

    tracing::info!(
        "Starting Vocalize (shortcut: {}, model: {}, theme: {:?})",
        config.shortcut.display_label(),
        config.active_model_id,
        config.theme
    );

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Vocalize")
        .with_app_id("vocalize")
        .with_decorations(false) // the app draws its own title bar
        .with_inner_size([1040.0, 720.0])
        .with_min_inner_size([800.0, 560.0]);

    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!(
        "../assets/icons/vocalize-icon-128.png"
    )) {
        viewport = viewport.with_icon(std::sync::Arc::new(icon));
    }

    let native_options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "Vocalize",
        native_options,
        Box::new(move |cc| Ok(Box::new(VocalizeApp::new(cc, paths, config)))),
    )
}
