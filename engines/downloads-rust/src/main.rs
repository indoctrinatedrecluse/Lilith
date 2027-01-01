use reqwest::blocking::Client;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::{self, BufRead, Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU8, Ordering};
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

struct Transfer {
    control: Arc<AtomicU8>,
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

fn run_download(id: u64, url: String, dest: String, ctl: Arc<AtomicU8>, out: Output) {
    let part = PathBuf::from(format!("{dest}.part"));
    let dest_path = PathBuf::from(&dest);
    event(&out, id, "preparing", 0, 0, 0, "");
    let mut done = fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
    let client = match Client::builder().connect_timeout(Duration::from_secs(20)).timeout(Duration::from_secs(120)).build() {
        Ok(c) => c,
        Err(e) => { event(&out,id,"failed",done,0,0,"network_error"); error(&out,id,"network_error",e); return; }
    };
    let mut req = client.get(&url);
    if done > 0 { req = req.header(reqwest::header::RANGE, format!("bytes={done}-")); }
    let mut response = match req.send() {
        Ok(r) => r,
        Err(e) => { event(&out,id,"failed",done,0,0,"network_error"); error(&out,id,"network_error",e); return; }
    };
    if done > 0 && response.status() != reqwest::StatusCode::PARTIAL_CONTENT {
        done = 0;
    }
    if !response.status().is_success() {
        let status = response.status().as_u16();
        event(&out,id,"failed",done,0,0,"http_status");
        error(&out,id,"http_status",format!("HTTP {status}"));
        return;
    }
    let total = response.content_length().map(|n| n + done).unwrap_or(0);
    if let Some(parent) = part.parent() {
        if let Err(e) = fs::create_dir_all(parent) {
            event(&out,id,"failed",done,total,0,"io_error"); error(&out,id,"io_error",e); return;
        }
    }
    let open = if done == 0 {
        OpenOptions::new().create(true).write(true).truncate(true).open(&part)
    } else {
        OpenOptions::new().create(true).append(true).open(&part)
    };
    let mut file = match open {
        Ok(f) => f,
        Err(e) => { event(&out,id,"failed",done,total,0,"io_error"); error(&out,id,"io_error",e); return; }
    };
    event(&out,id,"running",done,total,0,"");
    let mut rate_window = Instant::now();
    let mut rate_window_bytes = done;
    let mut last_emit = Instant::now();
    let mut buf = [0u8; 64 * 1024];
    loop {
        match ctl.load(Ordering::Acquire) {
            CANCELLED => { event(&out,id,"cancelled",done,total,0,""); return; }
            PAUSED => {
                event(&out,id,"paused",done,total,0,"");
                while ctl.load(Ordering::Acquire) == PAUSED { thread::sleep(Duration::from_millis(80)); }
                if ctl.load(Ordering::Acquire) == CANCELLED { event(&out,id,"cancelled",done,total,0,""); return; }
                event(&out,id,"running",done,total,0,"");
            }
            _ => {}
        }
        let n = match response.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) => { event(&out,id,"failed",done,total,0,"network_error"); error(&out,id,"network_error",e); return; }
        };
        if let Err(e) = file.write_all(&buf[..n]) {
            event(&out,id,"failed",done,total,0,"io_error"); error(&out,id,"io_error",e); return;
        }
        done += n as u64;
        if last_emit.elapsed() >= Duration::from_millis(100) {
            let elapsed = rate_window.elapsed().as_secs_f64();
            let rate = if elapsed > 0.0 { ((done - rate_window_bytes) as f64 / elapsed) as u64 } else { 0 };
            event(&out,id,"running",done,total,rate,"");
            last_emit = Instant::now();
            rate_window = Instant::now();
            rate_window_bytes = done;
        }
    }
    if let Err(e) = file.flush() {
        event(&out,id,"failed",done,total,0,"io_error"); error(&out,id,"io_error",e); return;
    }
    drop(file);
    if let Err(e) = fs::rename(&part, &dest_path) {
        event(&out,id,"failed",done,total,0,"io_error"); error(&out,id,"io_error",e); return;
    }
    event(&out,id,"completed",done,if total == 0 { done } else { total },0,"");
    emit(&out,json!({"v":V,"id":id,"type":"ok","message":"download completed","path":dest}));
}

