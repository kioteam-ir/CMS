use cms_server::{ServerConfig, build_router_from_config, registered_modules};
use tokio::net::TcpListener;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("info,cms_server=debug")),
        )
        .init();

    let config = match ServerConfig::from_env() {
        Ok(cfg) => cfg,
        Err(err) => {
            tracing::error!(error = %err, "failed to load server configuration");
            std::process::exit(1);
        }
    };

    for module in registered_modules() {
        tracing::info!(
            module = module.name,
            version = module.version,
            description = module.description,
            "registered CMS module"
        );
    }

    tracing::info!(
        engine = ?config.database.engine,
        schema = ?config.database.namespace.schema,
        table_prefix = %config.database.namespace.table_prefix,
        migrations_table = %config.database.namespace.migrations_table,
        "configured host database isolation namespace"
    );

    let app = match build_router_from_config(&config) {
        Ok(router) => router,
        Err(err) => {
            tracing::error!(error = %err, "failed to initialize CMS application");
            std::process::exit(1);
        }
    };

    let listener = match TcpListener::bind(config.bind_addr).await {
        Ok(listener) => listener,
        Err(err) => {
            tracing::error!(addr = %config.bind_addr, error = %err, "failed to bind TCP listener");
            std::process::exit(1);
        }
    };

    if config.auth.is_debug_bypass() {
        tracing::warn!(
            "CMS_DEBUG_SKIP_AUTH is ENABLED — cookie and JWT checks are bypassed! Never enable this in production."
        );
    }

    tracing::info!(
        addr = %config.bind_addr,
        base_origin = ?config.base_url.origin(),
        front_prefix = %config.base_url.front_prefix(),
        admin_prefix = %config.base_url.admin_prefix(),
        docs_enabled = config.docs_enabled,
        swagger_ui = %if config.docs_enabled { config.base_url.docs_path() } else { "disabled".to_owned() },
        "CMS backend server listening"
    );

    if let Err(err) = axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await
    {
        tracing::error!(error = %err, "server exited with error");
        std::process::exit(1);
    }
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };

    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut sigterm) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            sigterm.recv().await;
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        () = ctrl_c => tracing::info!("received Ctrl+C, shutting down gracefully"),
        () = terminate => tracing::info!("received SIGTERM, shutting down gracefully"),
    }
}
