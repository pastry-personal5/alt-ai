use super::policy;
use crate::{Diagnostic, profile::ResolvedProfile, transport::probe};
use serde_json::{Value, json};
use std::{
    fs::{self, OpenOptions},
    io::{self, Read},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

const MAX_CATALOG_BYTES: usize = 4 * 1024 * 1024;

pub(super) struct Catalog(PathBuf);

impl Catalog {
    pub(super) async fn new(profile: &ResolvedProfile, model: &str) -> Result<Self, Diagnostic> {
        let config = policy::config(profile);
        let default_home;
        let home = match &config.home {
            Some(home) => home,
            None => {
                default_home = config.cli.login_home.join(".codex");
                &default_home
            }
        };
        let cached = cached_entry(&home.join("models_cache.json"), model);
        let entry = match cached {
            Some(entry) => entry,
            None => {
                let mut probe_profile = profile.clone();
                probe_profile.profile.limits.record_bytes = MAX_CATALOG_BYTES;
                let args = ["debug".into(), "models".into(), "--bundled".into()];
                let (exit, bytes) = probe(super::launch(&probe_profile, &[]), &args).await?;
                if !exit.success() {
                    return Err(Diagnostic::ToolUnavailable);
                }
                entry_from(&bytes, model)?
            }
        };
        Self::write(restrict(entry)).map_err(|_| Diagnostic::ToolUnavailable)
    }

    fn write(entry: Value) -> io::Result<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let root = std::env::temp_dir().canonicalize()?;
        loop {
            let path = root.join(format!(
                "alt-ai-codex-catalog-{}-{}.json",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            let opened = OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&path);
            match opened {
                Ok(file) => {
                    let catalog = Self(path);
                    serde_json::to_writer(file, &json!({"models":[entry]}))?;
                    return Ok(catalog);
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }
    }

    pub(super) fn path(&self) -> Option<&str> {
        self.0.to_str()
    }
}

impl Drop for Catalog {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn cached_entry(path: &Path, model: &str) -> Option<Value> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(path)
        .ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    Read::take(file, MAX_CATALOG_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    entry_from(&bytes, model).ok()
}

/// Returns `ModelUnavailable` only if a readable catalog has no such entry.
fn entry_from(bytes: &[u8], model: &str) -> Result<Value, Diagnostic> {
    let unreadable = Diagnostic::ToolUnavailable;
    if bytes.len() > MAX_CATALOG_BYTES {
        return Err(unreadable);
    }
    let mut catalog: Value = serde_json::from_slice(bytes).map_err(|_| unreadable)?;
    let models = catalog
        .get_mut("models")
        .and_then(Value::as_array_mut)
        .ok_or(unreadable)?;
    let mut matches = models.iter_mut().filter(|entry| entry["slug"] == model);
    let entry = matches.next().ok_or(Diagnostic::ModelUnavailable)?.take();
    match matches.next() {
        None => Ok(entry),
        Some(_) => Err(unreadable),
    }
}

fn restrict(mut entry: Value) -> Value {
    entry["tool_mode"] = json!("direct");
    entry["apply_patch_tool_type"] = Value::Null;
    entry["experimental_supported_tools"] = json!([]);
    entry["multi_agent_version"] = json!("disabled");
    entry["supports_search_tool"] = json!(false);
    entry
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selects_one_model_and_owns_its_restricted_catalog() {
        let bytes =
            br#"{"models":[{"slug":"alternate"},{"slug":"test","tool_mode":"code_mode_only",
            "apply_patch_tool_type":"freeform","experimental_supported_tools":["clock"],
            "use_responses_lite":true}]}"#;
        let entry = entry_from(bytes, "test").unwrap();
        let catalog = Catalog::write(restrict(entry)).unwrap();
        let path = catalog.0.clone();
        let result: Value = serde_json::from_reader(fs::File::open(&path).unwrap()).unwrap();
        assert_eq!(
            result,
            json!({"models":[{"slug":"test","tool_mode":"direct",
            "apply_patch_tool_type":null,"experimental_supported_tools":[],"use_responses_lite":true,
            "multi_agent_version":"disabled","supports_search_tool":false}]})
        );
        drop(catalog);
        assert!(!path.exists());
        assert_eq!(
            entry_from(bytes, "missing"),
            Err(Diagnostic::ModelUnavailable)
        );
        for unreadable in [
            br#"{"models":[{"slug":"test"},{"slug":"test"}]}"#.as_slice(),
            b"{",
            b"{}",
            b"[]",
            b"true",
            br#"{"models":false}"#,
        ] {
            assert_eq!(
                entry_from(unreadable, "test"),
                Err(Diagnostic::ToolUnavailable)
            );
        }
    }
}
