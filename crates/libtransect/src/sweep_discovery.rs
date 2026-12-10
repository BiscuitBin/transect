use crate::store;
use std::{
    ffi::OsStr,
    fs, io,
    path::{Path, PathBuf},
};

fn run_id(text: &str) -> bool {
    uuid::Uuid::parse_str(text).is_ok_and(|uuid| {
        uuid.get_variant() == uuid::Variant::RFC4122
            && uuid.get_version() == Some(uuid::Version::SortRand)
            && uuid.hyphenated().to_string() == text
    })
}

pub(super) fn hidden(text: &str) -> bool {
    text.strip_prefix('.')
        .and_then(|rest| rest.rsplit_once('.'))
        .is_some_and(|(id, suffix)| matches!(suffix, "new" | "gone") && run_id(id))
}

fn sequence(name: &OsStr) -> Option<i64> {
    let digits = name.to_str()?.strip_suffix(".duckdb")?;
    let n = digits.parse::<i64>().ok()?;
    (n > 0 && digits == format!("{n:08}")).then_some(n)
}

pub(crate) fn files(location: &Path) -> io::Result<Vec<i64>> {
    let mut result = Vec::new();
    for entry in fs::read_dir(location)? {
        let entry = entry?;
        if let Some(number) = sequence(&entry.file_name())
            && entry.file_type()?.is_file()
        {
            result.push(number);
        }
    }
    result.sort_unstable();
    Ok(result)
}

pub(super) fn directories(root: &Path) -> io::Result<Vec<(String, PathBuf)>> {
    let mut paths = Vec::new();
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        if (run_id(&name) || hidden(&name)) && entry.file_type()?.is_dir() {
            paths.push((name, entry.path()));
        }
    }
    paths.sort_unstable();
    Ok(paths)
}

/// Scanning sizes acquires no claim: live runs and claimed leftovers both
/// contribute bytes. Reclamation separately requires our own exclusive lock.
pub(crate) fn root_bytes(root: &Path) -> u64 {
    let mut bytes = 0_u64;
    for (id, path) in directories(root).unwrap_or_default() {
        if run_id(&id) {
            for n in files(&path).unwrap_or_default() {
                bytes = bytes
                    .saturating_add(store::database_size(&path.join(format!("{n:08}.duckdb"))));
            }
        }
    }
    bytes
}
