//! Resolve imports exclusively from captured inputs and pinned descriptors.
use crate::model::{Diagnostic, Result};
use protox::file::{
    ChainFileResolver, DescriptorSetFileResolver, File, FileResolver, GoogleFileResolver,
};
use protox::prost_reflect::DescriptorPool;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

pub struct Schema {
    pub pool: DescriptorPool,
    pub files: Vec<String>,
    pub digest: String,
}

#[derive(Default)]
struct Sources(BTreeMap<String, String>);

impl FileResolver for Sources {
    fn open_file(&self, name: &str) -> std::result::Result<File, protox::Error> {
        let source = self
            .0
            .get(name)
            .ok_or_else(|| protox::Error::file_not_found(name))?;
        File::from_source(name, source)
    }
}

fn input_error(path: &Path, message: impl Into<String>) -> Diagnostic {
    let mut error = Diagnostic::new("BYG5002", message);
    error.file = Some(path.to_owned());
    error
}

impl Sources {
    fn collect(&mut self, root: &Path, dir: &Path) -> Result<()> {
        let mut entries = fs::read_dir(dir)?.collect::<std::io::Result<Vec<_>>>()?;
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            let path = entry.path();
            let kind = entry.file_type()?;
            if kind.is_symlink() {
                return Err(input_error(
                    &path,
                    "expected a regular API input without symbolic links",
                ));
            }
            if kind.is_dir() {
                if entry.file_name() != ".byg" && entry.file_name() != ".git" {
                    self.collect(root, &path)?;
                }
            } else if path.extension().is_some_and(|ext| ext == "proto") {
                let name = path
                    .strip_prefix(root)
                    .ok()
                    .and_then(Path::to_str)
                    .ok_or_else(|| input_error(&path, "expected a UTF-8 Protobuf path"))?;
                if !kind.is_file() || name.starts_with("google/") {
                    return Err(input_error(
                        &path,
                        "expected a regular project file outside the reserved google/ namespace",
                    ));
                }
                self.0.insert(name.to_owned(), fs::read_to_string(&path)?);
            }
        }
        Ok(())
    }
}

pub fn compile(root: &Path) -> Result<Schema> {
    if root.is_symlink() || !root.is_dir() {
        return Err(input_error(root, "expected a Protobuf source directory"));
    }
    let mut sources = Sources::default();
    sources.collect(root, root)?;
    let files: Vec<_> = sources.0.keys().cloned().collect();
    if files.is_empty() {
        return Err(input_error(root, "no .proto files in this directory"));
    }
    let mut resolver = ChainFileResolver::new();
    resolver.add(sources);
    resolver.add(GoogleFileResolver::new());
    let google =
        DescriptorSetFileResolver::decode(&include_bytes!("../../google/annotations.bin")[..])
            .map_err(|_| Diagnostic::new("BYG9007", "invalid embedded Google descriptors"))?;
    resolver.add(google);
    let mut compiler = protox::Compiler::with_file_resolver(resolver);
    compiler.include_imports(true).include_source_info(true);
    for file in &files {
        compiler.open_file(file).map_err(|error| {
            let path = error
                .file()
                .filter(|name| files.iter().any(|f| f == name))
                .unwrap_or(file);
            input_error(&root.join(path), error.to_string())
        })?;
    }
    let digest = format!(
        "{:x}",
        Sha256::digest(compiler.encode_file_descriptor_set())
    );
    Ok(Schema {
        pool: compiler.descriptor_pool(),
        files,
        digest,
    })
}
