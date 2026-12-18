# Should the client use tokio? The planning session's evaluation

- **Question:** the maintainer's, typed on 2026-12-18 at 07:32 UTC in answer to the question on the HTTP client: "In case it affects this and other choices, should we use tokio? would it help make things easier/more correct? Look at how apache datafusion uses it for both IO and compute."
- **Who wrote it:** Claude Fable 5.2, the planning session, on 2026-12-18 UTC. It evaluates `06-should-the-client-use-tokio.md`, the report of a remote Gemini 4 Neon session.
- **What it rests on:** that report, decision 0013, the specification, and what this session read or measured itself. Each claim below says which. "Read here" and "measured here" mean by this session, on this machine. "Neon read" and "Neon measured" mean the report says so and this session did not repeat it.
- **How far to trust it:** no reviewer has read this evaluation. Neon's live probes ran on Linux x86_64 only. Nothing was run on macOS. Nothing here is a decision.
- **Read the last section too.** Everything down to "Corrections" was written before the maintainer answered. The maintainer's answer of 2026-12-18 at 08:21 UTC changes the weights and adds a fourth candidate, `reqwest`. "After the maintainer's answer", at the end, says how.

## The answer in short

Not as the client's own design. Tokio would change one part, a push attempt, so it can only arrive inside an HTTP client, and the maintainer chooses that in ticket 10.

- **The other choices are not affected.** The core, the data writer, the thread that looks for leftovers, the waits and the tests would be the same with tokio as without it.
- **One part would change: a push attempt.** There tokio gives one time limit over the whole attempt and a clean way to drop an attempt. Both can be had from the standard library in a few lines, and decision 0013 does not ask for the second.
- **It costs** 15 more crates in the client, a runtime inside the host's process, and a limit on forked children that tokio's own documentation states.
- **So the question left is the one that was asked first:** which HTTP client the pusher uses. There were three candidates when this was written, and `reqwest` makes four. What this session recommends has moved twice: once with the research, and once with the maintainer's answer. The last section has where it stands.

## What "use tokio" could mean here

| Size | What it is | Verdict |
| --- | --- | --- |
| 1. As DataFusion uses it | Tasks in place of threads, for storing as well as pushing | Gains nothing, and changes adopted text |
| 2. For the hand-over | The pusher, the look for leftovers and every wait as tasks on one runtime | Gains nothing for the leftovers, and changes adopted text |
| 3. Inside the pusher's thread only | The pusher builds a current-thread runtime and runs one attempt at a time on it, behind the Transport port | The one real candidate. It is an HTTP client choice |

Sizes 1 and 2 would change text the maintainer has adopted. The specification says "Pushing runs on a thread of its own" (`PushingNeverHoldsUpStoring`, Derived), calls the data writer "each production run's own thread", and names "its data writer, its pusher and, if it sweeps, the thread that looks for leftovers" (`OneDataWriter`). All read here. Size 3 leaves each of them true.

## The other choices: what tokio would change

| Part | What it does | What tokio would change | Evidence |
| --- | --- | --- | --- |
| The core | One state machine behind one lock. It takes an event and returns effects, and makes no I/O | Nothing. It has no waits to schedule | The plan's own design. Neon read that `quinn-proto`, `str0m` and `rustls` are built this way so that no runtime is needed |
| The data writer | Blocking calls into DuckDB, one batch at a time | Nothing. It stays a thread of its own | Neon read: `tokio-rusqlite` and `async-duckdb` each keep a dedicated `std::thread` inside tokio programs, and no future can cancel a DuckDB call in progress. Not read here |
| The thread that looks for leftovers | Reads a folder, opens a DuckDB file, deletes files | Nothing. Tokio has no asynchronous file I/O | Read here, tokio 1.54.1 `src/fs/mod.rs` lines 9 to 12: "Tokio will use ordinary blocking file operations behind the scenes. This is done using the [`spawn_blocking`] threadpool" |
| The waits | The retry wait, the 5 second look, a file's age | A sleep in place of a timed wait on a condition. No easier and no more correct | Neon's judgement, and this session's |
| The tests | The core is driven by scripted events and a fake clock | Nothing. Tokio's paused clock tests a runtime's timers, and the core has none | Neon read the limits of `start_paused`. Not read here |
| A forked child | Fails loudly on a production establish, and never pushes | Nothing gained. One limit added: see below | Decision 0013, "What happens when the host forks", read here |

