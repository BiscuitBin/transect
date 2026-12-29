# macOS (Apple Silicon) Run Commands

Run from the repository root (`rust-toolchain.toml` pins Rust `1.99.1`). Each script compiles with `--locked` using only Rust and the crate versions pinned in its own `Cargo.lock`, writes only under its own `<card>/target/` directory, prints complete header, output, and footer to stdout, and leaves no temporary files behind.

- **k01:**
  ```sh
  ./k01/run.sh
  ```
  Runs controls, Part A (5 × 2,000 trials), Part B (200 trials, including 5 × 5 s long-watch trials), and Part C (200 trials + follow-up `Trigger`). Expected runtime after compilation: ~2 minutes typical (≤ ~7 minutes worst case even at 100% Part A deadlock).

- **k08:**
  ```sh
  ./k08/run.sh
  ```
  Runs all controls, Part K (`kameo =0.22.2` `RestForOne`, `Permanent` and `Transient`, K1, K2 before, K2 after; 50 trials each), Part R (`ractor =0.16.6`, 50 multi-thread waiting-message trials + 20 `ractor::rpc::call` cross-checks + 200 current-thread restart-latency crashes + controls/checks), and Part T (Plain Tokio `N = 3`, 50 trials each for first panic and 3rd/4th panic). Expected runtime after compilation: ~5–15 seconds.
