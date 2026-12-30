use tracing_subscriber::EnvFilter;

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let cfg = vocalize::config::AppConfig::default();
    tracing::info!(
        "Vocalize initialized (shortcut: {})",
        cfg.shortcut.display_label()
    );
}
