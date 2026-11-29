//! Replace the imported configuration file with a reviewed copy, after a
//! timestamped backup. This is the only path that writes a user's config: it
//! refuses when the file changed since import (other than by this app's own
//! last replacement), never overwrites a backup, and writes atomically.
use hyprland_editor_core::{lua::source_hash, source::SourceIdentity, storage, MAX_DOCUMENT_BYTES};
use std::{
    collections::HashMap,
    ffi::OsString,
    fs::{File, OpenOptions},
    io::Write,
    os::unix::{
        ffi::OsStringExt,
        fs::{MetadataExt, OpenOptionsExt, PermissionsExt},
    },
    path::{Path, PathBuf},
    sync::Mutex,
};

/// What this process last wrote to each replaced file, so a second replace or
/// an undo is not mistaken for an outside edit.
static WRITTEN: Mutex<Option<HashMap<PathBuf, String>>> = Mutex::new(None);

fn written(path: &Path) -> Option<String> {
    WRITTEN.lock().ok()?.as_ref()?.get(path).cloned()
}
fn record(path: &Path, content: &str) {
    if let Ok(mut map) = WRITTEN.lock() {
        map.get_or_insert_with(HashMap::new)
            .insert(path.to_owned(), source_hash(content));
    }
}

/// The file a replacement writes: the recorded symlink target when the import
/// went through links, otherwise the selected file itself.
#[derive(Clone, Debug)]
pub(super) struct Target {
    pub path: PathBuf,
    /// The path the user selected, when it is a symlink to `path`.
    pub link: Option<PathBuf>,
    sha256: String,
}

impl Target {
    pub fn new(origin: &SourceIdentity) -> Self {
        let selected = PathBuf::from(OsString::from_vec(origin.selected_path.clone()));
        let path = origin.resolved_path.clone().map_or_else(
            || selected.clone(),
            |p| PathBuf::from(OsString::from_vec(p)),
        );
        Target {
            link: (path != selected).then_some(selected),
            path,
            sha256: origin.sha256.clone(),
        }
    }
    /// The backup name for a timestamp such as `2026-11-29-0630`; later ones get
    /// a counter so an existing backup is never reused.
    pub fn backup_name(&self, stamp: &str, attempt: usize) -> PathBuf {
        let mut name = self.path.file_name().unwrap_or_default().to_owned();
        name.push(format!(".{stamp}"));
        if attempt > 0 {
            name.push(format!("-{attempt}"));
        }
        name.push(".bak");
        self.path.with_file_name(name)
    }
    /// Current bytes and mode, after checking the file is still the imported
    /// revision (or this process's last replacement) at the same place.
    fn current(&self) -> Result<(String, u32), String> {
        if let Some(link) = &self.link {
            let now =
                std::fs::canonicalize(link).map_err(|e| format!("{}: {e}", link.display()))?;
            if now != self.path {
                return Err(format!(
                    "{} now points to {} instead of the imported {}. Nothing was written.",
                    link.display(),
                    now.display(),
                    self.path.display()
                ));
            }
        }
        let (content, meta) =
            storage::read_bounded(&self.path, MAX_DOCUMENT_BYTES).map_err(|e| {
                format!(
                    "Cannot read {} as a regular file ({e}). Nothing was written.",
                    self.path.display()
                )
            })?;
        let hash = source_hash(&content);
        if hash != self.sha256 && Some(&hash) != written(&self.path).as_ref() {
            return Err(format!(
                "{} changed since it was imported. Nothing was written, so those edits are kept; import it again to include them.",
                self.path.display()
            ));
        }
        Ok((content, meta.mode() & 0o7777))
    }
    /// Back up the current file, then replace it with `content`. Returns the backup.
    pub fn replace(&self, content: &str, stamp: &str) -> Result<PathBuf, String> {
        let (current, mode) = self.current()?;
        let mut attempt = 0;
        let backup = loop {
            let path = self.backup_name(stamp, attempt);
            match create(&path, mode) {
                Ok(file) => break (path, file),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && attempt < 99 => {
                    attempt += 1
                }
                Err(e) => {
                    return Err(format!(
                        "Cannot create a backup beside the file: {e}. Nothing was written."
                    ))
                }
            }
        };
        let (backup, mut file) = backup;
        file.write_all(current.as_bytes())
            .and_then(|()| file.sync_all())
            .map_err(|e| {
                format!(
                    "Cannot write the backup {}: {e}. The original is unchanged.",
                    backup.display()
                )
            })?;
        drop(file);
        // Re-check just before the rename so an edit made meanwhile is kept.
        self.current()?;
        self.write_atomic(content, mode)?;
        Ok(backup)
    }
    /// Restore a backup made by `replace`, only while the file still holds the
    /// copy this process wrote.
    pub fn undo(&self, backup: &Path) -> Result<(), String> {
        let (content, meta) = storage::read_bounded(&self.path, MAX_DOCUMENT_BYTES)
            .map_err(|e| format!("Cannot read {}: {e}", self.path.display()))?;
        if written(&self.path) != Some(source_hash(&content)) {
            return Err(format!(
                "{} changed after the replacement; it was not restored. The backup is still at {}.",
                self.path.display(),
                backup.display()
            ));
        }
        let (saved, _) = storage::read_bounded(backup, MAX_DOCUMENT_BYTES)
            .map_err(|e| format!("Cannot read the backup {}: {e}", backup.display()))?;
        self.write_atomic(&saved, meta.mode() & 0o7777)
    }
    fn write_atomic(&self, content: &str, mode: u32) -> Result<(), String> {
        let dir = self.path.parent().ok_or("The file has no parent folder")?;
        let name = self.path.file_name().ok_or("The file has no name")?;
        let mut temp = None;
        for n in 0..100 {
            let mut tmp = OsString::from(".");
            tmp.push(name);
            tmp.push(format!(".hye-{}-{n}.tmp", std::process::id()));
            let path = dir.join(tmp);
            match create(&path, mode) {
                Ok(file) => {
                    temp = Some((path, file));
                    break;
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => {
                    return Err(format!(
                        "Cannot create a temporary file beside {}: {e}",
                        self.path.display()
                    ))
                }
            }
        }
        let (temp, mut file) = temp.ok_or("Cannot pick a temporary file name")?;
        let result = file
            .write_all(content.as_bytes())
            .and_then(|()| file.sync_all())
            .and_then(|()| std::fs::rename(&temp, &self.path))
            .and_then(|()| File::open(dir)?.sync_all());
        if let Err(e) = result {
            let _ = std::fs::remove_file(&temp);
            return Err(format!("Cannot replace {}: {e}", self.path.display()));
        }
        record(&self.path, content);
        Ok(())
    }
}

/// A new file that is never a followed link; the mode is set past the umask.
fn create(path: &Path, mode: u32) -> std::io::Result<File> {
    let file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(path)?;
    file.set_permissions(std::fs::Permissions::from_mode(mode))?;
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::symlink};

