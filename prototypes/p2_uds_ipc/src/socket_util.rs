use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

use rustix::event::{poll, PollFd, Timespec};
use rustix::io::Errno;
use rustix::net::sockopt;
use rustix::net::{RecvFlags, SendFlags};

use crate::error::{IpcError, Result};

/// Preferred socket buffer sizes for bulk data streaming (`framed_stream`).
/// macOS defaults `net.local.stream.{send,recv}space` to 8 KiB, which severely
/// throttles 64 KiB – 1 MiB transfers if left untouched.
const BULK_SOCKBUF_SIZES: &[usize] = &[4 * 1024 * 1024, 1024 * 1024, 256 * 1024, 64 * 1024];

/// Modest socket buffer sizes for `scm_rights_shm` control frames (each message
/// carries only a 16-byte header + small metadata + 1 `SCM_RIGHTS` fd). Keeping
/// this bounded limits in-flight fds and unfreed shm objects on macOS where
/// default `RLIMIT_NOFILE` can be as low as 256.
const CONTROL_SOCKBUF_SIZES: &[usize] = &[32 * 1024, 16 * 1024];

/// Configure a bulk-data UDS stream socket (`framed_stream`):
/// - Suppresses `SIGPIPE` on macOS/BSD (`SO_NOSIGPIPE`).
/// - Requests larger kernel send/recv buffers (gracefully falling back if capped).
pub fn configure_bulk_stream_socket(stream: &UnixStream) -> Result<()> {
    configure_stream_with_sizes(stream, BULK_SOCKBUF_SIZES)
}

/// Configure a control-channel UDS stream socket (`scm_rights_shm`):
/// - Suppresses `SIGPIPE` on macOS/BSD (`SO_NOSIGPIPE`).
/// - Keeps send/recv buffers modest to bound in-flight `SCM_RIGHTS` fds.
pub fn configure_control_stream_socket(stream: &UnixStream) -> Result<()> {
    configure_stream_with_sizes(stream, CONTROL_SOCKBUF_SIZES)
}

fn configure_stream_with_sizes(stream: &UnixStream, sizes: &[usize]) -> Result<()> {
    #[cfg(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "freebsd",
        target_os = "netbsd",
        target_os = "openbsd",
        target_os = "dragonfly",
    ))]
    {
        sockopt::set_socket_nosigpipe(stream, true)?;
    }

    for &size in sizes {
        if sockopt::set_socket_send_buffer_size(stream, size).is_ok() {
            break;
        }
    }
    for &size in sizes {
        if sockopt::set_socket_recv_buffer_size(stream, size).is_ok() {
            break;
        }
    }

    Ok(())
}

/// Read back the effective `(SO_SNDBUF, SO_RCVBUF)` sizes in bytes configured
/// by the kernel on `stream`.
pub fn effective_socket_buffers(stream: &UnixStream) -> Result<(usize, usize)> {
    let sndbuf = sockopt::socket_send_buffer_size(stream)?;
    let rcvbuf = sockopt::socket_recv_buffer_size(stream)?;
    Ok((sndbuf, rcvbuf))
}

/// Platform-appropriate `SendFlags` that avoids `SIGPIPE` on Linux.
#[inline]
pub fn send_flags_nosignal() -> SendFlags {
    #[cfg(target_os = "linux")]
    {
        SendFlags::NOSIGNAL
    }
    #[cfg(not(target_os = "linux"))]
    {
        SendFlags::empty()
    }
}

/// Platform-appropriate `RecvFlags` for `recvmsg` receiving `SCM_RIGHTS` fds.
#[inline]
pub fn recvmsg_flags_cmsg_cloexec() -> RecvFlags {
    #[cfg(target_os = "linux")]
    {
        RecvFlags::CMSG_CLOEXEC
    }
    #[cfg(not(target_os = "linux"))]
    {
        RecvFlags::empty()
    }
}

/// Ensure a received file descriptor has `FD_CLOEXEC` set on platforms without
/// `MSG_CMSG_CLOEXEC` (such as macOS).
#[inline]
pub fn ensure_fd_cloexec(fd: &OwnedFd) -> Result<()> {
    #[cfg(not(target_os = "linux"))]
    {
        rustix::io::fcntl_setfd(fd, rustix::io::FdFlags::CLOEXEC)?;
    }
    #[cfg(target_os = "linux")]
    {
        let _ = fd;
    }
    Ok(())
}

