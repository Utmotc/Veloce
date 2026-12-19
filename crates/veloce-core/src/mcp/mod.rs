use crate::engine::scheduler::VeloceEngine;
use crate::error::VeloceResult;
use crate::types::{BatchCreateRequest, CreateTaskRequest, HashAlgorithm, TaskStatus};
use serde_json::{json, Value};
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

const MCP_PROTOCOL_VERSION: &str = "2024-11-05";

fn jsonrpc_ok(id: Value, result: Value) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": result,
    })
}

fn jsonrpc_err(id: Value, code: i32, message: impl Into<String>) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {
            "code": code,
            "message": message.into(),
        }
    })
}

fn tool_result(payload: Value) -> Value {
    let text = serde_json::to_string_pretty(&payload).unwrap_or_else(|_| "{}".to_string());
    json!({
        "content": [
            {
                "type": "text",
                "text": text,
            }
        ],
        "isError": false,
    })
}

fn tool_error(message: impl Into<String>) -> Value {
    json!({
        "content": [
            {
                "type": "text",
                "text": message.into(),
            }
        ],
        "isError": true,
    })
}

fn list_tools_payload() -> Value {
    json!({
        "tools": [
            {
                "name": "resolve_url",
                "description": "Probe an HTTP/HTTPS download URL to inspect filename, byte size, resumability, and auto-categorized save directory without creating a task.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "url": { "type": "string", "description": "HTTP or HTTPS URL to probe" },
                        "referer": { "type": "string", "description": "Optional Referer header" }
                    },
                    "required": ["url"]
                }
            },
            {
                "name": "create_task",
                "description": "Create and start a high-speed multi-segment download task in Veloce.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "url": { "type": "string" },
                        "filename": { "type": "string" },
                        "saveDir": { "type": "string" },
                        "maxConnections": { "type": "integer", "minimum": 1, "maximum": 64 },
                        "speedLimitBps": { "type": "integer", "minimum": 0 },
                        "referer": { "type": "string" },
                        "autoCategorize": { "type": "boolean" }
                    },
                    "required": ["url"]
                }
            },
            {
                "name": "batch_create_tasks",
                "description": "Create multiple download tasks at once with optional rename template ({name}, {ext}, {date}, (01+1)).",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "urls": { "type": "array", "items": { "type": "string" } },
                        "saveDir": { "type": "string" },
                        "renameTemplate": { "type": "string" },
                        "maxConnections": { "type": "integer", "minimum": 1, "maximum": 64 },
                        "autoCategorize": { "type": "boolean" }
                    },
                    "required": ["urls"]
                }
            },
            {
                "name": "list_tasks",
                "description": "List download tasks stored in Veloce, optionally filtered by status.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "status": {
                            "type": "string",
                            "enum": ["queued", "probing", "running", "paused", "merging", "completed", "failed"]
                        }
                    }
                }
            },
            {
                "name": "get_task_detail",
                "description": "Get full metadata, speed, ETA, segment map, and SHA-256 digest for a task.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "taskId": { "type": "string" }
                    },
                    "required": ["taskId"]
                }
            },
            {
                "name": "control_task",
                "description": "Control a download task: pause, resume, retry, delete, or verify_hash.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "taskId": { "type": "string" },
                        "action": {
                            "type": "string",
                            "enum": ["pause", "resume", "retry", "delete", "verify_hash", "extract_archive"]
                        },
                        "deleteFiles": { "type": "boolean" },
                        "algorithm": {
                            "type": "string",
                            "enum": ["sha256", "sha512", "sha1", "md5"]
                        },
                        "expectedHash": { "type": "string" }
                    },
                    "required": ["taskId", "action"]
                }
            },
            {
                "name": "get_app_status",
                "description": "Get global Veloce status including live download speed, task counts, active speed schedule, portable mode, and API port.",
                "inputSchema": {
                    "type": "object",
                    "properties": {}
                }
            },
            {
                "name": "list_extensions",
                "description": "List installed pure-Rust boa_engine JS resolver extensions and their declared permissions.",
                "inputSchema": {
                    "type": "object",
                    "properties": {}
                }
            }
        ]
    })
}

