mod common;
mod part_k;
mod part_r;
mod part_t;

use std::env;

const MAIN_TRIALS: usize = 50;
const CONTROL_TRIALS: usize = 20;
const R_LATENCY_CRASHES: usize = 200;
const R_LATENCY_POLL_CRASHES: usize = 50;
const R_LATENCY_DELAY_CRASHES: usize = 20;
const R_RPC_CHECK_TRIALS: usize = 20;

fn main() {
    common::install_panic_hook();
    let mode = env::args().nth(1).unwrap_or_else(|| "all".to_string());

    println!(
        "k08_config mt_workers=4 main_trials={} control_trials={} r_latency_crashes={} t_max_panics_n={} profile=dev panic=unwind",
        MAIN_TRIALS,
        CONTROL_TRIALS,
        R_LATENCY_CRASHES,
        part_t::MAX_PANICS_N
    );

    let run_mt = |f: fn() -> std::pin::Pin<Box<dyn std::future::Future<Output = ()>>>| {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(4)
            .enable_all()
            .build()
            .expect("build multi-thread runtime");
        rt.block_on(f());
    };

    let run_ct = |f: fn() -> std::pin::Pin<Box<dyn std::future::Future<Output = ()>>>| {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("build current-thread runtime");
        rt.block_on(f());
    };

    match mode.as_str() {
        "all" => {
            run_mt(|| {
                Box::pin(async {
                    part_k::run_k_controls(CONTROL_TRIALS).await;
                    part_r::run_r_controls_mt(CONTROL_TRIALS).await;
                    part_t::run_t_controls(CONTROL_TRIALS).await;
                    part_k::run_part_k(MAIN_TRIALS).await;
                    part_r::run_part_r_messages_mt(MAIN_TRIALS, R_RPC_CHECK_TRIALS).await;
                    part_t::run_part_t(MAIN_TRIALS).await;
                })
            });
            run_ct(|| {
                Box::pin(async {
                    part_r::run_part_r_latency_ct(
                        R_LATENCY_CRASHES,
                        R_LATENCY_POLL_CRASHES,
                        R_LATENCY_DELAY_CRASHES,
                    )
                    .await;
                })
            });
        }
        "part-k" => run_mt(|| {
            Box::pin(async {
                part_k::run_k_controls(CONTROL_TRIALS).await;
                part_k::run_part_k(MAIN_TRIALS).await;
            })
        }),
        "part-r" => {
            run_mt(|| {
                Box::pin(async {
                    part_r::run_r_controls_mt(CONTROL_TRIALS).await;
                    part_r::run_part_r_messages_mt(MAIN_TRIALS, R_RPC_CHECK_TRIALS).await;
                })
            });
            run_ct(|| {
                Box::pin(async {
                    part_r::run_part_r_latency_ct(
                        R_LATENCY_CRASHES,
                        R_LATENCY_POLL_CRASHES,
                        R_LATENCY_DELAY_CRASHES,
                    )
                    .await;
                })
            });
        }
        "part-t" => run_mt(|| {
            Box::pin(async {
                part_t::run_t_controls(CONTROL_TRIALS).await;
                part_t::run_part_t(MAIN_TRIALS).await;
            })
        }),
        other => {
            eprintln!("Unknown mode: {other}. Expected: all | part-k | part-r | part-t");
            std::process::exit(2);
        }
    }
}
