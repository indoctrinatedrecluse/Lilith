use reqwest::blocking::Client;
use reqwest::header::{CONTENT_RANGE, ETAG, IF_RANGE, LAST_MODIFIED, RANGE};
use reqwest::StatusCode;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::{self, BufRead, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const V: u8 = 1;
const RUNNING: u8 = 0;
const PAUSED: u8 = 1;
const CANCELLED: u8 = 2;

#[derive(Deserialize)]
struct Request {
    #[serde(default)] v: u8,
    #[serde(default)] id: u64,
    #[serde(default)] cmd: String,
    #[serde(default)] operation_id: u64,
    #[serde(default)] url: String,
    #[serde(default)] path: String,
}

#[derive(Default, Deserialize, Serialize)]
struct PartMeta {
    url: String,
    etag: Option<String>,
    last_modified: Option<String>,
    total_bytes: u64,
}

struct Transfer {
    control: Arc<AtomicU8>,
    total: Arc<AtomicU64>,
    url: String,
    path: String,
}

type Transfers = Arc<Mutex<HashMap<u64, Transfer>>>;
type Output = Arc<Mutex<io::Stdout>>;

fn timestamp_ms() -> u128 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis()
}

fn emit(out: &Output, value: Value) {
    if let Ok(mut stdout) = out.lock() {
        let _ = serde_json::to_writer(&mut *stdout, &value);
        let _ = stdout.write_all(b"\n");
        let _ = stdout.flush();
    }
}

fn event(out: &Output, id: u64, phase: &str, done: u64, total: u64, rate: u64, code: &str) {
    emit(out, json!({"v":V,"id":id,"type":"event","operation_id":id,
        "kind":"download","phase":phase,"completed_units":done,"total_units":total,
        "rate_bps":rate,"timestamp_ms":timestamp_ms(),"error_code":code}));
}

fn error(out: &Output, id: u64, code: &str, message: impl ToString) {
    emit(out, json!({"v":V,"id":id,"type":"error","code":code,"message":message.to_string()}));
}

