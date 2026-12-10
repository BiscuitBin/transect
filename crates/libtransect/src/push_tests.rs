use super::*;
use std::io::{BufRead, BufReader, Cursor};
use std::net::TcpListener;
use std::thread;

impl<T: AsRef<[u8]>> ResponseStream for Cursor<T> {
    fn at_eof(&mut self) -> io::Result<bool> {
        Ok(self.fill_buf()?.is_empty())
    }
}

fn response(wire: &[u8]) -> io::Result<Answer> {
    read_answer(&mut Cursor::new(wire), "r", 7)
}

const CONFIRMED: &str = r#"{"confirmed":true,"run_id":"r","file":7,"extra":[]}"#;
const REFUSED: &str = r#"{"refused":true,"run_id":"r","file":7,"reason":"über"}"#;

#[test]
fn endpoint_validates_before_contacting_any_receiver() {
    for bad in [
        "",
        "http://",
        "https://localhost",
        "http:/localhost",
        "http://a:b@localhost",
        "http://@host",
        "http://host?x",
        "http://host/path#part",
        "http://host:70000",
        "http://host:",
        "http://host:-2",
        "http://host:12:12",
        "http://[::",
        "http://::1",
        "http://[not-v6]",
        "http://[::1]other",
        "http://:80",
        "http://host/wrong%2",
        "http://host/path\nX",
        "http://host/has space",
        "http://host\\else",
        "http://[::1]:x",
    ] {
        assert!(Endpoint::parse(bad).is_err(), "accepted {bad:?}");
    }
    let host = Endpoint::parse("HTTP://[::1]:1234/proxy/a%2Fb///").unwrap();
    assert_eq!((host.host.as_str(), host.port), ("::1", 1234));
    assert_eq!(host.prefix, "/proxy/a%2Fb");
    assert_eq!(Endpoint::parse("http://example.org/").unwrap().port, 80);
}

#[test]
fn reads_all_three_framings_and_skips_provisional_headers() {
    let answer = format!("HTTP/1.0 200 OK\r\n\r\n{CONFIRMED}");
    assert_eq!(response(answer.as_bytes()).unwrap(), Answer::Confirmed);
    let chunk = format!(
        "HTTP/1.1 100 Continue\r\nX: x\r\n\r\nHTTP/1.1 422 Refused\r\ntransfer-encoding: CHUNKED\r\n\r\n1;ext=x\r\n{{\r\n{:x}\r\n{}\r\n0\r\nX-Trailer: x\r\n\r\n",
        REFUSED.len() - 1,
        &REFUSED[1..]
    );
    assert_eq!(
        response(chunk.as_bytes()).unwrap(),
        Answer::Refused("über".into())
    );
    let fixed = format!(
        "HTTP/1.1 200 OK\r\ncOnTenT-LenGth: {}\r\n\r\n{CONFIRMED}ignored",
        CONFIRMED.len()
    );
    assert_eq!(response(fixed.as_bytes()).unwrap(), Answer::Confirmed);
}

