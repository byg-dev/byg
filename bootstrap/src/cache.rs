use serde::Serialize;
use sha2::{Digest, Sha256};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::rc::Rc;

type PassIndex = BTreeMap<(&'static str, String), Rc<BTreeSet<String>>>;

// Only trust the invoking user's cache. Never read pass markers from a checkout.
pub struct Cache {
    dir: Option<PathBuf>,
    context: String,
    read_only: bool,
    // Snapshot each checked shard only on demand. A command may verify the
    // same package in many services. Never share uncommitted pass keys.
    published: RefCell<PassIndex>,
}
impl Cache {
    pub fn disabled() -> Self {
        Self {
            dir: None,
            context: String::new(),
            read_only: true,
            published: RefCell::default(),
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
        Self {
            dir,
            context,
            read_only: false,
            published: RefCell::default(),
        }
    }
    pub fn preview(mut self) -> Self {
        self.read_only = true;
        self
    }
    pub fn available(&self) -> bool {
        self.path("type", "0").is_some()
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
    pub fn passes(&self, kind: &'static str) -> Passes<'_> {
        Passes {
            cache: self,
            kind,
            shards: Default::default(),
        }
    }
    // A checksum binds bytes to the requested key and catches truncation or
    // misplaced files. The cache must still be private to the invoking user.
    fn checksum(key: &str, bytes: &[u8]) -> [u8; 32] {
        Sha256::new()
            .chain_update(key)
            .chain_update(bytes)
            .finalize()
            .into()
    }
    pub fn read_blob(&self, kind: &str, key: &str) -> Option<Vec<u8>> {
        let data = fs::read(self.path(kind, key)?).ok()?;
        let (checksum, object) = data.split_at_checked(32)?;
        (checksum == Self::checksum(key, object)).then(|| object.to_vec())
    }
    pub fn record_blob(&self, kind: &str, key: &str, object: &[u8]) {
        if self.read_only {
            return;
        }
        let mut data = Self::checksum(key, object).to_vec();
        data.extend_from_slice(object);
        self.write(kind, key, &data);
    }
    fn write(&self, kind: &str, key: &str, data: &[u8]) {
        let Some(path) = self.path(kind, key) else {
            return;
        };
        let Some(dir) = path.parent() else { return };
        if fs::create_dir_all(dir).is_ok()
            && let Ok(mut temp) = tempfile::NamedTempFile::new_in(dir)
            && temp.write_all(data).is_ok()
        {
            let _ = temp.persist(path);
        }
    }
}

// Group proof keys by a digest prefix to avoid opening a file per definition.
// Parallel writers can evict each other's keys. A lost key causes a miss only.
#[derive(Default)]
struct Shard {
    previous: Rc<BTreeSet<String>>,
    current: BTreeSet<String>,
}

pub struct Passes<'a> {
    cache: &'a Cache,
    kind: &'static str,
    shards: BTreeMap<String, Shard>,
}
impl Passes<'_> {
    // Tentatively collect the requested keys. Publish only after all checks pass.
    pub fn probe(&mut self, key: &str) -> bool {
        let prefix = &key[..1];
        let shard = self.shards.entry(prefix.into()).or_insert_with(|| {
            let mut index = self.cache.published.borrow_mut();
            let previous = index
                .entry((self.kind, prefix.to_owned()))
                .or_insert_with(|| {
                    let keys = self
                        .cache
                        .read_blob(self.kind, prefix)
                        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
                        .unwrap_or_default();
                    Rc::new(keys)
                })
                .clone();
            Shard {
                previous,
                ..Default::default()
            }
        });
        shard.current.insert(key.to_owned());
        shard.previous.contains(key)
    }
    pub fn publish(self) {
        if self.cache.read_only || self.cache.dir.is_none() {
            return;
        }
        for (prefix, mut shard) in self.shards {
            if shard.current.is_subset(&shard.previous) {
                continue;
            }
            if shard.current.len() + shard.previous.len() <= 4096 {
                shard.current.extend(shard.previous.iter().cloned());
            }
            if let Ok(data) = serde_json::to_vec(&shard.current) {
                self.cache.record_blob(self.kind, &prefix, &data);
                self.cache
                    .published
                    .borrow_mut()
                    .insert((self.kind, prefix), Rc::new(shard.current));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_successful_passes_can_be_reused_across_groups() {
        let home = tempfile::tempdir().expect("cache directory");
        let mut cache = Cache::new("workspace".into());
        cache.dir = Some(home.path().to_owned());
        let key = cache.digest(&"fee");
        let mut rejected = cache.passes("type");
        assert!(!rejected.probe(&key));
        drop(rejected);
        let mut checked = cache.passes("type");
        assert!(!checked.probe(&key));
        checked.publish();
        assert!(cache.passes("type").probe(&key));
        assert!(!cache.passes("test").probe(&key));

        // The current command can still use its verified snapshot after
        // eviction. The next invocation must check again.
        std::fs::remove_file(cache.path("type", &key[..1]).expect("shard")).expect("evict");
        assert!(cache.passes("type").probe(&key));
        let mut next = Cache::new("workspace".into());
        next.dir = cache.dir.clone();
        assert!(!next.passes("type").probe(&key));
        let preview = next.preview();
        let mut tentative = preview.passes("type");
        assert!(!tentative.probe(&key));
        tentative.publish();
        assert!(!preview.passes("type").probe(&key));
    }
}
