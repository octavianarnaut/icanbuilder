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
        migrate(&mut v);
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
                        let previews: Vec<String> = v.canvases.iter().take(6).map(|c| c.svg.clone()).collect();
                        json!({"name": name, "modified": modified, "canvases": v.canvases.len(), "assets": v.assets.len(), "previews": previews, "ok": true})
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
