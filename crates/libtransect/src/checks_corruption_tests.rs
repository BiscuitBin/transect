use super::{Location, basic_file, claim};
use crate::{file_error, store};
use std::{fs, path::Path};

fn assert_damage(path: &Path, reason: &str) {
    let error = store::inspect_file(path).unwrap_err();
    assert!(error.to_string().contains(reason), "{error}");
    assert!(file_error::unreadable(&error), "{error}");
}

#[test]
fn inspection_recognises_damaged_magic_and_header_checksum() {
    let location = Location::new();
    let _claim = claim(&location.0);
    for (number, damaged, reason) in [
        (1, 8..12, "not a valid DuckDB database file!"),
        (2, 4296..4297, "checksum"),
    ] {
        let path = location.file(number);
        basic_file(&path).close().unwrap();
        let mut bytes = fs::read(&path).unwrap();
        for byte in &mut bytes[damaged] {
            *byte ^= 0xff;
        }
        fs::write(&path, bytes).unwrap();
        assert_damage(&path, reason);
    }
}

#[test]
fn inspection_recognises_corrupt_wal_entry_lengths_and_foreign_wals() {
    let location = Location::new();
    let _claim = claim(&location.0);
    let source = location.file(1);
    let live = basic_file(&source);
    let original = fs::read(source.with_added_extension("wal")).unwrap();
    let path = location.file(2);
    fs::copy(&source, &path).unwrap();
    let mut corrupt = original.clone();
    for byte in &mut corrupt[8..24] {
        *byte ^= 0xff;
    }
    fs::write(path.with_added_extension("wal"), corrupt).unwrap();
    live.close().unwrap();
    assert_damage(&path, "Failed to decode LEB128");

    let foreign = location.file(3);
    basic_file(&foreign).close().unwrap();
    fs::write(foreign.with_added_extension("wal"), original).unwrap();
    assert_damage(&foreign, "WAL does not match database file");
}
