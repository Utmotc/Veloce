use crate::db::Database;
use crate::error::{VeloceError, VeloceResult};
use crate::types::{ExtensionManifest, ResolvedResource};
use crate::vault::CredentialVault;
use boa_engine::object::ObjectInitializer;
use boa_engine::property::Attribute;
use boa_engine::{js_string, Context, JsError, JsValue, NativeFunction, Source};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use tracing::info;
use url::Url;

const MAX_LOOP_ITERATIONS: u64 = 200_000;
const MAX_RECURSION_LIMIT: usize = 64;
const SANDBOX_TIMEOUT_SECS: u64 = 20;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolveContextPayload {
    pub raw_input: String,
    pub url: Option<String>,
    pub extraction_code: Option<String>,
}

struct SandboxHost {
    manifest: ExtensionManifest,
    client: reqwest::Client,
    db: Arc<Database>,
    vault: Arc<CredentialVault>,
    handle: tokio::runtime::Handle,
}

thread_local! {
    static HOST_CTX: RefCell<Option<SandboxHost>> = const { RefCell::new(None) };
}

struct HostGuard;

impl Drop for HostGuard {
    fn drop(&mut self) {
        HOST_CTX.with(|cell| {
            *cell.borrow_mut() = None;
        });
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct JsFetchOptions {
    #[serde(default)]
    method: Option<String>,
    #[serde(default)]
    headers: HashMap<String, String>,
    #[serde(default)]
    body: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct JsFetchResponse {
    ok: bool,
    status: u16,
    url: String,
    body: String,
    headers: HashMap<String, String>,
}

/// Returns `true` if `target_url`'s host matches at least one allowed pattern in `permissions.hosts`.
/// An empty `allowed_hosts` slice denies all network access.
pub fn host_allowed(target_url: &str, allowed_hosts: &[String]) -> bool {
    if allowed_hosts.is_empty() {
        return false;
    }
    let Ok(parsed) = Url::parse(target_url) else {
        return false;
    };
    if !matches!(parsed.scheme(), "http" | "https") {
        return false;
    }
    let Some(host) = parsed.host_str().map(str::to_ascii_lowercase) else {
        return false;
    };

    for pattern in allowed_hosts {
        let p = pattern.trim().to_ascii_lowercase();
        if p.is_empty() {
            continue;
        }
        if let Some(suffix) = p.strip_prefix("*.") {
            if host == suffix || host.ends_with(&format!(".{suffix}")) {
                return true;
            }
        } else if host == p {
            return true;
        }
    }
    false
}

fn native_http_fetch(
    _this: &JsValue,
    args: &[JsValue],
    context: &mut Context,
) -> boa_engine::JsResult<JsValue> {
    let url = args
        .first()
        .map(|v| v.to_string(context))
        .transpose()?
        .map(|s| s.to_std_string_escaped())
        .unwrap_or_default();
    let opts_str = args
        .get(1)
        .map(|v| v.to_string(context))
        .transpose()?
        .map(|s| s.to_std_string_escaped())
        .unwrap_or_else(|| "{}".to_string());

    let opts: JsFetchOptions = serde_json::from_str(&opts_str).unwrap_or_default();

    let result_json = HOST_CTX.with(|cell| -> Result<String, String> {
        let borrow = cell.borrow();
        let host = borrow
            .as_ref()
            .ok_or_else(|| "沙箱宿主上下文未初始化".to_string())?;

        if !host_allowed(&url, &host.manifest.permissions.hosts) {
            return Err(format!(
                "权限拒绝：扩展 '{}' 未声明访问主机 '{url}' 的权限",
                host.manifest.id
            ));
        }

        let method_str = opts
            .method
            .as_deref()
            .unwrap_or("GET")
            .to_ascii_uppercase();
        let method = reqwest::Method::from_bytes(method_str.as_bytes())
            .map_err(|e| format!("无效 HTTP 方法: {e}"))?;

        let mut req = host
            .client
            .request(method, &url)
            .timeout(Duration::from_secs(12));
        for (k, v) in &opts.headers {
            req = req.header(k.as_str(), v.as_str());
        }
        if let Some(body) = opts.body {
            req = req.body(body);
        }

        let resp = host
            .handle
            .block_on(req.send())
            .map_err(|e| format!("网络请求失败: {e}"))?;
        let status = resp.status().as_u16();
        let ok = resp.status().is_success();
        let final_url = resp.url().to_string();
        let mut headers = HashMap::new();
        for (k, v) in resp.headers() {
            if let Ok(vs) = v.to_str() {
                headers.insert(k.as_str().to_ascii_lowercase(), vs.to_string());
            }
        }
        let body = host
            .handle
            .block_on(resp.text())
            .map_err(|e| format!("读取响应体失败: {e}"))?;

        let payload = JsFetchResponse {
            ok,
            status,
            url: final_url,
            body,
            headers,
        };
        serde_json::to_string(&payload).map_err(|e| e.to_string())
    });

    match result_json {
        Ok(s) => Ok(JsValue::from(js_string!(s))),
        Err(msg) => Err(JsError::from_opaque(JsValue::from(js_string!(msg)))),
    }
}

fn native_vault_get_account(
    _this: &JsValue,
    args: &[JsValue],
    context: &mut Context,
) -> boa_engine::JsResult<JsValue> {
    let site_key = args
        .first()
        .map(|v| v.to_string(context))
        .transpose()?
        .map(|s| s.to_std_string_escaped())
        .unwrap_or_default();

    let result = HOST_CTX.with(|cell| -> Result<Option<String>, String> {
        let borrow = cell.borrow();
        let host = borrow
            .as_ref()
            .ok_or_else(|| "沙箱宿主上下文未初始化".to_string())?;

        let allowed = host
            .manifest
            .permissions
            .vault
            .iter()
            .any(|v| v.eq_ignore_ascii_case(&site_key));
        if !allowed {
            return Err(format!(
                "权限拒绝：扩展 '{}' 未声明访问凭据站点 '{site_key}' 的权限",
                host.manifest.id
            ));
        }

        match host.vault.get_primary_secret(&site_key) {
            Ok(Some(secret)) => serde_json::to_string(&secret)
                .map(Some)
                .map_err(|e| e.to_string()),
            Ok(None) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    });

    match result {
        Ok(Some(s)) => Ok(JsValue::from(js_string!(s))),
        Ok(None) => Ok(JsValue::null()),
        Err(msg) => Err(JsError::from_opaque(JsValue::from(js_string!(msg)))),
    }
}

fn native_storage_get(
    _this: &JsValue,
    args: &[JsValue],
    context: &mut Context,
) -> boa_engine::JsResult<JsValue> {
    let key = args
        .first()
        .map(|v| v.to_string(context))
        .transpose()?
        .map(|s| s.to_std_string_escaped())
        .unwrap_or_default();

    let result = HOST_CTX.with(|cell| -> Result<Option<String>, String> {
        let borrow = cell.borrow();
        let host = borrow
            .as_ref()
            .ok_or_else(|| "沙箱宿主上下文未初始化".to_string())?;
        if !host.manifest.permissions.storage {
            return Err(format!(
                "权限拒绝：扩展 '{}' 未声明 storage 权限",
                host.manifest.id
            ));
        }
        host.db
            .ext_storage_get(&host.manifest.id, &key)
            .map_err(|e| e.to_string())
    });

    match result {
        Ok(Some(s)) => Ok(JsValue::from(js_string!(s))),
        Ok(None) => Ok(JsValue::null()),
        Err(msg) => Err(JsError::from_opaque(JsValue::from(js_string!(msg)))),
    }
}

fn native_storage_set(
    _this: &JsValue,
    args: &[JsValue],
    context: &mut Context,
) -> boa_engine::JsResult<JsValue> {
    let key = args
        .first()
        .map(|v| v.to_string(context))
        .transpose()?
        .map(|s| s.to_std_string_escaped())
        .unwrap_or_default();
    let value_json = args
        .get(1)
        .map(|v| v.to_string(context))
        .transpose()?
        .map(|s| s.to_std_string_escaped())
        .unwrap_or_else(|| "null".to_string());

    let result = HOST_CTX.with(|cell| -> Result<(), String> {
        let borrow = cell.borrow();
        let host = borrow
            .as_ref()
            .ok_or_else(|| "沙箱宿主上下文未初始化".to_string())?;
        if !host.manifest.permissions.storage {
            return Err(format!(
                "权限拒绝：扩展 '{}' 未声明 storage 权限",
                host.manifest.id
            ));
        }
        host.db
            .ext_storage_set(&host.manifest.id, &key, &value_json)
            .map_err(|e| e.to_string())
    });

    match result {
        Ok(()) => Ok(JsValue::from(true)),
        Err(msg) => Err(JsError::from_opaque(JsValue::from(js_string!(msg)))),
    }
}

fn native_log(
    _this: &JsValue,
    args: &[JsValue],
    context: &mut Context,
) -> boa_engine::JsResult<JsValue> {
    let msg = args
        .first()
        .map(|v| v.to_string(context))
        .transpose()?
        .map(|s| s.to_std_string_escaped())
        .unwrap_or_default();
    HOST_CTX.with(|cell| {
        if let Some(host) = cell.borrow().as_ref() {
            info!(extension_id = %host.manifest.id, "[JS Extension] {msg}");
        }
    });
    Ok(JsValue::undefined())
}

const VELOCE_JS_SHIM: &str = r#"
(function() {
  const n = globalThis.__veloce_native;
  globalThis.veloce = {
    http: {
      fetch(url, opts) {
        const raw = n.httpFetch(String(url), JSON.stringify(opts || {}));
        return JSON.parse(raw);
      }
    },
    vault: {
      getAccount(siteKey) {
        const raw = n.vaultGetAccount(String(siteKey));
        return raw ? JSON.parse(raw) : null;
      }
    },
    storage: {
      get(key) {
        const raw = n.storageGet(String(key));
        return raw ? JSON.parse(raw) : null;
      },
      set(key, val) {
        return n.storageSet(String(key), JSON.stringify(val));
      }
    },
    log(...args) {
      n.log(args.map(a => (typeof a === 'string' ? a : JSON.stringify(a))).join(' '));
    }
  };
})();
"#;

pub async fn run_extension_resolve(
    manifest: ExtensionManifest,
    script_source: String,
    payload: ResolveContextPayload,
    client: reqwest::Client,
    db: Arc<Database>,
    vault: Arc<CredentialVault>,
) -> VeloceResult<ResolvedResource> {
    let handle = tokio::runtime::Handle::current();
    let payload_json = serde_json::to_string(&payload)?;
    let ext_id = manifest.id.clone();
    let ext_name = manifest.name.clone();

    let join = tokio::time::timeout(
        Duration::from_secs(SANDBOX_TIMEOUT_SECS),
        tokio::task::spawn_blocking(move || -> VeloceResult<String> {
            HOST_CTX.with(|cell| {
                *cell.borrow_mut() = Some(SandboxHost {
                    manifest,
                    client,
                    db,
                    vault,
                    handle,
                });
            });
            let _guard = HostGuard;

            let mut context = Context::default();
            context
                .runtime_limits_mut()
                .set_loop_iteration_limit(MAX_LOOP_ITERATIONS);
            context
                .runtime_limits_mut()
                .set_recursion_limit(MAX_RECURSION_LIMIT);

            let native_obj = ObjectInitializer::new(&mut context)
                .function(
                    NativeFunction::from_fn_ptr(native_http_fetch),
                    js_string!("httpFetch"),
                    2,
                )
                .function(
                    NativeFunction::from_fn_ptr(native_vault_get_account),
                    js_string!("vaultGetAccount"),
                    1,
                )
                .function(
                    NativeFunction::from_fn_ptr(native_storage_get),
                    js_string!("storageGet"),
                    1,
                )
                .function(
                    NativeFunction::from_fn_ptr(native_storage_set),
                    js_string!("storageSet"),
                    2,
                )
                .function(
                    NativeFunction::from_fn_ptr(native_log),
                    js_string!("log"),
                    1,
                )
                .build();

            context
                .register_global_property(
                    js_string!("__veloce_native"),
                    native_obj,
                    Attribute::READONLY,
                )
                .map_err(|e| VeloceError::Internal(format!("注册沙箱桥接失败: {e}")))?;

            context
                .eval(Source::from_bytes(VELOCE_JS_SHIM.as_bytes()))
                .map_err(|e| VeloceError::Internal(format!("初始化 JS 沙箱失败: {e}")))?;

            context
                .eval(Source::from_bytes(script_source.as_bytes()))
                .map_err(|e| VeloceError::Internal(format!("加载扩展脚本失败: {e}")))?;

            let invoke_js = format!(
                r#"(function() {{
                  if (typeof globalThis.onResolve !== 'function') {{
                    throw new Error('扩展缺少 onResolve(ctx) 入口函数');
                  }}
                  const res = globalThis.onResolve({payload_json});
                  return JSON.stringify(res || null);
                }})()"#
            );

            let out = context
                .eval(Source::from_bytes(invoke_js.as_bytes()))
                .map_err(|e| VeloceError::Internal(format!("执行扩展解析失败: {e}")))?;

            let json_str = out
                .to_string(&mut context)
                .map_err(|e| VeloceError::Internal(format!("读取扩展返回值失败: {e}")))?
                .to_std_string_escaped();
            Ok(json_str)
        }),
    )
    .await
    .map_err(|_| VeloceError::Internal(format!("扩展 '{ext_id}' 执行超时（超过 {SANDBOX_TIMEOUT_SECS}s）")))?;

    let json_str = join
        .map_err(|e| VeloceError::Internal(format!("扩展沙箱线程异常: {e}")))??;

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct RawResolved {
        title: Option<String>,
        #[serde(default)]
        items: Vec<crate::types::ResolvedItem>,
        note: Option<String>,
    }

    if json_str == "null" || json_str.trim().is_empty() {
        return Err(VeloceError::Internal(format!(
            "扩展 '{ext_id}' 未返回有效的解析结果"
        )));
    }

    let parsed: RawResolved = serde_json::from_str(&json_str).map_err(|e| {
        VeloceError::Internal(format!("扩展 '{ext_id}' 返回 JSON 格式无效: {e}"))
    })?;

    Ok(ResolvedResource {
        source: "extension".to_string(),
        extension_id: Some(ext_id),
        title: parsed.title.unwrap_or(ext_name),
        items: parsed.items,
        media: None,
        bt: None,
        note: parsed.note,
    })
}
