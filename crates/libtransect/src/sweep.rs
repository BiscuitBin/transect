//! Discover only the canonical names written by Transect. Retain a location's
//! claim across every `DuckDB` open, including one that outlasts its run.

use crate::{Config, Production, claim::Claim, maintenance::Maintenance, queue::Queue};
use std::{path::Path, sync::Arc};

#[path = "sweep_discovery.rs"]
mod discovery;

pub(crate) use discovery::root_bytes;
use discovery::{directories, files, hidden};

pub(crate) fn work(m: &Maintenance, queue: &Queue, settings: &Production, config: &Config) {
    while let Some(final_scan) = m.sweep_phase() {
        scan(m, queue, &settings.root, config.root_disk_limit);
        if !m.after_scan(final_scan, config.sweep_interval) {
            break;
        }
    }
}

fn scan(m: &Maintenance, queue: &Queue, root: &Path, limit: u64) {
    let paths = directories(root).unwrap_or_default();
    for (id, path) in paths {
        if m.sweep_phase().is_none() {
            return;
        }
        if hidden(&id) {
            m.while_sweeping(|| Claim::clean_hidden(&path));
        } else if !m.contains(&id) {
            inspect_location(m, queue, &path, id);
        }
    }
    m.enforce_root(queue, root, limit);
}

fn inspect_location(m: &Maintenance, queue: &Queue, path: &Path, id: String) {
    let Some(Ok(claim)) = m.while_sweeping(|| Claim::acquire(path, id)) else {
        return;
    };
    let claim = Arc::new(claim);
    if !m.register(Arc::clone(&claim)) {
        return;
    }
    for number in files(path).unwrap_or_default() {
        if m.sweep_phase().is_none() {
            break;
        }
        m.inspect_swept(queue, &claim, number);
    }
    m.release_empty(&claim.id);
}

#[cfg(test)]
#[path = "sweep_tests.rs"]
#[expect(
    clippy::disallowed_macros,
    reason = "a failing test assertion should panic"
)]
mod tests;
