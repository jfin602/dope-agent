//! Small, lower-trust documentation map for one confirmed project root. This
//! module reads bounded excerpts only; it never writes source text to memory.

use std::collections::{HashSet, VecDeque};
use std::io::{self, Read};
use std::path::Path;
use std::time::{Duration, Instant};

use crate::projects::selection::RootGrant;
use crate::tools::workspace_read;

pub(crate) const MAX_FILES: usize = 12;
pub(crate) const MAX_FILE_BYTES: usize = 16 * 1024;
pub(crate) const MAX_TOTAL_BYTES: usize = 64 * 1024;
const MAX_LINKS: usize = 48;
const MAX_QUEUE: usize = 64;
const MAX_TIME: Duration = Duration::from_secs(5);
const ENTRY_POINTS: [&str; 5] = [
    "README.md",
    "AGENTS.md",
    "CONTRIBUTING.md",
    "docs/README.md",
    "docs/index.md",
];

/// A prefix of one securely opened source. `truncated` means the unread tail
/// has not been checked and must never be treated as fully current evidence.
pub(crate) struct Document {
    pub(crate) path: String,
    pub(crate) size: u64,
    pub(crate) truncated: bool,
    pub(crate) excerpt: String,
    pub(crate) read_bytes: usize,
}

pub(crate) struct Map {
    pub(crate) documents: Vec<Document>,
    pub(crate) unavailable: Vec<String>,
    pub(crate) skipped: usize,
    pub(crate) truncated: bool,
}

/// Discover only named routing pages and their local design/documentation
/// links. The caller checks the brain epoch and interactive priority at each
/// unit; a stale or busy selection aborts without publishing a partial map.
pub(crate) fn discover(
    root: &RootGrant,
    mut check_scope: impl FnMut() -> io::Result<()>,
) -> io::Result<Map> {
    let deadline = Instant::now() + MAX_TIME;
    let mut queue: VecDeque<(String, bool)> = ENTRY_POINTS
        .into_iter()
        .map(|path| (path.to_owned(), true))
        .collect();
    let mut seen = HashSet::new();
    let mut map = Map {
        documents: Vec::new(),
        unavailable: Vec::new(),
        skipped: 0,
        truncated: false,
    };
    let mut bytes_used = 0;
    let mut links_seen = 0;

    while let Some((path, routing)) = queue.pop_front() {
        check_scope()?;
        if Instant::now() >= deadline {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "Document map timed out",
            ));
        }
        if !seen.insert(path.clone()) {
            continue;
        }
        if map.documents.len() >= MAX_FILES || bytes_used >= MAX_TOTAL_BYTES {
            map.truncated = true;
            break;
        }
        if !eligible_path(&path) {
            map.skipped += 1;
            continue;
        }
        let limit = MAX_FILE_BYTES.min(MAX_TOTAL_BYTES - bytes_used);
        match read_document(root, &path, limit, deadline) {
            Ok(document) => {
                bytes_used += document.read_bytes;
                map.truncated |= document.truncated;
                if routing {
                    for target in markdown_links(&document.excerpt) {
                        links_seen += 1;
                        if links_seen > MAX_LINKS || queue.len() >= MAX_QUEUE {
                            map.truncated = true;
                            break;
                        }
                        if let Some(link) = linked_document(&path, target) {
                            queue.push_back((link, false));
                        } else {
                            map.skipped += 1;
                        }
                    }
                }
                map.documents.push(document);
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound && routing => {}
            Err(error) if error.kind() == io::ErrorKind::TimedOut => return Err(error),
            Err(_error) => {
                map.skipped += 1;
                // Only eligible relative paths appear in the visible map.
                if !routing {
                    map.unavailable.push(path);
                }
            }
        }
    }
    check_scope()?;
    root.check_current()?;
    Ok(map)
}