/// Send all bytes on a blocking UDS stream without triggering `SIGPIPE`,
/// retrying `EINTR` and looping on partial writes.
pub fn send_all_nosignal<Fd: AsFd>(fd: Fd, mut data: &[u8]) -> Result<()> {
    let flags = send_flags_nosignal();
    while !data.is_empty() {
        match rustix::net::send(&fd, data, flags) {
            Ok(0) => {
                return Err(IpcError::Io(std::io::Error::new(
                    std::io::ErrorKind::WriteZero,
                    "socket send returned 0 bytes",
                )));
            }
            Ok(n) => data = &data[n..],
            Err(Errno::INTR) => continue,
            Err(err) => return Err(err.into()),
        }
    }
    Ok(())
}

/// Run `poll()` respecting an optional deadline and retrying `EINTR`.
/// Returns `Ok(ready_count)` or `Err(IpcError::Timeout)` if the deadline expires.
pub fn poll_until_deadline(
    poll_fds: &mut [PollFd<'_>],
    deadline: Option<Instant>,
) -> Result<usize> {
    loop {
        let timeout_ts = match deadline {
            Some(dl) => {
                let now = Instant::now();
                if now >= dl {
                    return Err(IpcError::Timeout);
                }
                let rem = dl - now;
                Some(duration_to_timespec(rem))
            }
            None => None,
        };

        match poll(poll_fds, timeout_ts.as_ref()) {
            Ok(0) => {
                if deadline.is_some() {
                    return Err(IpcError::Timeout);
                }
            }
            Ok(n) => return Ok(n),
            Err(Errno::INTR) => continue,
            Err(err) => return Err(err.into()),
        }
    }
}

fn duration_to_timespec(dur: Duration) -> Timespec {
    // Clamp to a reasonable ceiling so platforms that use `poll(int timeout_ms)`
    // never reject large durations with `EINVAL`.
    let clamped = dur.min(Duration::from_secs(3600));
    Timespec {
        tv_sec: clamped.as_secs() as _,
        tv_nsec: clamped.subsec_nanos() as _,
    }
}

/// Returns true if an `Errno` indicates a peer disconnected abruptly (e.g. `SIGKILL`).
#[inline]
pub fn is_peer_disconnect(err: Errno) -> bool {
    matches!(
        err,
        Errno::CONNRESET | Errno::PIPE | Errno::CONNABORTED | Errno::NOTCONN
    )
}

/// Monotonic timestamp in nanoseconds shared across processes on the same host.
pub fn monotonic_now_ns() -> u64 {
    let ts = rustix::time::clock_gettime(rustix::time::ClockId::Monotonic);
    (ts.tv_sec as u64)
        .saturating_mul(1_000_000_000)
        .saturating_add(ts.tv_nsec as u64)
}

/// Best-effort description of the local host (OS, kernel, arch, CPU, logical cores).
pub fn host_machine_label() -> String {
    let u = rustix::system::uname();
    let sys = u.sysname().to_string_lossy();
    let rel = u.release().to_string_lossy();
    let mach = u.machine().to_string_lossy();
    let cores = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(0);
    let cpu = detect_cpu_model().unwrap_or_else(|| "unknown CPU".to_string());
    let env_tag = detect_env_tag();
    format!("{sys} {rel} ({mach}), {cpu}, {cores} logical cores{env_tag}")
}

fn detect_cpu_model() -> Option<String> {
    #[cfg(target_os = "linux")]
    {
        let cpuinfo = std::fs::read_to_string("/proc/cpuinfo").ok()?;
        for line in cpuinfo.lines() {
            if let Some(rest) = line.strip_prefix("model name") {
                if let Some((_, val)) = rest.split_once(':') {
                    return Some(val.trim().to_string());
                }
            }
        }
        None
    }
    #[cfg(target_os = "macos")]
    {
        let out = std::process::Command::new("sysctl")
            .args(["-n", "machdep.cpu.brand_string"])
            .output()
            .ok()?;
        if out.status.success() {
            let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !s.is_empty() {
                return Some(s);
            }
        }
        None
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        None
    }
}

fn detect_env_tag() -> &'static str {
    #[cfg(target_os = "linux")]
    {
        if std::path::Path::new("/.dockerenv").exists() {
            " [container]"
        } else if std::fs::read_to_string("/proc/cpuinfo")
            .map(|s| s.contains("hypervisor"))
            .unwrap_or(false)
        {
            " [VM]"
        } else {
            ""
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        ""
    }
}