fn is_allowed_url(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

/// Parses the starting byte offset and optional total size from a `Content-Range` header:
/// `bytes <start>-<end>/<total|*>`.
fn parse_content_range(header_val: &str) -> Option<(u64, Option<u64>)> {
    let rest = header_val.trim().strip_prefix("bytes ")?;
    let (range_part, total_part) = rest.split_once('/')?;
    let (start_s, _) = range_part.split_once('-')?;
    let start = start_s.trim().parse::<u64>().ok()?;
    let total = if total_part.trim() == "*" {
        None
    } else {
        total_part.trim().parse::<u64>().ok()
    };
    Some((start, total))
}

fn meta_path_for(part: &Path) -> PathBuf {
    PathBuf::from(format!("{}.meta", part.display()))
}

fn read_part_meta(part: &Path) -> Option<PartMeta> {
    let raw = fs::read_to_string(meta_path_for(part)).ok()?;
    serde_json::from_str::<PartMeta>(&raw).ok()
}

fn write_part_meta(part: &Path, meta: &PartMeta) {
    if let Ok(text) = serde_json::to_string(meta) {
        let _ = fs::write(meta_path_for(part), text);
    }
}

fn remove_part_meta(part: &Path) {
    let _ = fs::remove_file(meta_path_for(part));
}

fn commit_part(part: &Path, dest: &Path) -> io::Result<()> {
    match fs::rename(part, dest) {
        Ok(()) => Ok(()),
        Err(e) if dest.exists() && e.kind() == io::ErrorKind::AlreadyExists => {
            // Replace destination only after `.part` is fully flushed and closed.
            let backup = PathBuf::from(format!("{}.bak", dest.display()));
            let _ = fs::remove_file(&backup);
            fs::rename(dest, &backup)?;
            match fs::rename(part, dest) {
                Ok(()) => {
                    let _ = fs::remove_file(&backup);
                    Ok(())
                }
                Err(rename_err) => {
                    let _ = fs::rename(&backup, dest);
                    Err(rename_err)
                }
            }
        }
        Err(e) => Err(e),
    }
}

fn build_client() -> Result<Client, reqwest::Error> {
    Client::builder()
        .connect_timeout(Duration::from_secs(20))
        .timeout(Duration::from_secs(120))
        .build()
}

fn run_download(
    client: Option<Client>,
    id: u64,
    url: String,
    dest: String,
    ctl: Arc<AtomicU8>,
    total_out: Arc<AtomicU64>,
    out: Output,
) {
    if !is_allowed_url(&url) {
        event(&out, id, "failed", 0, 0, 0, "bad_arg");
        error(&out, id, "bad_arg", "only http:// and https:// URLs are supported");
        return;
    }

    let part = PathBuf::from(format!("{dest}.part"));
    let dest_path = PathBuf::from(&dest);
    event(&out, id, "preparing", 0, 0, 0, "");

    let client = match client {
        Some(c) => c,
        None => match build_client() {
            Ok(c) => c,
            Err(e) => {
                event(&out, id, "failed", 0, 0, 0, "network_error");
                error(&out, id, "network_error", e);
                return;
            }
        },
    };

    let existing_meta = read_part_meta(&part);
    let mut done = fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
    // If sidecar metadata exists and belongs to a different URL, start fresh instead of corrupting.
    if let Some(meta) = &existing_meta {
        if meta.url != url {
            done = 0;
        }
    }

    let mut req = client.get(&url);
    if done > 0 {
        req = req.header(RANGE, format!("bytes={done}-"));
        if let Some(meta) = &existing_meta {
            if let Some(validator) = meta.etag.as_deref().or(meta.last_modified.as_deref()) {
                req = req.header(IF_RANGE, validator);
            }
        }
    }

    let mut response = match req.send() {
        Ok(r) => r,
        Err(e) => {
            event(&out, id, "failed", done, 0, 0, "network_error");
            error(&out, id, "network_error", e);
            return;
        }
    };

    // Handle 416 Range Not Satisfiable explicitly: restart from byte 0 once if `.part` was oversized/stale.
    if done > 0 && response.status() == StatusCode::RANGE_NOT_SATISFIABLE {
        done = 0;
        remove_part_meta(&part);
        response = match client.get(&url).send() {
            Ok(r) => r,
            Err(e) => {
                event(&out, id, "failed", 0, 0, 0, "network_error");
                error(&out, id, "network_error", e);
                return;
            }
        };
    }

    let mut total: u64 = 0;
    if done > 0 {
        if response.status() == StatusCode::PARTIAL_CONTENT {
            let valid_range = response
                .headers()
                .get(CONTENT_RANGE)
                .and_then(|v| v.to_str().ok())
                .and_then(parse_content_range);
            match valid_range {
                Some((start, range_total)) if start == done => {
                    total = range_total
                        .or_else(|| response.content_length().map(|n| n + done))
                        .unwrap_or(0);
                }
                _ => {
                    // Server returned unexpected Content-Range; restart cleanly from 0.
                    done = 0;
                    remove_part_meta(&part);
                    response = match client.get(&url).send() {
                        Ok(r) => r,
                        Err(e) => {
                            event(&out, id, "failed", 0, 0, 0, "network_error");
                            error(&out, id, "network_error", e);
                            return;
                        }
                    };
                }
            }
        } else {
            // Server ignored Range (e.g. 200 OK or validator mismatch); overwrite `.part` from 0.
            done = 0;
        }
    }

    if !response.status().is_success() {
        let status = response.status().as_u16();
        event(&out, id, "failed", done, total, 0, "http_status");
        error(&out, id, "http_status", format!("HTTP {status}"));
        return;
    }

    if total == 0 {
        total = response.content_length().map(|n| n + done).unwrap_or(0);
    }
    total_out.store(total, Ordering::Release);

    if let Some(parent) = part.parent() {
        if !parent.as_os_str().is_empty() {
            if let Err(e) = fs::create_dir_all(parent) {
                event(&out, id, "failed", done, total, 0, "io_error");
                error(&out, id, "io_error", e);
                return;
            }
        }
    }

    let etag = response.headers().get(ETAG).and_then(|v| v.to_str().ok()).map(str::to_owned);
    let last_modified = response.headers().get(LAST_MODIFIED).and_then(|v| v.to_str().ok()).map(str::to_owned);
    write_part_meta(&part, &PartMeta { url: url.clone(), etag, last_modified, total_bytes: total });

    let open = if done == 0 {
        OpenOptions::new().create(true).write(true).truncate(true).open(&part)
    } else {
        OpenOptions::new().create(true).append(true).open(&part)
    };
    let mut file = match open {
        Ok(f) => f,
        Err(e) => {
            event(&out, id, "failed", done, total, 0, "io_error");
            error(&out, id, "io_error", e);
            return;
        }
    };

    event(&out, id, "running", done, total, 0, "");
    let mut rate_window = Instant::now();
    let mut rate_window_bytes = done;
    let mut last_emit = Instant::now();
    let mut buf = [0u8; 64 * 1024];
    loop {
        match ctl.load(Ordering::Acquire) {
            CANCELLED => {
                event(&out, id, "cancelled", done, total, 0, "");
                return;
            }
            PAUSED => {
                event(&out, id, "paused", done, total, 0, "");
                while ctl.load(Ordering::Acquire) == PAUSED {
                    thread::sleep(Duration::from_millis(80));
                }
                if ctl.load(Ordering::Acquire) == CANCELLED {
                    event(&out, id, "cancelled", done, total, 0, "");
                    return;
                }
                event(&out, id, "running", done, total, 0, "");
            }
            _ => {}
        }
        let n = match response.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) => {
                event(&out, id, "failed", done, total, 0, "network_error");
                error(&out, id, "network_error", e);
                return;
            }
        };
        if let Err(e) = file.write_all(&buf[..n]) {
            event(&out, id, "failed", done, total, 0, "io_error");
            error(&out, id, "io_error", e);
            return;
        }
        done += n as u64;
        if last_emit.elapsed() >= Duration::from_millis(100) {
            let elapsed = rate_window.elapsed().as_secs_f64();
            let rate = if elapsed > 0.0 {
                ((done - rate_window_bytes) as f64 / elapsed) as u64
            } else {
                0
            };
            event(&out, id, "running", done, total, rate, "");
            last_emit = Instant::now();
            rate_window = Instant::now();
            rate_window_bytes = done;
        }
    }

    if let Err(e) = file.flush() {
        event(&out, id, "failed", done, total, 0, "io_error");
        error(&out, id, "io_error", e);
        return;
    }
    drop(file);
    if let Err(e) = commit_part(&part, &dest_path) {
        event(&out, id, "failed", done, total, 0, "io_error");
        error(&out, id, "io_error", e);
        return;
    }
    remove_part_meta(&part);
    event(&out, id, "completed", done, if total == 0 { done } else { total }, 0, "");
    emit(&out, json!({"v":V,"id":id,"type":"ok","message":"download completed","path":dest}));
}

