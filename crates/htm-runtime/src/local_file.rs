//! Open only paths whose caller has already checked package containment.
//! Root documents may resolve an in-tree alias first; strict component paths
//! come here without canonicalizing away any symlink.

use std::fs::File;
use std::io::{self, Read};
use std::path::{Component, Path};

use rustix::fs::{AtFlags, FileType, Mode, OFlags, fstat, open, openat, statat};

#[derive(Debug)]
pub(crate) enum SecureReadError {
    Missing(io::Error),
    Symlink,
    Special,
    TooLarge,
    Mutation,
    Io(io::Error),
}

impl SecureReadError {
    pub(crate) fn from_io(error: io::Error) -> Self {
        if error.kind() == io::ErrorKind::NotFound {
            Self::Missing(error)
        } else {
            Self::Io(error)
        }
    }

    fn from_errno(error: rustix::io::Errno) -> Self {
        Self::from_io(error.into())
    }

    pub(crate) fn into_io(self) -> io::Error {
        match self {
            Self::Missing(e) | Self::Io(e) => e,
            Self::Symlink => {
                io::Error::new(io::ErrorKind::InvalidInput, "unexpected symbolic link")
            }
            Self::Special => io::Error::new(io::ErrorKind::InvalidInput, "expected a regular file"),
            Self::TooLarge => {
                io::Error::new(io::ErrorKind::InvalidData, "file exceeds the read limit")
            }
            Self::Mutation => {
                io::Error::new(io::ErrorKind::InvalidData, "file changed during read")
            }
        }
    }
}

/// Walk from the filesystem root with directory descriptors. Even if a
/// directory is replaced after validation, never follow a new link. PATH
/// requires only search permission on the directories, not enumeration.
pub(crate) fn read_regular_file(path: &Path, max_bytes: u64) -> Result<Vec<u8>, SecureReadError> {
    let mut parts = path.components().peekable();
    if parts.next() != Some(Component::RootDir) {
        return Err(SecureReadError::Special);
    }
    let dir_flags = OFlags::PATH | OFlags::DIRECTORY | OFlags::CLOEXEC | OFlags::NOFOLLOW;
    let mut directory = open("/", dir_flags, Mode::empty()).map_err(SecureReadError::from_errno)?;
    while let Some(part) = parts.next() {
        let Component::Normal(name) = part else {
            return Err(SecureReadError::Special);
        };
        if parts.peek().is_some() {
            directory = openat(&directory, name, dir_flags, Mode::empty()).map_err(|error| {
                // O_DIRECTORY can return ENOTDIR for both a file and a link.
                match statat(&directory, name, AtFlags::SYMLINK_NOFOLLOW) {
                    Ok(stat) if FileType::from_raw_mode(stat.st_mode).is_symlink() => {
                        SecureReadError::Symlink
                    }
                    Ok(stat) if !FileType::from_raw_mode(stat.st_mode).is_dir() => {
                        SecureReadError::Special
                    }
                    _ => SecureReadError::from_errno(error),
                }
            })?;
            continue;
        }
        let observed = statat(&directory, name, AtFlags::SYMLINK_NOFOLLOW)
            .map_err(SecureReadError::from_errno)?;
        let kind = FileType::from_raw_mode(observed.st_mode);
        if kind.is_symlink() {
            return Err(SecureReadError::Symlink);
        }
        if !kind.is_file() {
            return Err(SecureReadError::Special);
        }
        let flags = OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK;
        let descriptor =
            openat(&directory, name, flags, Mode::empty()).map_err(SecureReadError::from_errno)?;
        let before = fstat(&descriptor).map_err(SecureReadError::from_errno)?;
        if !FileType::from_raw_mode(before.st_mode).is_file() {
            return Err(SecureReadError::Special);
        }
        if observed.st_dev != before.st_dev || observed.st_ino != before.st_ino {
            return Err(SecureReadError::Mutation);
        }
        let length = u64::try_from(before.st_size).map_err(|_| SecureReadError::TooLarge)?;
        if length > max_bytes {
            return Err(SecureReadError::TooLarge);
        }
        let file = File::from(descriptor);
        let mut bytes = Vec::new();
        (&file)
            .take(max_bytes.saturating_add(1))
            .read_to_end(&mut bytes)
            .map_err(SecureReadError::from_io)?;
        if bytes.len() as u64 > max_bytes {
            return Err(SecureReadError::TooLarge);
        }
        let after = fstat(&file).map_err(SecureReadError::from_errno)?;
        let stable = before.st_dev == after.st_dev
            && before.st_ino == after.st_ino
            && before.st_size == after.st_size
            && before.st_mtime == after.st_mtime
            && before.st_mtime_nsec == after.st_mtime_nsec
            && before.st_ctime == after.st_ctime
            && before.st_ctime_nsec == after.st_ctime_nsec
            && length == bytes.len() as u64;
        if !stable {
            return Err(SecureReadError::Mutation);
        }

        return Ok(bytes);
    }
    Err(SecureReadError::Special)
}

pub(crate) fn read_text(
    path: &Path,
    max_bytes: u64,
    operation: &'static str,
) -> Result<String, crate::RuntimeError> {
    let bytes = read_regular_file(path, max_bytes).map_err(|error| match error {
        SecureReadError::TooLarge => crate::RuntimeError::LimitExceeded(format!(
            "{operation}: file exceeds {max_bytes} bytes"
        )),
        _ => crate::RuntimeError::io(operation, path, error.into_io()),
    })?;
    String::from_utf8(bytes).map_err(|error| {
        crate::RuntimeError::io(
            operation,
            path,
            io::Error::new(io::ErrorKind::InvalidData, error.utf8_error()),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    #[test]
    fn file_reads_enforce_limits_and_never_follow_replacement_links() {
        let root = std::env::temp_dir()
            .canonicalize()
            .unwrap()
            .join(format!("htmshell-local-read-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let assets = root.join("assets");
        std::fs::create_dir(&assets).unwrap();
        let file = assets.join("source");
        std::fs::write(&file, b"example").unwrap();
        assert_eq!(read_regular_file(&file, 7).unwrap(), b"example");
        assert!(matches!(
            read_regular_file(&file, 6),
            Err(SecureReadError::TooLarge)
        ));
        assert!(matches!(
            read_regular_file(&assets, 99),
            Err(SecureReadError::Special)
        ));
        // Model replacement after resolution, with both targets kept local.
        std::fs::rename(&file, assets.join("saved")).unwrap();
        symlink("saved", &file).unwrap();
        assert!(matches!(
            read_regular_file(&file, 7),
            Err(SecureReadError::Symlink)
        ));
        std::fs::rename(&assets, root.join("saved-assets")).unwrap();
        symlink("saved-assets", &assets).unwrap();
        assert!(matches!(
            read_regular_file(&assets.join("saved"), 7),
            Err(SecureReadError::Symlink)
        ));
        std::fs::remove_dir_all(root).unwrap();
    }
}
