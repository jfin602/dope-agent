//! Private project registration. Manifests contain management metadata only;
//! every project's conversation and learning records live in ContextEngine.

pub(crate) mod docs;
pub(crate) mod selection;

use std::ffi::CString;
use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::context::engine::ContextEngine;

const MANIFEST: &str = "project.json";
const DATABASE: &str = "memory.db";
const MAX_MANIFEST_BYTES: u64 = 4096;

/// One daemon process owns project mutations; no two IPC workers may publish
/// or replace registry metadata concurrently.
pub(crate) static MUTATION_LOCK: Mutex<()> = Mutex::new(());

/// IDs name private directories only. Names and source paths never become
/// application-owned file names or database locations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Project {
    pub(crate) version: u8,
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) root: PathBuf,
    pub(crate) active: bool,
}

#[derive(Debug, Default)]
pub(crate) struct ProjectList {
    pub(crate) projects: Vec<Project>,
    /// A bad entry is reported by opaque ID; it never blocks healthy brains.
    pub(crate) invalid_ids: Vec<String>,
}

/// The daemon serializes mutations on this registry. A caller supplies the
/// locked agent-home path; operations never derive it from a source folder.
pub(crate) struct Registry {
    agent_home: PathBuf,
}

impl Registry {
    pub(crate) fn new(agent_home: PathBuf) -> Self {
        Self { agent_home }
    }

    pub(crate) fn list(&self) -> io::Result<ProjectList> {
        self.check_home(false)?;
        let parent = self.projects_dir();
        if !parent.exists() {
            return Ok(ProjectList::default());
        }
        private_dir(&parent)?;
        let mut result = ProjectList::default();
        for entry in fs::read_dir(&parent)? {
            let entry = entry?;
            let name = entry.file_name();
            let Some(id) = name.to_str() else {
                result.invalid_ids.push("invalid-name".into());
                continue;
            };
            // An unfinished creation remains quarantined under its pending
            // name. It is never selectable or read as a project.
            if id.starts_with(".pending-") {
                continue;
            }
            if !valid_id(id) {
                result.invalid_ids.push("invalid-name".into());
                continue;
            }
            match self.read(id) {
                Ok(project) => result.projects.push(project),
                Err(_) => result.invalid_ids.push(id.into()),
            }
        }
        result
            .projects
            .sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
        result.invalid_ids.sort();
        Ok(result)
    }

    /// Stable ID pagination keeps each typed IPC reply below its frame cap,
    /// even when project names and canonical paths are near their limits.
    pub(crate) fn list_page(
        &self,
        after_id: Option<&str>,
    ) -> io::Result<(Vec<Project>, Option<String>, Vec<String>)> {
        if after_id.is_some_and(|id| !valid_id(id)) {
            return Err(input("Invalid project cursor"));
        }
        let mut list = self.list()?;
        list.projects.sort_by(|a, b| a.id.cmp(&b.id));
        let mut matching = list
            .projects
            .into_iter()
            .filter(|project| after_id.is_none_or(|after| project.id.as_str() > after));
        let page = matching.by_ref().take(2).collect::<Vec<_>>();
        let next = matching
            .next()
            .and_then(|_| page.last().map(|project| project.id.clone()));
        list.invalid_ids.truncate(8);
        Ok((page, next, list.invalid_ids))
    }

    /// Register an existing user-owned directory. Registration provisions a
    /// real private brain but does not select it or grant terminal access.
    #[cfg(test)]
    pub(crate) fn create_existing(&self, name: &str, root: &Path) -> io::Result<Project> {
        self.create_existing_with_id(name, root, &random_id()?)
    }