fn handle(req: Request, client: &Option<Client>, transfers: &Transfers, out: &Output) -> bool {
    if req.v != V {
        error(out, req.id, "protocol_version", "expected v: 1");
        return true;
    }
    match req.cmd.as_str() {
        "ping" => emit(out, json!({"v":V,"id":req.id,"type":"ok","message":"pong v1"})),
        "download_start" => {
            if req.url.is_empty() || req.path.is_empty() {
                error(out, req.id, "bad_arg", "url and path are required");
                return true;
            }
            if !is_allowed_url(&req.url) {
                error(out, req.id, "bad_arg", "only http:// and https:// URLs are supported");
                return true;
            }
            let mut map = match transfers.lock() {
                Ok(m) => m,
                Err(_) => {
                    error(out, req.id, "internal_error", "transfer registry unavailable");
                    return true;
                }
            };
            if map.contains_key(&req.id) {
                error(out, req.id, "duplicate_id", "operation_id is already active");
                return true;
            }
            let control = Arc::new(AtomicU8::new(RUNNING));
            let total = Arc::new(AtomicU64::new(0));
            map.insert(req.id, Transfer {
                control: control.clone(),
                total: total.clone(),
                url: req.url.clone(),
                path: req.path.clone(),
            });
            drop(map);
            let tr = transfers.clone();
            let o = out.clone();
            let c = client.clone();
            let url = req.url;
            let path = req.path;
            let id = req.id;
            thread::spawn(move || {
                run_download(c, id, url, path, control, total, o);
                if let Ok(mut m) = tr.lock() {
                    m.remove(&id);
                }
            });
            emit(out, json!({"v":V,"id":req.id,"type":"ok","message":"download accepted"}));
        }
        "download_pause" | "download_resume" | "download_cancel" => {
            let map = match transfers.lock() {
                Ok(m) => m,
                Err(_) => {
                    error(out, req.id, "internal_error", "transfer registry unavailable");
                    return true;
                }
            };
            if let Some(t) = map.get(&req.operation_id) {
                let val = match req.cmd.as_str() {
                    "download_pause" => PAUSED,
                    "download_resume" => RUNNING,
                    _ => CANCELLED,
                };
                t.control.store(val, Ordering::Release);
                emit(out, json!({"v":V,"id":req.id,"type":"ok","message":"control accepted"}));
            } else {
                error(out, req.id, "not_found", "operation is not active");
            }
        }
        "download_status" => {
            if let Ok(map) = transfers.lock() {
                for (id, t) in map.iter() {
                    if req.operation_id == 0 || req.operation_id == *id {
                        let phase = match t.control.load(Ordering::Acquire) {
                            PAUSED => "paused",
                            CANCELLED => "cancelled",
                            _ => "running",
                        };
                        let done = fs::metadata(format!("{}.part", t.path)).map(|m| m.len()).unwrap_or(0);
                        let total = t.total.load(Ordering::Acquire);
                        emit(out, json!({"v":V,"id":req.id,"type":"status","operation_id":id,"kind":"download","phase":phase,"completed_units":done,"total_units":total,"url":t.url,"path":t.path,"timestamp_ms":timestamp_ms()}));
                    }
                }
            }
            emit(out, json!({"v":V,"id":req.id,"type":"ok","message":"status complete"}));
        }
        "quit" => {
            emit(out, json!({"v":V,"id":req.id,"type":"ok","message":"bye"}));
            return false;
        }
        _ => error(out, req.id, "unknown_cmd", format!("unknown cmd: {}", req.cmd)),
    }
    true
}