## What DataFusion does, why, and whether the reason fits

**What it does.** Read here in `datafusion/core/src/lib.rs` at commit `7e7ae72a` (tag 56.0.0, checked here), lines 507 to 636:

> DataFusion automatically runs each plan with multiple CPU cores using a [Tokio] [`Runtime`] as a thread pool. While tokio is most commonly used for asynchronous network I/O, the combination of an efficient, work-stealing scheduler, and first class compiler support for automatic continuation generation (`async`) also makes it a compelling choice for CPU intensive applications

**Why, in its authors' words.** Two reasons, both in that passage. A query plan is cut into as many streams as there are cores, and a work-stealing scheduler spreads them. And "Using `async` for CPU intensive tasks makes it easy for [`TableProvider`]s to perform network I/O using standard Rust `async` during execution."

**What it costs them.** The same passage: "this design also makes it very easy to mix CPU intensive and latency sensitive I/O work on the same thread pool", and it "can lead to problems under load and/or when reading from network sources such as AWS S3". Their advice is two runtimes, one for each kind of work. Read here as well:

- Issue 13692, "Move CPU Bound Tasks off Tokio Threadpool", opened by `tustvold` on 2024-12-08 and still open: "DataFusion currently performs CPU-bound work on the tokio runtime and this can lead to issues where IO tasks are starved and unable to adequately service the IO. Crucially this occurs long before the actual resources of the threadpool are exhausted".
- The same author, in that issue: "We at Influx were aware of the need to run separate threadpools, and yet we still lost months to this class of issue", and "async is an abstraction designed for IO concurrency, not CPU parallelism."
- tokio issue 8085, opened by `alamb` on 2026-04-25 and still open, asks tokio for task priorities because the best practice today is "two different Tokio `Runtime`s, or thread pools".

**Whether the reason fits.** It does not, so DataFusion informs this choice and does not justify one. The judgement is this session's.

| DataFusion's reason | This client |
| --- | --- |
| Use every core for one query | The opposite aim. Decision 0013 records "the maintainer's wish to limit the effect on the host". One batch is stored at a time in each run, and one push runs at a time in each process |
| Operators that wait on many network reads at once | One PUT at a time, to one endpoint |
| Its operators are already `async` Rust | The store is a blocking C++ library |

**What it does teach.** Keep heavy or blocking work apart from network work that has a time limit. DataFusion learnt it the hard way and does it with two runtimes. The plan already does it with threads: the data writer, the pusher and the thread that looks for leftovers. That is the same lesson with less machinery, and the operating system keeps the three apart without our help.

## The one part tokio would change: a push attempt

What a push attempt needs, from decision 0013 and the specification (all read here):

| Need | Where it comes from | What it asks of a client |
| --- | --- | --- |
| One limit of 30 seconds over a whole attempt | Decision 0013, the table of limits | The time left is carried across the connection, every write and every read |
| A block's end does not wait on a slow push | The specification, `Establishing`: "That push may go on for up to push_timeout if the process lives, and holds up the process's other pushes" | Nothing. An attempt in progress may be left to run out its limit. Dropping it early is a kindness, not a rule |
| Three kinds of answer | Decision 0013, "The hand-over" | Read a status and a small body: 201 or 200 confirms, a 422 whose body names the run and file refuses, anything else is a failure |
| An answer sent before the upload ends | Open, in ticket 10 | See the note below |
| A name lookup that hangs | Ticket 10's second check | No candidate bounds it without a helper thread. Read here: tokio's `lookup_host` uses `spawn_blocking`, and `ureq` 3.5.1 starts a thread for each timed lookup (`resolver.rs` line 147). `std` gives a lookup no limit |

