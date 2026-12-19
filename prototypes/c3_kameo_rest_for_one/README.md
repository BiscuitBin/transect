# Prototype c3: OTP `RestForOne` Supervision Tree (`kameo`)

Standalone prototype evaluating `kameo` (`0.22.2`) built-in `SupervisionStrategy::RestForOne` on an ordered `ConnectionActor -> SessionActor -> WorkerActor` pipeline.

Run `cargo test` in this directory. See [FINDINGS.md](FINDINGS.md) for verdicts, source-code evidence, measured outputs, and caveats.
