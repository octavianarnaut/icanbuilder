//! Local files. Every file is `<name>.iconfamily` (JSON) in one folder, and
//! the open file is saved after every change, like Figma: there is no
//! "unsaved" state. Deleted files move to a `.trash` subfolder.
//!
//! `Workspace` wraps the editor (`api::App`) with these files, so the Tauri
//! shell and the browser harness behave the same.

use crate::api::App;
use crate::Project;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

pub const EXT: &str = "iconfamily";

pub struct Workspace {
    pub app: App,
    dir: PathBuf,
    /// Name of the open file (its file stem).
    pub current: String,
}

fn clean_name(name: &str) -> String {
    let s: String = name.trim().chars().map(|c| if "/\\:*?\"<>|".contains(c) || c.is_control() { '-' } else { c }).collect();
    let s = s.trim_start_matches('.').trim().to_string();
    if s.is_empty() { "Untitled".into() } else { s.chars().take(80).collect() }
}

/// Early canvas-first files had separate Subtract and Union nodes; they are
/// now the two modes of one Boolean node.
fn migrate(v: &mut Value) {
    if let Some(nodes) = v["nodes"].as_array_mut() {
        for n in nodes {
            let t = n["type"].as_str().unwrap_or("").to_string();
            if t == "subtract" || t == "union" {
                n["type"] = json!("boolean");
                n["op"] = json!(t);
                if n.get("gap").is_none() {
                    n["gap"] = json!(crate::DEFAULT_GAP);
                }
                if matches!(n["name"].as_str(), Some("Subtract") | Some("Union")) {
                    n["name"] = json!("Boolean");
                }
            }
        }
    }
}

/// Assets used to be frozen drawings (paths in a box from 0, 0) placed by
/// top-left corner and scale. Each becomes an asset canvas holding one pen
/// path per stroke, centered, and each placement an instance mapping it.
fn migrate_assets(v: &mut Value) {
    let Some(assets) = v.get("assets").and_then(|a| a.as_array()).cloned() else { return };
    v.as_object_mut().map(|o| o.remove("assets"));
    let size = v["settings"]["size"].as_f64().unwrap_or(24.0);
    let mut next = v["next_id"].as_u64().unwrap_or(0) as u32;
    let mut offsets = std::collections::BTreeMap::new();
    for a in &assets {
        let Some(id) = a["id"].as_u64().map(|x| x as u32) else { continue };
        let (w, h) = (a["w"].as_f64().unwrap_or(0.0), a["h"].as_f64().unwrap_or(0.0));
        let (ox, oy) = (((size - w) / 2.0).round(), ((size - h) / 2.0).round());
        offsets.insert(id, (ox, oy));
        let canvas = crate::Canvas { id, name: a["name"].as_str().unwrap_or("Asset").to_string(), asset: true };
        if let Some(cs) = v["canvases"].as_array_mut() {
            cs.push(serde_json::to_value(canvas).unwrap());
        }
        let paths: Vec<crate::geom::Path> = a["paths"].as_array().into_iter().flatten().filter_map(|d| d.as_str()).flat_map(crate::geom::parse_d).collect();
        for (i, path) in paths.iter().enumerate() {
            let mut geom = crate::Geom::from_path(path);
            geom.translate(ox, oy);
            next += 1;
            let name = if i == 0 { "Path".to_string() } else { format!("Path {}", i + 1) };
            let n = crate::Node { id: next, canvas: id, name, x: 20.0, y: 20.0 + 96.0 * i as f64, kind: crate::NodeKind::Shape { geom } };
            if let Some(ns) = v["nodes"].as_array_mut() {
                ns.push(serde_json::to_value(n).unwrap());
            }
        }
    }
    v["next_id"] = json!(next);
    if let Some(nodes) = v["nodes"].as_array_mut() {
        for n in nodes {
            if n["type"] != "instance" || n.get("m").is_some() {
                continue;
            }
            let (ox, oy) = n["asset"].as_u64().and_then(|a| offsets.get(&(a as u32))).copied().unwrap_or((0.0, 0.0));
            let k = n["scale"].as_f64().unwrap_or(1.0);
            let (l, t) = (n["left"].as_f64().unwrap_or(0.0), n["top"].as_f64().unwrap_or(0.0));
            n["m"] = json!([k, 0.0, 0.0, k, l - ox * k, t - oy * k]);
            for key in ["left", "top", "scale"] {
                n.as_object_mut().map(|o| o.remove(key));
            }
        }
    }
}

