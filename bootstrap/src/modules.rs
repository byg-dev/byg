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

// The snapshot lasts one command. Keep only importable packages and standard
// modules, never the services that consume them. Program clones share immutable
// definitions while each consumer retains its own namespace and import checks.
pub(crate) struct Modules<'a> {
    workspace: &'a workspace::Verified,
    packages: BTreeMap<&'a std::path::Path, Option<Program>>,
    embedded: BTreeMap<String, Program>,
}

impl<'a> Modules<'a> {
    pub fn new(workspace: &'a workspace::Verified) -> Self {
        Self {
            workspace,
            packages: workspace
                .packages
                .values()
                .map(|dir| (dir.as_path(), None))
                .collect(),
            embedded: BTreeMap::new(),
        }
    }

    pub fn directory(
        &mut self,
        files: &[PathBuf],
        load: impl FnOnce(&[PathBuf]) -> Result<Program>,
    ) -> Result<Program> {
        let Some(slot) = files
            .first()
            .and_then(|path| path.parent())
            .and_then(|dir| self.packages.get_mut(dir))
        else {
            return load(files);
        };
        if let Some(program) = slot {
            return Ok(program.clone());
        }
        let parsed = load(files)?;
        *slot = Some(parsed.clone());
        Ok(parsed)
    }

    fn standard(&mut self, name: &str) -> Result<Program> {
        if let Some(program) = self.embedded.get(name) {
            return Ok(program.clone());
        }
        let program = standard(name)?;
        self.embedded.insert(name.into(), program.clone());
        Ok(program)
    }
}

impl Program {
    pub fn resolve_modules(
        &mut self,
        modules: &mut Modules<'_>,
        files: &[PathBuf],
        load: impl Fn(&[PathBuf]) -> Result<Program>,
    ) -> Result<()> {
        let workspace = modules.workspace;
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
                modules.directory(paths, &load)?
            } else {
                modules.standard(&module)?
            };
            if let Some(binding) = &library.admission {
                return Err(vec![binding.error(
                    "BYG2025",
                    format!("{module} has an admission entry point"),
                )]);
            }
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::rc::Rc;

    #[test]
    fn imports_share_syntax_but_keep_their_own_namespace() {
        crate::precedence::initialize_for_tests();
        let root = tempfile::tempdir().expect("workspace");
        let dir = root.path().join("packages/pricing");
        std::fs::create_dir_all(&dir).expect("package");
        let files = [dir.join("price.byg")];
        std::fs::write(&files[0], "").expect("file");
        let mut workspace = workspace::Verified::default();
        workspace
            .packages
            .insert("packages.pricing".to_owned(), dir.clone());
        workspace.groups.insert(dir, files.to_vec());
        let mut modules = Modules::new(&workspace);
        let source = "record Price\n    value as Integer\nfunction fee() returns Integer\n    return 42\nfunction test_price() returns Bool\n    return true";
        let original = modules
            .directory(&files, |_| parser::parse(source))
            .expect("package syntax");
        let mut first = None;
        for _ in 0..2 {
            let mut consumer = Program::default();
            consumer.imports.insert("packages.pricing".to_owned());
            consumer.imports.insert("standard.resources".to_owned());
            consumer
                .resolve_modules(&mut modules, &[], |_| {
                    panic!("parsed the same package twice")
                })
                .expect("cached imports");
            assert!(Rc::ptr_eq(
                &original.functions["fee"],
                &consumer.functions["fee"]
            ));
            assert!(Rc::ptr_eq(
                &original.records["Price"],
                &consumer.records["Price"]
            ));
            assert!(!consumer.functions.contains_key("test_price"));
            let shared = &consumer.functions["valid_resource_id"];
            assert!(Rc::ptr_eq(
                first.get_or_insert_with(|| shared.clone()),
                shared
            ));
        }
        let owner = modules
            .directory(&files, |_| panic!("reloaded"))
            .expect("package");
        assert!(owner.functions.contains_key("test_price"));
        assert!(!owner.functions.contains_key("valid_resource_id"));
        let fresh = Modules::new(&workspace)
            .directory(&files, |_| parser::parse(source))
            .expect("new command");
        assert!(!Rc::ptr_eq(
            &fresh.functions["fee"],
            &owner.functions["fee"]
        ));
    }
}
