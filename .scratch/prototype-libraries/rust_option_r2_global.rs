// PROTOTYPE, KEPT FOR THE RECORD: see README.md beside it for its purpose,
// scope, strawman index and where its claims end. Not part of the Cargo
// workspace, not compiled by rustc, and authorises no code in crates/.
// It proposes and adopts nothing; where it disagrees with
// docs/specs/transect-client.allium, the specification wins.
//
// Rust sketch of Option R2 (process-global default confluence, with optional
// explicit override for tests).
//
// Shows:
// 1. A third-party crate (`acme_http_pool`) declaring lazily against
//    `transect::default_confluence()`, with zero host wiring required.
// 2. A host binary establishing `Production::new(...)` on `default_confluence()`.
// 3. Both what R2 avoids (host registration wiring, transitive-crate plumbing)
//    and the concrete Rust trade-offs: lazy mid-run declaration interacting
//    with Q36 (refusal while a run is in force), Config ordering (Q16), semver
//    split-brain across crate major versions, and parallel test collisions on
//    `default_confluence().establish(&fake)`.

// Hypothetical public surface of the `transect` crate (illustrative only).
// STRAWMAN (Q16, Q20, Q27, Q35): concrete type/builder names and placeholder
// error types (`DeclarationError`, `EstablishError::AlreadyEstablished`).
use std::path::Path;
use std::sync::OnceLock;
use transect::{
    Attribution, ClientHandle, Config, Confluence, DeclarationError, Fake, Production, Table,
    TenantScope, WriteOutcome,
};

// =============================================================================
// 1. Third-party crate: acme_http_pool
// =============================================================================

pub mod acme_http_pool {
    use super::*;

    /// STRAWMAN (Q20): typed row struct; names use ASCII [A-Za-z0-9_]
    /// (lowercase here by convention; case folding is open in Q20).
    #[derive(Debug, Clone)]
    pub struct PoolAcquire<'a> {
        pub pool: &'a str,
        pub wait_ms: f64,
        pub reused: bool,
    }

    #[derive(Debug, Clone)]
    pub struct PoolHealth<'a> {
        pub pool: &'a str,
        pub open_conns: i64,
        pub idle_conns: i64,
    }

    #[derive(Clone)]
    struct PoolTables {
        acquire: Table<PoolAcquire<'static>>,
        health: Table<PoolHealth<'static>>,
    }

    fn declare_on(confluence: &Confluence) -> Result<PoolTables, DeclarationError> {
        // Convention-based namespace (Option N1): crate name in ASCII
        // [A-Za-z0-9_] (lowercase here by convention; case folding open in Q20).
        let acquire = confluence.declare_time_series::<PoolAcquire<'static>>(
            "acme_http_pool", // STRAWMAN (Q9, Q20)
            "pool_acquire",
            TenantScope::TenantScoped,
        )?;
        let health = confluence.declare_keyed_state::<PoolHealth<'static>>(
            "acme_http_pool",
            "pool_health",
            TenantScope::TenantFree,
            &["pool"], // key is treated as a set (Q20 settled)
        )?;
        Ok(PoolTables { acquire, health })
    }

    // Unlike Python, Rust has no module-import execution hook (without
    // constructor/linker tricks from Option R4). So a library using a global
    // default confluence declares lazily on first construction or first use.
    //
    // WHAT R2 AVOIDS: host binaries need no per-crate `register_tables(...)`
    // call, transitive crates participate automatically, and library
    // constructors/functions need no `&Confluence` plumbing just to emit
    // telemetry.
    //
    // COST 1 (Q36 refusal during a run & non-atomic registration): If
    // `default_tables()` first runs inside `request()` while a run is in force,
    // a conflicting declaration returns `Err(DeclarationError)` on the serving
    // path (under Q36's interim). Because telemetry should not harm or abort
    // host application calls (`CONTEXT.md` standing guidance; `surface
    // Declaring` returns `Result::Err` rather than panicking), the library
    // must either:
    //   (a) absorb `Err` into `Option::None` via `.ok()` (silently disabling
    //       its own telemetry — and if `pool_acquire` succeeded before
    //       `pool_health` failed, leaving `pool_acquire` permanently orphaned
    //       on `default_confluence()`, since nothing removes a declared table),
    //   (b) surface `Err` from `HttpPool::new` (making a business constructor
    //       fallible for telemetry alone), or
    //   (c) panic in library code, harming the host.
    //
    // COST 2 (Q16 Config ordering): If `default_tables()` runs before the host
    // configures `default_confluence()`, `DeclareTable` has no host-supplied
    // `Config` yet.
    //
    // COST 3 (Semver split-brain): Two crates linking different semver-major
    // versions of `transect` each see a separate `default_confluence()` static.
    static DEFAULT_TABLES: OnceLock<Option<PoolTables>> = OnceLock::new();

    fn default_tables() -> Option<&'static PoolTables> {
        DEFAULT_TABLES
            .get_or_init(|| declare_on(transect::default_confluence()).ok())
            .as_ref()
    }

    pub struct HttpPool {
        name: String,
        // `None` uses the process-global default confluence; `Some` injects a
        // private confluence (needed for isolated parallel tests).
        custom: Option<(&'static Confluence, PoolTables)>,
    }

    impl HttpPool {
        /// Zero-wiring constructor for host code using `default_confluence()`.
        pub fn new(name: impl Into<String>) -> Self {
            Self {
                name: name.into(),
                custom: None,
            }
        }

        /// Explicit constructor for isolated unit tests (hybrid R2 + R1).
        pub fn with_confluence(
            name: impl Into<String>,
            confluence: &'static Confluence,
        ) -> Result<Self, DeclarationError> {
            let tables = declare_on(confluence)?;
            Ok(Self {
                name: name.into(),
                custom: Some((confluence, tables)),
            })
        }

        pub fn request(&self, _url: &str, telemetry: Option<&ClientHandle>) -> u16 {
            let wait_ms = 1.4;
            let tables = match &self.custom {
                Some((_, t)) => Some(t),
                None => default_tables(),
            };

            if let Some(tables) = tables {
                if let Some(client) = telemetry {
                    // COST 4 (Q24 cross-confluence write): If `client` came
                    // from a host-created `Confluence::new(...)` while `self`
                    // used `default_confluence()`, these writes are discarded
                    // and counted on `client`'s confluence (Q24 settled;
                    // counter name open).
                    client.write(
                        &tables.acquire,
                        &PoolAcquire {
                            pool: &self.name,
                            wait_ms,
                            reused: true,
                        },
                    );
                    client.write(
                        &tables.health,
                        &PoolHealth {
                            pool: &self.name,
                            open_conns: 4,
                            idle_conns: 2,
                        },
                    );
                } else {
                    let conf = self
                        .custom
                        .as_ref()
                        .map_or_else(transect::default_confluence, |(c, _)| *c);
                    // STRAWMAN (Q27): closure scope bounds handle lifetime;
                    // how Rust enforces single-thread/task affinity (e.g.
                    // !Send/!Sync) is open in Q27 (until decided, stated in
                    // docs only).
                    conf.with_client(None, |client| {
                        client.write(
                            &tables.acquire,
                            &PoolAcquire {
                                pool: &self.name,
                                wait_ms,
                                reused: true,
                            },
                        );
                        client.write(
                            &tables.health,
                            &PoolHealth {
                                pool: &self.name,
                                open_conns: 4,
                                idle_conns: 2,
                            },
                        );
                    });
                }
            }
            200
        }
    }
}