**A note on early answers (inferred here from two things read).** Decision 0013 has every receiver check the format version first, then whether it holds that file, then the contents, and compare a repeat's SHA-256. The format version is a column inside the file (`transect.file.layout_version`, ticket 45), and a hash needs every byte. So a receiver that follows the rules cannot refuse before it has read the whole file. An answer that comes early can only be a failure, and a failure that the client cannot read is still counted as a failure. Reading an early answer would change the text of a log record and save some upload, and no outcome. This is inferred, and it covers only a receiver that follows the rules. The test receiver is told to read the whole request before a refusal it was told to give (ticket 09). So it informs the choice of client and settles nothing: the open question in ticket 10, whether the real collector must read first, stays open.

### The three candidates

Measured here on 2026-12-18 with cargo 1.99.1, offline, from the registry cache: `cargo tree -e normal` and `-e normal,build` for `x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu` and `aarch64-apple-darwin`, against `duckdb` 1.20001.0 with `default-features = false` and `bundled` and `appender-arrow`. The versions in the cache are one release behind Neon's: tokio 1.54.1, hyper 1.12.0, `ureq` 3.5.1.

| | Our own client on `std::net` | `ureq` 3 | hyper on a tokio runtime inside the pusher |
| --- | --- | --- | --- |
| Crates added to the client | 0 | 8 (measured here; Neon measured 8) | 15 (measured here; Neon measured 15): hyper, tokio, mio, socket2, http, http-body, http-body-util, httparse and seven small ones |
| A logging crate compiled into the client | None | `log` (measured here) | None (measured here), as long as hyper-util's `client` feature is not used: it needs `tracing` (read here, 0.1.21) |
| `unsafe` in what is added | None beyond `std` | `ureq` forbids it in its own crate (read here) | Neon measured about 1,500 lines that mention `unsafe` across tokio, mio and socket2. Not counted here. Our own crates still forbid it |
| The 30 second limit | Ours to write: each read and write is given the time that is left | **Can be overrun.** Read here, 3.5.1 `tcp.rs` line 309: one socket timeout is set and then `write_all` loops, so each partial write starts the clock again. Neon measured 4.52 s against a limit of 1.5 s, on Linux, at 3.6.0. Not re-run here | One timer over the whole attempt. Neon measured 51.4 ms against a limit of 50 ms |
| Dropping an attempt | Shut the socket down from another thread, or let it run out | `Agent::shutdown` (read here that it exists; Neon measured it) | Drop the future |
| Asking before it uploads (`Expect: 100-continue`) | Ours to write, if wanted | Yes (Neon measured) | No. Read here, hyper 1.12.0 `role.rs`: only the server side reads the header |
| Reading the answer's text | Ours to write and test: a status line, headers, a body with a length or in chunks | The library's | The library's |
| In the host's process | Nothing new | A thread for each name lookup | A runtime: 3 file descriptors and about 212 KiB, no thread until a name is looked up (Neon measured, Linux) |
| A forked child | Nothing new | Nothing new | Read here, tokio 1.54.1 `src/runtime/mod.rs` lines 241 to 253: "Creating or using a Tokio runtime in a child process after the parent has used Tokio is not supported, even if the runtime in the child is newly created." The MVP's child never pushes, so this holds today. If forked workers are ever supported, which the register still asks, this client would have to go |
| Decision 0013's words | No dependency, so nothing to justify under decision 0005 | It is the "small blocking HTTP/1.1 client" the record expects. It meets "A Rust logging crate is ruled out for the MVP" head on | Not a blocking client, and tokio is a second dependency the record does not expect. A named departure |

