//! Browser test harness: serves `ui/` and answers the same `call` command as
//! the Tauri shell over HTTP, using the real core and a real files folder
//! (target/dev-files). Not part of the app.
//! Run: `cargo run -p icon-core --example dev_server` then open http://localhost:8790
use icon_core::store::Workspace;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;

const SHIM: &str = r#"<script>window.__TAURI__={core:{invoke:async(cmd,args={})=>{const r=await fetch('/invoke',{method:'POST',body:JSON.stringify({cmd,args})});const j=await r.json();if(j.error)throw new Error(j.error);return j.ok;}}};</script>"#;

fn main() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let ui = root.join("ui");
    let dir = std::env::var("ICON_FILES").map(Into::into).unwrap_or_else(|_| root.join("target/dev-files"));
    let mut ws = Workspace::open(dir);
    let port = std::env::var("PORT").unwrap_or_else(|_| "8790".into());
    let listener = TcpListener::bind(format!("127.0.0.1:{port}")).unwrap();
    eprintln!("dev server on http://localhost:{port}, files in {}", ws.dir().display());
    for stream in listener.incoming() {
        let Ok(mut s) = stream else { continue };
        let mut r = BufReader::new(s.try_clone().unwrap());
        let mut line = String::new();
        if r.read_line(&mut line).is_err() { continue; }
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() < 2 { continue; }
        let (method, path) = (parts[0], parts[1]);
        let mut len = 0;
        loop {
            let mut h = String::new();
            if r.read_line(&mut h).is_err() { break; }
            if h.trim().is_empty() { break; }
            if let Some(v) = h.to_ascii_lowercase().strip_prefix("content-length:") { len = v.trim().parse().unwrap_or(0); }
        }
        let (ctype, body): (&str, Vec<u8>) = if method == "POST" && path == "/invoke" {
            let mut buf = vec![0; len];
            r.read_exact(&mut buf).unwrap();
            let req: Value = serde_json::from_slice(&buf).unwrap_or(Value::Null);
            // The Tauri shell's own commands; the browser has no native dialogs.
            let res = match req["cmd"].as_str().unwrap_or("") {
                "call" => ws.call(req["args"]["cmd"].as_str().unwrap_or(""), &req["args"]["args"]),
                c => Err(format!("{c} is only in the app")),
            };
            let res = match res { Ok(v) => json!({"ok": v}), Err(e) => json!({"error": e}) };
            ("application/json", res.to_string().into_bytes())
        } else {
            let file = if path == "/" { "index.html" } else { path.trim_start_matches('/') };
            let data = std::fs::read(ui.join(file)).unwrap_or_default();
            let ct = if file.ends_with(".css") { "text/css" } else if file.ends_with(".js") { "text/javascript" } else { "text/html" };
            let data = if file == "index.html" {
                String::from_utf8(data).unwrap().replacen("<script src=\"main.js\">", &format!("{SHIM}<script src=\"main.js\">"), 1).into_bytes()
            } else { data };
            (ct, data)
        };
        let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n", body.len());
        let _ = s.write_all(&body);
    }
}
