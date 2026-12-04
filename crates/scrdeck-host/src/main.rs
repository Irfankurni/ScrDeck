use clap::Parser;
use scrdeck_host::{Cli, HostServer, HostSettings};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::RwLock;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // WebKitGTK on Linux Wayland/X11 bug workaround: disable DMABUF renderer to prevent mouse clicks from freezing
    #[cfg(target_os = "linux")]
    {
        if std::env::var("WEBKIT_DISABLE_DMABUF_RENDERER").is_err() {
            std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
        }
    }

    // Initialize tracing
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,scrdeck_host=debug,scrdeck_core=debug".into()),
        )
        .with(tracing_subscriber::fmt::layer().with_target(false))
        .init();

    let args = Cli::parse();

    println!("=====================================================");
    println!("  ScrDeck Desktop Host v{}", env!("CARGO_PKG_VERSION"));
    println!("  Mode: {}", if args.headless { "Headless CLI" } else { "GUI Desktop" });
    println!("=====================================================");

    let host_name = args.name.unwrap_or_else(|| {
        let hostname = match std::env::var("HOSTNAME") {
            Ok(h) => h,
            Err(_) => match std::env::var("USER") {
                Ok(u) => format!("{u}-pc"),
                Err(_) => "desktop-host".to_string(),
            },
        };
        format!("ScrDeck-{hostname}")
    });

    #[allow(unused_variables)]
    let settings = Arc::new(RwLock::new(HostSettings::default()));
    let telemetry = Arc::new(RwLock::new(scrdeck_host::TelemetryMetrics::default()));
    let tracker = Arc::new(scrdeck_host::TelemetryTracker::new(Arc::clone(&telemetry)));
    #[allow(unused_variables)]
    let active_pin: Arc<RwLock<Option<String>>> = Arc::new(RwLock::new(None));
    #[allow(unused_variables)]
    let cert_fingerprint: Arc<RwLock<Option<String>>> = Arc::new(RwLock::new(None));

    #[cfg(feature = "gui")]
    if !args.headless {
        let app_state = scrdeck_host::app::AppState {
            settings: Arc::clone(&settings),
            port: args.port,
            host_name: host_name.clone(),
            telemetry: Arc::clone(&telemetry),
            active_pin: Arc::clone(&active_pin),
            cert_fingerprint: Arc::clone(&cert_fingerprint),
        };

        // Spawn background QUIC and mDNS host server in async tokio runtime
        let port = args.port;
        let s_name = host_name.clone();
        let clip_poll = Duration::from_millis(args.clipboard_poll_ms);
        let s_tracker = Arc::clone(&tracker);
        let s_settings = Arc::clone(&settings);
        let s_pin = Arc::clone(&active_pin);
        let s_fp = Arc::clone(&cert_fingerprint);
        std::thread::spawn(move || {
            let rt = tokio::runtime::Runtime::new().expect("Failed to create tokio runtime");
            rt.block_on(async move {
                let server = HostServer::with_auth(
                    port,
                    s_name,
                    clip_poll,
                    s_tracker,
                    s_settings,
                    s_pin,
                    s_fp,
                );
                if let Err(e) = server.run().await {
                    tracing::error!("Host server error: {e}");
                }
            });
        });

        // Run Tauri v2 event loop on main thread
        scrdeck_host::app::run_tauri_app(app_state);
        return Ok(());
    }

    // Headless CLI execution mode
    let rt = tokio::runtime::Runtime::new()?;
    rt.block_on(async move {
        let server = HostServer::with_settings_and_tracker(
            args.port,
            host_name,
            Duration::from_millis(args.clipboard_poll_ms),
            tracker,
            settings,
        );
        server.run().await
    })?;

    Ok(())
}
