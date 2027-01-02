use crate::check::Graph;
use crate::model::{Diagnostic, Program, Result};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    project: Project,
    #[serde(default)]
    tools: std::collections::BTreeMap<String, Tool>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Project {
    name: String,
    version: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Tool {
    version: String,
    executable: String,
}

fn lock(manifest: &str) -> String {
    format!(
        "format = 1\ncompiler = \"{}\"\nmanifest = \"{:x}\"\n",
        env!("CARGO_PKG_VERSION"),
        Sha256::digest(manifest)
    )
}
fn resolve(dir: &Path) -> Result<String> {
    use std::fmt::Write as _;
    let raw = fs::read_to_string(dir.join("byg.toml"))?;
    let m: Manifest = toml::from_str(&raw).map_err(|_| {
        Diagnostic::new(
            "BYG4001",
            "expected [project] name and version and optional [tools.NAME] version and executable",
        )
    })?;
    if m.project.name.is_empty() || m.project.version.is_empty() {
        return Err(Diagnostic::new(
            "BYG4001",
            "project name and version must be nonempty",
        ));
    }
    let mut text = lock(&raw);
    for (name, tool) in m.tools {
        if !crate::parser::identifier(&name)
            || tool.version.is_empty()
            || !tool
                .version
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b".-+".contains(&c))
            || tool.executable.is_empty()
            || tool.executable.contains('/')
        {
            return Err(Diagnostic::new(
                "BYG4006",
                "expected a tool name, version and executable basename",
            ));
        }
        let paths = std::env::var_os("PATH").unwrap_or_default();
        let path = std::env::split_paths(&paths)
            .map(|p| p.join(&tool.executable))
            .find(|p| p.is_file())
            .ok_or_else(|| Diagnostic::new("BYG4006", format!("missing pinned tool {name}")))?;
        let mut hash = Sha256::new();
        std::io::copy(&mut fs::File::open(path)?, &mut hash)?;
        writeln!(
            text,
            "\n[tools.{name}]\nversion = \"{}\"\nsha256 = \"{:x}\"",
            tool.version,
            hash.finalize()
        )
        .expect("write string");
    }
    Ok(text)
}
pub fn relock(check: bool) -> Result<Value> {
    update(Path::new("byg.lock"), &resolve(Path::new("."))?, check)
}
#[derive(Default)]
pub struct Verified {
    pub lock: String,
    pub groups: BTreeMap<PathBuf, Vec<PathBuf>>,
    pub packages: BTreeMap<String, PathBuf>,
}

pub fn verify(path: &Path) -> Result<Verified> {
    let absolute = std::path::absolute(path)?;
    for dir in absolute.ancestors().skip(1) {
        if dir.join("byg.toml").try_exists()? {
            let expected = resolve(dir)?;
            if fs::read_to_string(dir.join("byg.lock")).ok().as_deref() != Some(&expected) {
                return Err(Diagnostic::new(
                    "BYG4002",
                    "manifest or tool drift detected. Review the inputs before running byg lock",
                ));
            }
            // A file-scoped invocation cannot bypass the workspace API gate.
            let root = if dir == std::env::current_dir()? {
                Path::new(".")
            } else {
                dir
            };
            let mut verified = Verified {
                lock: expected,
                ..Verified::default()
            };
            discover(root, root, &mut verified.groups)?;
            // Only index actual directories accepted by discovery. Never turn
            // an import string into an unchecked path on the filesystem.
            for path in verified.groups.keys() {
                let relative = path.strip_prefix(root).expect("workspace path");
                if !relative.starts_with("packages") {
                    continue;
                }
                let Some(parts) = relative
                    .iter()
                    .map(|s| s.to_str())
                    .collect::<Option<Vec<_>>>()
                else {
                    continue;
                };
                if parts.len() > 1 && parts.iter().all(|part| crate::parser::identifier(part)) {
                    verified.packages.insert(parts.join("."), path.clone());
                }
            }
            return Ok(verified);
        }
        if dir.join(".git").try_exists()? {
            break;
        }
    }
    Ok(Verified::default())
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
pub(crate) fn needs_update(path: &Path, text: &str) -> Result<bool> {
    if path.is_symlink() {
        return Err(Diagnostic::new(
            "BYG4004",
            "refusing to overwrite a symbolic link",
        ));
    }
    match fs::read(path) {
        Ok(bytes) => Ok(bytes != text.as_bytes()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(true),
        Err(e) => Err(e.into()),
    }
}
pub(crate) fn update(path: &Path, text: &str, check: bool) -> Result<Value> {
    if !needs_update(path, text)? {
        return Ok(json!({"artifact":path,"changed":false}));
    }
    if check {
        return Err(Diagnostic::new(
            "BYG4005",
            format!("{} needs regeneration", path.display()),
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
    let text = crate::parser::canonical(source)?;
    let ast = |s: &str| {
        crate::parser::parse(s)
            .map(|p| serde_json::json!(p))
            .map_err(|_| Diagnostic::new("BYG9008", "formatter could not verify its output"))
    };
    if ast(source)? != ast(&text)? {
        return Err(Diagnostic::new(
            "BYG9008",
            "formatting would change the program",
        ));
    }
    update(path, &text, check)
}
pub fn docs(path: &Path, p: &Program, g: &Graph, check: bool) -> Result<Value> {
    let text = crate::documentation::render(p, g);
    let dest = output(path, "docs")?
        .join(path.file_name().expect("source file"))
        .with_extension("md");
    update(&dest, &text, check)
}

pub fn discover(
    root: &Path,
    dir: &Path,
    groups: &mut std::collections::BTreeMap<PathBuf, Vec<PathBuf>>,
) -> Result<()> {
    let mut entries = fs::read_dir(dir)?.collect::<std::io::Result<Vec<_>>>()?;
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let path = entry.path();
        let kind = entry.file_type()?;
        let name = entry.file_name();
        if kind.is_symlink()
            && (dir != root
                || matches!(
                    name.to_str(),
                    Some("services" | "packages" | "api" | "contracts")
                ))
        {
            return Err(Diagnostic::new(
                "BYG4007",
                "workspace discovery cannot verify symbolic links",
            ));
        }
        if kind.is_dir() {
            if dir == root
                && !matches!(
                    name.to_str(),
                    Some("services" | "packages" | "api" | "contracts")
                )
            {
                continue;
            }
            if name == ".byg" {
                continue;
            }
            if path.join("byg.toml").try_exists()? {
                return Err(Diagnostic::new(
                    "BYG4007",
                    format!("nested workspace {} is unsupported", path.display()),
                ));
            }
            discover(root, &path, groups)?;
        } else if path.extension().is_some_and(|s| s == "proto") {
            let scope = dir
                .strip_prefix(root)
                .ok()
                .and_then(|path| path.iter().next());
            let api_root = match scope.and_then(|name| name.to_str()) {
                Some(name @ ("api" | "contracts")) => root.join(name),
                _ => dir.to_owned(),
            };
            return Err(crate::api::gate(&api_root));
        } else if path.extension().is_some_and(|s| s == "byg") && name != ".byg" {
            if !kind.is_file() {
                return Err(Diagnostic::new(
                    "BYG4007",
                    "expected a regular Byg source file",
                ));
            }
            groups.entry(dir.to_owned()).or_default().push(path);
        }
    }
    Ok(())
}