    /// The IPC approval can reserve an ID so the person sees the exact
    /// private database path before any file is created.
    pub(crate) fn create_existing_with_id(
        &self,
        name: &str,
        root: &Path,
        id: &str,
    ) -> io::Result<Project> {
        if !valid_id(id) {
            return Err(input("Invalid project ID"));
        }
        validate_name(name)?;
        let root = canonical_source(root)?;
        self.ensure_storage()?;
        self.reject_duplicate(&root, None)?;
        let pending = self.projects_dir().join(format!(".pending-{id}"));
        let published = self.project_dir(id);
        DirBuilder::new().mode(0o700).create(&pending)?;
        private_dir(&pending)?;
        // ContextEngine checks the same private directory and initializes its
        // full versioned schema. No project is visible until this succeeds.
        let engine = ContextEngine::open_at(&pending.join(DATABASE))?;
        drop(engine);
        let project = Project {
            version: 1,
            id: id.into(),
            name: name.into(),
            root,
            active: true,
        };
        write_manifest(&pending, &project)?;
        private_file(&pending.join(DATABASE))?;
        publish_new_directory(&pending, &published)?;
        private_dir(&published)?;
        Ok(project)
    }

    /// Creating a new workspace folder is a separate explicit operation. On
    /// registration failure, remove only the still-empty folder we created.
    #[cfg(test)]
    pub(crate) fn create_new(
        &self,
        name: &str,
        parent: &Path,
        folder: &str,
    ) -> io::Result<Project> {
        self.create_new_with_id(name, parent, folder, &random_id()?)
    }

    pub(crate) fn create_new_with_id(
        &self,
        name: &str,
        parent: &Path,
        folder: &str,
        id: &str,
    ) -> io::Result<Project> {
        if !valid_id(id) {
            return Err(input("Invalid project ID"));
        }
        validate_folder(folder)?;
        let parent = canonical_source(parent)?;
        let root = parent.join(folder);
        DirBuilder::new().mode(0o700).create(&root)?;
        let created = fs::symlink_metadata(&root)?;
        match self.create_existing_with_id(name, &root, id) {
            Ok(project) => Ok(project),
            Err(error) => {
                if fs::symlink_metadata(&root)
                    .is_ok_and(|now| now.dev() == created.dev() && now.ino() == created.ino())
                {
                    let _ = fs::remove_dir(&root);
                }
                Err(error)
            }
        }
    }

    pub(crate) fn rename(&self, id: &str, name: &str) -> io::Result<Project> {
        validate_name(name)?;
        let mut project = self.read(id)?;
        project.name = name.into();
        self.update(&project)?;
        Ok(project)
    }

    /// A re-link changes only metadata. The caller must separately confirm
    /// the new canonical read scope; an old read grant never follows it.
    pub(crate) fn relink(&self, id: &str, root: &Path) -> io::Result<Project> {
        let root = canonical_source(root)?;
        self.reject_duplicate(&root, Some(id))?;
        let mut project = self.read(id)?;
        project.root = root;
        self.update(&project)?;
        Ok(project)
    }

    pub(crate) fn set_active(&self, id: &str, active: bool) -> io::Result<Project> {
        let mut project = self.read(id)?;
        project.active = active;
        self.update(&project)?;
        Ok(project)
    }

    /// Delete only an explicitly inactive private brain. Source directories
    /// and the general database are never deletion targets. A failed removal
    /// stays quarantined under a pending name and cannot be selected.
    pub(crate) fn delete_brain(&self, id: &str) -> io::Result<()> {
        let project = self.read(id)?;
        if project.active {
            return Err(input("Unregister the project before deleting its brain"));
        }
        let directory = self.project_dir(id);
        for suffix in ["-journal", "-wal", "-shm"] {
            if directory.join(format!("{DATABASE}{suffix}")).exists() {
                return Err(invalid("Project database has a SQLite sidecar"));
            }
        }
        let quarantine = self.projects_dir().join(format!(".pending-delete-{id}"));
        publish_new_directory(&directory, &quarantine)?;
        let opened = open_private_dir(&quarantine)?;
        remove_file_at(&opened, DATABASE)?;
        remove_file_at(&opened, MANIFEST)?;
        let parent = open_private_dir(&self.projects_dir())?;
        let name = CString::new(format!(".pending-delete-{id}"))
            .map_err(|_| input("Invalid project ID"))?;
        // SAFETY: parent is a pinned directory and name is a live C string.
        let result =
            unsafe { libc::unlinkat(parent.as_raw_fd(), name.as_ptr(), libc::AT_REMOVEDIR) };
        if result != 0 {
            return Err(io::Error::last_os_error());
        }
        parent.sync_all()?;
        Ok(())
    }

