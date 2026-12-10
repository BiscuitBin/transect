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
    pub(crate) fn first_file(&self) -> PathBuf {
        self.path.join("00000001.duckdb")
    }

    pub(crate) fn create(root: &Path) -> io::Result<Self> {
        root.components()
            .next()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "empty root"))?;
        fs::create_dir_all(root)?;
        // The host can change its working directory during the run.
        let root = fs::canonicalize(root)?;
        let fresh = || Self::publish(&root, crate::queue::new_run_id());
        let mut result = fresh();
        while result
            .as_ref()
            .is_err_and(|e| lost_claim(e) && root.is_dir())
        {
            result = fresh();
        }
        result
    }

    fn publish(root: &Path, id: String) -> io::Result<Self> {
        let staged = root.join(format!(".{id}.new"));
        let path = root.join(&id);
        fs::create_dir(&staged)?;
        let file = staged.join("claim");
        let lock = File::options()
            .create_new(true)
            .write(true)
            .read(true)
            .open(&file)?;
        lock.try_lock()?;
        verify_file(&lock, &file)?;
        if path.try_exists()? {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        fs::rename(staged, &path)?;
        verify_file(&lock, &path.join("claim"))?;
        Ok(Self { id, path, lock })
    }

    // Keep the lock through the rename, the unlink and removal of the empty directory.
    pub(crate) fn remove_empty(&self) -> io::Result<()> {
        verify_file(&self.lock, &self.path.join("claim"))?;
        for entry in fs::read_dir(&self.path)? {
            if entry?.file_name() != "claim" {
                return Ok(());
            }
        }
        let gone = self.path.with_file_name(format!(".{}.gone", self.id));
        fs::rename(&self.path, &gone)?;
        fs::remove_file(gone.join("claim"))?;
        fs::remove_dir(gone)
    }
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