#[test]
fn only_the_matching_answer_for_this_file_finishes_it() {
    for (status, body) in [
        (422, CONFIRMED),
        (200, REFUSED),
        (302, CONFIRMED),
        (500, REFUSED),
        (200, r#"{"run_id":"s","file":7,"confirmed":true}"#),
        (200, r#"{"run_id":"r","file":8,"confirmed":true}"#),
        (422, r#"{"run_id":"r","file":7,"refused":true}"#),
        (200, r#"{"run_id":"r","file":7,"confirmed":"true"}"#),
        (
            422,
            r#"{"run_id":"r","file":7,"refused":false,"reason":""}"#,
        ),
        (200, "not JSON"),
    ] {
        assert!(response(format!("HTTP/1.1 {status} Whatever\r\n\r\n{body}").as_bytes()).is_err());
    }
}

#[test]
fn rejects_incomplete_ambiguous_or_excessive_framing() {
    for wire in [
        "HTTP/2 200 OK\r\n\r\n",
        "HTTP/1.1 xyz\r\n\r\n",
        "HTTP/1.1 20 OK\r\n\r\n",
        "HTTP/1.1 200\n\n",
        "HTTP/1.1 200 OK\r\nWhoops\r\n\r\n",
        "HTTP/1.1 200 OK\r\nContent-Length: 30\r\n\r\nshort",
        "HTTP/1.1 200 OK\r\nContent-Length: 65537\r\n\r\n",
        "HTTP/1.1 200 OK\r\nContent-Length: -5\r\n\r\n",
        "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nContent-Length: 3\r\n\r\n",
        "HTTP/1.1 200 OK\r\nTransfer-Encoding: gzip\r\n\r\n",
        "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nContent-Length: 2\r\n\r\n",
        "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n10001\r\n",
        "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n1\r\nxAB",
        "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\nG\r\n",
        "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n",
    ] {
        assert!(response(wire.as_bytes()).is_err(), "{wire}");
    }
    let valid = format!("{CONFIRMED}{}", " ".repeat(65536 - CONFIRMED.len()));
    assert_eq!(
        response(format!("HTTP/1.0 200 OK\r\n\r\n{valid}").as_bytes()).unwrap(),
        Answer::Confirmed
    );
    assert!(response(format!("HTTP/1.0 200 OK\r\n\r\n{valid} ").as_bytes()).is_err());
    assert!(
        response(
            format!(
                "HTTP/1.1 200 OK\r\nX: {}\r\n\r\n{CONFIRMED}",
                "a".repeat(65536)
            )
            .as_bytes()
        )
        .is_err()
    );
}

#[test]
fn posts_the_exact_file_and_request_target_to_a_receiver() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    let expected = std::fs::read(&path).unwrap();
    let receiver = thread::spawn(move || {
        let (socket, _) = listener.accept().unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let mut peer = BufReader::new(socket);
        let mut request = String::new();
        while !request.ends_with("\r\n\r\n") {
            assert!(peer.read_line(&mut request).unwrap() > 0);
        }
        let mut lines = request.trim_end().lines();
        assert_eq!(lines.next(), Some("POST /api/v1/runs/r/files/7 HTTP/1.1"));
        let headers = lines
            .map(str::to_ascii_lowercase)
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(
            headers,
            [
                format!("host: localhost:{port}"),
                "content-type: application/vnd.transect.duckdb; version=1".into(),
                format!("content-length: {}", expected.len()),
                "connection: close".into(),
            ]
            .into()
        );
        let mut body = vec![0; expected.len()];
        peer.read_exact(&mut body).unwrap();
        assert_eq!(body, expected);
        write!(
            peer.get_mut(),
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{CONFIRMED}",
            CONFIRMED.len()
        )
        .unwrap();
    });
    let endpoint = Endpoint::parse(&format!("http://localhost:{port}/api/")).unwrap();
    assert_eq!(
        endpoint
            .push(&path, ("r", 7), Duration::from_secs(2), None)
            .unwrap(),
        Answer::Confirmed
    );
    receiver.join().unwrap();
}

#[test]
fn expired_budgets_end_the_attempt_before_connecting() {
    let endpoint = Endpoint::parse("http://127.0.0.1:0").unwrap();
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    assert!(
        endpoint
            .push(&path, ("r", 7), Duration::ZERO, None)
            .is_err()
    );
    assert!(
        endpoint
            .push(
                &path,
                ("r", 7),
                Duration::from_secs(2),
                Some(Instant::now())
            )
            .is_err()
    );
}

#[test]
fn reads_a_refusal_even_when_body_write_breaks_early() {
    struct EarlyResponse(Cursor<Vec<u8>>);
    impl ResponseStream for EarlyResponse {
        fn at_eof(&mut self) -> io::Result<bool> {
            self.0.at_eof()
        }
    }
    impl Write for EarlyResponse {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::ErrorKind::BrokenPipe.into())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    impl Read for EarlyResponse {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            self.0.read(buf)
        }
    }
    let mut body = Cursor::new(vec![2; 8192]);
    let wire = format!("HTTP/1.0 422 No\r\n\r\n{REFUSED}").into_bytes();
    let mut peer = EarlyResponse(Cursor::new(wire));
    assert_eq!(
        send_body(&mut peer, &mut body, 8192, "r", 7).unwrap(),
        Answer::Refused("über".into())
    );
    body.set_position(0);
    assert_eq!(
        send_body(&mut peer, &mut body, 8192, "r", 7)
            .unwrap_err()
            .kind(),
        io::ErrorKind::BrokenPipe
    );
}

#[test]
fn timeout_bounds_a_stalled_response() {
    // The kernel accepts the connection into this listener's backlog; nobody
    // accepts it or responds. The shorter shutdown budget must end the read.
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let endpoint = Endpoint::parse(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    let before = Instant::now();
    let result = endpoint.push(
        &path,
        ("r", 7),
        Duration::from_secs(10),
        before.checked_add(Duration::from_millis(100)),
    );
    assert!(result.is_err());
    assert!(before.elapsed() < Duration::from_secs(2));
}

#[test]
fn close_framing_stops_reading_at_the_body_limit() {
    let head = "HTTP/1.1 200 OK\r\n\r\n";
    let mut wire = head.as_bytes().to_vec();
    wire.resize(head.len() + 65536 + 4096, b' ');
    let mut cursor = Cursor::new(wire);
    assert!(read_answer(&mut cursor, "r", 7).is_err());
    assert_eq!(cursor.position(), head.len() as u64 + 65536);
}

#[test]
fn closed_receiver_and_missing_file_stay_ordinary_failures() {
    let address = TcpListener::bind(("127.0.0.1", 0))
        .unwrap()
        .local_addr()
        .unwrap();
    let endpoint = Endpoint::parse(&format!("http://{address}")).unwrap();
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    assert!(
        endpoint
            .push(&path, ("r", 7), Duration::from_secs(2), None)
            .is_err()
    );
    let missing = path.join("absent");
    assert!(
        endpoint
            .push(&missing, ("r", 7), Duration::from_secs(2), None)
            .is_err()
    );
}

#[test]
fn switching_protocols_is_the_final_status_even_if_a_second_response_follows() {
    let wire =
        format!("HTTP/1.1 101 Switching Protocols\r\n\r\nHTTP/1.1 200 OK\r\n\r\n{CONFIRMED}");
    assert!(response(wire.as_bytes()).is_err());
}

#[test]
fn spaces_and_tabs_before_a_chunk_extension_are_accepted() {
    let wire = format!(
        "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n{:x} \t;id=1\r\n{CONFIRMED}\r\n0\r\n\r\n",
        CONFIRMED.len()
    );
    assert_eq!(response(wire.as_bytes()).unwrap(), Answer::Confirmed);
}

#[test]
fn headers_chunk_lines_and_trailers_spend_one_metadata_budget() {
    let fill = "a".repeat(16 * 1024);
    let wire = format!(
        "HTTP/1.1 103 Hints\r\nX: {fill}\r\n\r\nHTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nX: {fill}\r\n\r\n{:x};x={fill}\r\n{CONFIRMED}\r\n0\r\nX: {fill}\r\n\r\n",
        CONFIRMED.len()
    );
    assert!(response(wire.as_bytes()).is_err());
}

#[test]
fn local_read_failure_and_short_files_do_not_read_a_receivers_answer() {
    struct Broken;
    impl Read for Broken {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            Err(io::Error::other("local read failed"))
        }
    }

    struct Exchange(Cursor<Vec<u8>>, Vec<u8>);
    impl Read for Exchange {
        fn read(&mut self, dest: &mut [u8]) -> io::Result<usize> {
            self.0.read(dest)
        }
    }
    impl ResponseStream for Exchange {
        fn at_eof(&mut self) -> io::Result<bool> {
            self.0.at_eof()
        }
    }
    impl Write for Exchange {
        fn write(&mut self, src: &[u8]) -> io::Result<usize> {
            self.1.write(src)
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let wire = format!("HTTP/1.1 200 OK\r\n\r\n{CONFIRMED}").into_bytes();
    let mut peer = Exchange(Cursor::new(wire), Vec::new());
    let error = send_body(&mut peer, &mut Broken, 8, "r", 7).unwrap_err();
    assert_eq!(error.to_string(), "local read failed");
    assert_eq!(peer.0.position(), 0);
    let error = send_body(&mut peer, &mut io::empty(), 8, "r", 7).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::UnexpectedEof);
    assert!(unreadable(&error));
    assert_eq!(peer.0.position(), 0);
    let mut longer = Cursor::new(b"123456");
    assert_eq!(
        send_body(&mut peer, &mut longer, 2, "r", 7).unwrap(),
        Answer::Confirmed
    );
    assert_eq!(longer.position(), 2);
    assert_eq!(peer.1, b"12");
}

#[test]
fn push_timeout_charges_resolution_and_stops_before_opening_the_file() {
    struct SlowAddress;
    impl ToSocketAddrs for SlowAddress {
        type Iter = std::iter::Empty<std::net::SocketAddr>;
        fn to_socket_addrs(&self) -> io::Result<Self::Iter> {
            let (_sender, never) = std::sync::mpsc::channel::<()>();
            let _ = never.recv_timeout(Duration::from_millis(25));
            Ok(std::iter::empty())
        }
    }
    let endpoint = Endpoint::parse("http://localhost").unwrap();
    let deadline = Deadline::new(Duration::from_millis(10), None);
    let err = endpoint
        .push_to(Path::new("absent"), ("r", 7), deadline, SlowAddress)
        .unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::TimedOut);
}

#[test]
fn stalled_upload_reads_the_response_while_the_receiver_keeps_the_socket_open() {
    let path = std::env::temp_dir().join(format!("transect-upload-{}", uuid::Uuid::now_v7()));
    File::create_new(&path)
        .unwrap()
        .set_len(64 * 1024 * 1024)
        .unwrap();
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let endpoint = Endpoint::parse(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
    let (release, keep_open) = std::sync::mpsc::channel::<()>();
    let receiver = thread::spawn(move || {
        let (mut peer, _) = listener.accept().unwrap();
        write!(
            peer,
            "HTTP/1.1 422 No\r\nContent-Length: {}\r\n\r\n{REFUSED}",
            REFUSED.len()
        )
        .unwrap();
        let _ = keep_open.recv_timeout(Duration::from_secs(2));
    });
    let result = endpoint.push(&path, ("r", 7), Duration::from_secs(1), None);
    drop(release);
    receiver.join().unwrap();
    std::fs::remove_file(path).unwrap();
    assert_eq!(result.unwrap(), Answer::Refused("über".into()));
}

#[test]
fn missing_and_short_files_are_unreadable_but_network_failures_are_ordinary() {
    let unavailable = Endpoint::parse("http://127.0.0.1:0").unwrap();
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    let err = unavailable
        .push(&path.join("absent"), ("r", 7), Duration::from_secs(1), None)
        .unwrap_err();
    assert!(unreadable(&err));
    let err = unavailable
        .push(&path, ("r", 7), Duration::from_secs(1), None)
        .unwrap_err();
    assert!(!unreadable(&err));
    assert!(!unreadable(&response(b"not http").unwrap_err()));
}

#[test]
fn file_read_errors_mark_the_file_unreadable_but_an_expired_attempt_leaves_it_eligible() {
    let mut directory = File::open(env!("CARGO_MANIFEST_DIR")).unwrap();
    let mut body = socket::FileBody {
        file: &mut directory,
        deadline: Deadline::new(Duration::from_secs(1), None),
    };
    assert!(unreadable(&body.read(&mut [0]).unwrap_err()));
    body.deadline = Deadline::new(Duration::ZERO, None);
    let expired = body.read(&mut [0]).unwrap_err();
    assert_eq!(expired.kind(), io::ErrorKind::TimedOut);
    assert!(!unreadable(&expired));
}
#[test]
fn only_local_errors_that_prove_file_damage_are_unreadable() {
    for kind in [
        io::ErrorKind::NotFound,
        io::ErrorKind::NotADirectory,
        io::ErrorKind::IsADirectory,
        io::ErrorKind::UnexpectedEof,
    ] {
        assert!(unreadable(&file_error(kind.into())), "{kind:?}");
        assert!(!unreadable(&kind.into()));
    }
    for error in [
        io::Error::from_raw_os_error(24), // EMFILE on our supported platforms
        io::Error::from_raw_os_error(23), // ENFILE
        io::Error::from_raw_os_error(5),  // EIO
        io::ErrorKind::OutOfMemory.into(),
        io::ErrorKind::PermissionDenied.into(),
    ] {
        assert!(!unreadable(&file_error(error)));
    }
}