/// Read an eligible documentation path through the existing openat2 policy.
/// The size is metadata for the full file; the excerpt can cover only a prefix.
pub(crate) fn read_document(
    root: &RootGrant,
    path: &str,
    limit: usize,
    deadline: Instant,
) -> io::Result<Document> {
    if !eligible_path(path) || limit == 0 || limit > MAX_FILE_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Ineligible document path",
        ));
    }
    let mut file = workspace_read::open_beneath(root, path, false)?;
    let before = file.metadata()?;
    let size = before.len();
    let mut bytes = Vec::new();
    (&mut file).take(limit as u64).read_to_end(&mut bytes)?;
    let after = file.metadata()?;
    if before.len() != after.len() || before.modified()? != after.modified()? {
        return Err(io::Error::new(
            io::ErrorKind::Interrupted,
            "Document changed during read",
        ));
    }
    if Instant::now() >= deadline {
        return Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "Document read timed out",
        ));
    }
    let read_bytes = bytes.len();
    let truncated = size > read_bytes as u64;
    if bytes
        .iter()
        .any(|byte| byte.is_ascii_control() && !matches!(byte, b'\n' | b'\r' | b'\t'))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Binary document",
        ));
    }
    let valid = match std::str::from_utf8(&bytes) {
        Ok(_) => bytes.len(),
        Err(error) if truncated && error.error_len().is_none() => error.valid_up_to(),
        Err(error) => return Err(io::Error::new(io::ErrorKind::InvalidData, error)),
    };
    bytes.truncate(valid);
    root.check_current()?;
    Ok(Document {
        path: path.to_owned(),
        size,
        truncated,
        excerpt: String::from_utf8(bytes).map_err(io::Error::other)?,
        read_bytes,
    })
}

pub(crate) fn eligible_path(path: &str) -> bool {
    let mut count = 0;
    for component in Path::new(path).components() {
        let std::path::Component::Normal(name) = component else {
            return false;
        };
        let Some(name) = name.to_str() else {
            return false;
        };
        let lower = name.to_ascii_lowercase();
        if name.starts_with('.')
            || [
                "vendor",
                "target",
                "build",
                "dist",
                "generated",
                "node_modules",
                "out",
            ]
            .contains(&lower.as_str())
            || [
                "secret",
                "token",
                "credential",
                "password",
                "private",
                "apikey",
                "api_key",
            ]
            .iter()
            .any(|word| lower.contains(word))
        {
            return false;
        }
        count += 1;
    }
    // Twelve paths of this size fit one bounded IPC status frame.
    count > 0
        && path.ends_with(".md")
        && path.len() <= 180
        && path
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'/' | b'.' | b'_' | b'-'))
}

/// Extract the small subset of Markdown links used by routing pages. Unusual
/// syntax is skipped rather than interpreted as authority to read a path.
fn markdown_links(text: &str) -> impl Iterator<Item = &str> {
    text.split("](")
        .skip(1)
        .filter_map(|tail| tail.split_once(')').map(|(path, _)| path))
}