/// Icons used to be placed freely on a board. They are a grid now, in
/// reading order: top to bottom, then left to right (a row is every icon
/// within half a canvas of the row's first one).
fn migrate_grid(v: &mut Value) {
    let size = v["settings"]["size"].as_f64().unwrap_or(24.0);
    let Some(cs) = v["canvases"].as_array_mut() else { return };
    if !cs.iter().any(|c| c.get("x").is_some() || c.get("y").is_some()) {
        return;
    }
    let pos = |c: &Value| (c["y"].as_f64().unwrap_or(0.0), c["x"].as_f64().unwrap_or(0.0));
    let (mut icons, assets): (Vec<Value>, Vec<Value>) = cs.drain(..).partition(|c| !c["asset"].as_bool().unwrap_or(false));
    icons.sort_by(|a, b| pos(a).partial_cmp(&pos(b)).unwrap_or(std::cmp::Ordering::Equal));
    let mut rows: Vec<Vec<Value>> = vec![];
    let mut top = f64::NEG_INFINITY;
    for c in icons {
        let y = pos(&c).0;
        if y > top + size / 2.0 || rows.is_empty() {
            top = y;
            rows.push(vec![]);
        }
        rows.last_mut().unwrap().push(c);
    }
    for r in &mut rows {
        r.sort_by(|a, b| pos(a).1.partial_cmp(&pos(b).1).unwrap_or(std::cmp::Ordering::Equal));
    }
    cs.extend(rows.into_iter().flatten());
    cs.extend(assets);
    for c in cs.iter_mut() {
        if let Some(o) = c.as_object_mut() {
            o.remove("x");
            o.remove("y");
        }
    }
    v["format"] = json!(3);
}

/// Brings a saved file of any earlier version up to date.
pub fn upgrade(v: &mut Value) {
    migrate(v);
    migrate_assets(v);
    migrate_grid(v);
}

impl Workspace {
    /// Opens the folder and the last file used (or a new one).
    pub fn open(dir: PathBuf) -> Self {
        let _ = std::fs::create_dir_all(&dir);
        let mut w = Self { app: App::default(), dir, current: String::new() };
        let last = std::fs::read_to_string(w.dir.join(".last")).ok().map(|s| s.trim().to_string());
        let opened = last.filter(|n| w.path(n).exists()).map(|n| w.load(&n).is_ok()).unwrap_or(false);
        if !opened {
            let first = w.names().into_iter().find(|n| w.load(n).is_ok());
            if first.is_none() {
                let n = w.free_name("Untitled");
                w.app = App::default();
                w.current = n;
                let _ = w.write();
            }
        }
        w
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.join(format!("{name}.{EXT}"))
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn names(&self) -> Vec<String> {
        let mut v: Vec<(u64, String)> = std::fs::read_dir(&self.dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let p = e.path();
                if p.extension()? != EXT {
                    return None;
                }
                let m = e.metadata().ok()?.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_secs();
                Some((m, p.file_stem()?.to_string_lossy().to_string()))
            })
            .collect();
        v.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        v.into_iter().map(|(_, n)| n).collect()
    }

    fn free_name(&self, base: &str) -> String {
        let base = clean_name(base);
        if !self.path(&base).exists() {
            return base;
        }
        (2..).map(|n| format!("{base} {n}")).find(|n| !self.path(n).exists()).unwrap()
    }

    fn read(&self, name: &str) -> Result<Project, String> {
        let text = std::fs::read_to_string(self.path(name)).map_err(|e| format!("couldn't open {name}: {e}"))?;
        let mut v: Value = serde_json::from_str(&text).map_err(|_| format!("{name} isn't an icon family"))?;
        upgrade(&mut v);
        serde_json::from_value(v).map_err(|_| format!("{name} was made with an older version and can't be opened"))
    }

