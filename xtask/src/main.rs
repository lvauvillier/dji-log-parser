//! Project tasks, run with `cargo xtask <task>`:
//!
//! - `layers`: each crate depends only on crates of lower layers, and no crate below the apps
//!   depends on a UI crate (egui, eframe, winit…), even through another dependency
//! - `wasm [--exclude <crate>]…`: the crates that must run in the browser pass clippy for
//!   `wasm32-unknown-unknown`

use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::process::{Command, ExitCode};

use serde_json::Value;

/// Where each crate of the workspace sits: a crate depends only on lower layers. A new crate must
/// be added here, or `layers` fails.
const LAYERS: &[(&str, Layer)] = &[
    ("dji-log-parser", Layer::Core(0)),
    ("flight-model", Layer::Core(0)),
    ("flight-import", Layer::Core(1)),
    ("flight-store", Layer::Core(2)),
    ("flight-commands", Layer::Core(3)),
    ("dji-log-parser-js", Layer::App),
    ("dji-log-cli", Layer::App),
    ("dji-log-viewer", Layer::App),
    ("xtask", Layer::Tool),
];

/// Crates that must build for the browser
const WASM: &[&str] = &[
    "dji-log-parser",
    "dji-log-parser-js",
    "flight-model",
    "flight-import",
    "flight-store",
    "flight-commands",
    "dji-log-viewer",
];