    /// Return a validated single entry, including inactive registrations.
    pub(crate) fn read(&self, id: &str) -> io::Result<Project> {
        if !valid_id(id) {
            return Err(invalid("Invalid project ID"));
        }
        let directory = self.project_dir(id);
        let opened_dir = open_private_dir(&directory)?;
        let file = open_file_at(&opened_dir, MANIFEST)?;
        private_metadata(&file.metadata()?)?;
        if file.metadata()?.len() > MAX_MANIFEST_BYTES {
            return Err(invalid("Project manifest is too large"));
        }
        let mut bytes = Vec::new();
        file.take(MAX_MANIFEST_BYTES + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 > MAX_MANIFEST_BYTES {
            return Err(invalid("Project manifest is too large"));
        }
        let project: Project =
            serde_json::from_slice(&bytes).map_err(|_| invalid("Invalid project manifest"))?;
        if project.version != 1
            || project.id != id
            || validate_name(&project.name).is_err()
            || !project.root.is_absolute()
            || project.root.as_os_str().len() > 512
            || project
                .root
                .to_str()
                .is_none_or(|text| text.chars().any(char::is_control))
            || project
                .root
                .components()
                .any(|part| matches!(part, Component::CurDir | Component::ParentDir))
        {
            return Err(invalid("Invalid project metadata"));
        }
        let database = open_file_at(&opened_dir, DATABASE)?;
        private_metadata(&database.metadata()?)?;
        same_directory(&directory, &opened_dir)?;
        // The manifest never makes an unreadable or unknown-schema database
        // selectable. A bad brain is reported by ID while other entries list.
        ContextEngine::check_current_at(&directory.join(DATABASE))?;
        Ok(project)
    }

    pub(crate) fn database_path(&self, id: &str) -> io::Result<PathBuf> {
        if !valid_id(id) {
            return Err(input("Invalid project ID"));
        }
        Ok(self.project_dir(id).join(DATABASE))
    }

    pub(crate) fn new_id(&self) -> io::Result<String> {
        random_id()
    }

    fn update(&self, project: &Project) -> io::Result<()> {
        let directory = self.project_dir(&project.id);
        private_dir(&directory)?;
        write_manifest(&directory, project)
    }

    fn reject_duplicate(&self, root: &Path, except: Option<&str>) -> io::Result<()> {
        let list = self.list()?;
        if list
            .projects
            .iter()
            .any(|project| project.root == root && Some(project.id.as_str()) != except)
        {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "Project root is already registered",
            ));
        }
        Ok(())
    }

    fn ensure_storage(&self) -> io::Result<()> {
        self.check_home(true)?;
        let projects = self.projects_dir();
        if !projects.exists() {
            DirBuilder::new().mode(0o700).create(&projects)?;
        }
        private_dir(&projects)
    }

    fn check_home(&self, create: bool) -> io::Result<()> {
        let parent = self
            .agent_home
            .parent()
            .ok_or_else(|| invalid("Agent home parent missing"))?;
        let metadata = fs::symlink_metadata(parent)?;
        if !metadata.file_type().is_dir()
            || metadata.uid() != unsafe { libc::geteuid() }
            || metadata.mode() & 0o022 != 0
            || fs::canonicalize(parent)? != parent
        {
            return Err(invalid("Unsafe agent home parent"));
        }
        if create && !self.agent_home.exists() {
            DirBuilder::new().mode(0o700).create(&self.agent_home)?;
        }
        if self.agent_home.exists() {
            private_dir(&self.agent_home)?;
        }
        Ok(())
    }

    fn projects_dir(&self) -> PathBuf {
        self.agent_home.join("projects")
    }
    fn project_dir(&self, id: &str) -> PathBuf {
        self.projects_dir().join(id)
    }
}