fn main() {
    let transfers: Transfers = Arc::new(Mutex::new(HashMap::new()));
    let out = Arc::new(Mutex::new(io::stdout()));
    let client = build_client().ok();
    let args: Vec<String> = std::env::args().collect();
    if args.len() == 4 && args[1] == "--download" {
        run_download(
            client,
            1,
            args[2].clone(),
            args[3].clone(),
            Arc::new(AtomicU8::new(RUNNING)),
            Arc::new(AtomicU64::new(0)),
            out,
        );
        return;
    }
    for line in io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        let req = match serde_json::from_str::<Request>(&line) {
            Ok(r) => r,
            Err(e) => {
                error(&out, 0, "bad_json", e);
                continue;
            }
        };
        if !handle(req, &client, &transfers, &out) {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_versioned_download_start_request() {
        let req: Request = serde_json::from_str(
            r#"{"v":1,"id":17,"cmd":"download_start","url":"http://127.0.0.1/file.bin","path":"C:\\tmp\\file.bin"}"#,
        )
        .expect("valid protocol request");

        assert_eq!(req.v, V);
        assert_eq!(req.id, 17);
        assert_eq!(req.cmd, "download_start");
        assert_eq!(req.url, "http://127.0.0.1/file.bin");
        assert_eq!(req.path, "C:\\tmp\\file.bin");
    }

    #[test]
    fn transfer_control_values_are_distinct() {
        assert_ne!(RUNNING, PAUSED);
        assert_ne!(RUNNING, CANCELLED);
        assert_ne!(PAUSED, CANCELLED);
    }

    #[test]
    fn allows_only_http_and_https_urls() {
        assert!(is_allowed_url("http://127.0.0.1:8080/a.bin"));
        assert!(is_allowed_url("HTTPS://example.com/file.zip"));
        assert!(!is_allowed_url("file:///C:/Windows/System32/cmd.exe"));
        assert!(!is_allowed_url("ftp://example.com/a"));
        assert!(!is_allowed_url(""));
    }

    #[test]
    fn parses_content_range_headers() {
        assert_eq!(parse_content_range("bytes 1024-2047/4096"), Some((1024, Some(4096))));
        assert_eq!(parse_content_range("bytes 0-9/*"), Some((0, None)));
        assert_eq!(parse_content_range("items 0-9/10"), None);
    }
}
