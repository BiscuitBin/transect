use super::*;
use uuid::Uuid;

#[test]
fn publish_failure_cleans_its_staging_directory_and_collision_retries_end() {
    let root = std::env::temp_dir().join(Uuid::now_v7().to_string());
    fs::create_dir(&root).unwrap();
    let id = Uuid::now_v7().to_string();
    fs::create_dir(root.join(&id)).unwrap();
    assert!(Claim::publish(&root, id.clone()).is_err());
    assert!(!root.join(format!(".{id}.new")).exists());
    let mut attempts = 0;
    let result = Claim::create_with(&root, || {
        attempts += 1;
        id.clone()
    });
    assert_eq!(result.unwrap_err().kind(), io::ErrorKind::AlreadyExists);
    assert_eq!(attempts, 16);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn sweep_removes_only_unclaimed_staging_and_retirement_directories() {
    let root = std::env::temp_dir().join(Uuid::now_v7().to_string());
    fs::create_dir(&root).unwrap();
    for suffix in ["new", "gone"] {
        let path = root.join(format!(".{}.{suffix}", Uuid::now_v7()));
        fs::create_dir(&path).unwrap();
        Claim::clean_hidden(&path).unwrap();
        assert!(!path.exists());

        fs::create_dir(&path).unwrap();
        fs::write(path.join("keep"), []).unwrap();
        Claim::clean_hidden(&path).unwrap();
        assert!(path.join("keep").exists());
        let held = File::create(path.join("claim")).unwrap();
        held.try_lock().unwrap();
        fs::remove_file(path.join("keep")).unwrap();
        assert!(Claim::clean_hidden(&path).is_err());
        assert!(path.join("claim").exists());
        drop(held);
        Claim::clean_hidden(&path).unwrap();
        assert!(!path.exists());
    }
    fs::remove_dir(root).unwrap();
}
