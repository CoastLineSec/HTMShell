//! Linux directory notifications for an explicit, root-relative set of inputs.
//! The caller rebuilds the set after changes; no scanning or file reads here.

use rustix::fs::inotify::{self, CreateFlags, ReadFlags, WatchFlags};
use rustix::fs::{CWD, Mode, OFlags, ResolveFlags, openat2};
use rustix::io::Errno;
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::{OsStr, OsString};
use std::io;
use std::mem::MaybeUninit;
use std::os::fd::{AsFd, AsRawFd, BorrowedFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::path::{Component, Path, PathBuf};

// Bound both the transient directory plan (including missing prefixes) and
// the retained basename index. Shared ancestors count once per source.
const MAX_DIRECTORIES: usize = 4_096;
const MAX_NAMES: usize = 65_536;
const MAX_PATH_BYTES: usize = 4_096;
const MAX_TOTAL_PATH_BYTES: usize = 16 * 1024 * 1024;
const READ_BYTES: usize = 8 * 1024;
const MAX_READS_PER_TURN: usize = 4;

#[derive(Debug)]
pub(super) struct Source {
    fd: OwnedFd,
    names: BTreeMap<i32, BTreeSet<OsString>>,
}

impl AsFd for Source {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.fd.as_fd()
    }
}

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

fn directory_plan(inputs: &BTreeSet<PathBuf>) -> io::Result<BTreeMap<PathBuf, BTreeSet<OsString>>> {
    let mut directories = BTreeMap::<PathBuf, BTreeSet<OsString>>::new();
    let mut bytes_left = MAX_TOTAL_PATH_BYTES;
    let mut names_left = MAX_NAMES;
    for input in inputs {
        let bytes = input.as_os_str().as_bytes();
        if bytes.is_empty()
            || bytes.len() > MAX_PATH_BYTES
            || bytes.contains(&0)
            || input
                .components()
                .any(|c| !matches!(c, Component::Normal(_)))
        {
            return Err(invalid("expected a bounded relative watch input"));
        }
        bytes_left = bytes_left
            .checked_sub(bytes.len())
            .ok_or_else(|| invalid("watch input byte limit exceeded"))?;
        // Watch each ancestor's entry too. If a parent is missing, its
        // creation in the nearest existing directory still triggers a retry.
        let mut path = input.as_path();
        while let Some(parent) = path.parent() {
            let name = path
                .file_name()
                .ok_or_else(|| invalid("missing watch name"))?;
            let names = directories.entry(parent.to_owned()).or_default();
            let ancestors_covered = !names.is_empty();
            if names.insert(name.to_owned()) {
                names_left = names_left
                    .checked_sub(1)
                    .ok_or_else(|| invalid("watch entry limit exceeded"))?;
            }
            if directories.len() > MAX_DIRECTORIES {
                return Err(invalid("watch directory limit exceeded"));
            }
            if ancestors_covered {
                break;
            }
            path = parent;
        }
    }
    Ok(directories)
}

impl Source {
    pub(super) fn arm(root: &Path, inputs: &BTreeSet<PathBuf>) -> io::Result<Self> {
        if !root.is_absolute() || root.components().any(|c| c == Component::ParentDir) {
            return Err(invalid("expected an absolute composition root"));
        }
        let plan = directory_plan(inputs)?;
        let flags = OFlags::PATH | OFlags::DIRECTORY | OFlags::CLOEXEC;
        let root = openat2(CWD, root, flags, Mode::empty(), ResolveFlags::NO_SYMLINKS)?;
        let fd = inotify::init(CreateFlags::NONBLOCK | CreateFlags::CLOEXEC)?;
        let mask = WatchFlags::ONLYDIR
            | WatchFlags::CREATE
            | WatchFlags::MODIFY
            | WatchFlags::CLOSE_WRITE
            | WatchFlags::ATTRIB
            | WatchFlags::DELETE
            | WatchFlags::MOVE
            | WatchFlags::DELETE_SELF
            | WatchFlags::MOVE_SELF;
        let mut names = BTreeMap::<i32, BTreeSet<OsString>>::new();
        for (parent, children) in plan {
            let path = if parent.as_os_str().is_empty() {
                Path::new(".")
            } else {
                &parent
            };
            // Resolve every prefix from the pinned root. Never follow even an
            // in-tree alias: its approved canonical path is a separate input.
            let directory = match openat2(
                &root,
                path,
                flags,
                Mode::empty(),
                ResolveFlags::BENEATH | ResolveFlags::NO_SYMLINKS,
            ) {
                Ok(dir) => dir,
                Err(Errno::NOENT | Errno::NOTDIR | Errno::LOOP) => continue,
                Err(error) => return Err(error.into()),
            };
            // inotify has no add_watch_at. Follow this process's own pinned
            // descriptor, not a second lookup of a replaceable package path.
            let pinned = format!("/proc/self/fd/{}", directory.as_raw_fd());
            let wd = inotify::add_watch(&fd, pinned, mask)?;
            names.entry(wd).or_default().extend(children);
        }
        Ok(Self { fd, names })
    }