/// Process a single MCP JSON-RPC 2.0 request. Returns `None` for notifications.
pub async fn handle_mcp_request(engine: &Arc<VeloceEngine>, req: Value) -> Option<Value> {
    let method = req.get("method").and_then(Value::as_str)?;
    let id_opt = req.get("id").cloned();

    // JSON-RPC notifications have no id and require no reply
    if method == "notifications/initialized" || method.starts_with("notifications/") {
        return None;
    }

    let id = id_opt.unwrap_or(Value::Null);
    let params = req.get("params").cloned().unwrap_or_else(|| json!({}));

    let resp = match method {
        "initialize" => jsonrpc_ok(
            id,
            json!({
                "protocolVersion": MCP_PROTOCOL_VERSION,
                "capabilities": {
                    "tools": {}
                },
                "serverInfo": {
                    "name": "veloce",
                    "version": env!("CARGO_PKG_VERSION"),
                }
            }),
        ),
        "ping" => jsonrpc_ok(id, json!({})),
        "tools/list" => jsonrpc_ok(id, list_tools_payload()),
        "tools/call" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
            let res = dispatch_tool(engine, name, args).await;
            jsonrpc_ok(id, res)
        }
        other => jsonrpc_err(id, -32601, format!("Method not found: {other}")),
    };

    Some(resp)
}