### What this session recommends, and what changed

Our own client on `std::net`, for the MVP.

Before the research this session recommended `ureq`. Two things changed that:

1. **The limit.** A push attempt has 30 seconds. `ureq` can overrun it when a receiver reads slowly, which is one of the faults done-check case 4 names. The cause is read here in its source. The size of the overrun is Neon's measurement, on Linux only.
2. **The logging crate, measured.** With `ureq`, `log` is compiled into the client on all three platforms. Without it, no logging crate is.

hyper on tokio answers both, and its parsing is long proven. It is the right choice if library-maintained HTTP parsing matters more than a small footprint in the host. This session ranks it second because what it gives beyond that is one timer, and what it costs is 15 crates, a runtime in someone else's process and the limit on forked children.

**What our own client costs, said plainly.** We write and test the request, and the reading of an answer: its status line, its headers, a body given by length or in chunks, and limits on each. That reading is a pure function of bytes, so it can be unit-tested and fuzzed like the rest of the core. Neon guesses about 200 lines. Nobody has measured it. Encryption and sign-in, which come after the MVP, would very likely replace it with a library. The Transport port is what keeps that to one driver.

## When tokio would earn its place

- **One process that takes rows from every other process.** Decision 0013 keeps that open for after the MVP. Many connections at once is the work tokio is made for. The core takes events and makes no I/O, so nothing built now closes that off.
- **Encryption and sign-in.** A full client stack may then be worth its weight.

Either would come back to the maintainer as its own decision.

## Corrections

To Neon's report:

- **"+890.9 KiB" is not this option.** That build had the multi-thread runtime, hyper-util and `bytes`. The size of a current-thread runtime with hyper alone was not measured.
- **"Helps 2 of 12, hurts 4, neutral on 6" is for tokio in general.** For a runtime owned by the pusher's thread, the rows on fork and on interpreter exit do not arise in the MVP: a forked child never pushes, and no thread of ours touches Python.
- **"Strict 2 s shutdown over a 30 s HTTP PUT" overstates the rule.** The specification lets a push in progress run out its own limit. The 2 seconds bound the block's end, not the attempt.
- **Its line counts are guesses:** "about 200 lines" for our own client, "about 30" for a wrapper, "about 15" for asking before an upload. None was written or measured.
- **Its line numbers are for versions one release ahead of the cache here.** Where this file gives a line number, it is from the version named.

To this folder's index:

- `README.md` said the DuckDB crate's dependencies do not bring in `log`, read from manifests with no lockfile at hand. Measured here: a lockfile for the `duckdb` crate alone already lists `log` 0.4.35, through `chrono` and `iana-time-zone`, for `wasm32` only. On the MVP's three platforms nothing compiles it. So "no logging crate in the lockfile" cannot hold whichever client is chosen, and the sentence in decision 0013 can only be about what the client is built from. That reading is still the maintainer's to give.

## After the maintainer's answer

The evaluation above was shown to the maintainer as a page, with the question of which client the pusher uses. The answer, typed on 2026-12-18 at 08:21 UTC:

> Lets decide in ticket 10. Note that for the mvp it's ok if a dependency logs if it allows us to simplify and write less code. What about reqwest? https://docs.rs/reqwest/latest/reqwest/

So the choice is made in ticket 10, and nothing is chosen here. Two things follow for whoever puts the choice to the maintainer then.

### What the note changes

The recommendation above, a client of our own, rested on two weights: few dependencies, and no logging crate compiled into the client. The maintainer's note moves both. A dependency that logs is acceptable, and code we do not have to write counts for more than a short list of crates. The planning session reads the note that way, and the reading is its own.

- **The logging rows no longer count against a candidate.** That frees `ureq`, `reqwest`, and hyper-util's pooled client, which would spare the wrapper that hyper alone needs.
- **A client of our own goes to the back.** It is the candidate with the most code of ours to write and test.
- **What still counts:** whether an attempt keeps to 30 seconds, what the client puts in the host's process, and the limit on forked children.