    fn relevant(&self, wd: i32, events: ReadFlags, name: Option<&OsStr>) -> bool {
        if events.intersects(
            ReadFlags::QUEUE_OVERFLOW
                | ReadFlags::IGNORED
                | ReadFlags::UNMOUNT
                | ReadFlags::MOVE_SELF
                | ReadFlags::DELETE_SELF,
        ) {
            return true;
        }
        self.names
            .get(&wd)
            .is_some_and(|names| name.is_none_or(|name| names.contains(name)))
    }

    pub(super) fn drain(&mut self) -> io::Result<bool> {
        let mut buffer = [MaybeUninit::uninit(); READ_BYTES];
        let mut reader = inotify::Reader::new(&self.fd, &mut buffer);
        let mut changed = false;
        for _ in 0..MAX_READS_PER_TURN {
            // Finish each prefetched buffer. Excess *kernel* events leave
            // the fd readable for the next turn without starving other fds.
            loop {
                let event = match reader.next() {
                    Ok(event) => event,
                    Err(Errno::AGAIN | Errno::INTR) => return Ok(changed),
                    Err(error) => return Err(error.into()),
                };
                let name = event
                    .file_name()
                    .map(|name| OsStr::from_bytes(name.to_bytes()));
                changed |= self.relevant(event.wd(), event.events(), name);
                if reader.is_buffer_empty() {
                    break;
                }
            }
        }
        Ok(changed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::io::Write;
    use std::os::unix::fs::symlink;

    struct Fixture(PathBuf);

    impl Fixture {
        fn new(label: &str) -> Self {
            let path = std::env::temp_dir()
                .canonicalize()
                .unwrap()
                .join(format!("htmshell-watch-{label}-{}", std::process::id()));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn detects_in_place_writes_atomic_renames_and_recreation_without_matching_neighbors() {
        let Fixture(ref root) = Fixture::new("files");
        let target = root.join("panel.html");
        fs::write(&target, b"initial").unwrap();
        let mut source = Source::arm(root, &BTreeSet::from(["panel.html".into()])).unwrap();
        assert!(!source.drain().unwrap());
        let temp = root.join("panel.html.new");
        fs::write(&temp, b"replacement").unwrap();
        assert!(!source.drain().unwrap());
        fs::rename(&temp, &target).unwrap();
        assert!(source.drain().unwrap());
        let mut file = fs::OpenOptions::new().append(true).open(&target).unwrap();
        file.write_all(b"edit").unwrap();
        assert!(source.drain().unwrap());
        drop(file);
        assert!(source.drain().unwrap());
        fs::remove_file(&target).unwrap();
        assert!(source.drain().unwrap());
        fs::write(&target, b"restored").unwrap();
        assert!(source.drain().unwrap());
        assert!(!source.drain().unwrap());
    }

    #[test]
    fn watches_the_nearest_missing_ancestor_then_the_restored_tree() {
        let Fixture(ref root) = Fixture::new("parents");
        let inputs = BTreeSet::from(["lib/images/a.png".into(), "lib/images/b.png".into()]);
        let mut source = Source::arm(root, &inputs).unwrap();
        assert_eq!(source.names.len(), 1);
        fs::create_dir_all(root.join("lib/images")).unwrap();
        assert!(source.drain().unwrap());
        source = Source::arm(root, &inputs).unwrap();
        assert_eq!(source.names.len(), 3);
        fs::write(root.join("lib/images/b.png"), b"new").unwrap();
        assert!(source.drain().unwrap());
        fs::rename(root.join("lib"), root.join("moved")).unwrap();
        assert!(source.drain().unwrap());
        source = Source::arm(root, &inputs).unwrap();
        fs::write(root.join("moved/images/a.png"), b"unrelated").unwrap();
        assert!(!source.drain().unwrap());
        fs::rename(root.join("moved"), root.join("lib")).unwrap();
        assert!(source.drain().unwrap());
    }

    #[test]
    fn never_follows_symbolic_parents_but_watch_covers_authorized_canonical_input() {
        let Fixture(ref base) = Fixture::new("aliases");
        let root = base.join("root");
        let outside = base.join("outside");
        fs::create_dir_all(root.join("actual")).unwrap();
        fs::create_dir(&outside).unwrap();
        symlink(&outside, root.join("link")).unwrap();
        symlink(base, base.join("alias")).unwrap();
        let inputs = BTreeSet::from(["link/image.png".into(), "actual/image.png".into()]);
        assert!(Source::arm(&base.join("alias/root"), &inputs).is_err());
        let mut source = Source::arm(&root, &inputs).unwrap();
        fs::write(outside.join("image.png"), b"unrelated").unwrap();
        assert!(!source.drain().unwrap());
        fs::remove_file(root.join("link")).unwrap();
        symlink("actual", root.join("link")).unwrap();
        assert!(source.drain().unwrap());
        source = Source::arm(&root, &inputs).unwrap();
        fs::write(root.join("link/image.png"), b"watched").unwrap();
        assert!(source.drain().unwrap());
    }

    #[test]
    fn bounded_drains_leave_later_events_readable_and_overflow_invalidates() {
        let Fixture(ref root) = Fixture::new("burst");
        let mut source = Source::arm(root, &BTreeSet::from(["last".into()])).unwrap();
        assert!(source.relevant(-1, ReadFlags::QUEUE_OVERFLOW, None));
        // More than four buffers of unrelated notifications before the edit.
        let prefix = "x".repeat(200);
        for index in 0..200 {
            fs::create_dir(root.join(format!("{prefix}{index}"))).unwrap();
        }
        fs::write(root.join("last"), b"edit").unwrap();
        assert!(!source.drain().unwrap());
        assert!(source.drain().unwrap());
        assert!(!source.drain().unwrap());
    }

    #[test]
    fn rejects_absolute_traversal_and_excessive_watch_plans() {
        for invalid in ["", "/tmp/file", "../file", "dir/../file", "bad\0name"] {
            assert!(directory_plan(&BTreeSet::from([invalid.into()])).is_err());
        }
        let mut inputs = (1..MAX_DIRECTORIES)
            .map(|n| PathBuf::from(format!("dir-{n}/input")))
            .collect::<BTreeSet<_>>();
        assert_eq!(directory_plan(&inputs).unwrap().len(), MAX_DIRECTORIES);
        inputs.insert("extra/input".into());
        assert!(directory_plan(&inputs).is_err());
    }

    #[test]
    fn watch_name_limit_charges_shared_ancestors_only_once() {
        let mut inputs = (1..MAX_NAMES)
            .map(|n| PathBuf::from(format!("shared/{n}")))
            .collect::<BTreeSet<_>>();
        let plan = directory_plan(&inputs).unwrap();
        assert_eq!(plan[Path::new("")].len(), 1);
        assert_eq!(plan[Path::new("shared")].len(), MAX_NAMES - 1);
        inputs.insert("shared/extra".into());
        assert_eq!(
            directory_plan(&inputs).unwrap_err().to_string(),
            "watch entry limit exceeded"
        );
    }

    #[test]
    fn watch_byte_limits_apply_per_path_and_across_all_paths() {
        // Logical inputs only. Don't depend on filesystem name or inotify limits.
        let prefix = "x".repeat(MAX_PATH_BYTES - 4);
        let mut inputs = (0..MAX_TOTAL_PATH_BYTES / MAX_PATH_BYTES)
            .map(|n| PathBuf::from(format!("{prefix}{n:04x}")))
            .collect::<BTreeSet<_>>();
        assert_eq!(inputs.len() * MAX_PATH_BYTES, MAX_TOTAL_PATH_BYTES);
        assert!(directory_plan(&inputs).is_ok());
        inputs.insert("y".into());
        assert_eq!(
            directory_plan(&inputs).unwrap_err().to_string(),
            "watch input byte limit exceeded"
        );
        let too_long = PathBuf::from("x".repeat(MAX_PATH_BYTES + 1));
        assert_eq!(
            directory_plan(&BTreeSet::from([too_long]))
                .unwrap_err()
                .to_string(),
            "expected a bounded relative watch input"
        );
    }
}
