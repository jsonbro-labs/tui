//! Writing files so that a failure never leaves half of one.

use std::fs::{self, OpenOptions};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use tempfile::NamedTempFile;

/// Write a new file. Fails if there is one already.
pub fn create(path: &Path, text: &str) -> io::Result<()> {
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    let written = file
        .write_all(text.as_bytes())
        .and_then(|()| file.sync_all());
    if written.is_err() {
        // It was made just now, so nothing of the user's is lost.
        let _ = fs::remove_file(path);
    }
    written
}

/// Replace a file's contents in one step, keeping its permissions.
pub fn replace(path: &Path, text: &str) -> io::Result<()> {
    // Write to what a link points at, rather than replacing the link.
    let path = match fs::canonicalize(path) {
        Err(error) if error.kind() == ErrorKind::NotFound => path.to_owned(),
        found => found?,
    };
    let folder = path.parent().unwrap_or(Path::new("."));
    let mut file = NamedTempFile::new_in(folder)?;
    file.write_all(text.as_bytes())?;
    if let Ok(existing) = fs::metadata(&path) {
        if existing.permissions().readonly() {
            return Err(io::Error::new(
                ErrorKind::PermissionDenied,
                "it is read-only",
            ));
        }
        file.as_file().set_permissions(existing.permissions())?;
    }
    file.as_file().sync_all()?;
    file.persist(&path)?;
    Ok(())
}

/// A folder for the files of programs: from a variable, or in the user's home.
pub fn user_folder(windows: &str, standard: &str, in_home: &str) -> Option<PathBuf> {
    let from = |name| std::env::var_os(name).map(PathBuf::from);
    if cfg!(windows) {
        return from(windows);
    }
    // A relative one is to be ignored, says the standard.
    from(standard)
        .filter(|path| path.is_absolute())
        .or_else(|| Some(std::env::home_dir()?.join(in_home)))
}

/// A typed path, with `~` for the home folder.
pub fn expand(typed: &str) -> PathBuf {
    let home = || std::env::home_dir().filter(|home| !home.as_os_str().is_empty());
    match typed.strip_prefix('~') {
        Some(rest) if rest.is_empty() || rest.starts_with('/') => match home() {
            Some(home) => home.join(rest.trim_start_matches('/')),
            None => typed.into(),
        },
        _ => typed.into(),
    }
}

/// A path as short as it can be written, for display.
pub fn short(path: &Path) -> String {
    let here = std::env::current_dir().ok();
    if let Some(inside) = here.and_then(|here| path.strip_prefix(here).ok().map(Path::to_owned)) {
        return inside.to_string_lossy().into();
    }
    let home = std::env::home_dir().filter(|home| !home.as_os_str().is_empty());
    match home.and_then(|home| path.strip_prefix(home).ok().map(Path::to_owned)) {
        Some(inside) => format!("~/{}", inside.to_string_lossy()),
        None => path.to_string_lossy().into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creating_never_touches_a_file_that_is_there() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.json");
        create(&path, "1").unwrap();
        let error = create(&path, "2").unwrap_err();
        assert_eq!(error.kind(), ErrorKind::AlreadyExists);
        assert_eq!(fs::read_to_string(&path).unwrap(), "1");
        replace(&path, "2").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "2");
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn replacing_keeps_links_and_permissions_and_respects_read_only() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let folder = tempfile::tempdir().unwrap();
        let (path, link) = (folder.path().join("a.json"), folder.path().join("link"));
        create(&path, "1").unwrap();
        symlink(&path, &link).unwrap();
        let mode = |mode| fs::set_permissions(&path, fs::Permissions::from_mode(mode)).unwrap();
        mode(0o640);
        replace(&link, "2").unwrap();
        assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
        assert_eq!(fs::read_to_string(&path).unwrap(), "2");
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o640
        );
        mode(0o440);
        assert!(replace(&path, "3").is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "2");
    }

    #[test]
    fn only_a_leading_tilde_is_the_home_folder() {
        let home = std::env::home_dir().unwrap();
        assert_eq!(expand("~/a"), home.join("a"));
        assert_eq!(expand("~"), home);
        assert_eq!(expand("a~"), PathBuf::from("a~"));
        assert_eq!(expand("~b/c"), PathBuf::from("~b/c"));
    }
}