async fn dispatch_tool(engine: &Arc<VeloceEngine>, name: &str, args: Value) -> Value {
    match name {
        "resolve_url" => {
            let Some(url) = args.get("url").and_then(Value::as_str) else {
                return tool_error("Missing required argument: url");
            };
            let referer = args.get("referer").and_then(Value::as_str);
            match engine.resolve_input(url, None, referer).await {
                Ok(info) => tool_result(serde_json::to_value(info).unwrap_or_else(|_| json!({}))),
                Err(err) => tool_error(err.to_string()),
            }
        }
        "create_task" => {
            let Some(url) = args.get("url").and_then(Value::as_str) else {
                return tool_error("Missing required argument: url");
            };
            let req = CreateTaskRequest {
                url: url.to_string(),
                filename: args.get("filename").and_then(Value::as_str).map(ToString::to_string),
                browser_filename_hint: None,
                save_dir: args.get("saveDir").and_then(Value::as_str).map(ToString::to_string),
                max_connections: args.get("maxConnections").and_then(Value::as_u64).map(|v| v as u32),
                speed_limit_bps: args.get("speedLimitBps").and_then(Value::as_u64),
                headers: None,
                referer: args.get("referer").and_then(Value::as_str).map(ToString::to_string),
                auto_categorize: args.get("autoCategorize").and_then(Value::as_bool),
                start_immediately: Some(true),
                protocol: None,
                media_options: None,
                bt_options: None,
            };
            match engine.create_task(req) {
                Ok(task) => tool_result(serde_json::to_value(task).unwrap_or_else(|_| json!({}))),
                Err(err) => tool_error(err.to_string()),
            }
        }
        "batch_create_tasks" => {
            let urls: Vec<String> = args
                .get("urls")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(ToString::to_string)
                        .collect()
                })
                .unwrap_or_default();
            if urls.is_empty() {
                return tool_error("Argument 'urls' must be a non-empty array");
            }
            let req = BatchCreateRequest {
                urls,
                save_dir: args.get("saveDir").and_then(Value::as_str).map(ToString::to_string),
                rename_template: args
                    .get("renameTemplate")
                    .and_then(Value::as_str)
                    .map(ToString::to_string),
                max_connections: args.get("maxConnections").and_then(Value::as_u64).map(|v| v as u32),
                speed_limit_bps: None,
                headers: None,
                referer: None,
                auto_categorize: args.get("autoCategorize").and_then(Value::as_bool),
            };
            match engine.create_batch_tasks(req) {
                Ok(tasks) => tool_result(json!({ "count": tasks.len(), "tasks": tasks })),
                Err(err) => tool_error(err.to_string()),
            }
        }
        "list_tasks" => {
            let status_filter = args
                .get("status")
                .and_then(Value::as_str)
                .map(TaskStatus::from_db);
            match engine.get_snapshot() {
                Ok(snap) => {
                    let tasks: Vec<_> = snap
                        .tasks
                        .into_iter()
                        .filter(|t| status_filter.is_none_or(|st| t.record.status == st))
                        .collect();
                    tool_result(json!({ "count": tasks.len(), "tasks": tasks }))
                }
                Err(err) => tool_error(err.to_string()),
            }
        }
        "get_task_detail" => {
            let Some(task_id) = args.get("taskId").and_then(Value::as_str) else {
                return tool_error("Missing required argument: taskId");
            };
            match engine.get_task_view(task_id) {
                Ok(view) => tool_result(serde_json::to_value(view).unwrap_or_else(|_| json!({}))),
                Err(err) => tool_error(err.to_string()),
            }
        }
        "control_task" => {
            let Some(task_id) = args.get("taskId").and_then(Value::as_str) else {
                return tool_error("Missing required argument: taskId");
            };
            let Some(action) = args.get("action").and_then(Value::as_str) else {
                return tool_error("Missing required argument: action");
            };
            match action {
                "pause" => match engine.pause_task(task_id) {
                    Ok(()) => tool_result(json!({ "ok": true, "action": "pause", "taskId": task_id })),
                    Err(err) => tool_error(err.to_string()),
                },
                "resume" => match engine.resume_task(task_id) {
                    Ok(()) => tool_result(json!({ "ok": true, "action": "resume", "taskId": task_id })),
                    Err(err) => tool_error(err.to_string()),
                },
                "retry" => match engine.retry_task(task_id) {
                    Ok(()) => tool_result(json!({ "ok": true, "action": "retry", "taskId": task_id })),
                    Err(err) => tool_error(err.to_string()),
                },
                "delete" => {
                    let delete_files = args.get("deleteFiles").and_then(Value::as_bool).unwrap_or(false);
                    match engine.delete_task(task_id, delete_files) {
                        Ok(()) => tool_result(json!({ "ok": true, "action": "delete", "taskId": task_id, "deleteFiles": delete_files })),
                        Err(err) => tool_error(err.to_string()),
                    }
                }
                "verify_hash" => {
                    let algo = match args.get("algorithm").and_then(Value::as_str).unwrap_or("sha256") {
                        "sha512" => HashAlgorithm::Sha512,
                        "sha1" => HashAlgorithm::Sha1,
                        "md5" => HashAlgorithm::Md5,
                        _ => HashAlgorithm::Sha256,
                    };
                    let expected = args.get("expectedHash").and_then(Value::as_str).map(ToString::to_string);
                    match engine.verify_task_hash(task_id, algo, expected).await {
                        Ok(res) => tool_result(serde_json::to_value(res).unwrap_or_else(|_| json!({}))),
                        Err(err) => tool_error(err.to_string()),
                    }
                }
                "extract_archive" => match engine.extract_task_archive(task_id) {
                    Ok(res) => tool_result(serde_json::to_value(res).unwrap_or_else(|_| json!({}))),
                    Err(err) => tool_error(err.to_string()),
                },
                other => tool_error(format!("Unsupported action: {other}")),
            }
        }
        "get_app_status" => {
            let info = engine.app_info();
            match engine.get_snapshot() {
                Ok(snap) => tool_result(json!({
                    "app": info,
                    "totalDownloadBps": snap.total_download_bps,
                    "effectiveGlobalLimitBps": snap.effective_global_limit_bps,
                    "activeScheduleName": snap.active_schedule_name,
                    "ffmpeg": engine.get_ffmpeg_status(),
                    "counts": {
                        "total": snap.tasks.len(),
                        "active": snap.active_count,
                        "queued": snap.queued_count,
                        "paused": snap.paused_count,
                        "completed": snap.completed_count,
                        "failed": snap.failed_count,
                    }
                })),
                Err(err) => tool_error(err.to_string()),
            }
        }
        "list_extensions" => match engine.list_extensions() {
            Ok(exts) => tool_result(json!({ "count": exts.len(), "extensions": exts })),
            Err(err) => tool_error(err.to_string()),
        },
        other => tool_error(format!("Unknown tool: {other}")),
    }
}

/// Run the stdio MCP server (reads newline-delimited JSON-RPC from stdin, writes to stdout).
pub async fn run_stdio_mcp_server(engine: Arc<VeloceEngine>) -> VeloceResult<()> {
    let stdin = BufReader::new(tokio::io::stdin());
    let mut lines = stdin.lines();
    let mut stdout = tokio::io::stdout();

    while let Some(line) = lines.next_line().await? {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(parsed) = serde_json::from_str::<Value>(trimmed) else {
            let err_resp = jsonrpc_err(Value::Null, -32700, "Parse error");
            let mut buf = serde_json::to_vec(&err_resp)?;
            buf.push(b'\n');
            stdout.write_all(&buf).await?;
            stdout.flush().await?;
            continue;
        };

        if let Some(reply) = handle_mcp_request(&engine, parsed).await {
            let mut buf = serde_json::to_vec(&reply)?;
            buf.push(b'\n');
            stdout.write_all(&buf).await?;
            stdout.flush().await?;
        }
    }

    Ok(())
}