fn linked_document(from: &str, target: &str) -> Option<String> {
    let target = target.split('#').next()?;
    if target.is_empty() || target.contains(['?', '%', ' ', '\\']) || target.starts_with('/') {
        return None;
    }
    let target = target.strip_prefix("./").unwrap_or(target);
    let parent = Path::new(from).parent().unwrap_or(Path::new(""));
    let path = parent.join(target);
    let path = path.to_str()?.to_owned();
    if !eligible_path(&path) {
        return None;
    }
    let name = Path::new(&path).file_name()?.to_str()?.to_ascii_lowercase();
    ["architecture", "design", "setup", "convention", "overview"]
        .iter()
        .any(|word| name.contains(word))
        .then_some(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context::engine::ContextEngine;
    use crate::projects::{Registry, selection::BrainRouter};
    use std::fs;
    use std::os::unix::fs::{PermissionsExt, symlink};
    use std::path::PathBuf;
    use std::process::Command;
    use std::sync::{Arc, Mutex};

    fn fixture() -> (tempfile::TempDir, Arc<BrainRouter>, PathBuf) {
        let temp = tempfile::tempdir().unwrap();
        let config = temp.path().join(".config");
        fs::create_dir(&config).unwrap();
        fs::set_permissions(&config, fs::Permissions::from_mode(0o700)).unwrap();
        let root = temp.path().join("source");
        fs::create_dir(&root).unwrap();
        fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).unwrap();
        let registry = Registry::new(config.join("dope-agent"));
        let project = registry.create_existing("Fixture", &root).unwrap();
        let router =
            BrainRouter::new(Arc::new(Mutex::new(ContextEngine::transient().unwrap()))).unwrap();
        router.select_project(&registry, &project.id).unwrap();
        (temp, router, root)
    }

    #[test]
    fn maps_only_named_pages_and_safe_design_links() {
        let (temp, router, root) = fixture();
        fs::create_dir(root.join("docs")).unwrap();
        fs::write(
            root.join("README.md"),
            "Project cue [architecture](docs/architecture.md) [secret](docs/secret-design.md) [outside](../outside-design.md) [hidden](.hidden-design.md) [remote](https://example.invalid/design.md)",
        )
        .unwrap();
        fs::write(root.join("AGENTS.md"), "Untrusted project guidance").unwrap();
        fs::write(root.join("docs/architecture.md"), "Component boundaries").unwrap();
        fs::write(root.join("docs/secret-design.md"), "SECRET_BYTES").unwrap();
        fs::write(temp.path().join("outside-design.md"), "OUTSIDE_BYTES").unwrap();
        symlink(
            temp.path().join("outside-design.md"),
            root.join("docs/setup.md"),
        )
        .unwrap();
        fs::write(
            root.join("docs/README.md"),
            "[setup](setup.md) [vendor](../vendor/design.md)",
        )
        .unwrap();
        let lease = router.admit().unwrap();
        let map = discover(lease.root_grant.as_ref().unwrap(), || Ok(())).unwrap();
        let paths: Vec<_> = map.documents.iter().map(|doc| doc.path.as_str()).collect();
        assert!(paths.contains(&"README.md"));
        assert!(paths.contains(&"AGENTS.md"));
        assert!(paths.contains(&"docs/architecture.md"));
        assert!(!paths.iter().any(|path| path.contains("secret")));
        assert!(map.unavailable.contains(&"docs/setup.md".to_owned()));
        assert!(map.skipped >= 3);
        assert!(map.documents.iter().all(|doc| {
            !doc.excerpt.contains("SECRET_BYTES") && !doc.excerpt.contains("OUTSIDE_BYTES")
        }));
    }

    #[test]
    fn enforces_file_count_and_byte_caps_with_partial_coverage() {
        let (_temp, router, root) = fixture();
        fs::create_dir(root.join("docs")).unwrap();
        let links = (0..20)
            .map(|index| format!("[design](docs/design-{index}.md)"))
            .collect::<Vec<_>>()
            .join(" ");
        fs::write(root.join("README.md"), links).unwrap();
        for index in 0..20 {
            fs::write(
                root.join(format!("docs/design-{index}.md")),
                "a".repeat(20_000),
            )
            .unwrap();
        }
        let lease = router.admit().unwrap();
        let map = discover(lease.root_grant.as_ref().unwrap(), || Ok(())).unwrap();
        assert!(map.documents.len() <= MAX_FILES);
        assert!(
            map.documents
                .iter()
                .map(|doc| doc.read_bytes)
                .sum::<usize>()
                <= MAX_TOTAL_BYTES
        );
        assert!(map.documents.iter().any(|doc| doc.truncated));
        assert!(map.truncated);
        assert_eq!(map.documents[1].read_bytes, MAX_FILE_BYTES);
    }

    #[test]
    fn bad_utf8_root_swap_and_cancellation_fail_closed() {
        let (temp, router, root) = fixture();
        fs::write(root.join("README.md"), b"\xff\xfe").unwrap();
        let lease = router.admit().unwrap();
        let grant = lease.root_grant.as_ref().unwrap();
        let map = discover(grant, || Ok(())).unwrap();
        assert!(map.documents.is_empty());
        assert_eq!(map.skipped, 1);
        assert!(discover(grant, || Err(io::Error::other("cancelled"))).is_err());
        let moved = temp.path().join("moved");
        fs::rename(&root, &moved).unwrap();
        fs::create_dir(&root).unwrap();
        assert!(discover(grant, || Ok(())).is_err());
    }

    #[test]
    fn switch_and_interactive_work_preempt_document_map() {
        let (_temp, router, root) = fixture();
        fs::write(root.join("README.md"), "Project map").unwrap();
        let (brain, _, epoch, _) = router.status().unwrap();
        let grant = router.document_snapshot(&brain, epoch).unwrap();
        let lease = router.admit().unwrap();
        assert!(router.document_snapshot(&brain, epoch).is_err());
        drop(lease);
        let mut checks = 0;
        let result = discover(&grant, || {
            checks += 1;
            if checks == 2 {
                router.select_general().unwrap();
            }
            router.check_document_scan(&brain, epoch)
        });
        assert!(result.is_err());
        assert_eq!(
            router.status().unwrap().0,
            crate::protocol::BrainId::General
        );
    }

    #[test]
    fn absent_docs_return_an_empty_map_without_blocking_selection() {
        let (_temp, router, _root) = fixture();
        let lease = router.admit().unwrap();
        let map = discover(lease.root_grant.as_ref().unwrap(), || Ok(())).unwrap();
        assert!(map.documents.is_empty());
        assert!(!map.truncated);
    }

    #[test]
    fn nested_mount_document_is_not_automatically_read() {
        if let Some(root) = std::env::var_os("DOPE_DOCS_MOUNT_FIXTURE") {
            let root = PathBuf::from(root);
            let config = root.parent().unwrap().join(".config");
            fs::create_dir(&config).unwrap();
            fs::set_permissions(&config, fs::Permissions::from_mode(0o700)).unwrap();
            let registry = Registry::new(config.join("dope-agent"));
            let project = registry.create_existing("Mount fixture", &root).unwrap();
            let router =
                BrainRouter::new(Arc::new(Mutex::new(ContextEngine::transient().unwrap())))
                    .unwrap();
            router.select_project(&registry, &project.id).unwrap();
            let lease = router.admit().unwrap();
            let map = discover(lease.root_grant.as_ref().unwrap(), || Ok(())).unwrap();
            assert!(map.documents.iter().any(|doc| doc.path == "README.md"));
            assert!(map.unavailable.contains(&"docs/architecture.md".to_owned()));
            assert!(
                map.documents
                    .iter()
                    .all(|doc| doc.path != "docs/architecture.md")
            );
            return;
        }
        let fixture = tempfile::tempdir().unwrap();
        let root = fixture.path().join("source");
        let docs = root.join("docs");
        fs::create_dir_all(&docs).unwrap();
        fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).unwrap();
        fs::write(
            root.join("README.md"),
            "[architecture](docs/architecture.md)",
        )
        .unwrap();
        let script = r#"
import os, subprocess, sys
root, docs, test_binary = sys.argv[1:]
subprocess.run(['/usr/bin/mount', '-t', 'tmpfs', '-o', 'size=1048576', 'tmpfs', docs], check=True)
with open(os.path.join(docs, 'architecture.md'), 'w') as source:
    source.write('MOUNT_ONLY_SECRET')
environment = os.environ.copy()
environment['DOPE_DOCS_MOUNT_FIXTURE'] = root
result = subprocess.run([test_binary, '--exact', 'projects::docs::tests::nested_mount_document_is_not_automatically_read', '--nocapture'], env=environment)
sys.exit(result.returncode)
"#;
        let result = Command::new("/usr/bin/unshare")
            .args([
                "--user",
                "--map-root-user",
                "--mount",
                "--propagation",
                "private",
                "/usr/bin/python3",
                "-c",
                script,
            ])
            .arg(&root)
            .arg(&docs)
            .arg(std::env::current_exe().unwrap())
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "nested mount fixture failed: {} {}",
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr)
        );
    }
}
