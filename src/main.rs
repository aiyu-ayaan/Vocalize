use anyhow::Result;
use tracing_subscriber::EnvFilter;
use vocalize::config::{AppConfig, AppPaths};
use vocalize::ui::VocalizeApp;

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let paths = AppPaths::resolve()?;
    paths.ensure_dirs()?;

    let config_path = paths.config_file();
    let config = match AppConfig::load_from(&config_path) {
        Ok(cfg) => cfg,
        Err(err) => {
            tracing::warn!(
                path = %config_path.display(),
                error = %err,
                "failed to load config; using defaults"
            );
            AppConfig::default()
        }
    };

    tracing::info!(
        model = %config.active_model_id,
        shortcut = %config.shortcut.display_label(),
        "launching Vocalize desktop app"
    );

    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Vocalize")
            .with_inner_size([1080.0, 740.0])
            .with_min_inner_size([780.0, 560.0]),
        ..Default::default()
    };

    eframe::run_native(
        "Vocalize",
        native_options,
        Box::new(move |cc| Ok(Box::new(VocalizeApp::new(cc, paths, config)))),
    )
    .map_err(|err| anyhow::anyhow!("eframe error: {err}"))?;

    Ok(())
}
