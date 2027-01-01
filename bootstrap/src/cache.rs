use serde::Serialize;
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Write;
use std::path::PathBuf;

// Only trust the invoking user's cache. Never read pass markers from a checkout.
pub struct Cache {
    dir: Option<PathBuf>,
    context: String,
}
impl Cache {
    pub fn disabled() -> Self {
        Self {
            dir: None,
            context: String::new(),
        }
    }
    pub fn new(context: String) -> Self {
        let dir = if std::env::var_os("BYG_NO_CACHE").is_some() {
            None
        } else {
            std::env::var_os("HOME")
                .map(PathBuf::from)
                .map(|p| p.join(".cache/byg/bootstrap"))
                .filter(|p| p.is_absolute())
        };
        Self { dir, context }
    }
    pub fn digest(&self, input: &impl Serialize) -> String {
        let bytes = serde_json::to_vec(&(&self.context, input))
            .expect("compiler data contains only serializable types");
        format!("{:x}", Sha256::digest(bytes))
    }
    fn path(&self, kind: &str, key: &str) -> Option<PathBuf> {
        use std::sync::OnceLock;
        static VERSION: OnceLock<Option<String>> = OnceLock::new();
        let root = self.dir.as_ref()?;
        let version = VERSION
            .get_or_init(|| {
                let exe = std::env::current_exe().ok()?;
                Some(format!("{:x}", Sha256::digest(fs::read(exe).ok()?)))
            })
            .as_ref()?;
        Some(root.join(version).join(kind).join(key))
    }
    pub fn hit(&self, kind: &str, key: &str) -> bool {
        self.path(kind, key)
            .and_then(|path| fs::read_to_string(path).ok())
            .as_deref()
            == Some(key)
    }
    pub fn record(&self, kind: &str, key: &str) {
        let Some(path) = self.path(kind, key) else {
            return;
        };
        let Some(dir) = path.parent() else { return };
        if fs::create_dir_all(dir).is_ok()
            && let Ok(mut temp) = tempfile::NamedTempFile::new_in(dir)
            && temp.write_all(key.as_bytes()).is_ok()
        {
            let _ = temp.persist(path);
        }
    }
}