// =============================================================================
// 2. Host application
// =============================================================================

#[derive(Debug, Clone)]
pub struct HostOrder<'a> {
    pub order_id: &'a str,
    pub status: i64,
}

pub fn run_host_app(data_dir: &Path) -> Result<(), Box<dyn std::error::Error>> {
    // Host establishes on `default_confluence()`; no library wiring call is
    // needed. When `pool.request(...)` runs inside `establish`, `default_tables()`
    // declares lazily and `OpenCountersForLateTable` makes the tables usable at
    // once.
    let confluence = transect::default_confluence();
    let host_orders = confluence.declare_time_series::<HostOrder<'static>>(
        "billing",
        "orders",
        TenantScope::TenantScoped,
    )?;

    let pool = acme_http_pool::HttpPool::new("payments");

    // STRAWMAN (Q35): Production::new takes a required location; Fake::new
    // takes none.
    confluence.establish(Production::new(data_dir), || {
        // STRAWMAN (Q27): closure scope bounds handle lifetime; how Rust
        // enforces single-thread/task affinity (e.g. !Send/!Sync) is open in
        // Q27 (until decided, stated in docs only).
        confluence.with_client(Some("acme"), |client| {
            let status = pool.request("https://payments.example/charge", Some(client));
            client.write(
                &host_orders,
                &HostOrder {
                    order_id: "ord_1",
                    status: i64::from(status),
                },
            );
        });
    })?;

    Ok(())
}

// =============================================================================
// 3. Tests with the Fake reporter (parallelism & isolation trade-offs)
// =============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parallel_tests_need_explicit_confluence_or_serialisation()
    -> Result<(), Box<dyn std::error::Error>> {
        // Running two `#[test]` functions concurrently against
        // `transect::default_confluence().establish(&fake, ...)` fails the
        // second with placeholder `EstablishError::AlreadyEstablished`
        // (`OneRunInForcePerConfluence`).
        //
        // Isolating a test requires either an explicit `Confluence` (shown
        // here, via `Box::leak` or a lifetime parameter on `HttpPool`) or a
        // process-wide test mutex / single-threaded test runner.
        // STRAWMAN (Q16): Config::new validates values up front; Confluence::new
        // stays infallible.
        let confluence: &'static Confluence =
            Box::leak(Box::new(Confluence::new(Config::new(128, 4_096)?)));
        let pool = acme_http_pool::HttpPool::with_confluence("unit", confluence)?;

        let fake = Fake::new();
        confluence.establish(&fake, || {
            confluence.with_client(Some("tenant_a"), |client| {
                let _ = pool.request("https://example.test", Some(client));
            });
        })?;

        let writes = fake.writes();
        assert_eq!(writes.len(), 2);
        assert_eq!(writes[0].namespace, "acme_http_pool");
        assert_eq!(writes[0].name, "pool_acquire");
        assert_eq!(writes[0].outcome, WriteOutcome::Accepted);
        assert_eq!(writes[0].attribution, Some(Attribution::Attributed));
        assert_eq!(writes[0].tenant.as_deref(), Some("tenant_a"));
        Ok(())
    }
}