pub(crate) fn validate_name(name: &str) -> io::Result<()> {
    if name.trim() != name
        || name.is_empty()
        || name.len() > 80
        || name
            .chars()
            .any(|ch| ch.is_control() || ch == '/' || ch == '\\')
    {
        return Err(input(
            "Project name must be 1-80 visible bytes without slashes",
        ));
    }
    Ok(())
}

pub(crate) fn validate_folder(folder: &str) -> io::Result<()> {
    if folder.is_empty()
        || folder == "."
        || folder == ".."
        || folder.len() > 120
        || folder
            .chars()
            .any(|ch| ch.is_control() || ch == '/' || ch == '\\')
    {
        return Err(input("Invalid new folder name"));
    }
    Ok(())
}

pub(crate) fn valid_id(id: &str) -> bool {
    id.len() == 32
        && id
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
}

pub(crate) fn canonical_source(path: &Path) -> io::Result<PathBuf> {
    if !path.is_absolute() {
        return Err(input("Project root must be absolute"));
    }
    let root = fs::canonicalize(path)?;
    if root.as_os_str().len() > 512
        || root
            .to_str()
            .is_none_or(|text| text.chars().any(char::is_control))
    {
        return Err(input(
            "Project root is too long or contains control characters",
        ));
    }
    let metadata = fs::symlink_metadata(&root)?;
    // A project is an existing working directory, not private agent storage.
    // Group-writable source trees are valid when the current user owns the root;
    // the separately stored project brain still requires private permissions.
    if !metadata.file_type().is_dir() || metadata.uid() != unsafe { libc::geteuid() } {
        return Err(invalid("Project root must be a user-owned directory"));
    }
    Ok(root)
}

fn private_dir(path: &Path) -> io::Result<()> {
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.file_type().is_dir()
        || metadata.uid() != unsafe { libc::geteuid() }
        || metadata.mode() & 0o777 != 0o700
        || fs::canonicalize(path)? != path
    {
        return Err(invalid("Project directory must be private and canonical"));
    }
    Ok(())
}

fn private_file(path: &Path) -> io::Result<()> {
    let metadata = fs::symlink_metadata(path)?;
    private_metadata(&metadata)
}

fn private_metadata(metadata: &fs::Metadata) -> io::Result<()> {
    if !metadata.file_type().is_file()
        || metadata.uid() != unsafe { libc::geteuid() }
        || metadata.mode() & 0o777 != 0o600
    {
        return Err(invalid("Project file must be a private regular file"));
    }
    Ok(())
}

fn open_private_dir(path: &Path) -> io::Result<File> {
    private_dir(path)?;
    let directory = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
        .open(path)?;
    same_directory(path, &directory)?;
    Ok(directory)
}

fn same_directory(path: &Path, directory: &File) -> io::Result<()> {
    private_dir(path)?;
    let path_meta = fs::symlink_metadata(path)?;
    let pinned = directory.metadata()?;
    if (path_meta.dev(), path_meta.ino()) != (pinned.dev(), pinned.ino()) {
        return Err(invalid("Project directory changed during operation"));
    }
    Ok(())
}

fn open_file_at(directory: &File, name: &str) -> io::Result<File> {
    let name = CString::new(name).map_err(|_| input("Invalid project file name"))?;
    // SAFETY: directory is a pinned, already validated directory descriptor;
    // openat returns a new owned descriptor or -1, and never follows symlinks.
    let fd = unsafe {
        libc::openat(
            directory.as_raw_fd(),
            name.as_ptr(),
            libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_CLOEXEC,
        )
    };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: successful openat returned a fresh descriptor owned by this File.
    Ok(unsafe { File::from_raw_fd(fd) })
}