    fn load(&mut self, name: &str) -> Result<(), String> {
        let p = self.read(name)?;
        self.app = App::with(p);
        self.current = name.to_string();
        let _ = std::fs::write(self.dir.join(".last"), name);
        Ok(())
    }

    pub fn write(&self) -> Result<(), String> {
        let json = serde_json::to_string_pretty(&self.app.project).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(&self.dir).map_err(|e| e.to_string())?;
        std::fs::write(self.path(&self.current), json).map_err(|e| format!("couldn't save: {e}"))?;
        let _ = std::fs::write(self.dir.join(".last"), &self.current);
        Ok(())
    }

    /// Every file, newest first, with a preview of its first canvases.
    pub fn list(&self) -> Value {
        let files: Vec<Value> = self
            .names()
            .into_iter()
            .map(|name| {
                let modified = std::fs::metadata(self.path(&name))
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                match self.read(&name) {
                    Ok(p) => {
                        let v = p.view();
                        let icons: Vec<&crate::CanvasView> = v.canvases.iter().filter(|c| !c.asset).collect();
                        let previews: Vec<String> = icons.iter().take(6).map(|c| c.svg.clone()).collect();
                        json!({"name": name, "modified": modified, "canvases": icons.len(), "assets": v.assets.len(), "previews": previews, "ok": true})
                    }
                    Err(e) => json!({"name": name, "modified": modified, "ok": false, "error": e}),
                }
            })
            .collect();
        json!({"files": files, "current": self.current, "folder": self.dir})
    }

    fn info(&self) -> Value {
        json!({"name": self.current, "folder": self.dir})
    }

    fn view(&self) -> Value {
        let mut v = self.app.view();
        v["file"] = self.info();
        v
    }

    /// File commands, then editing commands (saved after every change).
    pub fn call(&mut self, cmd: &str, a: &Value) -> Result<Value, String> {
        let name = |k: &str| a[k].as_str().map(str::to_string).ok_or(format!("missing {k}"));
        match cmd {
            "list_files" => return Ok(self.list()),
            "new_file" => {
                let n = self.free_name(a["name"].as_str().unwrap_or("Untitled"));
                self.app = App::default();
                self.current = n;
                self.write()?;
            }
            "open_file" => self.load(&name("name")?)?,
            "rename_file" => {
                let from = a["name"].as_str().map(str::to_string).unwrap_or_else(|| self.current.clone());
                let to = clean_name(&name("to")?);
                if to != from {
                    if self.path(&to).exists() {
                        return Err(format!("there's already a file called {to}"));
                    }
                    std::fs::rename(self.path(&from), self.path(&to)).map_err(|e| e.to_string())?;
                    if from == self.current {
                        self.current = to.clone();
                        let _ = std::fs::write(self.dir.join(".last"), &to);
                    }
                }
            }
            "duplicate_file" => {
                let from = a["name"].as_str().map(str::to_string).unwrap_or_else(|| self.current.clone());
                let to = self.free_name(&format!("{from} copy"));
                std::fs::copy(self.path(&from), self.path(&to)).map_err(|e| e.to_string())?;
                self.load(&to)?;
            }
            "delete_file" => {
                let n = name("name")?;
                let trash = self.dir.join(".trash");
                std::fs::create_dir_all(&trash).map_err(|e| e.to_string())?;
                let stamp = std::time::SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
                std::fs::rename(self.path(&n), trash.join(format!("{n} {stamp}.{EXT}"))).map_err(|e| e.to_string())?;
                if n == self.current {
                    match self.names().into_iter().find(|x| self.read(x).is_ok()) {
                        Some(next) => self.load(&next)?,
                        None => {
                            self.app = App::default();
                            self.current = self.free_name("Untitled");
                            self.write()?;
                        }
                    }
                }
            }
            "file_info" => return Ok(self.info()),
            _ => {
                let mut out = self.app.call(cmd, a)?;
                if !matches!(cmd, "get_project" | "export_svg" | "save") {
                    self.write()?;
                }
                if out.get("view").is_some() {
                    out["view"]["file"] = self.info();
                }
                return Ok(out);
            }
        }
        Ok(json!({"ret": null, "view": self.view()}))
    }
}
