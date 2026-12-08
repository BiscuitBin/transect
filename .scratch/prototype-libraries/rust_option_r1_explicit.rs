// PROTOTYPE, KEPT FOR THE RECORD: see README.md beside it for its purpose,
// scope, strawman index and where its claims end. Not part of the Cargo
// workspace, not compiled by rustc, and authorises no code in crates/.
// It proposes and adopts nothing; where it disagrees with
// docs/specs/transect-client.allium, the specification wins.
//
// Rust sketch of Option R1 (explicit hand-off) with optional host namespace
// override (Option N2).
//
// Shows:
// 1. A third-party crate (`acme_http_pool`) declaring its tables against a
//    host-supplied `&Confluence`, returning `Result<_, DeclarationError>`
//    (`LoudFailure` on Transect's declaration calls, never a panic).
// 2. A host binary wiring the crate before `establish(Production::new(...))`.
// 3. Isolated crate unit tests and host tests using `Fake::new()`.

// Hypothetical public surface of the `transect` crate (illustrative only).
// STRAWMAN (Q16, Q20, Q27, Q35): concrete type/builder names and placeholder
// error type (`DeclarationError`).
use std::path::Path;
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

    /// Handles to `acme_http_pool`'s tables declared on one `Confluence`.
    #[derive(Clone)]
    pub struct PoolTables {
        pub acquire: Table<PoolAcquire<'static>>,
        pub health: Table<PoolHealth<'static>>,
    }

    /// Option R1 (+ Option N2): the library holds no global state. The host
    /// passes its `&Confluence` during start-up and may pass a custom namespace
    /// (or `None` to use the library's default `"acme_http_pool"`).
    ///
    /// Fails loudly with `Err(DeclarationError)` on any conflict or invalid
    /// declaration, never panicking (`LoudFailure` on Transect's declaration
    /// calls; Q36 interim).
    ///
    /// COST 1 (Host wiring): every host must explicitly call `register_tables`
    /// for each instrumented crate; transitive crates stay invisible unless
    /// intermediate crates thread `&Confluence` or re-export a binder.
    ///
    /// COST 2 (Non-atomic multi-table registration): if `pool_acquire`
    /// succeeds and `pool_health` returns `Err(DeclarationError)`,
    /// `pool_acquire` remains permanently attached to `confluence` (entity
    /// `Confluence`: nothing removes a declared table).
    pub fn register_tables(
        confluence: &Confluence,
        namespace_override: Option<&str>,
    ) -> Result<PoolTables, DeclarationError> {
        let ns = namespace_override.unwrap_or("acme_http_pool");

        let acquire = confluence.declare_time_series::<PoolAcquire<'static>>(
            ns,
            "pool_acquire",
            TenantScope::TenantScoped, // required; cannot be omitted in Rust type
        )?;

        let health = confluence.declare_keyed_state::<PoolHealth<'static>>(
            ns,
            "pool_health",
            TenantScope::TenantFree,
            &["pool"], // key is treated as a set (Q20 settled)
        )?;

        Ok(PoolTables { acquire, health })
    }

    pub struct HttpPool {
        name: String,
        tables: Option<PoolTables>,
    }

    impl HttpPool {
        pub fn new(name: impl Into<String>, tables: Option<PoolTables>) -> Self {
            Self {
                name: name.into(),
                tables,
            }
        }

        /// Writes rows through a host-supplied `&ClientHandle` (carrying the
        /// unit-of-work tenant binding). Never fails, never blocks, returns
        /// nothing (`NeverFailsNeverBlocks`).
        ///
        /// COST 3 (Signature plumbing): library methods that emit telemetry
        /// must accept `Option<&ClientHandle>` (or store handles), changing
        /// public signatures.
        pub fn request(&self, _url: &str, telemetry: Option<&ClientHandle>) -> u16 {
            let wait_ms = 1.4;
            if let (Some(client), Some(tables)) = (telemetry, &self.tables) {
                client.write(
                    &tables.acquire,
                    &PoolAcquire {
                        pool: &self.name,
                        wait_ms,
                        reused: true,
                    },
                );
                // Tenant-free table: handle's tenant is ignored and not dropped.
                client.write(
                    &tables.health,
                    &PoolHealth {
                        pool: &self.name,
                        open_conns: 4,
                        idle_conns: 2,
                    },
                );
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
    // Host owns Config (Q16) and creates the Confluence before any library
    // declares tables.
    // STRAWMAN (Q16): Config::new validates values up front so Confluence::new
    // stays infallible (matching CreateConfluence); Q16 leaves what refuses
    // invalid values open.
    let config = Config::new(10_000, 65_536)?;
    let confluence = Confluence::new(config);

    let host_orders = confluence.declare_time_series::<HostOrder<'static>>(
        "billing",
        "orders",
        TenantScope::TenantScoped,
    )?;

    // Host wires third-party libraries explicitly before establish.
    // A DeclarationError propagates cleanly as Err(...) at start-up.
    let pool_tables =
        acme_http_pool::register_tables(&confluence, Some("billing_http_pool"))?;
    let pool = acme_http_pool::HttpPool::new("payments", Some(pool_tables));

    // STRAWMAN (Q35): Production::new takes a required location; Fake::new
    // takes none. Closure scope (or guard) models the establish block.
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
// 3. Tests with the Fake reporter (library tests and host tests)
// =============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn library_unit_test_is_isolated_and_parallel_safe() -> Result<(), Box<dyn std::error::Error>>
    {
        let confluence = Confluence::new(Config::new(128, 4_096)?);
        let tables = acme_http_pool::register_tables(&confluence, None)?;
        let pool = acme_http_pool::HttpPool::new("unit", Some(tables.clone()));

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
        assert!(!writes[0].tenant_dropped);

        assert_eq!(writes[1].name, "pool_health");
        assert_eq!(writes[1].attribution, Some(Attribution::Untenanted));
        assert_eq!(writes[1].tenant, None);
        assert!(!writes[1].tenant_dropped);
        Ok(())
    }

    #[test]
    fn host_test_filters_library_writes() -> Result<(), Box<dyn std::error::Error>> {
        let confluence = Confluence::new(Config::new(128, 4_096)?);
        let host_orders = confluence.declare_time_series::<HostOrder<'static>>(
            "billing",
            "orders",
            TenantScope::TenantScoped,
        )?;
        let pool_tables = acme_http_pool::register_tables(&confluence, None)?;
        let pool = acme_http_pool::HttpPool::new("payments", Some(pool_tables));

        let fake = Fake::new();
        confluence.establish(&fake, || {
            confluence.with_client(Some("acme"), |client| {
                let status = pool.request("https://payments.example", Some(client));
                client.write(
                    &host_orders,
                    &HostOrder {
                        order_id: "ord_1",
                        status: i64::from(status),
                    },
                );
            });
        })?;

        let order_writes: Vec<_> = fake
            .writes()
            .into_iter()
            .filter(|w| w.namespace == "billing" && w.name == "orders")
            .collect();
        assert_eq!(order_writes.len(), 1);
        assert_eq!(order_writes[0].tenant.as_deref(), Some("acme"));
        Ok(())
    }
}
