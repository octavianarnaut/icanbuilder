//! One JSON entry point for the UI (Tauri) and the browser harness.
//! Keeps undo history: every change pushes a snapshot, unless `merge` is
//! set (a drag sends its first step without it, the rest with it).

use crate::{library, NodeKind, Project, Settings};
use serde_json::{json, Value};

const HISTORY: usize = 200;

#[derive(Default)]
pub struct App {
    pub project: Project,
    undo: Vec<Project>,
    redo: Vec<Project>,
}

pub fn library_json() -> Value {
    let prims: Vec<Value> = library::PRIMITIVES
        .iter()
        .map(|p| {
            let mut w = Project::empty();
            let i = w.add_node(NodeKind::Input { source: p.id.into() }, 0.0, 0.0).unwrap();
            let o = w.add_node(NodeKind::Output, 0.0, 0.0).unwrap();
            let c = w.connect(i, o, 0).unwrap();
            let svg = w.export_svg(c).unwrap();
            let inner = svg.split_once('>').map(|(_, r)| r.trim_end_matches("</svg>")).unwrap_or("").to_string();
            json!({"id": p.id, "name": p.name, "category": p.category, "svg": inner})
        })
        .collect();
    json!({"categories": library::CATEGORIES, "primitives": prims})
}

impl App {
    fn view(&self) -> Value {
        let mut v = serde_json::to_value(self.project.view()).unwrap();
        v["can_undo"] = json!(!self.undo.is_empty());
        v["can_redo"] = json!(!self.redo.is_empty());
        v
    }

    pub fn call(&mut self, cmd: &str, a: &Value) -> Result<Value, String> {
        let u = |k: &str| a[k].as_u64().map(|v| v as u32).ok_or(format!("missing {k}"));
        let f = |k: &str| a[k].as_f64().ok_or(format!("missing {k}"));
        let s = |k: &str| a[k].as_str().map(str::to_string).ok_or(format!("missing {k}"));
        let ids = |k: &str| -> Vec<u32> { a[k].as_array().map(|v| v.iter().filter_map(|x| x.as_u64()).map(|x| x as u32).collect()).unwrap_or_default() };
        let e = |r: Result<(), crate::Error>| r.map_err(|e| e.to_string());

        let mutating = !matches!(cmd, "get_library" | "get_project" | "export_svg" | "save" | "undo" | "redo");
        let before = if mutating && !a["merge"].as_bool().unwrap_or(false) { Some(self.project.clone()) } else { None };
        let p = &mut self.project;
        let mut ret = Value::Null;
        match cmd {
            "get_library" => return Ok(library_json()),
            "get_project" => {}
            "save" => return Ok(serde_json::to_value(&self.project).unwrap()),
            "load" => {
                let next: Project = serde_json::from_value(a["project"].clone()).map_err(|e| e.to_string())?;
                *p = next;
            }
            "reset" => *p = if a["empty"].as_bool().unwrap_or(false) { Project::empty() } else { Project::sample() },
            "undo" => {
                let prev = self.undo.pop().ok_or("nothing to undo")?;
                self.redo.push(std::mem::replace(&mut self.project, prev));
                return Ok(json!({"ret": null, "view": self.view()}));
            }
            "redo" => {
                let next = self.redo.pop().ok_or("nothing to redo")?;
                self.undo.push(std::mem::replace(&mut self.project, next));
                return Ok(json!({"ret": null, "view": self.view()}));
            }
            "set_settings" => {
                let st: Settings = serde_json::from_value(a["settings"].clone()).map_err(|e| e.to_string())?;
                p.set_settings(st);
            }
            "add_node" => {
                let kind = match s("kind")?.as_str() {
                    "input" => NodeKind::Input { source: s("source")? },
                    "subtract" => NodeKind::Subtract { gap: crate::DEFAULT_GAP },
                    "union" => NodeKind::Union,
                    "output" => NodeKind::Output,
                    k => return Err(format!("unknown node kind {k}")),
                };
                ret = json!(p.add_node(kind, f("x")?, f("y")?).map_err(|e| e.to_string())?);
            }
            "move_node" => e(p.move_node(u("id")?, f("x")?, f("y")?))?,
            "rename_node" => e(p.rename_node(u("id")?, &s("name")?))?,
            "swap_source" => e(p.swap_source(u("id")?, &s("source")?))?,
            "set_gap" => e(p.set_gap(u("id")?, f("gap")?))?,
            "delete_nodes" => p.delete_nodes(&ids("ids")),
            "connect" => ret = json!(p.connect(u("from")?, u("to")?, u("port")?).map_err(|e| e.to_string())?),
            "disconnect" => ret = serde_json::to_value(p.disconnect(u("edge")?).map_err(|e| e.to_string())?).unwrap(),
            "move_layers" => e(p.move_layers(u("canvas")?, &ids("nodes"), f("dx")?, f("dy")?))?,
            "set_box" => e(p.set_box(u("canvas")?, u("node")?, f("x")?, f("y")?, f("w")?, f("h")?))?,
            "reset_placement" => e(p.reset_placement(u("canvas")?, &ids("nodes")))?,
            "set_hidden" => p.set_hidden(u("canvas")?, u("node")?, a["hidden"].as_bool().unwrap_or(false)),
            "rename_canvas" => p.rename_canvas(u("canvas")?, &s("name")?),
            "export_svg" => return p.export_svg(u("canvas")?).map(Value::String).map_err(|e| e.to_string()),
            _ => return Err(format!("unknown command {cmd}")),
        }
        if cmd == "load" && a["fresh"].as_bool().unwrap_or(false) {
            self.undo.clear();
            self.redo.clear();
        } else if let Some(b) = before {
            if b != self.project {
                self.undo.push(b);
                if self.undo.len() > HISTORY {
                    self.undo.remove(0);
                }
                self.redo.clear();
            }
        }
        Ok(json!({"ret": ret, "view": self.view()}))
    }
}
