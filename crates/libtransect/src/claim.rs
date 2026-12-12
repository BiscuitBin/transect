//! A run publishes its directory only after locking the claim inside it.
use std::{
    fs::{self, File},
    io,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

#[derive(Debug)]
pub(crate) struct Claim {
    pub(crate) id: String,
    pub(crate) path: PathBuf,
    lock: File,
}

impl Claim {
    pub(crate) fn file(&self, number: i64) -> PathBuf {
        self.path.join(format!("{number:08}.duckdb"))
    }

    pub(crate) fn create(root: &Path) -> io::Result<Self> {
        Self::create_with(root, crate::queue::new_run_id)
    }

    fn create_with(root: &Path, mut fresh_id: impl FnMut() -> String) -> io::Result<Self> {
        root.components()
            .next()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "empty root"))?;
        fs::create_dir_all(root)?;
        // The host can change its working directory during the run.
        let root = fs::canonicalize(root)?;
        let attempt = || Self::publish(&root, fresh_id());
        retry_publication(attempt, &root)
    }

    fn publish(root: &Path, id: String) -> io::Result<Self> {
        let staged = root.join(format!(".{id}.new"));
        let path = root.join(&id);
        fs::create_dir(&staged)?;
        let locked = || -> io::Result<File> {
            let file = staged.join("claim");
            let lock = File::options()
                .create_new(true)
                .read(true)
                .write(true)
                .open(&file)?;
            lock.try_lock()?;
            verify_file(&lock, &file)?;
            if path.try_exists()? {
                return Err(io::ErrorKind::AlreadyExists.into());
            }
            fs::rename(&staged, &path)?;
            Ok(lock)
        };
        let lock = locked().inspect_err(|_| {
            let _ = Self::clean_hidden(&staged);
        })?;
        verify_file(&lock, &path.join("claim"))?;
        Ok(Self { id, path, lock })
    }

    pub(crate) fn acquire(path: &Path, id: String) -> io::Result<Self> {
        if !fs::symlink_metadata(path)?.is_dir() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let file = path.join("claim");
        let lock = match open_claim(&file) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                let created = File::options()
                    .read(true)
                    .write(true)
                    .create_new(true)
                    .open(&file)?;
                created.try_lock()?;
                verify_file(&created, &file)?;
                created
            }
            other => other?,
        };
        Ok(Self {
            path: path.into(),
            id,
            lock,
        })
    }

    pub(crate) fn clean_hidden(path: &Path) -> io::Result<()> {
        if !fs::symlink_metadata(path)?.is_dir() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let file = path.join("claim");
        match open_claim(&file) {
            Ok(lock) => {
                if only_claim(path)? {
                    verify_file(&lock, &file)?;
                    fs::remove_file(file)?;
                    fs::remove_dir(path)?;
                }
                Ok(())
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                // remove_dir checks emptiness atomically with removal. A publisher
                // can have installed its claim since we looked.
                match fs::remove_dir(path) {
                    Err(e) if e.kind() == io::ErrorKind::DirectoryNotEmpty => Ok(()),
                    other => other,
                }
            }
            Err(e) => Err(e),
        }
    }

    // Keep the lock through the rename, the unlink and removal of the empty directory.
    pub(crate) fn remove_empty(&self) -> io::Result<()> {
        verify_file(&self.lock, &self.path.join("claim"))?;
        if !only_claim(&self.path)? {
            return Ok(());
        }
        let gone = self.path.with_file_name(format!(".{}.gone", self.id));
        fs::rename(&self.path, &gone)?;
        fs::remove_file(gone.join("claim"))?;
        fs::remove_dir(gone)
    }
}

fn retry_publication(
    mut attempt: impl FnMut() -> io::Result<Claim>,
    root: &Path,
) -> io::Result<Claim> {
    let mut result = attempt();
    for _ in 1..16 {
        if !result
            .as_ref()
            .is_err_and(|e| lost_claim(e) && root.is_dir())
        {
            break;
        }
        result = attempt();
    }
    result
}

fn open_claim(path: &Path) -> io::Result<File> {
    if !fs::symlink_metadata(path)?.is_file() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let file = File::options().read(true).write(true).open(path)?;
    file.try_lock()?;
    verify_file(&file, path)?;
    Ok(file)
}

fn only_claim(path: &Path) -> io::Result<bool> {
    for entry in fs::read_dir(path)? {
        if entry?.file_name() != "claim" {
            return Ok(false);
        }
    }
    Ok(true)
}

fn lost_claim(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::NotFound | io::ErrorKind::AlreadyExists | io::ErrorKind::WouldBlock
    )
}

fn verify_file(lock: &File, path: &Path) -> io::Result<()> {
    let held = lock.metadata()?;
    let named = fs::symlink_metadata(path)?;
    if (held.dev(), held.ino()) != (named.dev(), named.ino()) {
        return Err(io::ErrorKind::NotFound.into());
    }
    Ok(())
}

#[cfg(test)]
#[expect(
    clippy::disallowed_macros,
    reason = "a failing test assertion should panic"
)]
mod tests {
    use super::*;
    use uuid::Uuid;

    #[test]
    fn claim_stays_anchored_when_the_root_alias_moves() {
        let parent = std::env::temp_dir().join(Uuid::now_v7().to_string());
        let spool = parent.join("spool");
        fs::create_dir_all(&spool).unwrap();
        let alias = parent.join("alias");
        std::os::unix::fs::symlink(&spool, &alias).unwrap();
        let claim = Claim::create(&alias).unwrap();
        fs::remove_file(alias).unwrap();
        assert!(claim.path.join("claim").is_file());
        claim.remove_empty().unwrap();
        fs::remove_dir_all(parent).unwrap();
    }

    #[test]
    fn live_claims_exclude_other_opens_and_keep_nonempty_locations() {
        let root = std::env::temp_dir().join(Uuid::now_v7().to_string());
        let c = Claim::create(&root).unwrap();
        assert_eq!(Uuid::parse_str(&c.id).unwrap().get_version_num(), 7);
        let other = File::open(c.path.join("claim")).unwrap();
        assert!(matches!(
            other.try_lock(),
            Err(fs::TryLockError::WouldBlock)
        ));
        fs::write(c.path.join("data"), []).unwrap();
        c.remove_empty().unwrap();
        assert!(c.path.is_dir());
        fs::remove_file(c.path.join("data")).unwrap();
        c.remove_empty().unwrap();
        assert!(!c.path.exists());
        fs::remove_dir(root).unwrap();
    }
}

#[cfg(test)]
#[path = "sweep_claim_tests.rs"]
#[expect(
    clippy::disallowed_macros,
    reason = "a failing test assertion should panic"
)]
mod sweep_tests;
