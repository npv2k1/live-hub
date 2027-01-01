use crate::error::AppError;
use std::{
    fs::{self, DirBuilder, File, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    sync::Mutex,
};
use tauri::{AppHandle, Manager};

static MIGRATION: Mutex<()> = Mutex::new(());
static TEMP_ID: AtomicU64 = AtomicU64::new(0);
const MARKER: &str = ".migrated-v1";

fn error() -> AppError {
    AppError::Settings("Không thể truy cập thư mục ~/.live-hub".into())
}

pub fn private_dir(path: &Path) -> io::Result<()> {
    let mut builder = DirBuilder::new();
    builder.recursive(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    match builder.create(path) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(e),
    }
    if !path.symlink_metadata()?.is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "not a real directory",
        ));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

fn temporary(dir: &Path) -> io::Result<(PathBuf, File)> {
    loop {
        let path = dir.join(format!(
            ".livehub-{}-{}.tmp",
            std::process::id(),
            TEMP_ID.fetch_add(1, Ordering::Relaxed)
        ));
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        match options.open(&path) {
            Ok(file) => return Ok((path, file)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
}

fn write_temp(
    target: &Path,
    contents: impl FnOnce(&mut File) -> io::Result<()>,
    replace: bool,
) -> io::Result<()> {
    let parent = target.parent().ok_or(io::ErrorKind::InvalidInput)?;
    let (temp, mut file) = temporary(parent)?;
    let result = contents(&mut file).and_then(|()| file.sync_all());
    drop(file);
    let result = result.and_then(|()| {
        if replace {
            fs::rename(&temp, target)
        } else {
            match fs::hard_link(&temp, target) {
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Ok(()),
                other => other,
            }
        }
    });
    let _ = fs::remove_file(temp);
    result
}

pub fn atomic_write(path: &Path, data: &[u8]) -> io::Result<()> {
    write_temp(path, |file| file.write_all(data), true)
}

fn copy_once(source: &Path, target: &Path) -> io::Result<()> {
    match source.symlink_metadata() {
        Ok(meta) if meta.is_file() => {}
        Ok(_) => return Ok(()), // Never follow links or special files.
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    }
    match target.symlink_metadata() {
        Ok(_) => return Ok(()), // Existing new data always wins.
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    write_temp(
        target,
        |file| {
            io::copy(&mut File::open(source)?, file)?;
            Ok(())
        },
        false,
    )
}

fn copy_folder(source: &Path, target: &Path, extensions: &[&str]) -> io::Result<()> {
    match source.symlink_metadata() {
        Ok(meta) if meta.is_dir() => {}
        Ok(_) => return Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    }
    private_dir(target)?;
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        if entry
            .path()
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| extensions.contains(&ext))
        {
            copy_once(&entry.path(), &target.join(entry.file_name()))?;
        }
    }
    Ok(())
}

fn migrate(root: &Path, legacy_config: &Path, legacy_data: &Path) -> io::Result<()> {
    if root.join(MARKER).is_file() {
        return Ok(());
    }
    copy_once(
        &legacy_config.join("settings.json"),
        &root.join("settings.json"),
    )?;
    copy_folder(
        &legacy_data.join("notes"),
        &root.join("notes"),
        &["jsonl", "wav"],
    )?;
    copy_folder(&legacy_data.join("logs"), &root.join("logs"), &["jsonl"])?;
    // Mark only after successful copies; deleted new notes are never resurrected.
    atomic_write(&root.join(MARKER), b"1\n")
}

pub fn root(app: &AppHandle) -> Result<PathBuf, AppError> {
    let _guard = MIGRATION.lock().map_err(|_| error())?;
    let base = app
        .path()
        .home_dir()
        .map_err(|_| error())?
        .join(".live-hub");
    private_dir(&base).map_err(|_| error())?;
    let root = if app.config().identifier.ends_with(".dev") {
        base.join("dev")
    } else {
        base
    };
    private_dir(&root).map_err(|_| error())?;
    if !root.join(MARKER).is_file() {
        let legacy_config = app.path().app_data_dir().map_err(|_| error())?;
        let legacy_data = app.path().app_local_data_dir().map_err(|_| error())?;
        migrate(&root, &legacy_config, &legacy_data).map_err(|_| error())?;
    }
    Ok(root)
}

pub fn folder(app: &AppHandle, name: &str) -> Result<PathBuf, AppError> {
    let path = root(app)?.join(name);
    private_dir(&path).map_err(|_| error())?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn migration_preserves_new_files_and_does_not_resurrect_deleted_notes() {
        let tmp = std::env::temp_dir().join(format!(
            "livehub-storage-{}-{}",
            std::process::id(),
            TEMP_ID.fetch_add(1, Ordering::Relaxed)
        ));
        private_dir(&tmp).unwrap();
        let old = tmp.join("old");
        let new = tmp.join("new");
        private_dir(&old).unwrap();
        private_dir(&new).unwrap();
        private_dir(&old.join("notes")).unwrap();
        private_dir(&old.join("logs")).unwrap();
        fs::write(old.join("settings.json"), b"old").unwrap();
        fs::write(new.join("settings.json"), b"new").unwrap();
        fs::write(old.join("notes/a.jsonl"), b"fixture").unwrap();
        fs::write(old.join("notes/a.wav"), b"wave").unwrap();
        fs::write(old.join("logs/log.jsonl"), b"log").unwrap();
        migrate(&new, &old, &old).unwrap();
        assert_eq!(fs::read(new.join("settings.json")).unwrap(), b"new");
        assert_eq!(fs::read(new.join("notes/a.jsonl")).unwrap(), b"fixture");
        assert_eq!(fs::read(new.join("notes/a.wav")).unwrap(), b"wave");
        assert_eq!(fs::read(new.join("logs/log.jsonl")).unwrap(), b"log");
        fs::remove_file(new.join("notes/a.jsonl")).unwrap();
        migrate(&new, &old, &old).unwrap();
        assert!(!new.join("notes/a.jsonl").exists());
        assert!(old.join("notes/a.jsonl").exists());
        fs::remove_dir_all(tmp).unwrap();
    }
    #[cfg(unix)]
    #[test]
    fn atomic_write_uses_private_mode_and_replaces_contents() {
        use std::os::unix::fs::PermissionsExt;
        let path = std::env::temp_dir().join(format!(
            "livehub-file-{}-{}",
            std::process::id(),
            TEMP_ID.fetch_add(1, Ordering::Relaxed)
        ));
        private_dir(&path).unwrap();
        let file = path.join("data");
        atomic_write(&file, b"first").unwrap();
        atomic_write(&file, b"second").unwrap();
        assert_eq!(fs::read(&file).unwrap(), b"second");
        assert_eq!(
            fs::metadata(&file).unwrap().permissions().mode() & 0o777,
            0o600
        );
        fs::remove_dir_all(path).unwrap();
    }
}
