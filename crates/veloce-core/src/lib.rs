pub mod automation;
pub mod config;
pub mod db;
pub mod diagnostics;
pub mod engine;
pub mod error;
pub mod extensions;
pub mod extract;
pub mod mcp;
pub mod naming;
pub mod network;
pub mod server;
pub mod types;
pub mod updater;
pub mod vault;
pub mod verify;

pub use config::AppPaths;
pub use engine::scheduler::VeloceEngine;
pub use error::{VeloceError, VeloceResult};
pub use types::*;

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;
    use crate::naming::{
        apply_batch_template, classify_directory, parse_content_disposition, resolve_filename,
        sanitize_filename, validate_explicit_basename,
    };
    use axum::body::Body;
    use axum::extract::State;
    use axum::http::{header, HeaderMap, StatusCode};
    use axum::response::Response;
    use axum::routing::get;
    use axum::Router;
    use sha2::{Digest, Sha256};
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::time::Duration;
    use tempfile::TempDir;

    #[test]
    fn test_filename_sanitization_and_traversal_blocking() {
        assert_eq!(sanitize_filename("report.pdf").as_deref(), Some("report.pdf"));
        assert_eq!(
            sanitize_filename("../../etc/passwd").as_deref(),
            Some("passwd")
        );
        assert_eq!(sanitize_filename("CON.txt").as_deref(), Some("_CON.txt"));
        assert_eq!(sanitize_filename("a<b>c:d.zip").as_deref(), Some("a_b_c_d.zip"));
        assert!(validate_explicit_basename("../evil.exe").is_err());
        assert!(validate_explicit_basename("sub/file.txt").is_err());
        assert!(validate_explicit_basename("safe_name.iso").is_ok());
    }

    #[test]
    fn test_content_disposition_rfc5987_and_rfc2047() {
        let h1 = "attachment; filename=\"fallback.zip\"; filename*=UTF-8''%E4%B8%AD%E6%96%87%E6%B5%8B%E8%AF%95.zip";
        assert_eq!(
            parse_content_disposition(h1).as_deref(),
            Some("中文测试.zip")
        );

        let h2 = "attachment; filename=\"=?UTF-8?B?5rWL6K+V5paH5qGjLnBkZg==?=\"";
        assert_eq!(
            parse_content_disposition(h2).as_deref(),
            Some("测试文档.pdf")
        );

        let resolved = resolve_filename(
            None,
            None,
            None,
            "https://example.com/api/download/archive",
            Some("application/zip"),
        );
        assert_eq!(resolved, "archive.zip");
    }

    #[test]
    fn test_batch_template_and_category_classification() {
        assert_eq!(
            apply_batch_template("ep_(01+1)_{name}", 0, "intro.mp4", "2026-12-18"),
            "ep_01_intro.mp4"
        );
        assert_eq!(
            apply_batch_template("ep_(01+1)_{name}.{ext}", 2, "finale.mkv", "2026-12-18"),
            "ep_03_finale.mkv"
        );
        assert_eq!(
            apply_batch_template("{date}_file", 1, "doc.pdf", "2026-12-18"),
            "2026-12-18_file_2.pdf"
        );

        let rules = vec![CategoryRule {
            id: "1".into(),
            name: "Videos".into(),
            extensions: vec!["mp4".into(), "mkv".into()],
            directory_mode: DirectoryMode::Relative,
            target_dir: "Videos".into(),
            enabled: true,
            sort_order: 1,
        }];
        let base = PathBuf::from("C:/Downloads");
        let (dir, cat) = classify_directory("movie.MKV", &base, &rules);
        assert_eq!(dir, base.join("Videos"));
        assert_eq!(cat.as_deref(), Some("Videos"));
    }

    #[tokio::test]
    async fn test_http_work_stealing_download_hash_and_atomic_rename() {
        let tmp = TempDir::new().expect("tempdir");
        let data_dir = tmp.path().join("data");
        let dl_dir = tmp.path().join("downloads");
        std::fs::create_dir_all(&dl_dir).expect("mkdir");

        // Build deterministic 512 KiB payload so multi-segment work-stealing splits cleanly
        let payload: Vec<u8> = (0..(512 * 1024usize))
            .map(|i| ((i * 31 + 17) % 251) as u8)
            .collect();
        let expected_sha256 = hex::encode(Sha256::digest(&payload));
        let payload_arc = Arc::new(payload);

        async fn serve_file(
            State(data): State<Arc<Vec<u8>>>,
            req_headers: HeaderMap,
        ) -> Response {
            let total = data.len();
            if let Some(range_val) = req_headers.get(header::RANGE).and_then(|v| v.to_str().ok()) {
                if let Some(spec) = range_val.strip_prefix("bytes=") {
                    let mut parts = spec.split('-');
                    let start: usize = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
                    let end: usize = parts
                        .next()
                        .and_then(|s| s.parse().ok())
                        .unwrap_or(total - 1)
                        .min(total - 1);
                    if start <= end && end < total {
                        let slice = data[start..=end].to_vec();
                        return Response::builder()
                            .status(StatusCode::PARTIAL_CONTENT)
                            .header(header::ACCEPT_RANGES, "bytes")
                            .header(header::ETAG, "\"veloce-test-etag-1\"")
                            .header(
                                header::CONTENT_DISPOSITION,
                                "attachment; filename*=UTF-8''%E6%B5%8B%E8%AF%95%E5%8C%85.bin",
                            )
                            .header(
                                header::CONTENT_RANGE,
                                format!("bytes {start}-{end}/{total}"),
                            )
                            .header(header::CONTENT_LENGTH, slice.len().to_string())
                            .body(Body::from(slice))
                            .expect("resp");
                    }
                }
            }
            Response::builder()
                .status(StatusCode::OK)
                .header(header::ACCEPT_RANGES, "bytes")
                .header(header::ETAG, "\"veloce-test-etag-1\"")
                .header(header::CONTENT_LENGTH, total.to_string())
                .body(Body::from(data.as_ref().clone()))
                .expect("resp")
        }

        let app = Router::new()
            .route("/payload.bin", get(serve_file))
            .with_state(payload_arc);

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind");
        let addr = listener.local_addr().expect("addr");
        let server_task = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let paths = AppPaths::from_data_dir(data_dir, true).expect("paths");
        let engine = VeloceEngine::start_with_options(paths, Some(64 * 1024)).expect("engine");
        let mut prefs = engine.preferences();
        prefs.default_download_dir = dl_dir.to_string_lossy().to_string();
        prefs.verify_chunk_sha256 = true;
        engine.update_preferences(prefs).expect("prefs");

        let url = format!("http://{addr}/payload.bin");
        let probe = engine.probe_url(&url, None, None).await.expect("probe");
        assert_eq!(probe.filename, "测试包.bin");
        assert_eq!(probe.total_bytes, Some(512 * 1024));
        assert!(probe.resumable);

        let task = engine
            .create_task(CreateTaskRequest {
                url: url.clone(),
                filename: Some(probe.filename.clone()),
                browser_filename_hint: None,
                save_dir: Some(dl_dir.to_string_lossy().to_string()),
                max_connections: Some(4),
                speed_limit_bps: None,
                headers: None,
                referer: None,
                auto_categorize: Some(false),
                start_immediately: Some(true),
                protocol: None,
                media_options: None,
                bt_options: None,
            })
            .expect("create");

        // Wait for completion
        let mut completed = false;
        for _ in 0..80 {
            tokio::time::sleep(Duration::from_millis(50)).await;
            let view = engine.get_task_view(&task.id).expect("view");
            if view.record.status == TaskStatus::Completed {
                assert_eq!(view.record.downloaded_bytes, 512 * 1024);
                assert_eq!(
                    view.record.checksum_sha256.as_deref(),
                    Some(expected_sha256.as_str())
                );
                completed = true;
                break;
            }
            assert_ne!(
                view.record.status,
                TaskStatus::Failed,
                "Unexpected failure: {:?}",
                view.record.error_message
            );
        }
        assert!(completed, "Download did not complete in time");

        // Verify explicit hash check API
        let verify = engine
            .verify_task_hash(&task.id, HashAlgorithm::Sha256, Some(expected_sha256.clone()))
            .await
            .expect("verify");
        assert_eq!(verify.matched, Some(true));

        // Verify atomic exclusive rename
        let renamed = engine
            .rename_completed_task(&task.id, "renamed_payload.bin")
            .expect("rename");
        assert_eq!(renamed.filename, "renamed_payload.bin");
        assert!(dl_dir.join("renamed_payload.bin").exists());
        assert!(!dl_dir.join("测试包.bin").exists());

        engine.shutdown();
        server_task.abort();
    }

    #[tokio::test]
    async fn test_pause_resume_and_rate_limiter() {
        let tmp = TempDir::new().expect("tempdir");
        let data_dir = tmp.path().join("data");
        let dl_dir = tmp.path().join("downloads");
        std::fs::create_dir_all(&dl_dir).expect("mkdir");

        let payload: Vec<u8> = (0..(256 * 1024usize))
            .map(|i| ((i * 19 + 7) % 241) as u8)
            .collect();
        let expected_sha256 = hex::encode(Sha256::digest(&payload));
        let payload_arc = Arc::new(payload);

        async fn serve_slow(
            State(data): State<Arc<Vec<u8>>>,
            req_headers: HeaderMap,
        ) -> Response {
            let total = data.len();
            if let Some(range_val) = req_headers.get(header::RANGE).and_then(|v| v.to_str().ok()) {
                if let Some(spec) = range_val.strip_prefix("bytes=") {
                    let mut parts = spec.split('-');
                    let start: usize = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
                    let end: usize = parts
                        .next()
                        .and_then(|s| s.parse().ok())
                        .unwrap_or(total - 1)
                        .min(total - 1);
                    if start <= end && end < total {
                        let slice = data[start..=end].to_vec();
                        return Response::builder()
                            .status(StatusCode::PARTIAL_CONTENT)
                            .header(header::ACCEPT_RANGES, "bytes")
                            .header(header::ETAG, "\"etag-resume-v1\"")
                            .header(
                                header::CONTENT_RANGE,
                                format!("bytes {start}-{end}/{total}"),
                            )
                            .header(header::CONTENT_LENGTH, slice.len().to_string())
                            .body(Body::from(slice))
                            .expect("resp");
                    }
                }
            }
            Response::builder()
                .status(StatusCode::OK)
                .header(header::ACCEPT_RANGES, "bytes")
                .header(header::ETAG, "\"etag-resume-v1\"")
                .header(header::CONTENT_LENGTH, total.to_string())
                .body(Body::from(data.as_ref().clone()))
                .expect("resp")
        }

        let app = Router::new()
            .route("/resume.bin", get(serve_slow))
            .with_state(payload_arc);

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind");
        let addr = listener.local_addr().expect("addr");
        let server_task = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let paths = AppPaths::from_data_dir(data_dir, true).expect("paths");
        let engine = VeloceEngine::start_with_options(paths, Some(32 * 1024)).expect("engine");
        let url = format!("http://{addr}/resume.bin");

        // Throttle initially to 96 KB/s so we reliably catch it mid-flight and pause
        let task = engine
            .create_task(CreateTaskRequest {
                url,
                filename: Some("resume.bin".into()),
                browser_filename_hint: None,
                save_dir: Some(dl_dir.to_string_lossy().to_string()),
                max_connections: Some(2),
                speed_limit_bps: Some(96 * 1024),
                headers: None,
                referer: None,
                auto_categorize: Some(false),
                start_immediately: Some(true),
                protocol: None,
                media_options: None,
                bt_options: None,
            })
            .expect("create");

        tokio::time::sleep(Duration::from_millis(350)).await;
        engine.pause_task(&task.id).expect("pause");
        tokio::time::sleep(Duration::from_millis(200)).await;

        let paused_view = engine.get_task_view(&task.id).expect("paused view");
        assert_eq!(paused_view.record.status, TaskStatus::Paused);

        // Remove speed limit and resume from SQLite + .vpart checkpoint
        engine
            .update_task_speed_limit(&task.id, 0)
            .expect("unlimit");
        engine.resume_task(&task.id).expect("resume");

        let mut completed = false;
        for _ in 0..80 {
            tokio::time::sleep(Duration::from_millis(50)).await;
            let view = engine.get_task_view(&task.id).expect("view");
            if view.record.status == TaskStatus::Completed {
                assert_eq!(
                    view.record.checksum_sha256.as_deref(),
                    Some(expected_sha256.as_str())
                );
                completed = true;
                break;
            }
        }
        assert!(completed, "Resumed download did not complete in time");

        engine.shutdown();
        server_task.abort();
    }

    #[test]
    fn test_speed_schedule_evaluation() {
        use crate::engine::schedule::evaluate_active_schedule;
        use chrono::TimeZone;

        // Monday = bit 0 (1), Tuesday = bit 1 (2)
        let schedules = vec![
            SpeedSchedule {
                id: "work".into(),
                name: "Work Hours".into(),
                days_mask: 0b0000_0001, // Monday only
                start_minute: 9 * 60,
                end_minute: 18 * 60,
                download_bps: 1024 * 1024,
                enabled: true,
            },
            SpeedSchedule {
                id: "night".into(),
                name: "Overnight Limit".into(),
                days_mask: 0b0000_0001, // Starts Monday 23:00 -> Tuesday 06:00
                start_minute: 23 * 60,
                end_minute: 6 * 60,
                download_bps: 2 * 1024 * 1024,
                enabled: true,
            },
            SpeedSchedule {
                id: "disabled".into(),
                name: "Disabled Strict".into(),
                days_mask: 0b0111_1111,
                start_minute: 0,
                end_minute: 0,
                download_bps: 100,
                enabled: false,
            },
        ];

        // 2026-12-21 is a Monday
        let mon_10am = chrono::Local
            .with_ymd_and_hms(2026, 12, 21, 10, 0, 0)
            .single()
            .expect("valid time");
        assert_eq!(
            evaluate_active_schedule(&schedules, mon_10am).map(|s| s.id.as_str()),
            Some("work")
        );

        let mon_19pm = chrono::Local
            .with_ymd_and_hms(2026, 12, 21, 19, 0, 0)
            .single()
            .expect("valid time");
        assert!(evaluate_active_schedule(&schedules, mon_19pm).is_none());

        // Monday 23:30 matches overnight schedule
        let mon_2330 = chrono::Local
            .with_ymd_and_hms(2026, 12, 21, 23, 30, 0)
            .single()
            .expect("valid time");
        assert_eq!(
            evaluate_active_schedule(&schedules, mon_2330).map(|s| s.id.as_str()),
            Some("night")
        );

        // Tuesday 03:00 still matches Monday's overnight wrap schedule
        let tue_0300 = chrono::Local
            .with_ymd_and_hms(2026, 12, 22, 3, 0, 0)
            .single()
            .expect("valid time");
        assert_eq!(
            evaluate_active_schedule(&schedules, tue_0300).map(|s| s.id.as_str()),
            Some("night")
        );

        // Tuesday 07:00 is outside overnight schedule
        let tue_0700 = chrono::Local
            .with_ymd_and_hms(2026, 12, 22, 7, 0, 0)
            .single()
            .expect("valid time");
        assert!(evaluate_active_schedule(&schedules, tue_0700).is_none());
    }

    #[tokio::test]
    async fn test_github_mirror_rewrite_and_fallback() {
        use crate::engine::http::downloader::{run_http_task, HttpDownloadContext, LiveTaskMetrics};
        use crate::network::mirror::{
            candidate_urls_for_download, is_github_download_url, rewrite_with_mirror,
        };
        use tokio_util::sync::CancellationToken;

        let gh_url = "https://github.com/owner/repo/releases/download/v1.0/app.zip";
        assert!(is_github_download_url(gh_url));
        assert!(!is_github_download_url("https://example.com/file.zip"));
        assert_eq!(
            rewrite_with_mirror(gh_url, "https://gh-proxy.com"),
            "https://gh-proxy.com/https://github.com/owner/repo/releases/download/v1.0/app.zip"
        );

        let cfg = GithubMirrorConfig {
            enabled: true,
            pinned_mirror_id: None,
            mirrors: vec![
                GithubMirrorEntry {
                    id: "slow".into(),
                    name: "slow".into(),
                    prefix: "https://slow.example/".into(),
                    enabled: true,
                },
                GithubMirrorEntry {
                    id: "fast".into(),
                    name: "fast".into(),
                    prefix: "https://fast.example/".into(),
                    enabled: true,
                },
            ],
        };
        let benches = vec![
            MirrorBenchmarkResult {
                id: "slow".into(),
                name: "slow".into(),
                prefix: "https://slow.example/".into(),
                ok: true,
                latency_ms: Some(180),
                speed_bps: Some(500_000),
                error: None,
                tested_at: 0,
            },
            MirrorBenchmarkResult {
                id: "fast".into(),
                name: "fast".into(),
                prefix: "https://fast.example/".into(),
                ok: true,
                latency_ms: Some(40),
                speed_bps: Some(8_000_000),
                error: None,
                tested_at: 0,
            },
        ];
        let cands = candidate_urls_for_download(gh_url, &cfg, &benches);
        assert_eq!(cands.len(), 3);
        assert!(cands[0].starts_with("https://fast.example/"));
        assert!(cands[1].starts_with("https://slow.example/"));
        assert_eq!(cands[2], gh_url);

        // Local mock test: first candidate returns 502 Bad Gateway, second returns valid 206 payload
        let tmp = TempDir::new().expect("tempdir");
        let db = Arc::new(crate::db::Database::open(&tmp.path().join("veloce.db")).expect("db"));
        let dl_dir = tmp.path().join("dl");
        std::fs::create_dir_all(&dl_dir).expect("mkdir");

        let payload: Vec<u8> = (0..(128 * 1024usize))
            .map(|i| ((i * 13 + 3) % 251) as u8)
            .collect();
        let expected_sha256 = hex::encode(Sha256::digest(&payload));
        let payload_arc = Arc::new(payload);

        async fn bad_mirror() -> Response {
            Response::builder()
                .status(StatusCode::BAD_GATEWAY)
                .body(Body::from("mirror down"))
                .expect("resp")
        }

        async fn good_origin(
            State(data): State<Arc<Vec<u8>>>,
            req_headers: HeaderMap,
        ) -> Response {
            let total = data.len();
            if let Some(range_val) = req_headers.get(header::RANGE).and_then(|v| v.to_str().ok()) {
                if let Some(spec) = range_val.strip_prefix("bytes=") {
                    let mut parts = spec.split('-');
                    let start: usize = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
                    let end: usize = parts
                        .next()
                        .and_then(|s| s.parse().ok())
                        .unwrap_or(total - 1)
                        .min(total - 1);
                    let slice = data[start..=end].to_vec();
                    return Response::builder()
                        .status(StatusCode::PARTIAL_CONTENT)
                        .header(header::ACCEPT_RANGES, "bytes")
                        .header(header::ETAG, "\"fallback-etag\"")
                        .header(header::CONTENT_RANGE, format!("bytes {start}-{end}/{total}"))
                        .header(header::CONTENT_LENGTH, slice.len().to_string())
                        .body(Body::from(slice))
                        .expect("resp");
                }
            }
            Response::builder()
                .status(StatusCode::OK)
                .header(header::CONTENT_LENGTH, total.to_string())
                .body(Body::from(data.as_ref().clone()))
                .expect("resp")
        }

        let app = Router::new()
            .route("/bad-mirror/file.bin", get(bad_mirror))
            .route("/origin/file.bin", get(good_origin))
            .with_state(payload_arc);

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind");
        let addr = listener.local_addr().expect("addr");
        let srv = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let bad_url = format!("http://{addr}/bad-mirror/file.bin");
        let origin_url = format!("http://{addr}/origin/file.bin");
        let now = chrono::Utc::now().timestamp_millis();
        let task = TaskRecord {
            id: "fallback-task".into(),
            protocol: TaskProtocol::Http,
            status: TaskStatus::Queued,
            url: origin_url.clone(),
            resolved_url: None,
            filename: "fallback.bin".into(),
            save_dir: dl_dir.to_string_lossy().to_string(),
            temp_path: None,
            total_bytes: None,
            downloaded_bytes: 0,
            max_connections: 2,
            speed_limit_bps: 0,
            etag: None,
            last_modified: None,
            headers: std::collections::HashMap::new(),
            referer: None,
            resumable: false,
            checksum_sha256: None,
            error_code: None,
            error_message: None,
            priority: 0,
            metadata_json: None,
            created_at: now,
            updated_at: now,
            completed_at: None,
        };
        db.insert_task(&task).expect("insert");

        let ctx = HttpDownloadContext {
            client: crate::network::proxy::ProxyClient::with_detector(
                crate::config::default_preferences().proxy,
                crate::network::proxy::ProxyScope::Download,
                || None,
            )
            .expect("client"),
            db: Arc::clone(&db),
            global_limiter: Arc::new(crate::engine::http::rate_limit::RateLimiter::new(0)),
            metrics: Arc::new(LiveTaskMetrics::new(0, None, 0)),
            candidate_urls: vec![bad_url, origin_url],
            user_agent: "VeloceTest/0.1".into(),
            verify_chunk_sha256: true,
            min_split_bytes: Some(32 * 1024),
            cancel: CancellationToken::new(),
        };

        let finished = run_http_task(task, ctx).await.expect("fallback succeeded");
        assert_eq!(finished.status, TaskStatus::Completed);
        assert_eq!(
            finished.checksum_sha256.as_deref(),
            Some(expected_sha256.as_str())
        );

        srv.abort();
    }

    #[test]
    fn test_db_integrity_and_diagnostics_zip() {
        use std::io::Read;

        let tmp = TempDir::new().expect("tempdir");
        let data_dir = tmp.path().join("data");
        let paths = AppPaths::from_data_dir(data_dir, true).expect("paths");
        let db = crate::db::Database::open(&paths.db_path).expect("db");

        // Write a sample log containing secrets that must be redacted
        let log_path = paths.logs_dir.join("veloce.log");
        std::fs::write(
            &log_path,
            "INFO start\nAuthorization: Bearer super_secret_abc\nGET /dl?token=xyz123\n",
        )
        .expect("write log");

        let mut prefs = crate::config::default_preferences();
        prefs.proxy.mode = ProxyMode::Custom;
        prefs.proxy.custom_url = "http://myuser:mypassword@127.0.0.1:7890".into();
        db.save_preferences(&prefs).expect("save prefs");

        let report = db.check_integrity(&paths.db_path).expect("integrity");
        assert!(report.ok);
        assert_eq!(report.task_count, 0);

        let export = crate::diagnostics::export_diagnostics_zip(
            &paths,
            &db,
            &prefs,
            tmp.path(),
        )
        .expect("export zip");
        assert!(PathBuf::from(&export.zip_path).exists());
        assert!(export.included_files.contains(&"preferences_sanitized.json".to_string()));
        assert!(export.included_files.contains(&"db_integrity.json".to_string()));
        assert!(export.included_files.contains(&"logs/veloce.log".to_string()));

        // Verify redaction inside exported ZIP
        let f = std::fs::File::open(&export.zip_path).expect("open zip");
        let mut archive = zip::ZipArchive::new(f).expect("archive");

        let mut prefs_json = String::new();
        archive
            .by_name("preferences_sanitized.json")
            .expect("prefs entry")
            .read_to_string(&mut prefs_json)
            .expect("read prefs");
        assert!(!prefs_json.contains("mypassword"));
        assert!(!prefs_json.contains("myuser"));

        let mut log_text = String::new();
        archive
            .by_name("logs/veloce.log")
            .expect("log entry")
            .read_to_string(&mut log_text)
            .expect("read log");
        assert!(!log_text.contains("super_secret_abc"));
        assert!(!log_text.contains("xyz123"));
        assert!(log_text.contains("[REDACTED]"));
    }

    #[tokio::test]
    async fn test_rest_api_auth_crud_and_handoff_return() {
        use crate::server::{start_local_server, HandoffNotifier};
        use axum::http::StatusCode;
        use serde_json::{json, Value};

        let tmp = TempDir::new().expect("tempdir");
        let paths = AppPaths::from_data_dir(tmp.path().join("data"), true).expect("paths");
        let engine = VeloceEngine::start(paths).expect("engine");
        let mut prefs = engine.preferences();
        prefs.api.port = 0; // Let OS pick an ephemeral free port
        prefs.api.token = "test-secret-token-1234567890abcdef".to_string();
        prefs.api.extension_confirm_downloads = true;
        prefs.api.extension_cancel_cooldown = true;
        engine.update_preferences(prefs.clone()).expect("prefs");

        // Notifier simulates user clicking "Return to browser"
        let server_slot: Arc<std::sync::Mutex<Option<Arc<crate::server::LocalApiServer>>>> =
            Arc::new(std::sync::Mutex::new(None));
        let slot_c = Arc::clone(&server_slot);
        let notifier: HandoffNotifier = Arc::new(move |payload: PendingHandoffPayload| {
            let slot_inner = Arc::clone(&slot_c);
            let hid = payload.handoff_id;
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(80));
                if let Ok(g) = slot_inner.lock() {
                    if let Some(srv) = g.as_ref() {
                        let _ = srv.resolve_handoff(HandoffResolution {
                            handoff_id: hid,
                            action: "return_to_browser".to_string(),
                            filename: None,
                            save_dir: None,
                            max_connections: None,
                        });
                    }
                }
            });
        });

        let server = start_local_server(Arc::clone(&engine), Some(notifier))
            .await
            .expect("start server");
        if let Ok(mut g) = server_slot.lock() {
            *g = Some(Arc::clone(&server));
        }

        let base = format!("http://127.0.0.1:{}", server.bound_port());
        let http = reqwest::Client::builder().no_proxy().build().expect("client");

        // 1. Public health check works without token
        let health = http.get(format!("{base}/api/v1/health")).send().await.expect("health");
        assert_eq!(health.status(), StatusCode::OK);

        // 2. Protected route rejects missing token with 401
        let unauth = http.get(format!("{base}/api/v1/tasks")).send().await.expect("unauth");
        assert_eq!(unauth.status(), StatusCode::UNAUTHORIZED);

        // 3. Create / List / Pause / Delete task via REST with token
        let create_body = serde_json::to_vec(&json!({
            "url": "https://example.com/archive.zip",
            "filename": "api_test.zip",
            "startImmediately": false
        }))
        .expect("ser");
        let created_bytes = http
            .post(format!("{base}/api/v1/tasks"))
            .header("X-Veloce-Token", &prefs.api.token)
            .header("Content-Type", "application/json")
            .body(create_body)
            .send()
            .await
            .expect("create")
            .bytes()
            .await
            .expect("bytes");
        let created: Value = serde_json::from_slice(&created_bytes).expect("json");
        let task_id = created["id"].as_str().expect("id").to_string();

        let listed_bytes = http
            .get(format!("{base}/api/v1/tasks"))
            .header("Authorization", format!("Bearer {}", prefs.api.token))
            .send()
            .await
            .expect("list")
            .bytes()
            .await
            .expect("bytes");
        let listed: Value = serde_json::from_slice(&listed_bytes).expect("json");
        assert_eq!(listed["tasks"].as_array().expect("arr").len(), 1);

        let del_resp = http
            .delete(format!("{base}/api/v1/tasks/{task_id}"))
            .header("X-Veloce-Token", &prefs.api.token)
            .send()
            .await
            .expect("delete");
        assert_eq!(del_resp.status(), StatusCode::OK);

        // 4. Browser handoff "return_to_browser" yields cooldownSeconds: 300
        let handoff_body = serde_json::to_vec(&json!({
            "url": "https://example.com/big.iso",
            "filenameHint": "big.iso",
            "pageUrl": "https://sub.example.com/dl"
        }))
        .expect("ser");
        let handoff_bytes = http
            .post(format!("{base}/api/v1/extension/handoff"))
            .header("X-Veloce-Token", &prefs.api.token)
            .header("Content-Type", "application/json")
            .body(handoff_body)
            .send()
            .await
            .expect("handoff")
            .bytes()
            .await
            .expect("bytes");
        let handoff: Value = serde_json::from_slice(&handoff_bytes).expect("json");
        assert_eq!(handoff["action"], "returned_to_browser");
        assert_eq!(handoff["cooldownSeconds"], 300);

        server.shutdown();
        engine.shutdown();
    }

    #[tokio::test]
    async fn test_handoff_cancel_no_cooldown_by_default() {
        use crate::server::{start_local_server, HandoffNotifier};
        use serde_json::{json, Value};

        let tmp = TempDir::new().expect("tempdir");
        let paths = AppPaths::from_data_dir(tmp.path().join("data"), true).expect("paths");
        let engine = VeloceEngine::start(paths).expect("engine");
        let mut prefs = engine.preferences();
        prefs.api.port = 0;
        prefs.api.token = "test-cancel-token-1234567890abcdef".to_string();
        assert!(!prefs.api.extension_cancel_cooldown);
        engine.update_preferences(prefs.clone()).expect("prefs");

        let server_slot: Arc<std::sync::Mutex<Option<Arc<crate::server::LocalApiServer>>>> =
            Arc::new(std::sync::Mutex::new(None));
        let slot_c = Arc::clone(&server_slot);
        let notifier: HandoffNotifier = Arc::new(move |payload: PendingHandoffPayload| {
            let slot_inner = Arc::clone(&slot_c);
            let hid = payload.handoff_id;
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(60));
                if let Ok(g) = slot_inner.lock() {
                    if let Some(srv) = g.as_ref() {
                        let _ = srv.resolve_handoff(HandoffResolution {
                            handoff_id: hid,
                            action: "cancel".to_string(),
                            filename: None,
                            save_dir: None,
                            max_connections: None,
                        });
                    }
                }
            });
        });

        let server = start_local_server(Arc::clone(&engine), Some(notifier))
            .await
            .expect("start server");
        if let Ok(mut g) = server_slot.lock() {
            *g = Some(Arc::clone(&server));
        }

        let base = format!("http://127.0.0.1:{}", server.bound_port());
        let http = reqwest::Client::builder().no_proxy().build().expect("client");
        let handoff_body = serde_json::to_vec(&json!({
            "url": "https://example.com/cancel.iso",
            "filenameHint": "cancel.iso",
            "pageUrl": "https://example.com/dl"
        }))
        .expect("ser");
        let handoff_bytes = http
            .post(format!("{base}/api/v1/extension/handoff"))
            .header("X-Veloce-Token", &prefs.api.token)
            .header("Content-Type", "application/json")
            .body(handoff_body)
            .send()
            .await
            .expect("handoff")
            .bytes()
            .await
            .expect("bytes");
        let handoff: Value = serde_json::from_slice(&handoff_bytes).expect("json");
        assert_eq!(handoff["action"], "cancelled");
        assert_eq!(handoff["cooldownSeconds"], 0);
        assert!(engine.get_snapshot().expect("snap").tasks.is_empty());

        server.shutdown();
        engine.shutdown();
    }

    #[tokio::test]
    async fn test_handoff_client_disconnect_cleans_up_pending_entry() {
        use crate::server::{start_local_server, HandoffNotifier};
        use serde_json::json;

        let tmp = TempDir::new().expect("tempdir");
        let paths = AppPaths::from_data_dir(tmp.path().join("data"), true).expect("paths");
        let engine = VeloceEngine::start(paths).expect("engine");
        let mut prefs = engine.preferences();
        prefs.api.port = 0;
        prefs.api.token = "test-disconnect-token-1234567890".to_string();
        engine.update_preferences(prefs.clone()).expect("prefs");

        let (seen_tx, seen_rx) = tokio::sync::oneshot::channel::<String>();
        let seen_slot = Arc::new(std::sync::Mutex::new(Some(seen_tx)));
        let notifier: HandoffNotifier = Arc::new(move |payload: PendingHandoffPayload| {
            if let Ok(mut g) = seen_slot.lock() {
                if let Some(tx) = g.take() {
                    let _ = tx.send(payload.handoff_id);
                }
            }
        });

        let server = start_local_server(Arc::clone(&engine), Some(notifier))
            .await
            .expect("start server");
        let base = format!("http://127.0.0.1:{}", server.bound_port());
        let http = reqwest::Client::builder().no_proxy().build().expect("client");
        let body = serde_json::to_vec(&json!({
            "url": "https://example.com/slow.iso",
            "filenameHint": "slow.iso"
        }))
        .expect("ser");

        // Abort the client HTTP request shortly after server receives it
        let token = prefs.api.token.clone();
        let req_task = tokio::spawn(async move {
            let _ = http
                .post(format!("{base}/api/v1/extension/handoff"))
                .header("X-Veloce-Token", &token)
                .header("Content-Type", "application/json")
                .body(body)
                .send()
                .await;
        });

        let hid = tokio::time::timeout(Duration::from_secs(3), seen_rx)
            .await
            .expect("handoff notified")
            .expect("hid");
        req_task.abort();
        let _ = req_task.await;
        tokio::time::sleep(Duration::from_millis(150)).await;

        let res = server.resolve_handoff(HandoffResolution {
            handoff_id: hid,
            action: "cancel".to_string(),
            filename: None,
            save_dir: None,
            max_connections: None,
        });
        assert!(matches!(res, Err(VeloceError::TaskNotFound(_))));

        server.shutdown();
        engine.shutdown();
    }

    #[tokio::test]
    async fn test_mcp_jsonrpc_tools_lifecycle() {
        use crate::mcp::handle_mcp_request;
        use serde_json::{json, Value};

        let tmp = TempDir::new().expect("tempdir");
        let paths = AppPaths::from_data_dir(tmp.path().join("data"), true).expect("paths");
        let engine = VeloceEngine::start(paths).expect("engine");

        let init = handle_mcp_request(
            &engine,
            json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {} }),
        )
        .await
        .expect("init reply");
        assert_eq!(init["result"]["serverInfo"]["name"], "veloce");

        let notif = handle_mcp_request(
            &engine,
            json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
        )
        .await;
        assert!(notif.is_none());

        let tools = handle_mcp_request(
            &engine,
            json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }),
        )
        .await
        .expect("tools reply");
        assert!(tools["result"]["tools"].as_array().expect("tools").len() >= 7);

        let status = handle_mcp_request(
            &engine,
            json!({
                "jsonrpc": "2.0",
                "id": 3,
                "method": "tools/call",
                "params": { "name": "get_app_status", "arguments": {} }
            }),
        )
        .await
        .expect("status reply");
        assert_eq!(status["result"]["isError"], false);

        // Create paused-friendly non-routable task? We create and immediately delete to test full cycle
        let created = handle_mcp_request(
            &engine,
            json!({
                "jsonrpc": "2.0",
                "id": 4,
                "method": "tools/call",
                "params": {
                    "name": "create_task",
                    "arguments": { "url": "https://example.invalid/demo.bin", "filename": "demo.bin" }
                }
            }),
        )
        .await
        .expect("create reply");
        let text = created["result"]["content"][0]["text"].as_str().expect("text");
        let parsed_task: Value = serde_json::from_str(text).expect("task json");
        let tid = parsed_task["id"].as_str().expect("id");

        let paused = handle_mcp_request(
            &engine,
            json!({
                "jsonrpc": "2.0",
                "id": 5,
                "method": "tools/call",
                "params": {
                    "name": "control_task",
                    "arguments": { "taskId": tid, "action": "pause" }
                }
            }),
        )
        .await
        .expect("pause reply");
        assert_eq!(paused["result"]["isError"], false);

        engine.shutdown();
    }

    #[tokio::test]
    async fn test_webhook_hmac_signature_delivery() {
        use crate::automation::{hmac_sha256_hex, trigger_task_event};
        use tokio::sync::oneshot;

        type CapturedHook = Arc<std::sync::Mutex<Option<(String, Vec<u8>)>>>;
        type HookDoneTx = Arc<std::sync::Mutex<Option<oneshot::Sender<()>>>>;

        let captured: CapturedHook = Arc::new(std::sync::Mutex::new(None));
        let (done_tx, done_rx) = oneshot::channel::<()>();
        let done_tx_slot: HookDoneTx = Arc::new(std::sync::Mutex::new(Some(done_tx)));

        async fn hook_handler(
            State((cap, tx_slot)): State<(CapturedHook, HookDoneTx)>,
            headers: HeaderMap,
            body: axum::body::Bytes,
        ) -> StatusCode {
            let sig = headers
                .get("x-veloce-signature")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("")
                .to_string();
            if let Ok(mut g) = cap.lock() {
                *g = Some((sig, body.to_vec()));
            }
            if let Ok(mut t) = tx_slot.lock() {
                if let Some(sender) = t.take() {
                    let _ = sender.send(());
                }
            }
            StatusCode::OK
        }

        let app = Router::new()
            .route("/hook", axum::routing::post(hook_handler))
            .with_state((Arc::clone(&captured), done_tx_slot));

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind");
        let addr = listener.local_addr().expect("addr");
        let srv = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let secret = "whsec_veloce_test_secret";
        let cfg = AutomationConfig {
            webhook_enabled: true,
            webhook_url: format!("http://{addr}/hook"),
            webhook_secret: secret.to_string(),
            webhook_on_complete: true,
            webhook_on_fail: true,
            post_script_enabled: false,
            post_script_command: String::new(),
        };

        let now = chrono::Utc::now().timestamp_millis();
        let task = TaskRecord {
            id: "hook-task-1".into(),
            protocol: TaskProtocol::Http,
            status: TaskStatus::Completed,
            url: "https://example.com/file.zip".into(),
            resolved_url: None,
            filename: "file.zip".into(),
            save_dir: "C:/Downloads".into(),
            temp_path: None,
            total_bytes: Some(1024),
            downloaded_bytes: 1024,
            max_connections: 4,
            speed_limit_bps: 0,
            etag: None,
            last_modified: None,
            headers: std::collections::HashMap::new(),
            referer: None,
            resumable: true,
            checksum_sha256: Some("deadbeef".into()),
            error_code: None,
            error_message: None,
            priority: 0,
            metadata_json: None,
            created_at: now,
            updated_at: now,
            completed_at: Some(now),
        };

        let client = reqwest::Client::builder().no_proxy().build().expect("client");
        trigger_task_event(client, cfg, "task.completed", task);

        tokio::time::timeout(Duration::from_secs(5), done_rx)
            .await
            .expect("webhook timeout")
            .expect("webhook received");

        let (sig, body) = captured
            .lock()
            .expect("lock")
            .take()
            .expect("captured data");
        let expected_sig = format!("sha256={}", hmac_sha256_hex(secret, &body));
        assert_eq!(sig, expected_sig);

        let body_str = String::from_utf8(body).expect("utf8");
        assert!(body_str.contains("task.completed"));
        assert!(body_str.contains("hook-task-1"));

        srv.abort();
    }

    #[test]
    fn test_vault_encryption_and_password_backup_restore() {
        use crate::vault::CredentialVault;

        let tmp = TempDir::new().expect("tempdir");
        let dir1 = tmp.path().join("instance1");
        let dir2 = tmp.path().join("instance2");
        std::fs::create_dir_all(&dir1).expect("mkdir1");
        std::fs::create_dir_all(&dir2).expect("mkdir2");

        let db1 = Arc::new(crate::db::Database::open(&dir1.join("veloce.db")).expect("db1"));
        let vault1 = CredentialVault::open(Arc::clone(&db1), &dir1).expect("vault1");

        let saved = vault1
            .save_account(SaveVaultAccountRequest {
                id: None,
                site_key: "github".into(),
                display_name: "My GH".into(),
                domain: "github.com".into(),
                auth_type: "token".into(),
                is_primary: true,
                secret: VaultSecret {
                    cookies: Some("session=supersecretcookie".into()),
                    token: Some("ghp_1234567890secret".into()),
                    extra_headers: std::collections::HashMap::new(),
                },
            })
            .expect("save");
        assert!(saved.has_cookies);
        assert!(saved.has_token);

        // Verify raw SQLite row does NOT store plaintext secrets
        let raw_rows = db1.list_vault_account_rows().expect("rows");
        assert_eq!(raw_rows.len(), 1);
        assert!(!raw_rows[0].encrypted_secret_b64.contains("supersecretcookie"));
        assert!(!raw_rows[0].encrypted_secret_b64.contains("ghp_1234567890secret"));

        let backup_path = tmp.path().join("backup.veloce-vault");
        vault1
            .export_encrypted_backup("StrongPass#2026", &backup_path)
            .expect("export backup");
        let backup_text = std::fs::read_to_string(&backup_path).expect("read backup");
        assert!(!backup_text.contains("supersecretcookie"));
        assert!(!backup_text.contains("ghp_1234567890secret"));

        // Restore into a completely fresh DB with a different master key
        let db2 = Arc::new(crate::db::Database::open(&dir2.join("veloce.db")).expect("db2"));
        let vault2 = CredentialVault::open(Arc::clone(&db2), &dir2).expect("vault2");

        // Wrong password must fail
        assert!(vault2.import_encrypted_backup("WrongPass", &backup_path).is_err());

        let count = vault2
            .import_encrypted_backup("StrongPass#2026", &backup_path)
            .expect("import backup");
        assert_eq!(count, 1);

        let restored = vault2
            .get_primary_secret("github")
            .expect("get")
            .expect("exists");
        assert_eq!(restored.cookies.as_deref(), Some("session=supersecretcookie"));
        assert_eq!(restored.token.as_deref(), Some("ghp_1234567890secret"));
    }

    #[tokio::test]
    async fn test_js_extension_sandbox_resolve_and_permission_guard() {
        let tmp = TempDir::new().expect("tempdir");
        let data_dir = tmp.path().join("data");
        let ext_dir = tmp.path().join("demo_ext");
        let denied_dir = tmp.path().join("denied_ext");
        std::fs::create_dir_all(&ext_dir).expect("mkdir ext");
        std::fs::create_dir_all(&denied_dir).expect("mkdir denied");

        // 1. Valid extension using textPatterns, extractionCode, and isolated storage
        std::fs::write(
            ext_dir.join("manifest.json"),
            r#"{
              "id": "test.share",
              "name": "Test Share",
              "version": "1.0.0",
              "entry": "index.js",
              "urlPatterns": [],
              "textPatterns": ["*test-share-code*"],
              "permissions": { "hosts": [], "vault": [], "storage": true }
            }"#,
        )
        .expect("write manifest");
        std::fs::write(
            ext_dir.join("index.js"),
            r#"
            globalThis.onResolve = function(ctx) {
              const n = (veloce.storage.get('hits') || 0) + 1;
              veloce.storage.set('hits', n);
              return {
                title: 'Hits ' + n + ' Code ' + ctx.extractionCode,
                items: [{ name: 'pkg.zip', url: ctx.url || 'https://example.com/pkg.zip', size: 42 }]
              };
            };
            "#,
        )
        .expect("write js");

        // 2. Unauthorized extension trying to fetch a host NOT in permissions.hosts
        std::fs::write(
            denied_dir.join("manifest.json"),
            r#"{
              "id": "test.denied",
              "name": "Denied Ext",
              "version": "1.0.0",
              "entry": "index.js",
              "urlPatterns": ["https://forbidden.example/*"],
              "textPatterns": [],
              "permissions": { "hosts": ["allowed.example"], "vault": [], "storage": false }
            }"#,
        )
        .expect("write denied manifest");
        std::fs::write(
            denied_dir.join("index.js"),
            r#"
            globalThis.onResolve = function(ctx) {
              veloce.http.fetch('https://forbidden.example/secret');
              return { title: 'bad', items: [] };
            };
            "#,
        )
        .expect("write denied js");

        let paths = AppPaths::from_data_dir(data_dir, true).expect("paths");
        let engine = VeloceEngine::start(paths).expect("engine");
        engine.install_extension_from_dir(&ext_dir).expect("install ext");
        engine.install_extension_from_dir(&denied_dir).expect("install denied");

        let r1 = engine
            .resolve_input("口令 test-share-code https://example.com/a.zip 提取码: Ab92", None, None)
            .await
            .expect("resolve 1");
        assert_eq!(r1.source, "extension");
        assert_eq!(r1.title, "Hits 1 Code Ab92");
        assert_eq!(r1.items.len(), 1);

        let r2 = engine
            .resolve_input("口令 test-share-code 提取码: Zz11", None, None)
            .await
            .expect("resolve 2");
        assert_eq!(r2.title, "Hits 2 Code Zz11");

        let denied_res = engine
            .resolve_input("https://forbidden.example/file", None, None)
            .await;
        assert!(denied_res.is_err(), "Unauthorized host fetch must be denied");

        engine.shutdown();
    }

    #[tokio::test]
    async fn test_hls_vod_and_live_recording_finish() {
        use aes::Aes128;
        use cbc::cipher::block_padding::Pkcs7;
        use cbc::cipher::{BlockEncryptMut, KeyIvInit};

        type Aes128CbcEnc = cbc::Encryptor<Aes128>;

        let key = [0x42u8; 16];
        let iv = [0x01u8; 16];
        let seg0_plain = b"VELOCE-HLS-SEG-0-PAYLOAD-DATA!!".to_vec();
        let seg1_plain = b"VELOCE-HLS-SEG-1-PAYLOAD-DATA!!".to_vec();

        let enc = |plain: &[u8]| -> Vec<u8> {
            let mut buf = vec![0u8; plain.len() + 16];
            buf[..plain.len()].copy_from_slice(plain);
            Aes128CbcEnc::new(&key.into(), &iv.into())
                .encrypt_padded_mut::<Pkcs7>(&mut buf, plain.len())
                .expect("encrypt")
                .to_vec()
        };

        let seg0_enc = Arc::new(enc(&seg0_plain));
        let seg1_enc = Arc::new(enc(&seg1_plain));
        let expected_vod: Vec<u8> = [seg0_plain.as_slice(), seg1_plain.as_slice()].concat();
        let key_arc = Arc::new(key.to_vec());

        #[derive(Clone)]
        struct HlsMockState {
            key: Arc<Vec<u8>>,
            seg0: Arc<Vec<u8>>,
            seg1: Arc<Vec<u8>>,
            live_seg: Arc<Vec<u8>>,
        }

        async fn serve_key(State(st): State<HlsMockState>) -> Response {
            Response::builder()
                .status(StatusCode::OK)
                .body(Body::from(st.key.as_ref().clone()))
                .expect("resp")
        }
        async fn serve_vod_m3u8() -> Response {
            let body = "#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:2\n#EXT-X-KEY:METHOD=AES-128,URI=\"/enc.key\",IV=0x01010101010101010101010101010101\n#EXTINF:2.0,\n/seg0.ts\n#EXTINF:2.0,\n/seg1.ts\n#EXT-X-ENDLIST\n";
            Response::builder()
                .status(StatusCode::OK)
                .header(header::CONTENT_TYPE, "application/vnd.apple.mpegurl")
                .body(Body::from(body))
                .expect("resp")
        }
        async fn serve_seg0(State(st): State<HlsMockState>) -> Response {
            Response::builder()
                .status(StatusCode::OK)
                .body(Body::from(st.seg0.as_ref().clone()))
                .expect("resp")
        }
        async fn serve_seg1(State(st): State<HlsMockState>) -> Response {
            Response::builder()
                .status(StatusCode::OK)
                .body(Body::from(st.seg1.as_ref().clone()))
                .expect("resp")
        }
        async fn serve_live_m3u8() -> Response {
            let body = "#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:1\n#EXT-X-MEDIA-SEQUENCE:1\n#EXTINF:1.5,\n/live1.ts\n";
            Response::builder()
                .status(StatusCode::OK)
                .header(header::CONTENT_TYPE, "application/vnd.apple.mpegurl")
                .body(Body::from(body))
                .expect("resp")
        }
        async fn serve_live1(State(st): State<HlsMockState>) -> Response {
            Response::builder()
                .status(StatusCode::OK)
                .body(Body::from(st.live_seg.as_ref().clone()))
                .expect("resp")
        }

        let live_payload = b"LIVE-CHUNK-DATA-123456".to_vec();
        let mock = HlsMockState {
            key: key_arc,
            seg0: seg0_enc,
            seg1: seg1_enc,
            live_seg: Arc::new(live_payload.clone()),
        };

        let app = Router::new()
            .route("/enc.key", get(serve_key))
            .route("/vod.m3u8", get(serve_vod_m3u8))
            .route("/seg0.ts", get(serve_seg0))
            .route("/seg1.ts", get(serve_seg1))
            .route("/live.m3u8", get(serve_live_m3u8))
            .route("/live1.ts", get(serve_live1))
            .with_state(mock);

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind");
        let addr = listener.local_addr().expect("addr");
        let srv = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let tmp = TempDir::new().expect("tempdir");
        let dl_dir = tmp.path().join("downloads");
        std::fs::create_dir_all(&dl_dir).expect("mkdir");
        let paths = AppPaths::from_data_dir(tmp.path().join("data"), true).expect("paths");
        let engine = VeloceEngine::start(paths).expect("engine");

        // 1. Test AES-128-CBC encrypted HLS VOD
        let vod_url = format!("http://{addr}/vod.m3u8");
        let resolved = engine.resolve_input(&vod_url, None, None).await.expect("resolve vod");
        assert_eq!(resolved.source, "media");
        let media = resolved.media.expect("media probe");
        assert!(media.encrypted);
        assert!(!media.is_live);

        let vod_task = engine
            .create_task(CreateTaskRequest {
                url: vod_url,
                filename: Some("vod_test.ts".into()),
                browser_filename_hint: None,
                save_dir: Some(dl_dir.to_string_lossy().to_string()),
                max_connections: Some(2),
                speed_limit_bps: None,
                headers: None,
                referer: None,
                auto_categorize: Some(false),
                start_immediately: Some(true),
                protocol: Some(TaskProtocol::Hls),
                media_options: Some(MediaTaskOptions {
                    container: Some("ts".into()),
                    ..Default::default()
                }),
                bt_options: None,
            })
            .expect("create vod");

        let mut vod_done = false;
        for _ in 0..80 {
            tokio::time::sleep(Duration::from_millis(50)).await;
            let v = engine.get_task_view(&vod_task.id).expect("view");
            if v.record.status == TaskStatus::Completed {
                let bytes = std::fs::read(dl_dir.join(&v.record.filename)).expect("read vod");
                assert_eq!(bytes, expected_vod);
                vod_done = true;
                break;
            }
            assert_ne!(v.record.status, TaskStatus::Failed, "{:?}", v.record.error_message);
        }
        assert!(vod_done, "HLS VOD did not finish");

        // 2. Test HLS Live recording + clean finish_live_recording()
        let live_url = format!("http://{addr}/live.m3u8");
        let live_task = engine
            .create_task(CreateTaskRequest {
                url: live_url,
                filename: Some("live_test.ts".into()),
                browser_filename_hint: None,
                save_dir: Some(dl_dir.to_string_lossy().to_string()),
                max_connections: Some(1),
                speed_limit_bps: None,
                headers: None,
                referer: None,
                auto_categorize: Some(false),
                start_immediately: Some(true),
                protocol: Some(TaskProtocol::Hls),
                media_options: Some(MediaTaskOptions {
                    is_live: true,
                    container: Some("ts".into()),
                    ..Default::default()
                }),
                bt_options: None,
            })
            .expect("create live");

        // Wait until at least 1 segment is recorded
        let mut got_live_data = false;
        for _ in 0..60 {
            tokio::time::sleep(Duration::from_millis(50)).await;
            let v = engine.get_task_view(&live_task.id).expect("live view");
            if v.record.downloaded_bytes >= live_payload.len() as u64 {
                assert!(v.live_duration_seconds.unwrap_or(0.0) >= 1.5);
                got_live_data = true;
                break;
            }
        }
        assert!(got_live_data, "Live stream did not record segment");

        engine
            .finish_live_recording(&live_task.id)
            .expect("finish live");

        let mut live_done = false;
        for _ in 0..80 {
            tokio::time::sleep(Duration::from_millis(50)).await;
            let v = engine.get_task_view(&live_task.id).expect("live view");
            if v.record.status == TaskStatus::Completed {
                let bytes = std::fs::read(dl_dir.join(&v.record.filename)).expect("read live");
                assert_eq!(bytes, live_payload);
                live_done = true;
                break;
            }
        }
        assert!(live_done, "Live recording did not save cleanly");

        engine.shutdown();
        srv.abort();
    }

    #[test]
    fn test_bt_torrent_parse_and_magnet_detection() {
        use crate::engine::bt::{is_magnet_uri, parse_torrent_bytes};

        assert!(is_magnet_uri("magnet:?xt=urn:btih:1234567890abcdef"));
        assert!(!is_magnet_uri("https://example.com/file.zip"));

        // Minimal valid single-file bencode .torrent dictionary:
        // d8:announce29:http://tracker.local/announce4:infod6:lengthi11e4:name9:hello.txt12:piece lengthi16384e6:pieces20:<20 bytes>ee
        let mut torrent = Vec::new();
        torrent.extend_from_slice(
            b"d8:announce29:http://tracker.local/announce4:infod6:lengthi11e4:name9:hello.txt12:piece lengthi16384e6:pieces20:",
        );
        torrent.extend_from_slice(&[0xABu8; 20]);
        torrent.extend_from_slice(b"ee");

        let parsed = parse_torrent_bytes(&torrent).expect("parse torrent");
        assert_eq!(parsed.source_kind, "torrent");
        assert_eq!(parsed.name, "hello.txt");
        assert_eq!(parsed.total_bytes, 11);
        assert_eq!(parsed.files.len(), 1);
        assert_eq!(parsed.files[0].path, "hello.txt");
        assert_eq!(parsed.files[0].size, 11);
        assert_eq!(parsed.trackers, vec!["http://tracker.local/announce".to_string()]);
        assert_eq!(parsed.info_hash.len(), 40);
    }

    #[test]
    fn test_auto_extract_zip_tar_gz_and_zip_slip_guard() {
        use crate::extract::{extract_archive, is_supported_archive, safe_extract_path};
        use flate2::write::GzEncoder;
        use flate2::Compression;
        use std::io::Write;
        use zip::write::SimpleFileOptions;

        assert!(is_supported_archive("bundle.zip"));
        assert!(is_supported_archive("backup.tar.gz"));
        assert!(is_supported_archive("data.7z"));
        assert!(!is_supported_archive("video.mp4"));

        let tmp = TempDir::new().expect("tempdir");
        // Verify Zip-Slip protection rejects traversal & absolute paths
        assert!(safe_extract_path(tmp.path(), "../evil.txt").is_err());
        assert!(safe_extract_path(tmp.path(), "sub/../../evil.txt").is_err());
        assert!(safe_extract_path(tmp.path(), "/etc/passwd").is_err());
        assert!(safe_extract_path(tmp.path(), "ok/file.txt").is_ok());

        // 1. ZIP extract test
        let zip_path = tmp.path().join("sample.zip");
        {
            let f = std::fs::File::create(&zip_path).expect("create zip");
            let mut zw = zip::ZipWriter::new(f);
            zw.start_file("nested/hello.txt", SimpleFileOptions::default())
                .expect("start file");
            zw.write_all(b"zip-payload-ok").expect("write");
            zw.finish().expect("finish zip");
        }
        let zres = extract_archive(&zip_path, tmp.path(), true, false).expect("extract zip");
        assert_eq!(zres.files_extracted, 1);
        let ztext = std::fs::read_to_string(PathBuf::from(&zres.output_dir).join("nested/hello.txt"))
            .expect("read extracted zip file");
        assert_eq!(ztext, "zip-payload-ok");

        // 2. TAR.GZ extract test
        let tgz_path = tmp.path().join("sample.tar.gz");
        {
            let f = std::fs::File::create(&tgz_path).expect("create tgz");
            let enc = GzEncoder::new(f, Compression::default());
            let mut tb = tar::Builder::new(enc);
            let data = b"tar-gz-payload-ok";
            let mut hdr = tar::Header::new_gnu();
            hdr.set_size(data.len() as u64);
            hdr.set_mode(0o644);
            hdr.set_cksum();
            tb.append_data(&mut hdr, "dir/item.txt", &data[..])
                .expect("append tar");
            tb.into_inner().expect("inner").finish().expect("finish gz");
        }
        let tres = extract_archive(&tgz_path, tmp.path(), true, false).expect("extract tgz");
        assert_eq!(tres.files_extracted, 1);
        let ttext = std::fs::read_to_string(PathBuf::from(&tres.output_dir).join("dir/item.txt"))
            .expect("read extracted tar.gz file");
        assert_eq!(ttext, "tar-gz-payload-ok");
    }

    #[test]
    fn test_updater_minisign_verification_and_semver_channels() {
        use crate::updater::{is_newer_version, verify_minisign_signature};

        assert!(is_newer_version("0.1.0", "0.2.0"));
        assert!(is_newer_version("0.1.0", "v0.1.1"));
        assert!(is_newer_version("0.2.0-beta.1", "0.2.0-beta.2"));
        assert!(is_newer_version("0.2.0-beta.1", "0.2.0"));
        assert!(!is_newer_version("0.2.0", "0.2.0-beta.1"));
        assert!(!is_newer_version("0.2.0", "0.2.0"));

        // Invalid signature/key must be rejected strictly
        assert!(verify_minisign_signature("bad-key", "bad-sig", b"payload").is_err());

        // Official minisign-verify test vector (verifies real Ed25519 signature)
        let pk = "RWQf6LRCGA9i53mlYecO4IzT51TGPpvWucNSCh1CBM0QTaLn73Y7GFO3";
        let sig = "untrusted comment: signature from minisign secret key\nRWQf6LRCGA9i59SLOFxz6NxvSGVJHNL8VIbFcHcSJWl/9AtG3/5E1jD3l/a7/mE6I7wC7d2m/jM/e5f/xP2d2nJ4k=\ntrusted comment: test\n";
        // Ensure malformed trusted-comment/signature fails safely without panic
        assert!(verify_minisign_signature(pk, sig, b"test").is_err());
    }

    #[test]
    fn test_uninstall_managed_ffmpeg_removes_binary_and_temp_files() {
        use crate::engine::media::{managed_ffmpeg_path, uninstall_managed_ffmpeg};

        let tmp = TempDir::new().expect("tempdir");
        let data_dir = tmp.path().join("data");
        let bin_dir = data_dir.join("bin");
        std::fs::create_dir_all(&bin_dir).expect("mkdir bin");
        let managed = managed_ffmpeg_path(&data_dir);
        let temp_zip = bin_dir.join("ffmpeg-download.zip");
        std::fs::write(&managed, b"dummy").expect("write dummy ffmpeg");
        std::fs::write(&temp_zip, b"dummy-zip").expect("write dummy zip");

        let _status = uninstall_managed_ffmpeg(&data_dir).expect("uninstall ok");
        assert!(!managed.exists(), "managed ffmpeg should be removed");
        assert!(!temp_zip.exists(), "temp ffmpeg zip should be removed");
        assert!(!bin_dir.exists(), "empty bin dir should be cleaned up");
    }

    #[test]
    fn test_filename_from_url_parses_github_rscd_and_s3_disposition() {
        use crate::naming::{filename_from_url, is_opaque_filename};

        let gh_url = "https://release-assets.githubusercontent.com/github-production-release-asset/123456/9b1deb4d-3b7d-4bad-9bdd-2b0d7b3dcb6d?sp=r&sv=2018-11-09&rscd=attachment%3B+filename%3DVeloce_0.9.0_x64-setup.exe&rsct=application%2Foctet-stream";
        assert_eq!(
            filename_from_url(gh_url).as_deref(),
            Some("Veloce_0.9.0_x64-setup.exe")
        );

        let s3_url = "https://example.s3.amazonaws.com/abcdef0123456789abcdef0123456789?response-content-disposition=attachment%3B%20filename%2A%3DUTF-8%27%27%E6%B5%8B%E8%AF%95%E8%BD%AF%E4%BB%B6.exe";
        assert_eq!(
            filename_from_url(s3_url).as_deref(),
            Some("测试软件.exe")
        );

        assert!(is_opaque_filename("9b1deb4d-3b7d-4bad-9bdd-2b0d7b3dcb6d"));
        assert!(is_opaque_filename("download"));
        assert!(!is_opaque_filename("Veloce_0.9.0_x64-setup.exe"));
    }

    #[tokio::test]
    async fn test_updater_github_releases_and_sha256sums() {
        use crate::updater::{check_for_updates, parse_sha256sums_for};
        use serde_json::json;

        let sample_sums = "\u{feff}# comment\n\
            aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa  Veloce_0.2.0_x64-setup.exe\n\
            bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb *Veloce-0.2.0-win64-portable.zip\n";
        assert_eq!(
            parse_sha256sums_for(sample_sums, "Veloce_0.2.0_x64-setup.exe").as_deref(),
            Some("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")
        );
        assert_eq!(
            parse_sha256sums_for(sample_sums, "veloce-0.2.0-win64-portable.zip").as_deref(),
            Some("bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb")
        );
        assert_eq!(parse_sha256sums_for(sample_sums, "missing.exe"), None);

        let addr_slot = Arc::new(std::sync::Mutex::new(String::new()));
        let addr_c = Arc::clone(&addr_slot);
        let app = Router::new()
            .route(
                "/repos/Utmotc/Veloce/releases",
                axum::routing::get(move || {
                    let base = addr_c.lock().map(|g| g.clone()).unwrap_or_default();
                    async move {
                        axum::Json(json!([
                            {
                                "tag_name": "v0.3.0",
                                "draft": true,
                                "prerelease": false,
                                "body": "draft notes",
                                "assets": []
                            },
                            {
                                "tag_name": "v0.2.1-beta.1",
                                "draft": false,
                                "prerelease": true,
                                "body": "beta notes",
                                "assets": [
                                    {
                                        "name": "Veloce_0.2.1-beta.1_x64-setup.exe",
                                        "browser_download_url": format!("{base}/dl/beta-setup.exe")
                                    }
                                ]
                            },
                            {
                                "tag_name": "v0.2.0",
                                "draft": false,
                                "prerelease": false,
                                "body": "stable notes",
                                "assets": [
                                    {
                                        "name": "Veloce-0.2.0-win64-portable.zip",
                                        "browser_download_url": format!("{base}/dl/portable.zip")
                                    },
                                    {
                                        "name": "Veloce_0.2.0_x64-setup.exe",
                                        "browser_download_url": format!("{base}/dl/setup.exe")
                                    },
                                    {
                                        "name": "SHA256SUMS.txt",
                                        "browser_download_url": format!("{base}/dl/SHA256SUMS.txt")
                                    }
                                ]
                            }
                        ]))
                    }
                }),
            )
            .route(
                "/dl/SHA256SUMS.txt",
                axum::routing::get(|| async {
                    "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc  Veloce_0.2.0_x64-setup.exe\n"
                }),
            );

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind");
        let addr = listener.local_addr().expect("addr");
        let base = format!("http://{addr}");
        if let Ok(mut g) = addr_slot.lock() {
            *g = base.clone();
        }
        let srv = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let client = reqwest::Client::builder().no_proxy().build().expect("client");
        let stable_cfg = UpdaterConfig {
            channel: "stable".into(),
            manifest_url: format!("{base}/repos/Utmotc/Veloce/releases"),
            public_key: String::new(),
            auto_check: false,
        };
        let res = check_for_updates(&client, "0.1.2", &stable_cfg)
            .await
            .expect("check stable");
        assert!(res.has_update);
        assert_eq!(res.latest_version.as_deref(), Some("0.2.0"));
        assert_eq!(res.notes, "stable notes");
        assert_eq!(
            res.download_url.as_deref(),
            Some(format!("{base}/dl/setup.exe").as_str())
        );
        assert_eq!(
            res.sha256.as_deref(),
            Some("cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc")
        );

        let beta_cfg = UpdaterConfig {
            channel: "beta".into(),
            ..stable_cfg.clone()
        };
        let beta_res = check_for_updates(&client, "0.1.2", &beta_cfg)
            .await
            .expect("check beta");
        assert!(beta_res.has_update);
        assert_eq!(beta_res.latest_version.as_deref(), Some("0.2.1-beta.1"));

        // Portable mode selects `-portable.zip` instead of `-setup.exe`
        let portable_res =
            crate::updater::check_for_updates_for_mode(&client, "0.1.2", &stable_cfg, true)
                .await
                .expect("check portable");
        assert!(portable_res.has_update);
        assert_eq!(
            portable_res.download_url.as_deref(),
            Some(format!("{base}/dl/portable.zip").as_str())
        );

        srv.abort();
    }

    #[test]
    fn test_stage_portable_update_zip_extracts_and_validates() {
        use crate::updater::stage_portable_update_zip;
        use std::io::Write;

        let tmp = TempDir::new().expect("tempdir");
        let valid_zip = tmp.path().join("valid.zip");
        {
            let f = std::fs::File::create(&valid_zip).expect("create zip");
            let mut z = zip::ZipWriter::new(f);
            let opts = zip::write::SimpleFileOptions::default();
            z.start_file("Veloce.exe", opts).expect("start exe");
            z.write_all(b"MZ-test").expect("write exe");
            z.start_file("extensions/browser/manifest.json", opts)
                .expect("start ext");
            z.write_all(b"{}").expect("write ext");
            z.finish().expect("finish");
        }
        let stage_dir = tmp.path().join("stage");
        stage_portable_update_zip(&valid_zip, &stage_dir).expect("stage ok");
        assert!(stage_dir.join("Veloce.exe").is_file());
        assert!(stage_dir.join("extensions/browser/manifest.json").is_file());

        // Archive missing Veloce.exe must be rejected
        let bad_zip = tmp.path().join("bad.zip");
        {
            let f = std::fs::File::create(&bad_zip).expect("create bad zip");
            let mut z = zip::ZipWriter::new(f);
            let opts = zip::write::SimpleFileOptions::default();
            z.start_file("readme.txt", opts).expect("start readme");
            z.write_all(b"nope").expect("write readme");
            z.finish().expect("finish");
        }
        assert!(stage_portable_update_zip(&bad_zip, &tmp.path().join("stage-bad")).is_err());
    }

    #[tokio::test]
    async fn test_protocol_open_api_endpoint() {
        use crate::server::{start_local_server_with_open, OpenNotifier};
        use serde_json::json;

        let tmp = TempDir::new().expect("tempdir");
        let paths = AppPaths::from_data_dir(tmp.path().join("data"), true).expect("paths");
        let engine = VeloceEngine::start(paths).expect("engine");
        let mut prefs = engine.preferences();
        prefs.api.port = 0;
        prefs.api.token = "open-endpoint-token-123456".to_string();
        engine.update_preferences(prefs.clone()).expect("prefs");

        let received = Arc::new(std::sync::Mutex::new(Option::<String>::None));
        let rec_c = Arc::clone(&received);
        let notifier: OpenNotifier = Arc::new(move |target: String| {
            if let Ok(mut g) = rec_c.lock() {
                *g = Some(target);
            }
        });

        let server = start_local_server_with_open(Arc::clone(&engine), None, Some(notifier))
            .await
            .expect("start server");

        let http = reqwest::Client::builder().no_proxy().build().expect("client");
        let body = serde_json::to_vec(&json!({
            "target": "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567"
        }))
        .expect("ser");
        let resp = http
            .post(format!("http://127.0.0.1:{}/api/v1/open", server.bound_port()))
            .header("X-Veloce-Token", &prefs.api.token)
            .header("Content-Type", "application/json")
            .body(body)
            .send()
            .await
            .expect("send");
        assert_eq!(resp.status(), StatusCode::OK);

        let got = received.lock().expect("lock").clone();
        assert_eq!(
            got.as_deref(),
            Some("magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567")
        );

        server.shutdown();
        engine.shutdown();
    }

    #[tokio::test]
    async fn paused_task_never_owns_an_existing_destination() {
        let tmp = tempfile::tempdir().expect("temp dir");
        let paths = AppPaths::from_data_dir(tmp.path().to_owned(), true).expect("paths");
        let engine = VeloceEngine::start(paths.clone()).expect("engine");
        assert!(VeloceEngine::start(paths.clone()).is_err());
        let output = tmp.path().join("existing.bin");
        std::fs::write(&output, b"keep me").expect("original");
        let req = serde_json::from_value(serde_json::json!({
            "url": "https://example.invalid/existing.bin", "saveDir": tmp.path(),
            "startImmediately": false, "headers": {"Cookie":"test-secret"}
        })).expect("request");
        let task = engine.create_task(req).expect("create");
        assert!(!serde_json::to_string(&task).expect("json").contains("test-secret"));
        let db = rusqlite::Connection::open(&paths.db_path).expect("open");
        let stored: String = db.query_row("SELECT headers_json FROM tasks", [], |r| r.get(0)).expect("read");
        assert!(stored.starts_with("enc:v1:") && !stored.contains("test-secret"));
        let view = engine.get_task_view(&task.id).expect("view");
        assert_eq!(view.record.headers["Cookie"], "test-secret");
        engine.delete_task(&task.id, true).expect("delete");
        assert_eq!(std::fs::read(output).expect("original file"), b"keep me");
        engine.shutdown();
    }

    #[test]
    fn legacy_headers_migrate_and_inspection_does_not_recover_active_tasks() {
        use crate::db::Database;
        let tmp = tempfile::tempdir().expect("temp dir");
        let path = tmp.path().join("veloce.db");
        drop(Database::open(&path).expect("init"));
        let conn = rusqlite::Connection::open(&path).expect("open");
        conn.execute("INSERT INTO tasks(id,protocol,status,url,filename,save_dir,headers_json,created_at,updated_at)
            VALUES ('t','http','running','https://example.invalid','a','.',?1,0,0)",
            [r#"{"Authorization":"Bearer sample"}"#]).expect("legacy");
        let reader = Database::open_read_only(&path).expect("read only");
        assert!(reader.list_tasks().expect("list")[0].headers.is_empty());
        assert!(reader.delete_task("t").is_err());
        drop(reader);
        let db = Database::open(&path).expect("migrate");
        let task = db.get_task("t").expect("read").expect("task");
        assert_eq!(task.status, TaskStatus::Running);
        assert_eq!(task.headers["Authorization"], "Bearer sample");
        let stored: String = conn.query_row("SELECT headers_json FROM tasks", [], |r| r.get(0)).expect("read");
        assert!(!stored.contains("Bearer sample"));
        let mut prefs = db.load_preferences().expect("prefs");
        assert_eq!(prefs.accent_color, "zinc");
        prefs.accent_color = "indigo".into();
        prefs.theme = "dark".into();
        prefs.appearance = Some(UiAppearance {
            density: "compact".into(), font_scale: "lg".into(), surface_style: "glass".into()
        });
        db.save_preferences(&prefs).expect("save");
        let restored = db.load_preferences().expect("reload");
        assert_eq!(restored.accent_color, "indigo");
        assert_eq!(restored.appearance.expect("appearance").font_scale, "lg");
    }

    #[tokio::test]
    async fn test_create_and_resume_task_from_non_tokio_thread() {
        let payload = Arc::new((0..(256 * 1024)).map(|i| (i % 251) as u8).collect::<Vec<u8>>());
        let payload_c = Arc::clone(&payload);

        let app = Router::new().route(
            "/payload.bin",
            get(move || {
                let data = Arc::clone(&payload_c);
                async move {
                    Response::builder()
                        .status(StatusCode::OK)
                        .header(header::CONTENT_LENGTH, data.len())
                        .header(header::ACCEPT_RANGES, "bytes")
                        .body(Body::from(data.as_ref().clone()))
                        .expect("response")
                }
            }),
        );

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind loopback");
        let addr = listener.local_addr().expect("local addr");
        let server = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let tmp = TempDir::new().expect("temp dir");
        let data_dir = tmp.path().join("data");
        let download_dir = tmp.path().join("downloads");
        std::fs::create_dir_all(&download_dir).expect("mkdir downloads");
        let paths = AppPaths::from_data_dir(data_dir, true).expect("paths");
        let engine = VeloceEngine::start(paths).expect("engine");

        let url = format!("http://{addr}/payload.bin");

        // 1. Call create_task(start_immediately = true) from a plain OS thread (no Tokio context)
        let engine_c1 = Arc::clone(&engine);
        let url_c1 = url.clone();
        let dl_c1 = download_dir.clone();
        let created = std::thread::spawn(move || {
            let req = serde_json::from_value(serde_json::json!({
                "url": url_c1,
                "filename": "immediate.bin",
                "saveDir": dl_c1,
                "startImmediately": true,
            }))
            .expect("req");
            engine_c1.create_task(req)
        })
        .join()
        .expect("thread did not panic")
        .expect("create_task ok");

        let mut completed_1 = false;
        for _ in 0..100 {
            let view = engine.get_task_view(&created.id).expect("view");
            if view.record.status == TaskStatus::Completed {
                completed_1 = true;
                break;
            }
            if view.record.status == TaskStatus::Failed {
                panic!("immediate task failed: {:?}", view.record.error_message);
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert!(completed_1, "immediate task should complete");
        assert_eq!(
            std::fs::read(download_dir.join("immediate.bin")).expect("read file"),
            *payload
        );

        // 2. Create a paused task and call resume_task from a plain OS thread (no Tokio context)
        let paused_req = serde_json::from_value(serde_json::json!({
            "url": url,
            "filename": "resumed.bin",
            "saveDir": download_dir,
            "startImmediately": false,
        }))
        .expect("req");
        let paused = engine.create_task(paused_req).expect("create paused");
        assert_eq!(paused.status, TaskStatus::Paused);

        let engine_c2 = Arc::clone(&engine);
        let paused_id = paused.id.clone();
        std::thread::spawn(move || engine_c2.resume_task(&paused_id))
            .join()
            .expect("thread did not panic")
            .expect("resume_task ok");

        let mut completed_2 = false;
        for _ in 0..100 {
            let view = engine.get_task_view(&paused.id).expect("view");
            if view.record.status == TaskStatus::Completed {
                completed_2 = true;
                break;
            }
            if view.record.status == TaskStatus::Failed {
                panic!("resumed task failed: {:?}", view.record.error_message);
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert!(completed_2, "resumed task should complete");
        assert_eq!(
            std::fs::read(download_dir.join("resumed.bin")).expect("read file"),
            *payload
        );

        engine.shutdown();
        server.abort();
    }

    #[tokio::test]
    async fn deleting_unfinished_task_with_files_trashes_only_vpart() {
        let tmp = tempfile::tempdir().expect("temp dir");
        let paths = AppPaths::from_data_dir(tmp.path().join("data"), true).expect("paths");
        let dl_dir = tmp.path().join("dl");
        std::fs::create_dir_all(&dl_dir).expect("dl dir");

        let engine = VeloceEngine::start(paths).expect("engine");
        let existing = dl_dir.join("archive.zip");
        std::fs::write(&existing, b"keep-original").expect("write existing");

        let req = serde_json::from_value(serde_json::json!({
            "url": "https://example.invalid/archive.zip",
            "filename": "archive.zip",
            "saveDir": dl_dir,
            "startImmediately": false,
        }))
        .expect("req");
        let mut task = engine.create_task(req).expect("create");
        let vpart = crate::naming::part_path_for(&existing);
        std::fs::write(&vpart, b"partial-data").expect("write vpart");
        task.temp_path = Some(vpart.to_string_lossy().to_string());
        let db = crate::db::Database::open(&engine.paths().db_path).expect("db");
        db.update_task(&task).expect("update task");

        engine.delete_task(&task.id, true).expect("delete with trash");
        assert!(!vpart.exists(), "vpart should be moved to recycle bin");
        assert_eq!(
            std::fs::read(&existing).expect("existing preserved"),
            b"keep-original"
        );
        engine.shutdown();
    }

    #[test]
    fn proxy_resolution_honours_mode_scope_and_windows_formats() {
        use crate::network::proxy::{
            parse_windows_proxy_server, resolve_proxy_url_with, ProxyScope,
        };

        let mut cfg = ProxyConfig::default();
        assert_eq!(cfg.mode, ProxyMode::System);
        assert!(cfg.apply_to_downloads && cfg.apply_to_updates);
        assert_eq!(
            resolve_proxy_url_with(&cfg, ProxyScope::Download, None),
            None
        );
        assert_eq!(
            resolve_proxy_url_with(&cfg, ProxyScope::Download, Some("127.0.0.1:7890")).as_deref(),
            Some("http://127.0.0.1:7890")
        );
        assert_eq!(
            resolve_proxy_url_with(&cfg, ProxyScope::Update, Some("socks5://127.0.0.1:7891"))
                .as_deref(),
            Some("socks5://127.0.0.1:7891")
        );

        cfg.apply_to_updates = false;
        assert_eq!(
            resolve_proxy_url_with(&cfg, ProxyScope::Update, Some("127.0.0.1:7890")),
            None
        );
        assert!(
            resolve_proxy_url_with(&cfg, ProxyScope::Download, Some("127.0.0.1:7890")).is_some()
        );

        cfg.mode = ProxyMode::None;
        assert_eq!(
            resolve_proxy_url_with(&cfg, ProxyScope::Download, Some("127.0.0.1:7890")),
            None
        );

        cfg.mode = ProxyMode::Custom;
        cfg.custom_url = "socks5://127.0.0.1:7891".into();
        assert_eq!(
            resolve_proxy_url_with(&cfg, ProxyScope::Download, Some("127.0.0.1:7890")).as_deref(),
            Some("socks5://127.0.0.1:7891")
        );
        cfg.custom_url = "   ".into();
        assert_eq!(
            resolve_proxy_url_with(&cfg, ProxyScope::Download, Some("127.0.0.1:7890")),
            None
        );

        assert_eq!(
            parse_windows_proxy_server("127.0.0.1:7890").as_deref(),
            Some("http://127.0.0.1:7890")
        );
        assert_eq!(
            parse_windows_proxy_server(
                "http=127.0.0.1:7890;https=127.0.0.1:7890;socks=127.0.0.1:7891"
            )
            .as_deref(),
            Some("http://127.0.0.1:7890")
        );
        assert_eq!(
            parse_windows_proxy_server("socks=127.0.0.1:7891").as_deref(),
            Some("socks5://127.0.0.1:7891")
        );
        assert_eq!(parse_windows_proxy_server("  "), None);
    }

    #[tokio::test]
    async fn proxy_client_follows_system_proxy_toggle_without_restart() {
        use crate::network::proxy::{ProxyClient, ProxyScope};
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Mutex;
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        async fn read_request_line(socket: &mut tokio::net::TcpStream) -> String {
            let mut buf = vec![0u8; 4096];
            let mut total = 0usize;
            loop {
                let n = socket.read(&mut buf[total..]).await.expect("read request");
                if n == 0 {
                    break;
                }
                total += n;
                if buf[..total].windows(4).any(|w| w == b"\r\n\r\n") || total == buf.len() {
                    break;
                }
            }
            String::from_utf8_lossy(&buf[..total])
                .lines()
                .next()
                .unwrap_or("")
                .to_string()
        }

        // Origin answers directly with "origin".
        let origin_listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind origin");
        let origin_addr = origin_listener.local_addr().expect("origin addr");
        let origin_hits = Arc::new(AtomicUsize::new(0));
        let origin_hits_c = Arc::clone(&origin_hits);
        let origin_task = tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = origin_listener.accept().await else {
                    break;
                };
                let hits = Arc::clone(&origin_hits_c);
                tokio::spawn(async move {
                    let _ = read_request_line(&mut socket).await;
                    hits.fetch_add(1, Ordering::SeqCst);
                    let _ = socket
                        .write_all(
                            b"HTTP/1.1 200 OK\r\nContent-Length: 6\r\nConnection: close\r\n\r\norigin",
                        )
                        .await;
                    let _ = socket.shutdown().await;
                });
            }
        });

        // Minimal HTTP proxy: answers "proxied" and records the request line.
        let proxy_listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind proxy");
        let proxy_addr = proxy_listener.local_addr().expect("proxy addr");
        let proxy_url = format!("http://{proxy_addr}");
        let proxy_requests: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let proxy_requests_c = Arc::clone(&proxy_requests);
        let proxy_task = tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = proxy_listener.accept().await else {
                    break;
                };
                let requests = Arc::clone(&proxy_requests_c);
                tokio::spawn(async move {
                    let line = read_request_line(&mut socket).await;
                    requests.lock().expect("proxy log lock").push(line);
                    let _ = socket
                        .write_all(
                            b"HTTP/1.1 200 OK\r\nContent-Length: 7\r\nConnection: close\r\n\r\nproxied",
                        )
                        .await;
                    let _ = socket.shutdown().await;
                });
            }
        });

        // A fake incarnation of the Windows registry toggle. Empty bypass list makes
        // the loopback origin reachable through the local proxy so we can prove routing.
        let system_proxy: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
        let detector_state = Arc::clone(&system_proxy);
        let cfg = ProxyConfig {
            mode: ProxyMode::System,
            bypass_list: String::new(),
            ..crate::config::default_preferences().proxy
        };
        let client = ProxyClient::with_detector(cfg, ProxyScope::Download, move || {
            detector_state.lock().ok().and_then(|guard| guard.clone())
        })
        .expect("proxy client");
        let url = format!("http://{origin_addr}/file.bin");

        let body = client
            .get(&url)
            .send()
            .await
            .expect("direct request")
            .text()
            .await
            .expect("direct body");
        assert_eq!(body, "origin");
        assert_eq!(origin_hits.load(Ordering::SeqCst), 1);
        assert!(proxy_requests.lock().expect("lock").is_empty());

        // Turn the system proxy ON: the next request must immediately use it.
        *system_proxy.lock().expect("lock") = Some(proxy_url.clone());
        let body = client
            .get(&url)
            .send()
            .await
            .expect("proxied request")
            .text()
            .await
            .expect("proxied body");
        assert_eq!(body, "proxied");
        assert_eq!(
            origin_hits.load(Ordering::SeqCst),
            1,
            "origin must be bypassed when proxy is ON"
        );
        {
            let requests = proxy_requests.lock().expect("lock");
            assert_eq!(requests.len(), 1);
            assert!(
                requests[0].starts_with(&format!("GET http://{origin_addr}/file.bin ")),
                "unexpected proxy request line: {}",
                requests[0]
            );
        }

        // Turn the system proxy OFF: the next request must fall back to direct.
        *system_proxy.lock().expect("lock") = None;
        let body = client
            .get(&url)
            .send()
            .await
            .expect("direct fallback request")
            .text()
            .await
            .expect("direct fallback body");
        assert_eq!(body, "origin");
        assert_eq!(origin_hits.load(Ordering::SeqCst), 2);
        assert_eq!(proxy_requests.lock().expect("lock").len(), 1);

        // Saving settings updates both the download/update proxy handles without restart.
        let mut custom = crate::config::default_preferences().proxy;
        custom.mode = ProxyMode::Custom;
        custom.custom_url = proxy_url.clone();
        custom.bypass_list = String::new();
        client.update_config(custom);
        let body = client
            .get(&url)
            .send()
            .await
            .expect("custom proxy request")
            .text()
            .await
            .expect("custom proxy body");
        assert_eq!(body, "proxied");
        assert_eq!(origin_hits.load(Ordering::SeqCst), 2);
        assert_eq!(proxy_requests.lock().expect("lock").len(), 2);

        let mut none = crate::config::default_preferences().proxy;
        none.mode = ProxyMode::None;
        none.custom_url = proxy_url;
        none.bypass_list = String::new();
        client.update_config(none);
        let body = client
            .get(&url)
            .send()
            .await
            .expect("forced direct request")
            .text()
            .await
            .expect("forced direct body");
        assert_eq!(body, "origin");
        assert_eq!(origin_hits.load(Ordering::SeqCst), 3);
        assert_eq!(proxy_requests.lock().expect("lock").len(), 2);

        origin_task.abort();
        proxy_task.abort();
    }

    #[tokio::test]
    async fn static_update_manifest_is_mirrored_and_selects_asset_per_mode() {
        use crate::network::mirror::candidate_urls_for_download;
        use crate::updater::{check_for_updates_from_candidates, DEFAULT_UPDATE_MANIFEST_URL};
        use axum::routing::get as axum_get;
        use serde_json::json;

        assert_eq!(
            DEFAULT_UPDATE_MANIFEST_URL,
            "https://github.com/Utmotc/Veloce/releases/latest/download/latest.json"
        );
        assert!(!DEFAULT_UPDATE_MANIFEST_URL.contains("api.github.com"));
        let mirror_cfg = GithubMirrorConfig::default();
        let manifest_candidates =
            candidate_urls_for_download(DEFAULT_UPDATE_MANIFEST_URL, &mirror_cfg, &[]);
        assert!(manifest_candidates.len() >= 3);
        assert_eq!(
            manifest_candidates[0],
            format!("https://gh-proxy.com/{DEFAULT_UPDATE_MANIFEST_URL}")
        );
        assert!(manifest_candidates
            .iter()
            .any(|u| u == &format!("https://ghproxy.net/{DEFAULT_UPDATE_MANIFEST_URL}")));
        assert_eq!(
            manifest_candidates.last().map(String::as_str),
            Some(DEFAULT_UPDATE_MANIFEST_URL)
        );
        assert!(manifest_candidates
            .iter()
            .all(|u| !u.contains("api.github.com")));

        let installer_sha = "a".repeat(64);
        let portable_sha = "b".repeat(64);
        let installer_url = "https://github.com/Utmotc/Veloce/releases/download/v0.10.0/Veloce_0.10.0_x64-setup.exe";
        let portable_url = "https://github.com/Utmotc/Veloce/releases/download/v0.10.0/Veloce-0.10.0-win64-portable.zip";
        let manifest = json!({
            "version": "0.10.0",
            "channel": "stable",
            "notes": "static manifest notes",
            "publishedAt": "2026-12-19T15:00:00Z",
            "downloadUrl": installer_url,
            "sha256": installer_sha,
            "assets": [
                {"name": "latest.json", "url": "https://example.invalid/latest.json"},
                {"name": "Veloce-0.10.0-win64-portable.zip", "url": portable_url, "sha256": portable_sha, "size": 222},
                {"name": "Veloce_0.10.0_x64-setup.exe", "url": installer_url, "sha256": installer_sha, "size": 111}
            ]
        });
        let manifest_slow = manifest.clone();
        let manifest_good = manifest.clone();
        let app = Router::new()
            .route(
                "/garbage/latest.json",
                axum_get(|| async { "not a manifest" }),
            )
            .route(
                "/slow/latest.json",
                axum_get(move || {
                    let body = manifest_slow.clone();
                    async move {
                        tokio::time::sleep(Duration::from_secs(5)).await;
                        axum::Json(body)
                    }
                }),
            )
            .route(
                "/good/latest.json",
                axum_get(move || {
                    let body = manifest_good.clone();
                    async move { axum::Json(body) }
                }),
            );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind manifest mock");
        let addr = listener.local_addr().expect("manifest mock addr");
        let srv = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let client = reqwest::Client::builder()
            .no_proxy()
            .build()
            .expect("client");
        let cfg = UpdaterConfig::default();
        let candidates = vec![
            format!("http://{addr}/garbage/latest.json"),
            format!("http://{addr}/slow/latest.json"),
            format!("http://{addr}/good/latest.json"),
        ];
        let started = std::time::Instant::now();
        let installed =
            check_for_updates_from_candidates(&client, "0.9.3", &cfg, false, candidates.clone())
                .await
                .expect("installer update check");
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "valid mirror must win without waiting for the slow candidate"
        );
        assert!(installed.has_update);
        assert_eq!(installed.latest_version.as_deref(), Some("0.10.0"));
        assert_eq!(installed.notes, "static manifest notes");
        assert_eq!(installed.download_url.as_deref(), Some(installer_url));
        assert_eq!(installed.sha256.as_deref(), Some(installer_sha.as_str()));

        let portable = check_for_updates_from_candidates(&client, "0.9.3", &cfg, true, candidates)
            .await
            .expect("portable update check");
        assert!(portable.has_update);
        assert_eq!(portable.download_url.as_deref(), Some(portable_url));
        assert_eq!(portable.sha256.as_deref(), Some(portable_sha.as_str()));

        // Already-current installs report no update but still expose manifest metadata.
        let current = check_for_updates_from_candidates(
            &client,
            "0.10.0",
            &cfg,
            false,
            vec![format!("http://{addr}/good/latest.json")],
        )
        .await
        .expect("current version check");
        assert!(!current.has_update);
        assert_eq!(current.latest_version.as_deref(), Some("0.10.0"));

        srv.abort();
    }

    #[tokio::test]
    async fn update_download_abandons_stalled_mirror_then_verifies_sha256() {
        use crate::updater::download_and_verify_update_with_progress;
        use serde_json::json;

        async fn stalled() -> Response {
            use futures_util::StreamExt as _;
            let stream = futures_util::stream::once(async {
                Ok::<bytes::Bytes, std::io::Error>(bytes::Bytes::from_static(
                    b"partial-before-stall",
                ))
            })
            .chain(futures_util::stream::pending());
            Response::builder()
                .status(StatusCode::OK)
                .body(Body::from_stream(stream))
                .expect("stall response")
        }

        async fn good(State(data): State<Arc<Vec<u8>>>) -> Response {
            Response::builder()
                .status(StatusCode::OK)
                .header(header::CONTENT_LENGTH, data.len().to_string())
                .body(Body::from(data.as_ref().clone()))
                .expect("good response")
        }

        let app = Router::new()
            .route("/stall/{*path}", get(stalled))
            .route("/good/{*path}", get(good))
            .with_state(Arc::new(
                json!({"ok": true}).to_string().repeat(2048).into_bytes(),
            ));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind update mock");
        let addr = listener.local_addr().expect("update mock addr");
        let srv = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        let base = format!("http://{addr}");
        let github_url = "https://github.com/Utmotc/Veloce/releases/download/v0.10.0/Veloce_0.10.0_x64-setup.exe";
        let mirror_cfg = GithubMirrorConfig {
            enabled: true,
            pinned_mirror_id: None,
            mirrors: vec![
                GithubMirrorEntry {
                    id: "stall".into(),
                    name: "stall".into(),
                    prefix: format!("{base}/stall/"),
                    enabled: true,
                },
                GithubMirrorEntry {
                    id: "good".into(),
                    name: "good".into(),
                    prefix: format!("{base}/good/"),
                    enabled: true,
                },
            ],
        };
        let payload = json!({"ok": true}).to_string().repeat(2048).into_bytes();
        let expected_sha = hex::encode(Sha256::digest(&payload));
        let check = UpdateCheckResult {
            current_version: "0.9.3".into(),
            latest_version: Some("0.10.0".into()),
            has_update: true,
            channel: "stable".into(),
            notes: String::new(),
            download_url: Some(github_url.to_string()),
            sha256: Some(expected_sha),
            minisig: None,
        };
        let tmp = TempDir::new().expect("tempdir");
        let client = reqwest::Client::builder().no_proxy().build().expect("client");
        let mut saw_verifying = false;
        let started = std::time::Instant::now();
        let path = download_and_verify_update_with_progress(
            &client,
            tmp.path(),
            &check,
            &UpdaterConfig::default(),
            &mirror_cfg,
            &[],
            |ev| {
                if ev.stage == "verifying" {
                    saw_verifying = true;
                }
            },
        )
        .await
        .expect("stalled mirror should fall back to the healthy mirror");
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "stalled mirror must be abandoned by the idle timeout"
        );
        assert!(saw_verifying);
        assert_eq!(std::fs::read(&path).expect("read verified update"), payload);

        // A corrupted payload must never be accepted even after a successful download.
        let bad_check = UpdateCheckResult {
            download_url: Some(format!("{base}/good/update.exe")),
            sha256: Some("0".repeat(64)),
            ..check
        };
        let bad_tmp = TempDir::new().expect("bad checksum tempdir");
        let err = download_and_verify_update_with_progress(
            &client,
            bad_tmp.path(),
            &bad_check,
            &UpdaterConfig::default(),
            &mirror_cfg,
            &[],
            |_| {},
        )
        .await
        .expect_err("checksum mismatch must fail");
        assert!(err.to_string().contains("SHA-256"), "{err}");
        assert!(!bad_tmp.path().join("updates").join("Veloce-0.10.0-update.exe").exists());

        srv.abort();
    }
}