fn handle(req: Request, transfers: &Transfers, out: &Output) -> bool {
    if req.v != V { error(out,req.id,"protocol_version","expected v: 1"); return true; }
    match req.cmd.as_str() {
        "ping" => emit(out,json!({"v":V,"id":req.id,"type":"ok","message":"pong v1"})),
        "download_start" => {
            if req.url.is_empty() || req.path.is_empty() { error(out,req.id,"bad_arg","url and path are required"); return true; }
            let mut map = match transfers.lock() { Ok(m) => m, Err(_) => { error(out,req.id,"internal_error","transfer registry unavailable"); return true; } };
            if map.contains_key(&req.id) { error(out,req.id,"duplicate_id","operation_id is already active"); return true; }
            let control = Arc::new(AtomicU8::new(RUNNING));
            map.insert(req.id,Transfer{control:control.clone(),url:req.url.clone(),path:req.path.clone()});
            drop(map);
            let tr = transfers.clone(); let o = out.clone(); let url = req.url; let path = req.path; let id=req.id;
            thread::spawn(move || { run_download(id,url,path,control,o); if let Ok(mut m)=tr.lock(){m.remove(&id);} });
            emit(out,json!({"v":V,"id":req.id,"type":"ok","message":"download accepted"}));
        }
        "download_pause" | "download_resume" | "download_cancel" => {
            let map = match transfers.lock() { Ok(m)=>m,Err(_)=>{error(out,req.id,"internal_error","transfer registry unavailable");return true;} };
            if let Some(t)=map.get(&req.operation_id) {
                let val=match req.cmd.as_str(){"download_pause"=>PAUSED,"download_resume"=>RUNNING,_=>CANCELLED};
                t.control.store(val,Ordering::Release);
                emit(out,json!({"v":V,"id":req.id,"type":"ok","message":"control accepted"}));
            } else { error(out,req.id,"not_found","operation is not active"); }
        }
        "download_status" => {
            if let Ok(map)=transfers.lock() { for (id,t) in map.iter() { if req.operation_id==0 || req.operation_id==*id {
                let phase=match t.control.load(Ordering::Acquire){PAUSED=>"paused",CANCELLED=>"cancelled",_=>"running"};
                let done=fs::metadata(format!("{}.part",t.path)).map(|m|m.len()).unwrap_or(0);
                emit(out,json!({"v":V,"id":req.id,"type":"status","operation_id":id,"kind":"download","phase":phase,"completed_units":done,"total_units":0,"url":t.url,"path":t.path,"timestamp_ms":timestamp_ms()}));
            } } }
            emit(out,json!({"v":V,"id":req.id,"type":"ok","message":"status complete"}));
        }
        "quit" => { emit(out,json!({"v":V,"id":req.id,"type":"ok","message":"bye"})); return false; }
        _ => error(out,req.id,"unknown_cmd",format!("unknown cmd: {}",req.cmd)),
    }
    true
}

fn main() {
    let transfers: Transfers=Arc::new(Mutex::new(HashMap::new()));
    let out=Arc::new(Mutex::new(io::stdout()));
    let args: Vec<String> = std::env::args().collect();
    if args.len() == 4 && args[1] == "--download" {
        run_download(1,args[2].clone(),args[3].clone(),Arc::new(AtomicU8::new(RUNNING)),out);
        return;
    }
    for line in io::stdin().lock().lines() {
        let Ok(line)=line else { break };
        let req=match serde_json::from_str::<Request>(&line) { Ok(r)=>r,Err(e)=>{error(&out,0,"bad_json",e);continue;} };
        if !handle(req,&transfers,&out) { break; }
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
}
