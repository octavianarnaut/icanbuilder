//! One JSON entry point for the UI (Tauri) and the browser harness.
//! Keeps undo history: every change pushes a snapshot, unless `merge` is
//! set (a drag sends its first step without it, the rest with it).

use crate::{Geom, NodeKind, Project, Settings};
use serde_json::{json, Value};

const HISTORY: usize = 200;

#[derive(Default)]
pub struct App {
    pub project: Project,
    undo: Vec<Project>,
    redo: Vec<Project>,
}

/// Commands that never change the project.
pub const READ_ONLY: &[&str] = &["get_project", "export_svg", "save", "undo", "redo"];

impl App {
    pub fn with(project: Project) -> Self {
        Self { project, undo: vec![], redo: vec![] }
    }

    pub fn view(&self) -> Value {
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
        let geom = |k: &str| -> Result<Geom, String> { serde_json::from_value(a[k].clone()).map_err(|e| format!("bad shape: {e}")) };
        let e = |r: Result<(), crate::Error>| r.map_err(|e| e.to_string());
        let r = |r: Result<u32, crate::Error>| r.map(|v| json!(v)).map_err(|e| e.to_string());

        let mutating = !READ_ONLY.contains(&cmd);
        let before = if mutating && !a["merge"].as_bool().unwrap_or(false) { Some(self.project.clone()) } else { None };
        let p = &mut self.project;
        let mut ret = Value::Null;
        match cmd {
            "get_project" => {}
            "save" => return Ok(serde_json::to_value(&self.project).unwrap()),
            "load" => {
                let mut v = a["project"].clone();
                crate::store::upgrade(&mut v);
                let next: Project = serde_json::from_value(v).map_err(|e| e.to_string())?;
                *p = next;
            }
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
            // canvases
            "add_canvas" => {
                let at = match (a["x"].as_f64(), a["y"].as_f64()) {
                    (Some(x), Some(y)) => Some((x, y)),
                    _ => None,
                };
                ret = json!(p.add_canvas(at, a["name"].as_str()));
            }
            "move_canvas" => e(p.move_canvas(u("canvas")?, f("x")?, f("y")?))?,
            "rename_canvas" => e(p.rename_canvas(u("canvas")?, &s("name")?))?,
            "delete_canvas" => e(p.delete_canvas(u("canvas")?))?,
            "duplicate_canvas" => ret = r(p.duplicate_canvas(u("canvas")?))?,
            // shapes and nodes
            "add_shape" => ret = r(p.add_shape(u("canvas")?, geom("geom")?))?,
            "set_geom" => e(p.set_geom(u("id")?, geom("geom")?))?,
            "add_op" => {
                let kind = match s("kind")?.as_str() {
                    "boolean" | "subtract" => if a["op"].as_str() == Some("union") || s("kind")? == "union" { NodeKind::union() } else { NodeKind::subtract() },
                    "union" => NodeKind::union(),
                    "cloner" => NodeKind::cloner(a["mode"].as_str().unwrap_or("linear"), p.settings.size),
                    "isometric" => NodeKind::Isometric { face: a["face"].as_str().unwrap_or("top").into(), angle: 30.0 },
                    "group" => NodeKind::Group { open: true },
                    "symmetry" => NodeKind::Symmetry {
                        mode: a["mode"].as_str().unwrap_or("left-right").into(),
                        around: "canvas".into(),
                        cx: p.settings.size / 2.0,
                        cy: p.settings.size / 2.0,
                    },
                    k => return Err(format!("unknown operation {k}")),
                };
                ret = r(p.add_op(u("canvas")?, kind, f("x")?, f("y")?))?;
            }
            "group" => ret = r(p.group(&ids("ids")))?,
            "ungroup" => ret = json!(p.ungroup(u("id")?).map_err(|e| e.to_string())?),
            "combine" => ret = r(p.combine(&ids("ids"), s("kind")? == "subtract"))?,
            "move_node" => e(p.move_node(u("id")?, f("x")?, f("y")?))?,
            "rename_node" => e(p.rename_node(u("id")?, &s("name")?))?,
            "set_gap" => e(p.set_gap(u("id")?, f("gap")?))?,
            "set_params" => {
                // Merges `params` into an operation's settings.
                let id = u("id")?;
                let mut k = serde_json::to_value(&p.node(id).map_err(|e| e.to_string())?.kind).unwrap();
                for (key, v) in a["params"].as_object().ok_or("missing params")? {
                    if key != "type" {
                        k[key] = v.clone();
                    }
                }
                let kind: NodeKind = serde_json::from_value(k).map_err(|e| format!("bad settings: {e}"))?;
                e(p.set_kind(id, kind))?;
            }
            "delete_nodes" => p.delete_nodes(&ids("ids")),
            "connect" => ret = r(p.connect(u("from")?, u("to")?, u("port")?))?,
            "disconnect" => ret = serde_json::to_value(p.disconnect(u("edge")?).map_err(|e| e.to_string())?).unwrap(),
            "copy_nodes" => {
                let out = p
                    .copy_nodes(&ids("ids"), u("canvas")?, a["dx"].as_f64().unwrap_or(0.0), a["dy"].as_f64().unwrap_or(0.0), a["gy"].as_f64().unwrap_or(0.0))
                    .map_err(|e| e.to_string())?;
                ret = json!(out);
            }
            "move_shapes" => e(p.move_shapes(&ids("ids"), f("dx")?, f("dy")?))?,
            "set_box" => e(p.set_box(u("id")?, f("x")?, f("y")?, f("w")?, f("h")?))?,
            "transform" => {
                let v: Vec<f64> = a["m"].as_array().ok_or("missing m")?.iter().filter_map(|x| x.as_f64()).collect();
                if v.len() != 6 {
                    return Err("m needs 6 numbers".into());
                }
                let m = icon_core_affine(&v);
                e(p.transform(&ids("ids"), m))?;
            }
            "swap_shape" => e(p.swap_shape(u("id")?, a["shape"].as_str().unwrap_or("rect"), a["asset"].as_u64().map(|x| x as u32)))?,
            "set_hidden" => p.set_hidden(u("id")?, a["hidden"].as_bool().unwrap_or(false)),
            "reorder" => e(p.reorder(u("id")?, a["top"].as_bool().unwrap_or(true)))?,
            // assets
            "save_asset" => ret = r(p.save_asset(u("id")?, a["name"].as_str()))?,
            "rename_asset" => e(p.rename_asset(u("asset")?, &s("name")?))?,
            "delete_asset" => e(p.delete_asset(u("asset")?))?,
            "detach" => ret = r(p.detach(u("id")?))?,
            "place_asset" => ret = r(p.place_asset(u("asset")?, u("canvas")?, f("x")?, f("y")?))?,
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

fn icon_core_affine(v: &[f64]) -> crate::geom::Affine {
    crate::geom::Affine { a: v[0], b: v[1], c: v[2], d: v[3], e: v[4], f: v[5] }
}