/// Crates that only the apps may use, matched by prefix
const UI: &[&str] = &[
    "egui", "eframe", "winit", "walkers", "epaint", "emath", "ecolor",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Layer {
    /// Libraries with no UI: may depend on lower layers only
    Core(u8),
    /// Binaries and bindings: may depend on any library and on UI crates
    App,
    /// Development tools, outside the layers
    Tool,
}

fn main() -> ExitCode {
    let task = env::args().nth(1);
    let result = match task.as_deref() {
        Some("layers") => layers(),
        Some("wasm") => wasm(&env::args().skip(2).collect::<Vec<_>>()),
        _ => {
            eprintln!("usage: cargo xtask <layers|wasm [--exclude <crate>]…>");
            return ExitCode::FAILURE;
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

/// The dependency graph of the workspace, from `cargo metadata`
struct Graph {
    /// Names of the workspace crates
    members: BTreeSet<String>,
    /// Normal dependencies of each crate, by name
    dependencies: BTreeMap<String, BTreeSet<String>>,
}

impl Graph {
    fn load() -> Result<Graph, String> {
        let output = Command::new(env::var("CARGO").unwrap_or_else(|_| "cargo".into()))
            .args(["metadata", "--format-version", "1", "--locked"])
            .output()
            .map_err(|error| format!("cargo metadata: {error}"))?;
        if !output.status.success() {
            return Err(String::from_utf8_lossy(&output.stderr).into_owned());
        }
        let metadata: Value =
            serde_json::from_slice(&output.stdout).map_err(|error| error.to_string())?;

        let names: BTreeMap<&str, &str> = metadata["packages"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|p| Some((p["id"].as_str()?, p["name"].as_str()?)))
            .collect();
        let name = |id: &Value| {
            id.as_str()
                .and_then(|id| names.get(id))
                .map(|n| n.to_string())
        };

        let members = metadata["workspace_members"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(name)
            .collect();
        let mut dependencies: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for node in metadata["resolve"]["nodes"]
            .as_array()
            .into_iter()
            .flatten()
        {
            let Some(package) = name(&node["id"]) else {
                continue;
            };
            // Normal dependencies only: build scripts and tests may use anything
            let normal = node["deps"].as_array().into_iter().flatten().filter(|dep| {
                dep["dep_kinds"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .any(|kind| kind["kind"].is_null())
            });
            dependencies
                .entry(package)
                .or_default()
                .extend(normal.filter_map(|dep| name(&dep["pkg"])));
        }
        Ok(Graph {
            members,
            dependencies,
        })
    }

    /// Every crate a crate depends on, directly or not
    fn closure(&self, package: &str) -> BTreeSet<String> {
        let mut seen = BTreeSet::new();
        let mut todo = vec![package.to_owned()];
        while let Some(next) = todo.pop() {
            for dep in self.dependencies.get(&next).into_iter().flatten() {
                if seen.insert(dep.clone()) {
                    todo.push(dep.clone());
                }
            }
        }
        seen
    }
}

fn layer_of(package: &str) -> Option<Layer> {
    LAYERS
        .iter()
        .find(|(name, _)| *name == package)
        .map(|(_, layer)| *layer)
}

fn is_ui(package: &str) -> bool {
    UI.iter().any(|prefix| package.starts_with(prefix))
}

/// The violations of the layers in a graph
fn violations(graph: &Graph) -> Vec<String> {
    let mut errors = Vec::new();
    for member in &graph.members {
        let Some(layer) = layer_of(member) else {
            errors.push(format!(
                "{member}: not in the layers, add it to LAYERS in xtask/src/main.rs"
            ));
            continue;
        };
        let Layer::Core(level) = layer else {
            continue;
        };
        for dep in graph.dependencies.get(member).into_iter().flatten() {
            if !graph.members.contains(dep) {
                continue;
            }
            match layer_of(dep) {
                Some(Layer::Core(dep_level)) if dep_level < level => {}
                Some(other) => errors.push(format!(
                    "{member} (layer {level}) depends on {dep} ({})",
                    match other {
                        Layer::Core(l) => format!("layer {l}"),
                        Layer::App => "an app".into(),
                        Layer::Tool => "a tool".into(),
                    }
                )),
                None => {}
            }
        }
        for dep in graph.closure(member) {
            if is_ui(&dep) {
                errors.push(format!(
                    "{member} (layer {level}) depends on the UI crate {dep}"
                ));
            }
        }
    }
    errors
}

fn layers() -> Result<(), String> {
    let graph = Graph::load()?;
    let errors = violations(&graph);
    if errors.is_empty() {
        println!("layers: {} crates checked", graph.members.len());
        Ok(())
    } else {
        Err(format!("layers:\n  {}", errors.join("\n  ")))
    }
}

fn wasm(args: &[String]) -> Result<(), String> {
    let packages = wasm_packages(args)?;
    let mut command = Command::new(env::var("CARGO").unwrap_or_else(|_| "cargo".into()));
    command.args([
        "clippy",
        "--all-targets",
        "--target",
        "wasm32-unknown-unknown",
    ]);
    for package in &packages {
        command.args(["-p", package]);
    }
    command.args(["--", "-D", "warnings"]);
    let status = command
        .status()
        .map_err(|error| format!("cargo clippy: {error}"))?;
    if status.success() {
        println!("wasm: {} crates checked", packages.len());
        Ok(())
    } else {
        Err("wasm: clippy failed".into())
    }
}

/// The crates of [`WASM`] but those given with `--exclude`
fn wasm_packages(args: &[String]) -> Result<Vec<&'static str>, String> {
    let mut excluded = BTreeSet::new();
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match (arg.as_str(), args.next()) {
            ("--exclude", Some(name)) if WASM.contains(&name.as_str()) => {
                excluded.insert(name.as_str());
            }
            ("--exclude", Some(name)) => return Err(format!("wasm: `{name}` is not checked")),
            _ => return Err(format!("wasm: unexpected `{arg}`")),
        }
    }
    Ok(WASM
        .iter()
        .copied()
        .filter(|name| !excluded.contains(name))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wasm_excludes_named_crates_only() {
        let args = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let all = wasm_packages(&[]).unwrap();
        assert_eq!(all, WASM);
        let some = wasm_packages(&args(&["--exclude", "dji-log-viewer"])).unwrap();
        assert_eq!(some.len(), WASM.len() - 1);
        assert!(!some.contains(&"dji-log-viewer"));
        assert!(wasm_packages(&args(&["--exclude", "nope"])).is_err());
        assert!(wasm_packages(&args(&["--exclude"])).is_err());
    }

    fn graph(edges: &[(&str, &str)]) -> Graph {
        let mut dependencies: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for (from, to) in edges {
            dependencies
                .entry((*from).into())
                .or_default()
                .insert((*to).into());
        }
        Graph {
            members: ["flight-model", "flight-import", "dji-log-cli"]
                .map(String::from)
                .into(),
            dependencies,
        }
    }

    #[test]
    fn lower_layers_and_apps_are_allowed() {
        let graph = graph(&[
            ("flight-import", "flight-model"),
            ("dji-log-cli", "flight-import"),
            ("dji-log-cli", "eframe"),
        ]);
        assert!(violations(&graph).is_empty());
    }

    #[test]
    fn upward_dependencies_are_refused() {
        let graph = graph(&[("flight-model", "flight-import")]);
        assert_eq!(
            violations(&graph),
            ["flight-model (layer 0) depends on flight-import (layer 1)"]
        );
    }

    #[test]
    fn ui_crates_are_refused_below_the_apps_even_indirectly() {
        let graph = graph(&[
            ("flight-import", "some-plotting-crate"),
            ("some-plotting-crate", "egui"),
        ]);
        assert_eq!(
            violations(&graph),
            ["flight-import (layer 1) depends on the UI crate egui"]
        );
    }

    #[test]
    fn unknown_crates_must_be_placed() {
        let mut graph = graph(&[]);
        graph.members.insert("some-new-crate".into());
        assert_eq!(violations(&graph).len(), 1);
    }
}
