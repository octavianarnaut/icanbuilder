//! Browser test harness: serves `ui/` and answers the same commands as the
//! Tauri shell over HTTP, using the real core. Not part of the app.
//! Run: `cargo run -p icon-core --example dev_server` then open http://localhost:8790
use icon_core::{library, BoolOp, Element, Workspace};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;

fn library_json() -> Value {
    let prims: Vec<Value> = library::PRIMITIVES
        .iter()
        .map(|p| {
            let mut w = Workspace::new();
            let a = w.artboards[0].id;
            w.add_shape(a, p.id).unwrap();
            let svg: String = w.view().artboards[0].render[0].elements.iter().map(Element::to_svg).collect();
            json!({"id": p.id, "name": p.name, "category": p.category, "svg": svg,
                "directions": p.directions.allowed(), "default_direction": p.default_direction,
                "span": p.span, "min_size": library::MIN_SIZE, "max_size": p.max_size(), "size_step": library::SIZE_STEP})
        })
        .collect();
    json!({"categories": library::CATEGORIES, "primitives": prims})
}

fn call(w: &mut Workspace, cmd: &str, a: &Value) -> Result<Value, String> {
    let u = |k: &str| a[k].as_u64().unwrap_or(0) as u32;
    let f = |k: &str| a[k].as_f64().unwrap_or(0.0);
    let ab = u("artboard");
    let view = |w: &Workspace| serde_json::to_value(w.view()).unwrap();
    let e = |r: Result<(), icon_core::Error>| r.map_err(|e| e.to_string());
    match cmd {
        "get_library" => Ok(library_json()),
        "get_workspace" => Ok(view(w)),
        "add_artboard" => { w.add_artboard(); Ok(view(w)) }
        "add_shape" => { let id = w.add_shape(ab, a["primitive"].as_str().unwrap()).map_err(|e| e.to_string())?; Ok(json!([id, view(w)])) }
        "move_layers" => {
            let ids: Vec<u32> = a["ids"].as_array().unwrap().iter().map(|v| v.as_u64().unwrap() as u32).collect();
            e(w.move_layers(ab, &ids, f("dx"), f("dy")))?; Ok(view(w))
        }
        "set_direction" => { e(w.set_direction(ab, u("id"), u("direction") as u8))?; Ok(view(w)) }
        "set_size" => { e(w.set_size(ab, u("id"), a["size"].as_i64().unwrap() as i32))?; Ok(view(w)) }
        "set_visible" => { e(w.set_visible(ab, u("id"), a["visible"].as_bool().unwrap()))?; Ok(view(w)) }
        "rename" => { e(w.rename(ab, u("id"), a["name"].as_str().unwrap()))?; Ok(view(w)) }
        "rename_artboard" => { e(w.rename_artboard(ab, a["name"].as_str().unwrap()))?; Ok(view(w)) }
        "make_boolean" => { let id = w.make_boolean(ab, u("a"), u("b")).map_err(|e| e.to_string())?; Ok(json!([id, view(w)])) }
        "release_boolean" => { e(w.release_boolean(ab, u("id")))?; Ok(view(w)) }
        "swap_boolean" => { e(w.swap_boolean(ab, u("id")))?; Ok(view(w)) }
        "set_boolean" => { e(w.set_boolean(ab, u("id"), BoolOp::Subtract, f("gap")))?; Ok(view(w)) }
        "delete_layers" => {
            for id in a["ids"].as_array().unwrap() { let _ = w.delete_layer(ab, id.as_u64().unwrap() as u32); }
            Ok(view(w))
        }
        "export_svg" => w.export_svg(ab).map(Value::String).map_err(|e| e.to_string()),
        _ => Err(format!("unknown command {cmd}")),
    }
}

const SHIM: &str = r#"<script>window.__TAURI__={core:{invoke:async(cmd,args={})=>{const r=await fetch('/invoke',{method:'POST',body:JSON.stringify({cmd,args})});const j=await r.json();if(j.error)throw new Error(j.error);return j.ok;}}};</script>"#;

fn main() {
    let ui = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ui");
    let mut w = Workspace::new();
    let listener = TcpListener::bind("127.0.0.1:8790").unwrap();
    eprintln!("dev server on http://localhost:8790");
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
            r.read_line(&mut h).unwrap();
            if h.trim().is_empty() { break; }
            if let Some(v) = h.to_ascii_lowercase().strip_prefix("content-length:") { len = v.trim().parse().unwrap_or(0); }
        }
        let (ctype, body): (&str, Vec<u8>) = if method == "POST" && path == "/invoke" {
            let mut buf = vec![0; len];
            r.read_exact(&mut buf).unwrap();
            let req: Value = serde_json::from_slice(&buf).unwrap();
            let res = match call(&mut w, req["cmd"].as_str().unwrap_or(""), &req["args"]) {
                Ok(v) => json!({"ok": v}),
                Err(e) => json!({"error": e}),
            };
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
        let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
        let _ = s.write_all(&body);
    }
}