fn random_id() -> io::Result<String> {
    let mut bytes = [0_u8; 16];
    File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

fn write_manifest(directory: &Path, project: &Project) -> io::Result<()> {
    let pinned = open_private_dir(directory)?;
    let temporary = format!(".manifest-{}", random_id()?);
    let bytes = serde_json::to_vec(project).map_err(io::Error::other)?;
    if bytes.len() as u64 > MAX_MANIFEST_BYTES {
        return Err(input("Project metadata is too large"));
    }
    let name = CString::new(temporary.as_str()).map_err(|_| input("Invalid temporary name"))?;
    // SAFETY: pinned is a private directory; O_EXCL and O_NOFOLLOW prevent
    // replacing an existing entry or following an attacker-created symlink.
    let fd = unsafe {
        libc::openat(
            pinned.as_raw_fd(),
            name.as_ptr(),
            libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL | libc::O_NOFOLLOW | libc::O_CLOEXEC,
            0o600,
        )
    };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: successful openat returned a fresh owned descriptor.
    let mut file = unsafe { File::from_raw_fd(fd) };
    file.write_all(&bytes)?;
    file.sync_all()?;
    private_metadata(&file.metadata()?)?;
    let destination = CString::new(MANIFEST).unwrap();
    // SAFETY: both names are live C strings and refer to the same pinned
    // directory. renameat replaces only its manifest entry atomically.
    let result = unsafe {
        libc::renameat(
            pinned.as_raw_fd(),
            name.as_ptr(),
            pinned.as_raw_fd(),
            destination.as_ptr(),
        )
    };
    if result != 0 {
        return Err(io::Error::last_os_error());
    }
    pinned.sync_all()?;
    same_directory(directory, &pinned)?;
    Ok(())
}

/// RENAME_NOREPLACE prevents a concurrent or malicious process from making
/// an empty destination directory disappear during publication.
fn publish_new_directory(pending: &Path, published: &Path) -> io::Result<()> {
    let parent = pending
        .parent()
        .ok_or_else(|| input("Pending parent missing"))?;
    if published.parent() != Some(parent) {
        return Err(input("Project publication must stay in one directory"));
    }
    let pinned = open_private_dir(parent)?;
    let from = CString::new(
        pending
            .file_name()
            .ok_or_else(|| input("Pending name missing"))?
            .as_bytes(),
    )
    .map_err(|_| input("Invalid pending path"))?;
    let to = CString::new(
        published
            .file_name()
            .ok_or_else(|| input("Project name missing"))?
            .as_bytes(),
    )
    .map_err(|_| input("Invalid project path"))?;
    // SAFETY: both names are live C strings relative to the pinned parent.
    let result = unsafe {
        libc::renameat2(
            pinned.as_raw_fd(),
            from.as_ptr(),
            pinned.as_raw_fd(),
            to.as_ptr(),
            libc::RENAME_NOREPLACE,
        )
    };
    same_directory(parent, &pinned)?;
    if result == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

fn remove_file_at(directory: &File, name: &str) -> io::Result<()> {
    let name = CString::new(name).map_err(|_| input("Invalid project file name"))?;
    // SAFETY: directory pins the private project directory. unlinkat never
    // follows a symlink in the final component and cannot reach source files.
    let result = unsafe { libc::unlinkat(directory.as_raw_fd(), name.as_ptr(), 0) };
    if result == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

fn input(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}
fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn fixture() -> (tempfile::TempDir, Registry, PathBuf, PathBuf) {
        let temp = tempfile::tempdir().unwrap();
        let config = temp.path().join(".config");
        DirBuilder::new().mode(0o700).create(&config).unwrap();
        let first = temp.path().join("source-a");
        let second = temp.path().join("source-b");
        fs::create_dir(&first).unwrap();
        fs::create_dir(&second).unwrap();
        fs::set_permissions(&first, fs::Permissions::from_mode(0o700)).unwrap();
        fs::set_permissions(&second, fs::Permissions::from_mode(0o700)).unwrap();
        let registry = Registry::new(config.join("dope-agent"));
        (temp, registry, first, second)
    }

    #[test]
    fn project_brains_are_private_distinct_and_stable_across_updates() {
        let (_temp, registry, first, second) = fixture();
        registry.ensure_storage().unwrap();
        let general = registry.agent_home.join(DATABASE);
        fs::write(&general, b"existing general data").unwrap();
        fs::set_permissions(&general, fs::Permissions::from_mode(0o600)).unwrap();
        let before = fs::read(&general).unwrap();

        let a = registry.create_existing("Rust Rig", &first).unwrap();
        let b = registry.create_existing("Other", &second).unwrap();
        assert_ne!(a.id, b.id);
        for project in [&a, &b] {
            let directory = registry.project_dir(&project.id);
            assert_eq!(
                fs::metadata(&directory).unwrap().permissions().mode() & 0o777,
                0o700
            );
            assert_eq!(
                fs::metadata(directory.join(MANIFEST))
                    .unwrap()
                    .permissions()
                    .mode()
                    & 0o777,
                0o600
            );
            assert_eq!(
                fs::metadata(directory.join(DATABASE))
                    .unwrap()
                    .permissions()
                    .mode()
                    & 0o777,
                0o600
            );
            let engine = ContextEngine::open_at(&directory.join(DATABASE)).unwrap();
            assert!(engine.recent_exchanges().unwrap().is_empty());
        }
        assert!(!first.join(DATABASE).exists());
        assert!(!second.join(DATABASE).exists());
        assert_eq!(fs::read(&general).unwrap(), before);

        let renamed = registry.rename(&a.id, "Rust Lessons").unwrap();
        assert_eq!(renamed.id, a.id);
        assert_eq!(renamed.root, first);
        assert!(!registry.set_active(&a.id, false).unwrap().active);
        assert!(registry.set_active(&a.id, true).unwrap().active);
        let restarted = Registry::new(registry.agent_home.clone());
        let a_database = registry.project_dir(&a.id).join(DATABASE);
        let before_list = fs::read(&a_database).unwrap();
        assert_eq!(restarted.list().unwrap().projects.len(), 2);
        assert_eq!(fs::read(&a_database).unwrap(), before_list);
        assert_eq!(restarted.read(&a.id).unwrap().name, "Rust Lessons");
    }

    #[test]
    fn group_writable_user_owned_source_is_accepted_without_relaxing_brain_privacy() {
        let (_temp, registry, first, _second) = fixture();
        fs::set_permissions(&first, fs::Permissions::from_mode(0o775)).unwrap();

        let project = registry.create_existing("Group workspace", &first).unwrap();
        assert_eq!(project.root, first);
        assert_eq!(
            fs::metadata(&first).unwrap().permissions().mode() & 0o777,
            0o775
        );
        assert_eq!(
            fs::metadata(registry.project_dir(&project.id))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o700
        );
        assert_eq!(
            fs::metadata(registry.project_dir(&project.id).join(DATABASE))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );
    }

    #[test]
    fn invalid_names_duplicates_and_corrupt_entry_do_not_cross_brains() {
        let (_temp, registry, first, second) = fixture();
        assert!(registry.create_existing("../escape", &first).is_err());
        assert!(registry.create_existing(&"a".repeat(81), &first).is_err());
        assert!(
            registry
                .create_existing("Relative", Path::new("source-a"))
                .is_err()
        );
        let a = registry.create_existing("A", &first).unwrap();
        let b = registry.create_existing("B", &second).unwrap();
        assert!(registry.create_existing("Duplicate", &first).is_err());
        assert!(registry.relink(&b.id, &first).is_err());
        fs::write(registry.project_dir(&b.id).join(MANIFEST), b"{broken").unwrap();
        let list = registry.list().unwrap();
        assert_eq!(
            list.projects
                .iter()
                .map(|project| project.id.as_str())
                .collect::<Vec<_>>(),
            [a.id.as_str()]
        );
        assert_eq!(list.invalid_ids, [b.id]);
        assert_eq!(registry.read(&a.id).unwrap().root, first);
    }

    #[test]
    fn explicit_new_folder_and_quarantined_creation_stay_outside_source_data() {
        let (_temp, registry, first, _second) = fixture();
        assert!(registry.create_new("Bad", &first, "../other").is_err());
        let project = registry.create_new("New", &first, "lesson").unwrap();
        assert_eq!(project.root, first.join("lesson"));
        assert!(!project.root.join(DATABASE).exists());
        let pending = registry
            .projects_dir()
            .join(format!(".pending-{}", random_id().unwrap()));
        DirBuilder::new().mode(0o700).create(pending).unwrap();
        let list = registry.list().unwrap();
        assert_eq!(list.projects.len(), 1);
        assert!(list.invalid_ids.is_empty());
    }

    #[test]
    fn inactive_brain_deletion_preserves_the_source_and_other_brains() {
        let (_temp, registry, first, second) = fixture();
        let source_file = first.join("main.rs");
        fs::write(&source_file, "owner source").unwrap();
        let a = registry.create_existing("A", &first).unwrap();
        let b = registry.create_existing("B", &second).unwrap();
        let general = registry.agent_home.join(DATABASE);
        fs::write(&general, b"unrelated general bytes").unwrap();
        fs::set_permissions(&general, fs::Permissions::from_mode(0o600)).unwrap();
        let general_before = fs::read(&general).unwrap();
        let b_path = registry.project_dir(&b.id).join(DATABASE);
        let b_before = fs::read(&b_path).unwrap();
        assert!(registry.delete_brain(&a.id).is_err());
        registry.set_active(&a.id, false).unwrap();
        registry.delete_brain(&a.id).unwrap();
        assert!(!registry.project_dir(&a.id).exists());
        assert_eq!(fs::read_to_string(source_file).unwrap(), "owner source");
        assert_eq!(fs::read(&b_path).unwrap(), b_before);
        assert_eq!(fs::read(&general).unwrap(), general_before);
        assert_eq!(registry.list().unwrap().projects.len(), 1);
    }

    #[test]
    fn symlinked_manifest_directory_and_path_traversal_fail_closed() {
        use std::os::unix::fs::symlink;
        let (_temp, registry, first, second) = fixture();
        let a = registry.create_existing("A", &first).unwrap();
        let b = registry.create_existing("B", &second).unwrap();
        assert!(registry.read("../memory.db").is_err());
        let manifest = registry.project_dir(&a.id).join(MANIFEST);
        let original = registry.project_dir(&a.id).join("saved-manifest");
        fs::rename(&manifest, &original).unwrap();
        symlink(&original, &manifest).unwrap();
        assert!(registry.read(&a.id).is_err());
        assert_eq!(registry.read(&b.id).unwrap().name, "B");
        assert_eq!(
            registry.list().unwrap().invalid_ids,
            std::slice::from_ref(&a.id)
        );
        fs::remove_file(&manifest).unwrap();
        fs::rename(&original, &manifest).unwrap();

        let directory = registry.project_dir(&a.id);
        let moved = registry.projects_dir().join(format!(".pending-{}", a.id));
        fs::rename(&directory, &moved).unwrap();
        symlink(&first, &directory).unwrap();
        assert!(registry.read(&a.id).is_err());
        assert!(!first.join(DATABASE).exists());
    }

    #[test]
    fn failed_publication_leaves_no_selectable_project() {
        let (_temp, registry, first, _second) = fixture();
        registry.ensure_storage().unwrap();
        let id = registry.new_id().unwrap();
        // A conflicting destination must never be replaced by rename.
        DirBuilder::new()
            .mode(0o700)
            .create(registry.project_dir(&id))
            .unwrap();
        assert!(registry.create_existing_with_id("A", &first, &id).is_err());
        let list = registry.list().unwrap();
        assert!(list.projects.is_empty());
        assert_eq!(list.invalid_ids, [id]);
    }

    #[test]
    fn corrupt_brain_blocks_only_its_own_registration() {
        let (_temp, registry, first, second) = fixture();
        let a = registry.create_existing("A", &first).unwrap();
        let b = registry.create_existing("B", &second).unwrap();
        fs::write(
            registry.project_dir(&a.id).join(DATABASE),
            b"corrupt SQLite",
        )
        .unwrap();
        assert!(registry.read(&a.id).is_err());
        let listed = registry.list().unwrap();
        assert_eq!(listed.invalid_ids, [a.id]);
        assert_eq!(listed.projects[0].id, b.id);
    }
}
