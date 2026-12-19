use clap::{Parser, Subcommand};
use std::time::Duration;
use veloce_core::mcp::run_stdio_mcp_server;
use veloce_core::server::start_local_server;
use veloce_core::{AppPaths, CreateTaskRequest, TaskStatus, VeloceEngine};

#[derive(Parser)]
#[command(name = "veloce", version, about = "Veloce headless download manager CLI & MCP server")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Probe a URL to inspect filename, size, and resumability without downloading
    Probe { url: String },
    /// Download a file via HTTP/HTTPS multi-segment work-stealing engine
    Download {
        url: String,
        #[arg(short = 'd', long)]
        dir: Option<String>,
        #[arg(short = 'n', long)]
        name: Option<String>,
        #[arg(short = 'c', long, default_value_t = 8)]
        connections: u32,
        #[arg(long, default_value_t = 0)]
        limit_kbps: u64,
    },
    /// List stored download tasks
    List,
    /// Run headless Veloce daemon exposing authenticated REST API, SSE, and /mcp HTTP endpoint
    Serve {
        #[arg(short = 'p', long)]
        port: Option<u16>,
    },
    /// Run stdio MCP server for AI agents (stdin/stdout JSON-RPC 2.0)
    Mcp,
}

#[tokio::main]
async fn main() {
    let cli = Cli::parse();
    let is_mcp = matches!(cli.command, Commands::Mcp);

    // Strictly route logs to stderr when running stdio MCP so stdout stays pure JSON-RPC
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new(if is_mcp { "warn" } else { "info" }));
    if is_mcp {
        tracing_subscriber::fmt()
            .with_env_filter(filter)
            .with_writer(std::io::stderr)
            .init();
    } else {
        tracing_subscriber::fmt().with_env_filter(filter).init();
    }

    let paths = match AppPaths::discover() {
        Ok(p) => p,
        Err(e) => {
            eprintln!("Failed to initialize Veloce paths: {e}");
            std::process::exit(1);
        }
    };
    if matches!(cli.command, Commands::List | Commands::Probe { .. }) {
        if let Err(e) = inspect(&paths, &cli.command).await {
            eprintln!("Query failed: {e}");
            std::process::exit(1);
        }
        return;
    }
    let engine = match VeloceEngine::start(paths) {
        Ok(e) => e,
        Err(e) => {
            eprintln!("Failed to start Veloce engine: {e}");
            std::process::exit(1);
        }
    };

    match cli.command {
        Commands::List | Commands::Probe { .. } => return,
        Commands::Download {
            url,
            dir,
            name,
            connections,
            limit_kbps,
        } => {
            let task = match engine.create_task(CreateTaskRequest {
                url,
                filename: name,
                browser_filename_hint: None,
                save_dir: dir,
                max_connections: Some(connections),
                speed_limit_bps: Some(limit_kbps * 1024),
                headers: None,
                referer: None,
                auto_categorize: None,
                start_immediately: Some(true),
                protocol: None,
                media_options: None,
                bt_options: None,
            }) {
                Ok(t) => t,
                Err(e) => {
                    eprintln!("Create task failed: {e}");
                    std::process::exit(1);
                }
            };

            println!("Started task {} -> {}", task.id, task.filename);
            loop {
                tokio::time::sleep(Duration::from_millis(300)).await;
                let Ok(view) = engine.get_task_view(&task.id) else {
                    break;
                };
                match view.record.status {
                    TaskStatus::Completed => {
                        println!(
                            "\nCompleted: {}/{} ({} bytes, sha256: {})",
                            view.record.save_dir,
                            view.record.filename,
                            view.record.downloaded_bytes,
                            view.record.checksum_sha256.as_deref().unwrap_or("-")
                        );
                        break;
                    }
                    TaskStatus::Failed => {
                        eprintln!(
                            "\nFailed: {}",
                            view.record
                                .error_message
                                .as_deref()
                                .unwrap_or("Unknown error")
                        );
                        engine.shutdown();
                        std::process::exit(1);
                    }
                    _ => {
                        let pct = view
                            .record
                            .total_bytes
                            .filter(|&t| t > 0)
                            .map(|t| (view.record.downloaded_bytes as f64 / t as f64) * 100.0)
                            .unwrap_or(0.0);
                        print!(
                            "\r{:.1}%  {:.2} MB/s  conns={}    ",
                            pct,
                            view.speed_bps as f64 / 1_048_576.0,
                            view.active_connections
                        );
                    }
                }
            }
        }
        Commands::Serve { port } => {
            if let Some(p) = port {
                let mut prefs = engine.preferences();
                prefs.api.port = p;
                if let Err(e) = engine.update_preferences(prefs) {
                    eprintln!("Failed to set port: {e}");
                    std::process::exit(1);
                }
            }
            let server = match start_local_server(std::sync::Arc::clone(&engine), None).await {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("Failed to start API server: {e}");
                    std::process::exit(1);
                }
            };
            let token = engine.preferences().api.token;
            let bound = server.bound_port();
            println!("Veloce headless daemon listening on http://127.0.0.1:{bound}");
            println!("  Health : http://127.0.0.1:{bound}/api/v1/health");
            println!("  REST   : http://127.0.0.1:{bound}/api/v1/tasks");
            println!("  SSE    : http://127.0.0.1:{bound}/api/v1/events");
            println!("  MCP    : http://127.0.0.1:{bound}/mcp");
            println!("  Token  : {token}");
            println!("Press Ctrl+C to stop.");
            let _ = tokio::signal::ctrl_c().await;
            server.shutdown();
        }
        Commands::Mcp => {
            if let Err(e) = run_stdio_mcp_server(std::sync::Arc::clone(&engine)).await {
                eprintln!("MCP server error: {e}");
                engine.shutdown();
                std::process::exit(1);
            }
        }
    }

    engine.shutdown();
}

async fn inspect(paths: &AppPaths, command: &Commands) -> veloce_core::VeloceResult<()> {
    use veloce_core::db::Database;
    use veloce_core::engine::http::probe::{build_headers, probe_url};
    use veloce_core::network::proxy::{build_http_client, ProxyScope};
    let db = paths.db_path.try_exists()?.then(|| Database::open_read_only(&paths.db_path)).transpose()?;
    if let Commands::Probe { url } = command {
        let (prefs, rules) = match db {
            Some(db) => (db.load_preferences()?, db.list_category_rules()?),
            None => (veloce_core::config::default_preferences(), Vec::new()),
        };
        let client = build_http_client(&prefs.proxy, ProxyScope::Download)?;
        let headers = build_headers(&Default::default(), None, &prefs.user_agent);
        let info = probe_url(&client, url, &headers, std::path::Path::new(&prefs.default_download_dir),
            &rules, prefs.auto_categorize).await?;
        println!("{}", serde_json::to_string_pretty(&info)?);
    } else if let Some(db) = db {
        for t in db.list_tasks()? {
            println!("{}  [{:?}]  {}  ({} / {:?} bytes)",
                t.id, t.status, t.filename, t.downloaded_bytes, t.total_bytes);
        }
    }
    Ok(())
}
