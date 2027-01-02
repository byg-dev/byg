//! Resolve imports from a verified workspace snapshot and the embedded library.
use crate::model::{Diagnostic, Program};
use crate::{parser, workspace};
use std::collections::BTreeMap;
use std::path::PathBuf;

type Result<T> = std::result::Result<T, Vec<Diagnostic>>;

fn standard(name: &str) -> Result<Program> {
    let source = match name {
        "standard.numbers" => include_str!("../../standard/numbers/numbers.byg"),
        "standard.text" => include_str!("../../standard/text/text.byg"),
        "standard.resources" => include_str!("../../standard/resources/resources.byg"),
        "standard.utf8" => include_str!("../../runtime/utf8.byg"),
        _ => {
            return Err(vec![Diagnostic::new(
                "BYG2017",
                format!("unknown module {name}"),
            )]);
        }
    };
    let mut p = parser::parse(source)?;
    let leaf = name.strip_prefix("standard.").expect("standard module");
    let file = if leaf == "utf8" {
        "runtime/utf8.byg".to_owned()
    } else {
        format!("standard/{leaf}/{leaf}.byg")
    };
    for key in p.records.keys().chain(p.functions.keys()) {
        p.origins.insert(key.clone(), PathBuf::from(&file));
    }
    Ok(p)
}

fn cycle(name: &str) -> Vec<Diagnostic> {
    vec![Diagnostic::new(
        "BYG2024",
        format!("circular import involving {name}"),
    )]
}

impl Program {
    pub fn resolve_modules(
        &mut self,
        workspace: &workspace::Verified,
        files: &[PathBuf],
        load: impl Fn(&[PathBuf]) -> Result<Program>,
    ) -> Result<()> {
        let root = files.first().and_then(|path| path.canonicalize().ok());
        let mut pending = self.imports.clone();
        let mut libraries = BTreeMap::new();
        // Load each directory once, including diamond dependencies.
        while let Some(module) = pending.pop_first() {
            if libraries.contains_key(&module) {
                continue;
            }
            let mut library = if let Some(dir) = workspace.packages.get(&module) {
                let paths = &workspace.groups[dir];
                if let Some(path) = paths.first()
                    && root.as_deref() == path.canonicalize().ok().as_deref()
                {
                    return Err(cycle(&module));
                }
                load(paths)?
            } else {
                standard(&module)?
            };
            if library.functions.contains_key("main") {
                return Err(vec![
                    Diagnostic::new("BYG2025", format!("{module} has an entry point"))
                        .located(&library, "main"),
                ]);
            }
            library.functions.retain(|n, _| !n.starts_with("test_"));
            library.origins.retain(|n, _| !n.starts_with("test_"));
            pending.extend(library.imports.iter().cloned());
            libraries.insert(module, library);
        }

        // A module cycle is invalid even when no function calls cross it.
        let mut indegree = BTreeMap::new();
        let mut clients: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for (module, library) in &libraries {
            indegree.insert(module.as_str(), library.imports.len());
            for dependency in &library.imports {
                clients.entry(dependency).or_default().push(module);
            }
        }
        let mut ready: Vec<_> = indegree
            .iter()
            .filter_map(|(&name, &n)| (n == 0).then_some(name))
            .collect();
        while let Some(name) = ready.pop() {
            indegree.remove(name);
            for &client in clients.get(name).into_iter().flatten() {
                let n = indegree.get_mut(client).expect("pending client");
                *n -= 1;
                if *n == 0 {
                    ready.push(client);
                }
            }
        }
        if let Some((name, _)) = indegree.first_key_value() {
            return Err(cycle(name));
        }
        for (module, library) in libraries {
            for (name, path) in library.origins {
                if let Some(first) = self.origins.insert(name.clone(), path) {
                    return Err(vec![Diagnostic::new(
                        "BYG1004",
                        format!(
                            "{module} exports {name}, already defined in {}",
                            first.display()
                        ),
                    )]);
                }
                self.owners.insert(name, module.clone());
            }
            self.dependencies.insert(module, library.imports);
            self.records.extend(library.records);
            self.functions.extend(library.functions);
        }
        Ok(())
    }

    /// Check direct dependencies before consulting any cached type result.
    pub fn check_import(
        &self,
        caller: &str,
        target: &str,
        line: usize,
    ) -> crate::model::Result<()> {
        if self.dependencies.is_empty() || !self.origins.contains_key(target) {
            return Ok(());
        }
        let owner = self.owners.get(caller);
        let source = self.owners.get(target);
        let imports = owner.map_or(&self.imports, |name| &self.dependencies[name]);
        if source == owner || source.is_some_and(|module| imports.contains(module)) {
            return Ok(());
        }
        let message = match source {
            Some(module) => format!("{caller} uses {target} without importing {module}"),
            None => format!("imported function or type {caller} cannot refer to local {target}"),
        };
        Err(Diagnostic::new("BYG2025", message)
            .at(line, 1)
            .located(self, caller))
    }
}
