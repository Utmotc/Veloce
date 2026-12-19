use crate::types::{GithubMirrorConfig, GithubMirrorEntry, MirrorBenchmarkResult};
use futures_util::future::join_all;
use futures_util::StreamExt;
use reqwest::header::RANGE;
use std::time::{Duration, Instant};
use url::Url;

const BENCHMARK_TIMEOUT: Duration = Duration::from_secs(6);
const BENCHMARK_RANGE_BYTES: u64 = 256 * 1024;
pub const DEFAULT_GITHUB_TEST_URL: &str =
    "https://raw.githubusercontent.com/github/gitignore/main/Rust.gitignore";

/// Determine whether a URL is a GitHub download endpoint suitable for mirror acceleration.
pub fn is_github_download_url(raw_url: &str) -> bool {
    let Ok(parsed) = Url::parse(raw_url.trim()) else {
        return false;
    };
    let Some(host) = parsed.host_str().map(str::to_ascii_lowercase) else {
        return false;
    };
    if host == "raw.githubusercontent.com" || host == "objects.githubusercontent.com" {
        return true;
    }
    if host == "github.com" {
        let path = parsed.path().to_ascii_lowercase();
        return path.contains("/releases/download/")
            || path.contains("/releases/latest/download/")
            || path.contains("/archive/")
            || path.contains("/raw/")
            || path.ends_with(".zip")
            || path.ends_with(".tar.gz");
    }
    false
}

/// Rewrite a direct GitHub URL with a gh-proxy style mirror prefix.
pub fn rewrite_with_mirror(raw_url: &str, prefix: &str) -> String {
    let mut norm = prefix.trim().to_string();
    if !norm.ends_with('/') {
        norm.push('/');
    }
    format!("{norm}{}", raw_url.trim())
}

/// Concurrently benchmark all enabled GitHub mirrors and return sorted results
/// (successful mirrors first, ordered by fastest throughput then lowest latency).
pub async fn benchmark_mirrors(
    client: &reqwest::Client,
    mirrors: &[GithubMirrorEntry],
    test_url: &str,
) -> Vec<MirrorBenchmarkResult> {
    let futs = mirrors
        .iter()
        .filter(|m| m.enabled)
        .map(|m| benchmark_single_mirror(client, m, test_url));

    let mut results = join_all(futs).await;
    results.sort_by(|a, b| match (a.ok, b.ok) {
        (true, false) => std::cmp::Ordering::Less,
        (false, true) => std::cmp::Ordering::Greater,
        (true, true) => {
            let sa = a.speed_bps.unwrap_or(0);
            let sb = b.speed_bps.unwrap_or(0);
            sb.cmp(&sa)
                .then_with(|| a.latency_ms.unwrap_or(u64::MAX).cmp(&b.latency_ms.unwrap_or(u64::MAX)))
        }
        (false, false) => a.name.cmp(&b.name),
    });
    results
}

async fn benchmark_single_mirror(
    client: &reqwest::Client,
    mirror: &GithubMirrorEntry,
    test_url: &str,
) -> MirrorBenchmarkResult {
    let tested_at = chrono::Utc::now().timestamp_millis();
    let target_url = rewrite_with_mirror(test_url, &mirror.prefix);

    let probe = async {
        let start = Instant::now();
        let resp = client
            .get(&target_url)
            .header(RANGE, format!("bytes=0-{}", BENCHMARK_RANGE_BYTES - 1))
            .send()
            .await
            .map_err(|e| e.to_string())?;

        let status = resp.status();
        let latency_ms = start.elapsed().as_millis() as u64;
        if !status.is_success() {
            return Err(format!("HTTP {}", status.as_u16()));
        }

        let dl_start = Instant::now();
        let mut received = 0u64;
        let mut stream = resp.bytes_stream();
        while let Some(chunk_res) = stream.next().await {
            let chunk = chunk_res.map_err(|e| e.to_string())?;
            received += chunk.len() as u64;
            if received >= BENCHMARK_RANGE_BYTES {
                break;
            }
        }
        let dl_secs = dl_start.elapsed().as_secs_f64().max(0.001);
        let speed_bps = (received as f64 / dl_secs) as u64;
        Ok::<(u64, u64), String>((latency_ms, speed_bps))
    };

    match tokio::time::timeout(BENCHMARK_TIMEOUT, probe).await {
        Ok(Ok((latency_ms, speed_bps))) => MirrorBenchmarkResult {
            id: mirror.id.clone(),
            name: mirror.name.clone(),
            prefix: mirror.prefix.clone(),
            ok: true,
            latency_ms: Some(latency_ms),
            speed_bps: Some(speed_bps),
            error: None,
            tested_at,
        },
        Ok(Err(err)) => MirrorBenchmarkResult {
            id: mirror.id.clone(),
            name: mirror.name.clone(),
            prefix: mirror.prefix.clone(),
            ok: false,
            latency_ms: None,
            speed_bps: None,
            error: Some(err),
            tested_at,
        },
        Err(_) => MirrorBenchmarkResult {
            id: mirror.id.clone(),
            name: mirror.name.clone(),
            prefix: mirror.prefix.clone(),
            ok: false,
            latency_ms: None,
            speed_bps: None,
            error: Some("测速超时".to_string()),
            tested_at,
        },
    }
}

/// Build an ordered list of candidate download URLs with direct origin fallback at the end.
pub fn candidate_urls_for_download(
    raw_url: &str,
    cfg: &GithubMirrorConfig,
    cached_benchmarks: &[MirrorBenchmarkResult],
) -> Vec<String> {
    let trimmed = raw_url.trim().to_string();
    if !cfg.enabled || !is_github_download_url(&trimmed) {
        return vec![trimmed];
    }

    let enabled_mirrors: Vec<&GithubMirrorEntry> =
        cfg.mirrors.iter().filter(|m| m.enabled).collect();
    if enabled_mirrors.is_empty() {
        return vec![trimmed];
    }

    let mut ordered: Vec<&GithubMirrorEntry> = Vec::with_capacity(enabled_mirrors.len());

    // 1. Pinned mirror takes top priority if enabled
    if let Some(ref pinned_id) = cfg.pinned_mirror_id {
        if let Some(m) = enabled_mirrors.iter().find(|m| &m.id == pinned_id) {
            ordered.push(*m);
        }
    }

    // 2. Next add mirrors sorted by cached benchmark results (successful & fastest first)
    let mut bench_sorted: Vec<&MirrorBenchmarkResult> = cached_benchmarks
        .iter()
        .filter(|b| b.ok)
        .collect();
    bench_sorted.sort_by(|a, b| {
        b.speed_bps
            .unwrap_or(0)
            .cmp(&a.speed_bps.unwrap_or(0))
            .then_with(|| a.latency_ms.unwrap_or(u64::MAX).cmp(&b.latency_ms.unwrap_or(u64::MAX)))
    });
    for b in bench_sorted {
        if let Some(m) = enabled_mirrors.iter().find(|m| m.id == b.id) {
            if !ordered.iter().any(|existing| existing.id == m.id) {
                ordered.push(*m);
            }
        }
    }

    // 3. Append any remaining enabled mirrors in configured order
    for m in enabled_mirrors {
        if !ordered.iter().any(|existing| existing.id == m.id) {
            ordered.push(m);
        }
    }

    let mut candidates: Vec<String> = ordered
        .into_iter()
        .map(|m| rewrite_with_mirror(&trimmed, &m.prefix))
        .collect();
    // Always keep the direct origin URL as the final fallback
    candidates.push(trimmed);
    candidates
}
