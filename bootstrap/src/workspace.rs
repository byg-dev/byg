use crate::check::Graph;
use crate::model::{Diagnostic, Program, Result};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    project: Project,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Project {
    name: String,
    version: String,
}
fn lock(manifest: &str) -> String {
    format!(
        "format = 1\ncompiler = \"{}\"\nmanifest = \"{:x}\"\n",
        env!("CARGO_PKG_VERSION"),
        Sha256::digest(manifest)
    )
}
pub fn verify(path: &Path) -> Result<()> {
    let dir = path.parent().unwrap_or(Path::new("."));
    let manifest = dir.join("byg.toml");
    if !manifest.try_exists()? {
        return Ok(());
    }
    let raw = fs::read_to_string(manifest)?;
    let m: Manifest = toml::from_str(&raw).map_err(|_| {
        Diagnostic::new(
            "BYG4001",
            "bootstrap accepts only [project] name and version",
        )
    })?;
    if m.project.name.is_empty() || m.project.version.is_empty() {
        return Err(Diagnostic::new(
            "BYG4001",
            "project name and version must be nonempty",
        ));
    }
    if fs::read_to_string(dir.join("byg.lock")).ok().as_deref() != Some(&lock(&raw)) {
        return Err(Diagnostic::new(
            "BYG4002",
            "missing or outdated byg.lock for this compiler and manifest",
        ));
    }
    Ok(())
}
pub fn init(dry_run: bool) -> Result<Value> {
    let raw = "[project]\nname = \"hello\"\nversion = \"0.1.0\"\n";
    let lock = lock(raw);
    let files = [
        ("byg.toml", raw),
        ("byg.lock", lock.as_str()),
        (
            "main.byg",
            "function main() returns Integer\n    return 42\n",
        ),
        (".gitignore", ".byg/\n"),
    ];
    let mut names = Vec::new();
    for (name, _) in files {
        if Path::new(name).try_exists()? {
            if name == ".gitignore" {
                continue;
            }
            return Err(Diagnostic::new("BYG4003", format!("{name} already exists")));
        }
        names.push(name);
    }
    if !dry_run {
        for (name, text) in files {
            if names.contains(&name) {
                fs::File::create_new(name)?.write_all(text.as_bytes())?
            }
        }
    }
    Ok(json!({"files":names,"dryRun":dry_run}))
}

pub fn output(path: &Path, kind: &str) -> Result<PathBuf> {
    let mut dir = path.parent().unwrap_or(Path::new(".")).to_path_buf();
    for part in [".byg", kind] {
        dir.push(part);
        if dir.is_symlink() {
            return Err(Diagnostic::new(
                "BYG4004",
                "refusing a symlinked output directory",
            ));
        }
    }
    Ok(dir)
}
fn update(path: &Path, text: &str, check: bool) -> Result<Value> {
    if fs::read_to_string(path).ok().as_deref() == Some(text) {
        return Ok(json!({"artifact":path,"changed":false}));
    }
    if check {
        return Err(Diagnostic::new(
            "BYG4005",
            format!("{} needs regeneration", path.display()),
        ));
    }
    if path.is_symlink() {
        return Err(Diagnostic::new(
            "BYG4004",
            "refusing to overwrite a symbolic link",
        ));
    }
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(dir)?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    tmp.write_all(text.as_bytes())?;
    if let Ok(meta) = fs::metadata(path) {
        tmp.as_file().set_permissions(meta.permissions())?
    }
    tmp.persist(path).map_err(|e| e.error)?;
    Ok(json!({"artifact":path,"changed":true}))
}
pub fn format(path: &Path, source: &str, check: bool) -> Result<Value> {
    let lines = source
        .lines()
        .map(|line| line.trim_end_matches(' '))
        .collect::<Vec<_>>()
        .join("\n");
    let text = format!("{}\n", lines.trim_end_matches('\n'));
    update(path, &text, check)
}
pub fn docs(path: &Path, p: &Program, g: &Graph, check: bool) -> Result<Value> {
    use std::fmt::Write as _;
    let mut text = String::from("# Byg functions\n");
    for (name, f) in p {
        writeln!(text, "\n## `{name}`\n\n```byg\n{}\n```", f.signature(name))
            .expect("write string");
        for callee in &g.calls[name] {
            writeln!(text, "\nCalls `{callee}`.").expect("write string")
        }
    }
    let dest = output(path, "docs")?
        .join(path.file_name().expect("source file"))
        .with_extension("md");
    update(&dest, &text, check)
}