### `reqwest`

Read here on 2026-12-18: version 0.13.5, released 2026-09-08, from the crates.io API and from its repository at tag `v0.13.5` (`Cargo.toml`, `src/lib.rs`, and `src/blocking/mod.rs`, `client.rs` and `body.rs`). Nothing was built or run. It is not in the registry cache here, so its crates were not counted here.

| | `reqwest`, blocking client |
| --- | --- |
| What it is | The widely used client built on hyper, hyper-util and tokio. Its `blocking` feature gives calls that block, which is what the pusher's thread wants |
| Code of ours | The least of the four. One call builds the request from a `File` or a reader with a known length, sets a time limit and sends it |
| Crates added | 58 without its default features and without `blocking` (Neon measured). `blocking` adds `futures-channel` and `futures-util` (read here). Not counted here |
| Logging crates | `log`, not optional, and `tracing` through hyper-util's `client` feature (read here). Acceptable under the note |
| Licences | MIT or Apache-2.0. Neon found `Unicode-3.0` among its dependencies, through the `icu` crates. `deny.toml` allows it (read here) |
| Minimum Rust | 1.85.0, below our 1.99 |
| The 30 second limit | **Depends on where the limit is set** (read here, not run). Each wait starts a fresh limit (`src/blocking/wait.rs`). With the limit set on the client alone, one wait covers the upload and the answer's status and headers (`execute_request`), and reading the body is then given the whole limit again (`src/blocking/response.rs`, `bytes` and `read`), so an attempt can take twice the limit, or more if the body is read in pieces. With the limit set on the request, its documentation says it "is applied from when the request starts connecting until the response body has finished" (`src/blocking/request.rs` lines 357 to 361) |
| An answer sent before the upload ends | Read while it uploads, if the receiver does not reset the connection (Neon measured). It cannot ask before it uploads: it is hyper underneath |
| In the host's process | **A thread of its own, with a tokio runtime on it,** for each client: `reqwest-internal-sync-runtime` (read here, `client.rs` lines 1424 to 1430). So the pusher's thread waits on a second thread. Dropping the client joins that thread (lines 1402 to 1415) |
| A forked child | The same statement of tokio's as for hyper. The MVP's child never pushes, so it holds today |
| Its own warning | The blocking client "must *not* be executed within an async runtime, or it will panic when attempting to block" (read here, `src/blocking/mod.rs`). Nothing of ours is one |
| Decision 0013's words | Blocking, and not small. The record expects "a small blocking HTTP/1.1 client" |
| After the MVP | Encryption is a feature flag away, which is not true of a client of our own |

**Beside the others.** `reqwest` is hyper on tokio with the wrapper already written, at four times the crates. By its documentation it answers the fault found in `ureq`'s limit, if the limit is set on the request, and it reads an answer while it uploads. It costs what tokio costs, plus a thread.

### What the planning session would say in ticket 10, as things stand

1. **`ureq`, if its limit can be kept.** It is the small blocking client the record expects, it adds 8 crates and no runtime, and the note lifts the one objection the plan had to it. What stands against it is the overrun during an upload. The cause is read here in its source, and the size is Neon's measurement on Linux. Nobody has run it on macOS, or looked for a way to bound it, such as shutting the agent down from another thread when the limit passes.
2. **`reqwest`'s blocking client, if it cannot.** The least code of ours, and by its documentation one limit over the whole attempt when that limit is set on the request (read, not run), for about 60 crates, tokio in the host's process and one more thread.
3. **hyper with hyper-util**, where `reqwest`'s extras are not wanted: fewer crates, more code of ours.
4. **A client of our own**, only if every library fails a check.

This order is the planning session's, made without the measurement that would settle it. The choice is the maintainer's, in ticket 10.
