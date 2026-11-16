use std::fmt::Write;
use std::path::Path;

// Embeds the `processing` and `lygia` WESL packages as tables of module sources; they are
// registered with bevy at startup, so any shader can import them.
fn main() {
    let mut code = String::new();
    package(
        &mut code,
        "PROCESSING",
        "processing",
        Path::new("shaders/processing"),
    );
    package(&mut code, "LYGIA", "lygia", Path::new("../../lygia"));
    engine(&mut code);
    let out = Path::new(&std::env::var_os("OUT_DIR").unwrap()).join("shader_modules.rs");
    std::fs::write(out, code).unwrap();
}

// Bevy's own shader modules that ours import, for editors to resolve those imports. A bevy
// module is named after its crate and its path under `src`.
fn engine(code: &mut String) {
    let query = |offline: &[&str]| {
        std::process::Command::new(std::env::var_os("CARGO").unwrap())
            .args(["metadata", "--format-version", "1", "--locked"])
            .args(offline)
            .output()
            .expect("cargo metadata")
    };
    let mut metadata = query(&["--offline"]);
    if !metadata.status.success() {
        // it reads every package in the lockfile, and a build only downloads its own platform's
        println!(
            "cargo::warning=downloading the other platforms' packages to locate bevy's shaders"
        );
        metadata = query(&[]);
    }
    assert!(
        metadata.status.success(),
        "cargo metadata failed: {}",
        String::from_utf8_lossy(&metadata.stderr)
    );
    let metadata: serde_json::Value = serde_json::from_slice(&metadata.stdout).unwrap();
    let crates: std::collections::BTreeMap<String, std::path::PathBuf> = metadata["packages"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|package| {
            let name = package["name"].as_str()?;
            let manifest = Path::new(package["manifest_path"].as_str()?);
            name.starts_with("bevy_")
                .then(|| (name.to_string(), manifest.parent().unwrap().join("src")))
        })
        .collect();

    // the crates our packages import, and the crates those import
    let mut wanted: Vec<String> = Vec::new();
    let mut sources: Vec<String> = ["shaders/processing.wesl", "shaders/processing"]
        .iter()
        .flat_map(|path| wesl_files(Path::new(path)))
        .map(|path| std::fs::read_to_string(path).unwrap())
        .collect();
    let mut modules = Vec::new();
    while let Some(source) = sources.pop() {
        for name in crates.keys() {
            if source.contains(&format!("{name}::")) && !wanted.contains(name) {
                wanted.push(name.clone());
                let mut found = Vec::new();
                walk(&crates[name], name, "", &mut found);
                for (_, _, path) in &found {
                    sources.push(std::fs::read_to_string(path).unwrap());
                }
                modules.extend(found);
            }
        }
    }
    modules.sort();
    table(code, "ENGINE", modules);
}

fn wesl_files(path: &Path) -> Vec<std::path::PathBuf> {
    if path.is_file() {
        return vec![path.to_path_buf()];
    }
    let mut files = Vec::new();
    for entry in std::fs::read_dir(path).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() || path.extension().is_some_and(|ext| ext == "wesl") {
            files.extend(wesl_files(&path));
        }
    }
    files
}

// A package is a directory of modules; its root module is the `.wesl` file beside it.
fn package(code: &mut String, table_name: &str, name: &str, dir: &Path) {
    println!("cargo::rerun-if-changed={}", dir.display());
    let mut modules = Vec::new();
    let root = dir.with_extension("wesl");
    if root.is_file() {
        println!("cargo::rerun-if-changed={}", root.display());
        modules.push((name.to_string(), "package.wesl".to_string(), root));
    }
    walk(dir, name, "", &mut modules);
    modules.sort();
    table(code, table_name, modules);
}

fn table(code: &mut String, table: &str, modules: Vec<(String, String, std::path::PathBuf)>) {
    writeln!(code, "pub static {table}: &[ShaderModule] = &[").unwrap();
    for (path, file, source) in modules {
        let source = std::fs::canonicalize(source).unwrap();
        writeln!(
            code,
            "    ShaderModule {{ path: {path:?}, file: {file:?}, source: include_str!({source:?}) }},"
        )
        .unwrap();
    }
    writeln!(code, "];").unwrap();
}

fn walk(
    dir: &Path,
    module: &str,
    file: &str,
    modules: &mut Vec<(String, String, std::path::PathBuf)>,
) {
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) else {
            continue;
        };
        // a module name has to be an identifier
        let ident = stem.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            && !stem.starts_with(|c: char| c.is_ascii_digit());
        if !ident {
            continue;
        }
        if path.is_dir() {
            // lygia's own tests are not part of the package
            if module == "lygia" && stem == "test" {
                continue;
            }
            walk(
                &path,
                &format!("{module}::{stem}"),
                &format!("{file}{stem}/"),
                modules,
            );
        } else if path.extension().is_some_and(|ext| ext == "wesl") {
            modules.push((
                format!("{module}::{stem}"),
                format!("{file}{stem}.wesl"),
                path,
            ));
        }
    }
}