    fn dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("hye-replace-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }
    fn target(path: &Path) -> Target {
        Target::new(&storage::read_source(path).unwrap().identity)
    }

    #[test]
    fn replaces_with_a_backup_keeps_the_mode_and_undoes() {
        let dir = dir("basic");
        let file = dir.join("hyprland.lua");
        fs::write(&file, "old\n").unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o640)).unwrap();
        let target = target(&file);
        // An existing backup with the same timestamp is never overwritten.
        fs::write(target.backup_name("2026-11-29-0630", 0), "earlier").unwrap();
        let backup = target.replace("new\n", "2026-11-29-0630").unwrap();
        assert_eq!(backup, dir.join("hyprland.lua.2026-11-29-0630-1.bak"));
        assert_eq!(fs::read_to_string(&backup).unwrap(), "old\n");
        assert_eq!(
            fs::read_to_string(target.backup_name("2026-11-29-0630", 0)).unwrap(),
            "earlier"
        );
        assert_eq!(fs::read_to_string(&file).unwrap(), "new\n");
        assert_eq!(fs::metadata(&file).unwrap().mode() & 0o7777, 0o640);
        assert_eq!(
            fs::read_dir(&dir).unwrap().count(),
            3,
            "no temporary file is left"
        );
        // A second replace from the same import is not an outside edit.
        target.replace("newer\n", "2026-11-29-0631").unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "newer\n");
        let last = dir.join("hyprland.lua.2026-11-29-0631.bak");
        assert_eq!(fs::read_to_string(&last).unwrap(), "new\n");
        target.undo(&last).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "new\n");
        assert_eq!(fs::metadata(&file).unwrap().mode() & 0o7777, 0o640);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn refuses_outside_edits_and_moved_links() {
        let dir = dir("refuse");
        let file = dir.join("hyprland.conf");
        fs::write(&file, "a = 1\n").unwrap();
        let target = target(&file);
        fs::write(&file, "a = 2 # hand edit\n").unwrap();
        let error = target.replace("a = 3\n", "stamp").unwrap_err();
        assert!(error.contains("changed since it was imported"), "{error}");
        assert_eq!(fs::read_to_string(&file).unwrap(), "a = 2 # hand edit\n");
        assert_eq!(
            fs::read_dir(&dir).unwrap().count(),
            1,
            "no backup on refusal"
        );
        // Undo is refused once the file no longer holds the written copy.
        fs::write(&file, "a = 1\n").unwrap();
        let backup = target.replace("a = 3\n", "stamp").unwrap();
        fs::write(&file, "a = 4\n").unwrap();
        assert!(target.undo(&backup).unwrap_err().contains("changed after"));
        assert_eq!(fs::read_to_string(&file).unwrap(), "a = 4\n");

        // A symlinked config is written at its recorded target, explicitly.
        let real = dir.join("real.lua");
        fs::write(&real, "x\n").unwrap();
        let link = dir.join("hyprland.lua");
        symlink(&real, &link).unwrap();
        let captured = crate::capture_worker::read_selected(&link);
        // The isolated capture worker may be unavailable in unit tests; build
        // the identity a capture through the link records instead.
        let mut identity = storage::read_source(&real).unwrap().identity;
        if let Ok(c) = captured {
            identity = c.identity;
        } else {
            identity.selected_path = link.as_os_str().as_encoded_bytes().to_vec();
            identity.resolved_path = Some(
                fs::canonicalize(&real)
                    .unwrap()
                    .as_os_str()
                    .as_encoded_bytes()
                    .to_vec(),
            );
        }
        let target = Target::new(&identity);
        assert_eq!(target.link.as_deref(), Some(link.as_path()));
        target.replace("y\n", "stamp").unwrap();
        assert_eq!(fs::read_to_string(&real).unwrap(), "y\n");
        assert!(fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink());
        // Pointed elsewhere since import: refused.
        let other = dir.join("other.lua");
        fs::write(&other, "y\n").unwrap();
        fs::remove_file(&link).unwrap();
        symlink(&other, &link).unwrap();
        assert!(target
            .replace("z\n", "stamp2")
            .unwrap_err()
            .contains("now points to"));
        // A target that became a link is not followed.
        let plain = Target::new(&storage::read_source(&other).unwrap().identity);
        fs::rename(&other, dir.join("moved.lua")).unwrap();
        symlink(dir.join("moved.lua"), &other).unwrap();
        assert!(plain
            .replace("z\n", "stamp3")
            .unwrap_err()
            .contains("regular file"));
        fs::remove_dir_all(&dir).unwrap();
    }
}
