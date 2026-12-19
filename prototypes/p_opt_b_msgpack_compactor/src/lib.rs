//! Prototype r3 (Option B): Self-describing MessagePack rows + consumer columnar compactor.

pub fn crate_ready() -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smoke_skeleton() {
        assert!(crate_ready());
    }
}
