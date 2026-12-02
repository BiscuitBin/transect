# Research: a declaration refused during a run

- **Ticket:** `issues/23-research-the-why-a-declaration-refused-during-a-run.md`. It bears on `surface Declaring` of `docs/specs/transect-client.allium`: its guarantee `LoudFailure` and its `@guidance`, for a table declared while a run is in force (`DeclareTable`, `OpenCountersForLateTable`). It names open question 20 (what makes a declaration valid) and resolves nothing.
- **Sources read:** on 2026-12-02 (UTC), from 03:15, which was 2026-12-01 in the maintainer's local time (UTC−8). The sections below give the UTC date.
- **Web research:** authorised by the maintainer on 2026-12-01 for this ticket, for the agent working it, for its research subagents, its reviewers and its triagers. All of it was read-only: nothing was posted, filed or sent.
- **State of this file:** the findings, up to "Candidates not examined", passed the first adversarial review in two rounds. This client's constraints, fit, the answer on start-up and later, the verdict and what the findings bear on were written after it, and the second review covers them in two rounds. The second round's fixes, one addition by the author after it (B1's "No stated rationale found") and the fixes from a final code review were applied after the last adversarial round and were not reviewed again. Nothing here recommends a posture, edits the specification or answers an open question.

## How the sources were checked

- **Survey.** Three research subagents each surveyed one group: comparables that refuse a definition loudly after start-up, comparables that went or stayed quiet, and new leads. Each was given leads from the author's memory and from research 15 and 16 as unverified, fetched every source itself with `curl` or the GitHub CLI, read-only, saved the raw text with a manifest of fetch times, and checked its own quotations by machine against that text. Nothing is cited from research 15 or 16 on trust: where this file covers a system those files cover, its sources were fetched again at a pin.
- **Pins.** Source and documentation files are pinned to the latest release tag on the read date, resolved from the project's releases or tags, not from memory; a project with no releases is pinned to its newest tag or a commit. Issue, pull request and Trac threads have no versions and are cited by comment where one comment is meant.
- **Condensing.** The three reports were condensed into the sections below. Quotations were moved unchanged, each with its `Source:` line before it. A `Source:` line names the labels of the quotations under it, such as `(quoted as A1.2)`, and the text uses those labels to refer back to them.
- **Machine check.** Every blockquote was checked again by the author's own script, which fetches each cited source itself into an empty cache, independently of the subagents' saved files: a pinned file through `raw.githubusercontent.com`; an issue, pull request, comment, review comment or commit through the GitHub REST API, a quotation cited to one comment against that comment alone; any other page as HTML with the tags stripped and entities unescaped, where inline code appears without backticks. A quotation that matches only once whitespace is collapsed, because the source uses CRLF line endings, wraps differently or indents code, is still verbatim in its wording. At the draft there were 144 blockquotes from 114 distinct links: 138 matched character for character and 6 once whitespace was collapsed. After the first adversarial review there were 176 blockquotes from 131 distinct links: 170 matched character for character and 6 once whitespace was collapsed. The triagers added quotations from sources they fetched themselves, and the author added four after the first review's second round, from the surveys' evidence on invalid definitions (B1.39, A5.12 to A5.14), which only the second review covers. After the second review's first round there were 193 blockquotes from 141 distinct links: 187 matched character for character and 6 once whitespace was collapsed. Its triagers added A1.18, A5.15 to A5.19, B1.40 to B1.49 and B2.6, each from a source they fetched. The second round's triager added A5.20, A5.21 and B1.50, each from the GitHub REST API, and the author added A5.22 after a final code review. At the last check, after every review, each source was fetched again into an empty cache: 197 blockquotes from 144 distinct links, 191 matching character for character and 6 once whitespace was collapsed (A1.1, A4.2, A5.4, B2.1, B2.2 and B3.4, for indentation, wrapping and HTML), and none missing. The check found one wrong link at the draft: a survey had cited the first commit of OpenTelemetry pull request #153 by a full hash that does not exist. The link now names the commit that the pull request's commit list and c24t's comment (B1.18) give, `1b6737a`, and the quotation matches it.
- **What the machine check does not cover.** A short phrase quoted inside a sentence was checked by the subagents against their saved text. The quotations from this repository, in "The question", were checked against the worktree.
- **Speakers.** Each stated why names its speaker and their role. A role comes from the project's own record where one exists (a maintainers file, a README, Django's committers list, `dev.golang.org/owners`, the person's own statement), and otherwise from GitHub's `author_association` on that comment as fetched (`OWNER`, `MEMBER`, `COLLABORATOR`, `CONTRIBUTOR`, `NONE`). A reason given by a user, a reviewer or a third party is labelled as such and is not the authors' stated why.
- **Absence.** Where a section says no reason was found, it says where was looked.
- **Three questions.** Each section answers the ticket's three: why a conflicting definition made after start-up fails loudly, quietly or not at all, and what users reported; whether any reason is stated that separates a refusal at start-up from one later; and whether a loud failure after start-up was reported to end or harm a host. Each also records the form of "loud" (a process-ending failure, a catchable exception or a returned error), whether a repeated definition was identical or differing, and who registered it (application code or a library the developer does not control). A reported harm is classed as **process ended**, **request failed**, **scrape/export failed**, or other, named.

## The question

The specification, at `8e0b4d1`, line numbers that commit's:

- **Declare at any time.** "A table may be declared at any time, with or without a run in force." (comment before `rule DeclareTable`, line 443) and "A table declared while a run is in force is usable at once." (before `rule OpenCountersForLateTable`, line 468).
- **A refusal is loud.** "A declaration that omits the tenant scope matches neither rule here, and neither does one that repeats a namespace and name with any difference: both fail loudly and change nothing." (lines 445 to 447). `LoudFailure` (line 1137): "A declaration that is refused fails loudly and changes nothing: an exception in Python, an error result in Rust, never a panic."
- **An identical redeclaration is not refused.** `RedeclarationReturnsTheSameTable` (line 1141): "Redeclaring a namespace and name with an identical definition gives back the table that already exists. Any difference fails loudly."
- **The reason given.** The `@guidance` of `surface Declaring` (line 1152): "Declaring fails loudly because it runs at start-up, where the developer can see it."

A table declared while a run is in force need not be declared at start-up, so that reason does not cover every such declaration (L4, below). Ticket 15 raised this ("A tension in the specification's own guidance", research 15) and the maintainer sent it to ticket 16, which ran in parallel and never took it up. In ticket 20 the maintainer chose a follow-up research ticket. This file is that research.

## The findings at a glance

"When" is when a definition may be made. "Late conflict" is what happens to a conflicting definition made after start-up, by default. "Start-up vs later" is whether the project states a reason that separates the two.

| Comparable | When | Late conflict, by default | Identical repeat | Start-up vs later stated |
| --- | --- | --- | --- | --- |
| A1 `client_golang` | Any time | `Register` returns an error; `MustRegister` and `promauto` panic | Refused, with the existing collector in the error | No: registration against scrape |
| A2 `client_python` | Any time (in the constructor) | Raises `ValueError` | Refused | No |
| A3 `client_java` 1.x | Any time | Throws `IllegalArgumentException` | Refused | No: registration against scrape; start-up assumed |
| A4 Rust `prometheus` | Any time | Returns `Err(AlreadyReg)`; the documented pattern unwraps it | Refused | No |
| A5 Go standard library | Usually in `init` | `ServeMux.Handle` and `flag` panic | Refused | Effective Go: a panic at initialisation as a "possible counterexample" |
| A6 grpc-go | Before `Serve` only | `log.Fatalf`: the process exits | Refused (`Fatalf`) | The rule is itself a line at `Serve`; no reason for exiting over an error |
| A7 Django | At import | `RuntimeError`; a reload of the same class and module warns | Reload warns and replaces | No: identity, not time |
| A8 SQLAlchemy | Any time | `InvalidRequestError` for repeated columns or other positional items, unless a flag says what to do; keyword arguments alone are ignored | Refused if it repeats columns or other positional items, unless flagged | No |
| A9 OpenTelemetry Java `GlobalOpenTelemetry` | Once, before any `get`; early recommended | Throws `IllegalStateException` | Refused | No: an order of calls; early use recommended (A9.2) |
| B1 OpenTelemetry specification | Any time | A working instrument and a warning (since 2022) | Aggregated together | Yes, for the API and SDK; its examples are configuration (`error-handling.md`, 2019); applied to instrument registration only in discussion (B1.13, B1.16, B1.43) |
| B2 OpenTelemetry JS | Any time | A separate stream and a diagnostic warning | One stream | Configuration against an API call |
| B3 Micrometer | Any time (often per call) | Every registry, the Prometheus one included: throws on a type clash under the same name and tags. The Prometheus registry's own checks: skip and warn | Returns the existing meter | No: registration against scrape |
| B4 .NET `System.Diagnostics.Metrics` | Any time | Kept side by side, no error | Returns the cached instrument | No |
| B5 Rust `metrics` | Any time | No error channel; the exporter keeps one description | Not refused | No |

## A. Comparables that refuse a conflicting definition loudly after start-up

### A1. Prometheus `client_golang` (v1.25.0)

The official Prometheus client for Go. Tag `v1.25.0` (released 2026-10-08). Read 2026-12-02.

**What it does.**

- `Registry.Register` returns an `error` when a collector's descriptors are invalid or inconsistent with ones already registered; `MustRegister` panics on that error. Registration takes the registry's lock and may happen at any point; nothing in `registry.go` treats a registration before the first scrape differently from one after (Inferred from the code).

  Source: https://github.com/prometheus/client_golang/blob/v1.25.0/prometheus/registry.go (quoted as A1.1, A1.2)

  > // MustRegister works like Register but registers any number of
  > // Collectors and panics upon the first registration that causes an
  > // error.

- An identical collector is refused too, with an `AlreadyRegisteredError` that carries the existing collector, so a caller can switch to it. The package's own example does that, and panics on any other error:

  > This can be used to
  > // find out if an equal Collector has been registered before and switch over to
  > // using the old one, as demonstrated in the example.

  Source: https://github.com/prometheus/client_golang/blob/v1.25.0/prometheus/examples_test.go (quoted as A1.4)

  > 		if errors.As(err, are) {
  > 			// A counter for that metric has been registered before.
  > 			// Use the old counter from now on.
  > 			reqCounter = are.ExistingCollector.(prometheus.Counter)
  > 		} else {
  > 			// Something else went wrong!
  > 			panic(err)
  > 		}

- A differing definition of a name stays refused for the life of the registry, even after `Unregister`:

  Source: https://github.com/prometheus/client_golang/blob/v1.25.0/prometheus/registry.go (quoted as A1.3)

  > 	// dimHashesByName is left untouched as those must be consistent
  > 	// throughout the lifetime of a program.

- `promauto` constructors register on construction and always panic on failure:

  Source: https://github.com/prometheus/client_golang/blob/v1.25.0/prometheus/promauto/auto.go (quoted as A1.5)

  > With the constructors in the promauto
  > // package, registration is automatic, and if it fails, it will always
  > // panic.

- A collector that describes nothing is "unchecked": it is not checked at registration, and an inconsistency fails at scrape time instead. The HTTP handler's default on a gather error is HTTP 500 (`HTTPErrorOnError`), read in `promhttp/http.go`.

  Source: https://github.com/prometheus/client_golang/blob/v1.25.0/prometheus/doc.go (quoted as A1.6)

  > No checks are performed at registration time, but metric consistency will
  > // still be ensured at scrape time, i.e. any inconsistencies will lead to scrape
  > // errors.

- **Form of loud:** a returned `error` from `Register`, which the caller handles; a Go panic from `MustRegister` and `promauto`, which ends the process unless recovered.

**Stated why.**

- *Check at registration, because registration "will usually be" at start-up.* The package documentation (no named author; who wrote it was not checked by blame):

  Source: https://github.com/prometheus/client_golang/blob/v1.25.0/prometheus/doc.go (quoted as A1.7)

  > Inconsistencies are ideally detected at registration time, not at collect
  > // time. The former will usually be detected at start-up time of a program,
  > // while the latter will only happen at scrape time, possibly not even on the
  > // first scrape if the inconsistency only becomes relevant later.

  The same paragraph names what the check covers:

  Source: https://github.com/prometheus/client_golang/blob/v1.25.0/prometheus/doc.go (quoted as A1.18)

  > An error is returned if the registered Collector is incompatible or
  > // inconsistent with already registered metrics.

- *Why a panic is a problem here, and why `promauto` is a separate package.* The `promauto` package documentation, which beorn7 wrote in pull request #385, whose body says the reasoning is in that comment:

  Source: https://github.com/prometheus/client_golang/blob/v1.25.0/prometheus/promauto/auto.go (quoted as A1.8, A1.9)

  > Panicking is
  > // problematic in this case because it doesn't just happen on input provided by
  > // the caller that is invalid on its own. Things are a bit more subtle here:
  > // Metric creation and registration tend to be spread widely over the
  > // codebase. It can easily happen that an incompatible metric is added to an
  > // unrelated part of the code, and suddenly code that used to work perfectly
  > // fine starts to panic

  > You first create the metric, and then you decide explicitly if
  > // you want to register it with a local or the global registry, and if you want
  > // to handle the error or risk a panic.

  Source: https://github.com/prometheus/client_golang/pull/385 (quoted as A1.10)

  > Finally, I found an easy solution to provide the "evil"
  > auto-registration without getting death threats from the wardens of Go
  > purity. The reasoning can be found in the package's doc comment.

  beorn7 is `CONTRIBUTOR` on pull request #385 (2018). His role is his own statement in 2021 (A1.14). He is not in `MAINTAINERS.md` at `v1.25.0`, which names vesari, bwplotka and kakkoyun.

- *Why a differing redefinition is refused for the binary's lifetime.* beorn7 (`CONTRIBUTOR`):

  Source: https://github.com/prometheus/client_golang/issues/203#issuecomment-827144006 (quoted as A1.11)

  > That's not possible by design. The idea is that one and the same binary, during its lifetime, never exposes metrics that are inconsistent with each other.

  Source: https://github.com/prometheus/client_golang/issues/669#issuecomment-545499304 (quoted as A1.12)

  > The intention of the library is that a binary will only ever expose consistent metrics over its lifetime. If you really wanted to break that behavior, you would need to create a whole new registry.

- *The panicking path belongs in `promauto`.* beorn7 (`CONTRIBUTOR`), 2020, in issue #715, which the stale bot closed in 2025 without action:

  Source: https://github.com/prometheus/client_golang/issues/715 (quoted as A1.13)

  > Whoever doesn't care about panicking, can and should use `promauto` constructors, no matter if they want the local or the global registry. Whoever wants to play safe, won't use `MustRegister` anyway.

  Source: https://github.com/prometheus/client_golang/issues/715#issuecomment-853282639 (quoted as A1.14)

  > I mostly assigned this to myself as a “default” because I used to be the maintainer of this repo.

  bwplotka (`MEMBER`; named in `MAINTAINERS.md` at `v1.25.0`):

  Source: https://github.com/prometheus/client_golang/issues/715#issuecomment-586003677 (quoted as A1.15)

  > Hm, I like the `promauto` in a way that making this part auto-registered and panicking and removing panicking part from `prometheus` seems like a clean and reasonable separation.

**Inferred.**

- The start-up passage (A1.7) is a reason for checking at registration rather than at scrape. It does not say what a registration made later should do, and no passage found treats a registration after start-up separately.
- The authors present the error-returning `Register` as the safe form ("Whoever wants to play safe, won't use `MustRegister` anyway", A1.13); the panic is opt-in.

**No stated rationale found.** For allowing registration at any time rather than only before serving. Read `doc.go`, `registry.go` and `promauto/auto.go` at `v1.25.0`; issues #203, #669, #715, #716, #733 and pull request #385. Searches: `repo:prometheus/client_golang "duplicate metrics collector registration attempted"`, `repo:prometheus/client_golang promauto panic`, `repo:prometheus/client_golang MustRegister panic runtime`, `repo:prometheus/client_golang "a previously registered descriptor with the same fully-qualified name"`.

**Constraints.** One global registry per process by default, or explicit custom registries. The guarantee is a consistent exposition from one binary over its lifetime (A1.11, A1.12). A pull model: an inconsistency left to collect time becomes a scrape error (A1.6, A1.7).

**Costs and dissent.**

- The authors name the cost of panicking themselves: an unrelated change can start a panic in code that used to work (A1.8).
- A differing definition that registration cannot see fails the scrape. Issue #1820 (johnharris85, `NONE`, 2025, open): help text that differs between two client versions in one binary fails validation. kakkoyun (`MEMBER`; in `MAINTAINERS.md`):

  Source: https://github.com/prometheus/client_golang/issues/1820#issuecomment-3069326395 (quoted as A1.16)

  > Rather than disabling the strict check, we can add a special case to handle version discrepancies maybe.

  Pull request #2006 (spor3006, `CONTRIBUTOR`, open) proposes a callback:

  Source: https://github.com/prometheus/client_golang/pull/2006 (quoted as A1.17)

  > Gather fails when two collected metrics share a name but have different help text. Register already rejects this for checked collectors, so in practice it hits unchecked collectors, such as the OpenTelemetry Prometheus exporter, that share a registry with native collectors. A difference as small as a trailing period then fails the whole scrape (#1820).

- Chose otherwise: Micrometer's Prometheus registry skips a conflicting registration and logs, except a type clash under the same name and tags, which throws (B3).

**User reports.**

| Link | Date | Reporter | Identical or differing | Who registered | Form of loud | Harm | Outcome |
| --- | --- | --- | --- | --- | --- | --- | --- |
| [#733](https://github.com/prometheus/client_golang/issues/733) | 2020-04-08 | fcddk (`NONE`) | Reporter says differing const labels; the error is `AlreadyRegisteredError`, which `registry.go` returns for a collector equal to one already registered (Inferred from the code); beorn7 suspected the same metrics registered twice | Application: an exporter registering per-VM collectors, the same three domains again 30 s apart (Inferred from its logs) | Returned error, logged by the application at a level marked `W!` | Other: metrics not registered ("Data loss due to this reason.") | Closed for lack of follow-up |
| [#669](https://github.com/prometheus/client_golang/issues/669) | 2019-10-23 | hedemonde (`NONE`) | Differing: re-registered after `Unregister` with other labels | Application | Returned error | None reported | By design (A1.12) |
| [#203](https://github.com/prometheus/client_golang/issues/203) | 2016-05-31 | haspeterd (`NONE`) | Differing help, in tests | Application tests | Panic (`MustRegister`) | Other: tests | A separate registry per test |
| [#716](https://github.com/prometheus/client_golang/issues/716) | 2020-02-24 | bigpigeon (`NONE`) | Identical: one counter registered by `promauto` and again by `MustRegister` | Application, in `main` | Panic | Process ended, at start-up (Inferred from the report) | "This is expected" (bwplotka) |
| [#1820](https://github.com/prometheus/client_golang/issues/1820) | 2025-06-11 | johnharris85 (`NONE`) | Differing help across two client versions | Library: another client version's collector | Gather error, not at registration | Scrape/export failed | Open; pull request #2006 open |

No report was found of a registration made after start-up whose panic ended a running process (searches above).

**Start-up vs later.** The one passage that names start-up is A1.7. It contrasts registration with scrape, not an early registration with a late one.

**Unverified.** Who wrote the `doc.go` passage (not checked by blame). Research 15 quoted pull request #2006's body as saying a help difference "turns a metadata mismatch into a hard `/metrics` outage"; the body as fetched on 2026-12-02 does not contain that sentence, and a comment of 2026-11-28 says the description was updated.

### A2. Prometheus `client_python` (v0.26.0)

The official Prometheus client for Python. Tag `v0.26.0` (released 2026-07-24). Read 2026-12-02.

**What it does.**

- A metric registers itself in its constructor, into the global `REGISTRY` by default, at whatever point the constructor runs. A name already in the registry raises `DuplicateTimeseries`, a `ValueError`, whether or not the definition is identical: the check is on names only (Inferred from `registry.py`). The registry offers no public lookup by name (requested in issue #1071, open).

  Source: https://github.com/prometheus/client_python/blob/v0.26.0/prometheus_client/registry.py (quoted as A2.1, A2.2)

  > class DuplicateTimeseries(ValueError):
  >     def __init__(self, duplicates: Set[str]):
  >         msg = 'Duplicated timeseries in CollectorRegistry: {}'.format(
  >             duplicates)

  > REGISTRY = CollectorRegistry(auto_describe=True)

- **Form of loud:** a catchable exception, raised from the metric's constructor; usually at module import, so by default nobody catches it.

**Stated why.** csmarchbanks (`MEMBER`; the only name in `MAINTAINERS.md` at `v0.26.0`), replying to a proposal to make construction get-or-set so that reloaded code works:

Source: https://github.com/prometheus/client_python/issues/993#issuecomment-1911094553 (quoted as A2.3)

> My concern with a get-or-set feature is what if two files actually tried to create identical metrics? Then you could get unexpected behavior if the second usage started changing the metric defined in the first file. I would prefer to error in that case, but maybe I am missing something?
>
> Another option could be to make it easier to clear an entire registry (including the default registry). Would that also help your reloading use case?

csmarchbanks (`MEMBER`), on a differing pair whose family names collide:

Source: https://github.com/prometheus/client_python/issues/818#issuecomment-1167353374 (quoted as A2.4)

> Hello, this is by design, specifically from the [OpenMetrics specification](https://github.com/OpenObservability/OpenMetrics/blob/main/specification/OpenMetrics.md#name):
> > MetricFamily names are a string and MUST be unique within a MetricSet

brian-brazil (`CONTRIBUTOR`; his role in this repository Unverified):

Source: https://github.com/prometheus/client_python/issues/450#issuecomment-520423284 (quoted as A2.5)

> This is by design, metrics almost never be shared across different pieces of code. If you think you want this then either move the metric up the call stack, or name your metric more uniquely.

**Inferred.** The maintainer's reason for raising on an identical repeat is ambiguity of ownership, two places sharing one metric (A2.3), not timing.

**No stated rationale found.** For raising rather than warning, and for a check on names only, beyond the quotations above. Read `registry.py` and `metrics.py` at `v0.26.0`; issues #221, #281, #450, #468, #537, #626, #815, #818, #993, #1042, #1071. Searches: `repo:prometheus/client_python "Duplicated timeseries"` (18 results), `repo:prometheus/client_python reload metric registry`, `repo:prometheus/client_python "get or create" OR idempotent OR "already registered"`.

**Constraints.** One global registry by default; registration is a side effect of construction, usually at module import. Names are unique within the exposition (A2.4).

**Costs and dissent.** Reloads and re-imports repeat an identical definition and fail. arrdem (`NONE`), issue #993:

Source: https://github.com/prometheus/client_python/issues/993 (quoted as A2.6)

> This makes the default behavior of the library code-reloading unsafe. Today if you reload code which invokes `Counter()`, you get a new counter instance which encounters a name conflict when it tries to register itself.

kerrick-js (`NONE`), issue #1042:

Source: https://github.com/prometheus/client_python/issues/1042 (quoted as A2.7)

> I think instantiating a metric should be idempotent. If you are passing the exact same metric name, docstring, labels, etc., you should get back the same metric object instance.

Chose otherwise: `client_golang` returns the existing collector inside its error (A1); Micrometer returns the existing meter (B3).

**User reports.**

| Link | Date | Reporter | Identical or differing | Who registered | Form of loud | Harm | Outcome |
| --- | --- | --- | --- | --- | --- | --- | --- |
| [#1042](https://github.com/prometheus/client_python/issues/1042) | 2024-07-01 | kerrick-js (`NONE`) | Identical: module reload through IPython autoreload | Application module | `ValueError`, caught by autoreload and printed | Other: module reload failed | Open, no reply |
| [#993](https://github.com/prometheus/client_python/issues/993) | 2024-01-09 | arrdem (`NONE`) | Identical: code reload | Application | `ValueError` | Other: reload unsafe | Open; the maintainer prefers the error |
| [#815](https://github.com/prometheus/client_python/issues/815) | 2022-05-23 | nkov (`NONE`) | Not stated | Application, under gunicorn in multiprocess mode | `ValueError`, after the service had run (A2.8) | Other: metrics stopped being populated; the request's outcome not stated | Open; the maintainer asked for a reproducer |
| [#450](https://github.com/prometheus/client_python/issues/450) | 2019-08-12 | AndreLouisCaron (`NONE`) | Identical: several WSGI apps in one process | Application | `ValueError` | None stated | By design (A2.5) |
| [#1071](https://github.com/prometheus/client_python/issues/1071) | 2024-11-15 | Lancetnik (`NONE`) | Identical: a registry shared between middlewares | Third-party library (FastStream) | `ValueError` | None stated | Open |
| [#745](https://github.com/prometheus/client_python/issues/745) | 2022-01-13 | 4815162342lost (`NONE`) | Identical: dynamic names created again on each loop | Application, after start-up | `ValueError`, caught by the reporter | None stated | Closed by 2022-01-14, no comments |
| [#537](https://github.com/prometheus/client_python/issues/537) | 2020-04-16 | robinwangrubin (`NONE`) | Identical: gauges constructed again under the same names and help on each pass of a loop (A2.9, A2.10) | Application: a custom exporter, after it started its HTTP server; Inferred: on the loop's second pass, unless one response repeats a name | `ValueError`; the code shown has no handler | Not stated | Closed the same day; brian-brazil pointed to the mailing list |
| [#818](https://github.com/prometheus/client_python/issues/818) | 2022-06-14 | shaung (`NONE`) | Differing: a gauge and a counter whose family names collide | Application, at import | `ValueError` | None stated | By design (A2.4) |

Source: https://github.com/prometheus/client_python/issues/815 (quoted as A2.8)

> This works for a few calls but eventually I get the dreaded `Duplicated timeseries in CollectorRegistry` error and no additional metrics are populated.

Source: https://github.com/prometheus/client_python/issues/537 (quoted as A2.9, A2.10)

>     start_http_server(8000)
>     # Generate some requests.
>     while True:
>         Aliyun_MongoDB_monitor('dds-xxxxxxxxxxxxx')
>         time.sleep(60)

> I found out that i can't run `Gauge(monitor_item_name, 'Description of gauge').set(monitor_item_volume)` multiple times.

**Start-up vs later.** None found, in `registry.py`, `metrics.py` and the issues listed.

**Unverified.** brian-brazil's role in `client_python` at the time.

### A3. Prometheus `client_java` (v1.10.0)

The official Prometheus client for Java, the 1.x line. Tag `v1.10.0` (released 2026-10-16). Read 2026-12-02. Issues before 2023 concern the old `simpleclient` (0.x), and are labelled so.

**What it does.**

- `PrometheusRegistry.register` throws an unchecked `IllegalArgumentException` on a conflict, and rolls the registration back. Read from source, not run: the same collector instance twice, the same name with a different type, and the same name with the same label schema all throw; the last fires for an identical redefinition too, and no path returns the existing metric. Since 1.5.0 (pull request #1800) the same name with a different label schema is allowed when help and unit are equal. Collectors that give no descriptor at registration are not checked. At scrape time conflicting snapshots throw in the scrape handler.

  Source: https://github.com/prometheus/client_java/blob/v1.10.0/docs/content/getting-started/registry.md (quoted as A3.1, A3.2)

  > While it is OK to register the same metric with multiple registries, it is illegal to register the
  > same metric name multiple times with the same registry.

  > Validation of duplicate metric names and label schemas happens at registration time only.

- **Form of loud:** a catchable unchecked exception in the caller's thread; by default nobody catches it. Registration may happen at any time in the program's life.

**Stated why.** Speakers' roles: `MAINTAINERS.md` at `v1.10.0` lists fstab, dhoard, zeitlinger and jaydeluca, with tomwilkie as emeritus. brian-brazil and pheyken are `CONTRIBUTOR` and not listed; brian-brazil's past role was not confirmed from a project record.

- *Fail at registration instead of at scrape* (`simpleclient`, 2017). brian-brazil (`CONTRIBUTOR`):

  Source: https://github.com/prometheus/client_java/issues/279#issuecomment-346324529 (quoted as A3.3)

  > A common user mistake is to not make their metrics `static`, and thus there'd be duplicate metrics which mess everything up. Historically Prometheus would reject such bad input and fail the scrape, however discovering and debugging that was tricky for users. So in order to fail faster and make it easier for users to fix, the client library now detects this and throws an exception.
  > A related mistake is having the same metric defined in two different files, which now fails at startup.

- *Register once, for the life of the process* (`simpleclient`, 2017). brian-brazil (`CONTRIBUTOR`):

  Source: https://github.com/prometheus/client_java/issues/279#issuecomment-316345156 (quoted as A3.4)

  > A given metric is only meant to be registered once, typically via a class static initialiser so this doesn't usually come up in standard usage.

  Source: https://github.com/prometheus/client_java/issues/279#issuecomment-346287754 (quoted as A3.5)

  > Once a metric is registered, it should stay registered until the process terminates. Time series should not appear and disappear over the lifetime of the process, that's difficult to deal with semantically.

- *Why an equal registration does not return the existing metric* (`simpleclient`, 2017). brian-brazil (`CONTRIBUTOR`), answering a suggestion to cache the input:

  Source: https://github.com/prometheus/client_java/issues/279#issuecomment-346317724 (quoted as A3.6)

  > We purposefully avoid that on performance grounds.

- *A clash from a library pulled in* (`simpleclient`, 2021). brian-brazil (`CONTRIBUTOR`):

  Source: https://github.com/prometheus/client_java/issues/696#issuecomment-920353692 (quoted as A3.7)

  > Think of it this way, if you suddenly pull in a library that has a clashing metric name rather than having an obvious failure at startup indicating that the name clash needs fixing instead your graphs/alerts will silently break.

- *Fail fast at registration rather than at scrape* (1.x, 2023). fstab (`MEMBER`; in `MAINTAINERS.md`):

  Source: https://github.com/prometheus/client_java/issues/901#issuecomment-1845347760 (quoted as A3.8)

  > As always in software design, there's a trade-off: Checking for name conflicts early allows us to fail fast. In most cases we can fail already during registration and don't need to wait for the scrape. With your design, registering collectors that produce the same metric name should be allowed as long as those metrics produce different label values. The downside is that this does not allow a fail-fast approach on metric name conflicts.

- *An error is intended* (1.x, 2024). pheyken (`CONTRIBUTOR`; not in `MAINTAINERS.md`), answering a user:

  Source: https://github.com/prometheus/client_java/issues/1174#issuecomment-2472512390 (quoted as A3.9)

  > This is the intended behavior of the prometheus client in general. E.g. if you register any other metric twice, an error would be thrown as well (e.g. you cannot have two counters with the same name).

**Inferred.** The stated reasons assume registration runs in a static initialiser or at start-up ("typically via a class static initialiser", A3.4; "now fails at startup", A3.3). A Java static initialiser runs when its class is first initialised, which may be after start-up; that is the researcher's knowledge, not a fetched source.

**No stated rationale found.** For a reason that separates a refusal at start-up from one later, or that says what a registration after start-up should do. Searches: `repo:prometheus/client_java "already registered" OR "Duplicate metric name"` (26 results; read #52, #279, #359, #696, #942, #1174, #1321, #1712, #1728, #1800), `repo:prometheus/client_java register exception startup` (10), `repo:prometheus/client_java "fail fast"` (23; read #901), `repo:prometheus/client_java IllegalArgumentException register crash` (5; read #699), `repo:prometheus/client_java registerIfAbsent OR "register if absent" OR getOrCreate` (1, off topic).

**Constraints.** A pull model: one scrape renders every registered family, so a duplicate can make the whole exposition invalid (A3.3). One process-wide default registry. History: `simpleclient` did not check in 2015, threw at registration from 2017, and 1.x kept the check and relaxed it in 1.5.0 for differing label names.

**Costs and dissent.**

- Reloads, redeploys and tests repeat identical definitions and are refused; the maintainers' answer in those threads was to reuse the metric or clear the registry (#279, #359).
- codefromthecrypt (`NONE`), 2017:

  Source: https://github.com/prometheus/client_java/issues/279#issuecomment-346310844 (quoted as A3.10)

  > Right now, feedback feels quite draconian, limited and arbitrary

- A reversal in 1.5.0: the same name with differing label names went from refused to allowed (#696, #1800).

**User reports.**

| Link | Date | Reporter | Identical or differing | Who registered | Form of loud | Harm | Outcome |
| --- | --- | --- | --- | --- | --- | --- | --- |
| [#279](https://github.com/prometheus/client_java/issues/279) (`simpleclient`) | 2017-07-19 | lupo112 (`NONE`) | Identical: tests with several Spring contexts; a devtools class reload | Application; later reporters, client_java's own `MetricsFilter` | `IllegalArgumentException` | Other: a test failed; a reloaded development server did not start | Advice to make metrics `static` or clear the registry; closed 2019 |
| [#359](https://github.com/prometheus/client_java/issues/359) (`simpleclient`) | 2018-03-26 | evfool (`NONE`) | Identical: a WAR redeploy re-runs `init` | Library: client_java's `MetricsFilter` | Exception at filter `init` | Other: the redeployed web application blocked from starting | As designed |
| [#699](https://github.com/prometheus/client_java/issues/699) (`simpleclient`) | 2021-09-16 | fmmr (`NONE`) | Neither: one collector exposing a name twice, from mixed library versions | Library: `simpleclient_hotspot` | `IllegalArgumentException` in a static initialiser | Process ended, at start-up: upgrading "causes our apps to crash" (Solr start) | Mixed versions found; closed |
| [#1174](https://github.com/prometheus/client_java/issues/1174) (1.x) | 2024-11-07 | ChrisMcD1 (`NONE`) | Identical: a dependency-injection container built the class twice | Application, registering a library collector | Exception while scraping | Scrape/export failed | The user fixed the injection; "intended" (A3.9) |
| [#1712](https://github.com/prometheus/client_java/issues/1712) (1.x, before 1.5.0) | 2025-12-01 | YellowFlora (`NONE`) | Differing: two Dropwizard metrics mapped to one name, different help | Library adapter (`DropwizardExports`) | `IllegalArgumentException` in the scrape | Scrape/export failed | The name case fixed in 1.5.0 |
| [#1321](https://github.com/prometheus/client_java/issues/1321) (1.x) | 2025-04-08 | kpur-sbab (`NONE`) | Differing: names that collide after sanitising | Library adapter (`DropwizardExports`) | Exception when the endpoint is called | Scrape/export failed | Open; a filter as workaround |

The harms in #1174, #1712 and #1321 were reported on 1.x versions before `v1.10.0` and were not reproduced at it.

**Start-up vs later.** Registration against scrape: A3.3, A3.8. Start-up assumed: "now fails at startup" (A3.3), "an obvious failure at startup" (A3.7). No reason found that contrasts two times.

**Unverified.** What the scrape handler's `exchange.handleException` sends back at `v1.10.0`; brian-brazil's and pheyken's roles.

### A4. Rust `prometheus` crate (`tikv/rust-prometheus` v0.14.0)

No GitHub release; newest tag `v0.14.0`. Read 2026-12-02.

**What it does.**

- `Registry::register` returns `Result<()>`; it does not panic on a conflict. Read from source, not run: a descriptor's id hashes the fully qualified name and the const label values only, and `register` returns `Err(Error::AlreadyReg)` when that id is already present, before it compares help and label names. So `AlreadyReg` covers an identical redefinition, and also a differing one with the same name and const label values (Inferred from the code). The existing collector is not returned (issues #248, #495, #525).

  Source: https://github.com/tikv/rust-prometheus/blob/v0.14.0/src/errors.rs (quoted as A4.1)

  > /// A duplicate metric collector has already been registered.

- The `register_*!` macros panic only on an invalid definition (they `unwrap` the metric's construction) and return the registration's `Result`. The crate's documented `lazy_static` pattern unwraps that result, so with it a duplicate panics wherever the static is first dereferenced:

  Source: https://github.com/tikv/rust-prometheus/blob/v0.14.0/src/lib.rs (quoted as A4.2)

  > lazy_static! {
  >     static ref HIGH_FIVE_COUNTER: IntCounter =
  >     register_int_counter!("highfives", "Number of high fives received").unwrap();
  > }

- **Form of loud:** a returned error by default; a panic where the caller or a library unwraps it, as the crate's own example does.

**Stated why.** No statement by the crate's authors was found of why registration returns an error, or why it refuses an identical redefinition. A proposal to make `register` panic by default, breezewish (`MEMBER`), pull request #201, 2018:

Source: https://github.com/tikv/rust-prometheus/pull/201 (quoted as A4.3)

> This PR renames `(un)register` to `try_(un)register` to better conform Rust's naming convention. Also provides `(un)register` as `try_(un)register.unwrap()`. In this way, user can simply use `register` in most cases without adding `unwrap()`.

Hoverbear (`CONTRIBUTOR`; no project role record found) objected:

Source: https://github.com/tikv/rust-prometheus/pull/201#issuecomment-423344561 (quoted as A4.4)

> I don't think Rust trends towards having dangerous, unsafe, panicing APIs as the 'default' call in most places. `io::Write`, `io::Read`, etc all return results instead of panicing. This is better both for semantics (the choice to panic is explicit) and for safety (code is more easily improved, since panics are a terribly unfriendly user experience).

The pull request was closed unmerged in 2019; the thread gives no reason for closing it. The repository has no maintainers file at `v0.14.0`.

**Inferred.** The `lazy_static` pattern initialises on first use, which may be after start-up; no fetched source says so.

**No stated rationale found.** Searches: `repo:tikv/rust-prometheus AlreadyReg` (6 results: #247, #248, #333, #386, #495, #525, all read), `repo:tikv/rust-prometheus "Duplicate metrics collector registration"` (0), `repo:tikv/rust-prometheus register panic` (12; read #115, #201, #306), `repo:tikv/rust-prometheus unwrap lazy_static register` (7, titles). Files read: `src/registry.rs`, `src/errors.rs`, `src/macros.rs`, `src/lib.rs`, `src/desc.rs`, `CHANGELOG.md`.

**Constraints.** A library crate in a language where a panic ends the thread, and usually the process; the choice to panic is left to the caller. A global default registry used by the macros. No get-or-create.

**Costs and dissent.** No way to recover the existing handle after `AlreadyReg`. sunng87 (`NONE`), issue #525 (closed as a duplicate of #495, open):

Source: https://github.com/tikv/rust-prometheus/issues/525 (quoted as A4.5)

> Currently, if we try to register the same metric to registry, we get an error and there is no way to fetch the metric from registry. This make it impossible to reuse the metric. Of course we can get before register but in concurrent scenario it can break.

**User reports.**

| Link | Date | Reporter | Identical or differing | Who registered | Form of loud | Harm | Outcome |
| --- | --- | --- | --- | --- | --- | --- | --- |
| [#386](https://github.com/tikv/rust-prometheus/issues/386) | 2021-01-24 | sazzer (`NONE`) | Identical: one metric in several tests | Application, through `register_*!` | `Err(AlreadyReg)` | Other: tests fail | Open |
| [#495](https://github.com/tikv/rust-prometheus/issues/495) | 2023-07-16 | sazzer (`NONE`) | Identical: registered in a per-request middleware, after start-up | Application | `Err(AlreadyReg)`, which the code shown unwraps | Not stated ("hitting problems"); Inferred that the unwrap would panic in the request path | Open |
| [opendal#4854](https://github.com/apache/opendal/issues/4854) | 2024-07-04 | evenyag (`CONTRIBUTOR` there) | Identical: a second operator built with the same layer | Third-party library: opendal's `PrometheusLayer` | `AlreadyReg` unwrapped by the library (A4.6) | Other: users unable to create several operators | opendal refactored |
| [greptimedb#2861](https://github.com/GreptimeTeam/greptimedb/pull/2861) | 2023-12-04 | Taylor-lagrange (`CONTRIBUTOR` there) | Identical: several object stores | Third-party library: opendal's `PrometheusLayer` | The pull request says "crash" (A4.7); that it was the library's panic comes from opendal#4854 | Process ended (Inferred from "crash"); whether at start-up or later not stated | Replaced by its own layer |

Source: https://github.com/apache/opendal/issues/4854 (quoted as A4.6)

> However, the registry panics if we create `PrometheusMetrics` with the same registry more than once.

Source: https://github.com/GreptimeTeam/greptimedb/pull/2861 (quoted as A4.7)

> Use self implementation of `PrometheusMetricsLayer` to replace `opendal`'s `PrometheusLayer` to solve the crash caused by repeated registration of metrics under multiple `object_store`s ( solve by use  `lazy_static`), and add the `opendal_` prefix to the metric.

**Start-up vs later.** None found; no author statement in this crate names start-up.

**Unverified.** That `AlreadyReg` covers a differing help or type in practice (read from code, not run); when GreptimeDB built its object stores.

### A5. The Go standard library: `regexp`, `text/template`, `net/http`, `flag` and Effective Go (go1.27.4)

Tag `go1.27.4`; Effective Go and the Go wiki pinned to commits of `golang/website` (`f9824da`) and `golang/wiki` (`995ac8a`). Read 2026-12-02.

**What it does.**

- The `Must` forms panic where the plain forms return an `error`, and say they are for initialisation. Only `regexp` uses the phrase "safe initialization of global variables"; `text/template.Must` says "variable initializations":

  Source: https://github.com/golang/go/blob/go1.27.4/src/regexp/regexp.go (quoted as A5.1)

  > // MustCompile is like [Compile] but panics if the expression cannot be parsed.
  > // It simplifies safe initialization of global variables holding compiled regular
  > // expressions.

  Source: https://github.com/golang/go/blob/go1.27.4/src/text/template/helper.go (quoted as A5.2)

  > // Must is a helper that wraps a call to a function returning ([*Template], error)
  > // and panics if the error is non-nil. It is intended for use in variable
  > // initializations such as

- `net/http.ServeMux` panics on a conflicting registration, at whatever time it is made:

  Source: https://github.com/golang/go/blob/go1.27.4/src/net/http/server.go (quoted as A5.3)

  > // If the given pattern conflicts with one that is already registered
  > // or if the pattern is invalid, Handle panics.

- `flag` panics on an invalid name, and on a name already defined, at whatever time the flag is defined. It checks a name for nothing else, so the empty name passes (read from source):

  Source: https://github.com/golang/go/blob/go1.27.4/src/flag/flag.go (quoted as A5.12)

  > 	if strings.HasPrefix(name, "-") {
  > 		panic(f.sprintf("flag %q begins with -", name))
  > 	} else if strings.Contains(name, "=") {
  > 		panic(f.sprintf("flag %q contains =", name))
  > 	}

  Source: https://github.com/golang/go/blob/go1.27.4/src/flag/flag.go (quoted as A5.22)

  > 		panic(msg) // Happens only if flags are declared with identical names

- **Form of loud:** a Go panic, which ends the process unless recovered. Registration into package-level registries (`DefaultServeMux`, `flag.CommandLine`) commonly runs in `init`.

**Stated why.**

- *Effective Go: a panic during initialisation as a possible counterexample.* Published by the Go project, no individual author:

  Source: https://github.com/golang/website/blob/f9824da7097d4b1780b46fbda5409788a7b5679c/_content/doc/effective_go.html (quoted as A5.4)

  > This is only an example but real library functions should avoid panic. If the problem can be masked or worked around, it's always better to let things continue to run rather than taking down the whole program. One possible counterexample is during initialization: if the library truly cannot set itself up, it might be reasonable to panic, so to speak.

  The Go wiki's code review guidance:

  Source: https://github.com/golang/wiki/blob/995ac8a6f5b7a79d5a211c47cc462bdbed5ff209/CodeReviewComments.md (quoted as A5.5)

  > Don't use panic for normal error handling. Use error and multiple return values.

- *`net/http` duplicate registration: a panic "generally at program start time".* Proposal #55942 (2022) asked `ServeMux.Handle` to return an error. neild (`CONTRIBUTOR`; listed as an owner of `net/http` on `dev.golang.org/owners`, read 2026-12-02):

  Source: https://github.com/golang/go/issues/55942#issuecomment-1262914010 (quoted as A5.6)

  > That said, I'm extremely dubious about the value of doing this. If two pieces of code attempt to register the same path, your choices largely come down to not starting the program, or picking a winner. Picking a winner is a poor choice; there's a fault in the program logic and we have no way to tell how serious it is. It isn't difficult to construct scenarios where papering over the error causes a significant outage or security vulnerability.
  >
  > Panicking immediately surfaces the issue in a clear fashion, generally at program start time.

  In the same comment, on returning an error instead:

  Source: https://github.com/golang/go/issues/55942#issuecomment-1262914010 (quoted as A5.15)

  > If panics are a problem due to too many sources registering handlers on `DefaultServeMux`, I don't see how returning an error helps: Instead of a panic, you either get effectively random behavior over which handler is registered, or something looks at the error and panics anyway.

  The next day, on tests:

  Source: https://github.com/golang/go/issues/55942#issuecomment-1263813434 (quoted as A5.16)

  > Panicking in this case seems better than returning an error that the test might ignore.

  The proposal was closed as not planned; neild's first comment also gives a compatibility reason, that the standard library takes no breaking changes.

- *`flag`: no failure mode guaranteed for a programmer error.* bcmills (`CONTRIBUTOR`; owner role not checked):

  Source: https://github.com/golang/go/issues/31694#issuecomment-496640000 (quoted as A5.7)

  > I think that would over-specify the behavior: it is a programmer error to attempt to register a duplicate flag, so the `flag` package should not guarantee any particular failure mode if that should occur. (For example, it could just as reasonably log an error message and invoke `os.Exit`.)

- *An invalid flag name: a panic rather than a flag nobody can set.* Issue #41792, "flag: panic if flag name begins with - or contains =", was closed in 2021, and the panic is in `flag.go` at `go1.27.4` (A5.12). rsc (`CONTRIBUTOR`; listed as an owner of `net/http` and `regexp` on `dev.golang.org/owners`):

  Source: https://github.com/golang/go/issues/41792#issuecomment-713736983 (quoted as A5.13)

  > The empty string seems unlikely, but I could see someone unfamiliar with how the flag package works trying to use flag.Bool("-b") to add a -b flag. A panic with a clear message would be better than silently installing an inaccessible flag.

- *A duplicate registration as a signal.* bradfitz (`CONTRIBUTOR`; `dev.golang.org/owners` today lists him for other packages, not `net/http`), 2018:

  Source: https://github.com/golang/go/issues/24137#issuecomment-409293498 (quoted as A5.8)

  > In some way the panic from ServeMux duplicate registration is almost a feature in that it alerts you that you've loaded two copies of x/net/trace when you almost certainly want just one in your program.

**Inferred.** The `Must` wrappers and Effective Go tie panicking to the initialisation of package-level state, which Go runs before `main`; this is Go's language model, not quoted from a fetched page.

**No stated rationale found.** No Go document was found that says what a library should do when the same refusal happens after start-up, beyond Effective Go's "it's always better to let things continue to run" (A5.4). The Go FAQ ("Why does Go not have exceptions?") does not separate initialisation from later. Searches: `repo:golang/go ServeMux "multiple registrations" panic error instead` (8; read #55942, #24137), `repo:golang/go "flag redefined" panic` (11; read #31694, #41792), `repo:golang/go expvar Publish panic "Reuse of exported var name"` (1, not read). Files read: `regexp/regexp.go`, `text/template/helper.go`, `net/http/server.go` at `go1.27.4`; Effective Go; the FAQ; the wiki's `CodeReviewComments.md`; proposal #61410's body, searched for "panic", "startup", "initiali" and "conflict".

**Constraints.** The Go 1 compatibility promise blocks a change of signature (#55942). Registration into package-level registries runs in `init`, before `main`.

**Costs and dissent.**

- matttproud (`CONTRIBUTOR`), the proposal's author:

  Source: https://github.com/golang/go/issues/55942 (quoted as A5.9)

  > In effect, this means that it's infeasible in large codebases to ensure that there is central control over who is registering what.

- bsiegert (`CONTRIBUTOR`):

  Source: https://github.com/golang/go/issues/55942#issuecomment-1263752221 (quoted as A5.10)

  > Returning an error would be an opportunity to handle it in an orderly fashion. For instance, a framework could take that error and export it to a monitoring system.

- ianthehat (`NONE`), on checking names. First, against a check when a flag is defined, since some programs use `flag` without ever calling `Parse`, with names that do not matter there:

  Source: https://github.com/golang/go/issues/41792#issuecomment-704274526 (quoted as A5.17)

  > For this reason checking at `Var` time or with a `vet` check both seem like a bad breaking change to me.

  Then on a check at `Parse` instead, the "this" below:

  Source: https://github.com/golang/go/issues/41792#issuecomment-704274526 (quoted as A5.14)

  > Even this is still a dangerous breaking change, if there is some library out there registering a global flag with a bad name it could break everybody that depends (even indirectly) on that library with no easy workaround.

  His conclusion, in the same comment:

  Source: https://github.com/golang/go/issues/41792#issuecomment-704274526 (quoted as A5.18)

  > My conclusion is if we were starting from nothing I would agree with the checks being added to Parse, but from where we are right now it does not seem like an overall beneficial change to do anything at all.

  When rsc proposed a panic for the default flag set alone, he accepted it:

  Source: https://github.com/golang/go/issues/41792#issuecomment-718133596 (quoted as A5.19)

  > I would be fine with any call that directly ends up in `flag.CommandLine.Var` causing a panic.

  rsc then set the default flag set aside. He proposed one rule for every flag set: let the empty name through, and panic for a name that begins with `-` or contains `=`:

  Source: https://github.com/golang/go/issues/41792#issuecomment-721897068 (quoted as A5.20)

  > I don't really want to change behavior based on _which_ set it is.
  > What about letting "" go through as a way to "comment out" a flag or bypass (sketchily) safehtml's API,
  > but panic if the flag begins with `-` or contains `=`?

  ianthehat answered:

  Source: https://github.com/golang/go/issues/41792#issuecomment-721899124 (quoted as A5.21)

  > I would be more okay with that, I think the empty string is the only truly special case, all other uses I have seen that were not using parse were still (I think) using valid flag names (sometimes by accident, because they were using things like valid field names for instance)

  That is the rule in `flag.go` at `go1.27.4`. `FlagSet.Var` panics, on every flag set, for a name that begins with `-` or contains `=`, and checks for nothing else, so the empty name passes (A5.12, read from source). A5.14's case is a library that others depend on, registering a bad name.

**User reports.**

| Link | Date | Reporter | Identical or differing | Who registered | Form of loud | Harm | Outcome |
| --- | --- | --- | --- | --- | --- | --- | --- |
| [#24137](https://github.com/golang/go/issues/24137) | 2018-02-26 | jeanbza (`CONTRIBUTOR`) | Identical: two vendored copies of `x/net/trace` register one path | Third-party library, in `init` | Go panic | Process ended, at start-up (Inferred: `init` runs before `main`) | A clearer panic message; "almost a feature" (A5.8) |
| [#24137, comment](https://github.com/golang/go/issues/24137#issuecomment-408208672) | 2018-07-26 | e-nikolov (`NONE`) | Identical | Third-party library in a dynamically loaded plugin | Go panic (A5.11) | Inferred: process ended, after start-up if the plugins were loaded later; the reporter states neither | bradfitz: plugins cannot hold separate copies of packages that keep global state |
| [#24137, comment](https://github.com/golang/go/issues/24137#issuecomment-434160480) | 2018-10-30 | gotoxu (`NONE`) | Identical | Third-party library in a Hyperledger Fabric plugin | Go panic | Inferred: process ended; when the plugin was loaded not stated | No change beyond the message |

Source: https://github.com/golang/go/issues/24137#issuecomment-408208672 (quoted as A5.11)

> The panic also happens for similar reasons when an application dynamically loads 2 different plugins if both have vendored /x/net/trace, since they will both try to register the same route.

**Start-up vs later.** Effective Go (A5.4), published by the Go project, treats a failure at initialisation differently from one later, as OpenTelemetry's error-handling principles do (B1.5): "real library functions should avoid panic", with initialisation as "one possible counterexample". The reason it gives turns on whether "the problem can be masked or worked around", and initialisation is where it places a library that "truly cannot set itself up". It concerns such a library, not a conflicting definition. neild's "generally at program start time" (A5.6) assumes start-up. The `Must` forms say where the panic is meant to be used, not what should happen elsewhere.

**Unverified.** The roles of bradfitz (in 2018), bcmills and matttproud beyond their GitHub association.

### A6. grpc-go (v1.85.0)

Tag `v1.85.0` (released 2026-10-27). Read 2026-12-02.

**What it does.**

- `RegisterService` after `Serve`, and a duplicate service name, both call `logger.Fatalf`, which logs and calls `os.Exit(1)` (traced through `grpclog/component.go` and `grpclog/grpclog.go`). `RegisterService` has no error result.

  Source: https://github.com/grpc/grpc-go/blob/v1.85.0/server.go (quoted as A6.1)

  > 	if s.serve {
  > 		logger.Fatalf("grpc: Server.RegisterService after Server.Serve for %q", sd.ServiceName)
  > 	}
  > 	if _, ok := s.services[sd.ServiceName]; ok {
  > 		logger.Fatalf("grpc: Server.RegisterService found duplicate service registration for %q", sd.ServiceName)
  > 	}

  Source: https://github.com/grpc/grpc-go/blob/v1.85.0/grpclog/grpclog.go (quoted as A6.2)

  > // Fatalf logs to the FATAL log. Arguments are handled in the manner of fmt.Printf.
  > // It calls os.Exit() with exit code 1.

- **Form of loud:** the process exits; nothing can catch it.

**Stated why.** Pull request #828 (petermattis, `CONTRIBUTOR`, merged 2017) added the check after `Serve`, beside the existing duplicate check. menghanl (`CONTRIBUTOR`; listed under "Emeritus Maintainers" in `MAINTAINERS.md` at `v1.85.0`):

Source: https://github.com/grpc/grpc-go/pull/828#issuecomment-239002139 (quoted as A6.3)

> By design, `s.m` should be read only after `server.start`, so this lock is not necessary here.

Source: https://github.com/grpc/grpc-go/pull/1370#issuecomment-315148518 (quoted as A6.4)

> Also, registering new services to a server after `serve()` is called is not a valid use case.
> It fatals after #828.

Source: https://github.com/grpc/grpc-go/pull/1370#issuecomment-315416357 (quoted as A6.5)

> The purpose of not support registering after `serve()` is to avoid the overhead of mutex when reading from the service handler map. We didn't see the need to register new service handlers after the server has been started.

**Inferred.**

- The stated why (A6.5) is for refusing a late registration, so the handler map can be read without a lock; it is not a reason for choosing `Fatalf` over an error. A late registration that went through unchecked had already ended a process through a concurrent map read and write (#1370, below), so the refusal replaced one process-ending failure with another, earlier and clearer one.
- `Fatalf` may follow from `RegisterService` having no error result; no author says so.

**No stated rationale found.** For `Fatalf` rather than an error or a panic. Read pull request #828 (body, comments, files), pull request #1370, issues #7527 and #8156, `server.go`, `MAINTAINERS.md`. Searches: `repo:grpc/grpc-go "RegisterService after"` (1: #828), `repo:grpc/grpc-go register service after serve`, `repo:grpc/grpc-go RegisterService Fatalf`, `repo:grpc/grpc-go "duplicate service registration"`, `repo:grpc/grpc-go Fatalf "return an error" logger.Fatal`.

**Constraints.** Services are fixed before `Serve`, and the handler map is read without a lock on every stream (A6.3, A6.5). Registration is normally generated code called during set-up.

**Costs and dissent.** moypray (`NONE`), for containerd, asked for a lock instead of a prohibition:

Source: https://github.com/grpc/grpc-go/pull/1370#issuecomment-315242544 (quoted as A6.6)

> Yeap, this is not a standard initialization process, but it should not be panic.

**User reports.**

| Link | Date | Reporter | Identical or differing | Who registered | Form of loud | Harm | Outcome |
| --- | --- | --- | --- | --- | --- | --- | --- |
| [#1370](https://github.com/grpc/grpc-go/pull/1370) | 2017-07-13 | moypray (`NONE`) | Neither: a new service registered after `Serve` | Application (containerd), after `Serve` on its health server and before it had registered its real service (A6.7) | Go runtime fatal error, concurrent map read and write, on a grpc-go without #828 | Process ended, after `Serve`, while containerd was still loading its data (A6.7) | Pull request closed; containerd to stop registering late |
| [#7527](https://github.com/grpc/grpc-go/issues/7527) | 2024-08-18 | afifurrohman-id (`NONE`) | Differing implementations of one service name | Application, before `Serve` | `logger.Fatalf` | Process ended, at start-up | Register once |

Source: https://github.com/grpc/grpc-go/pull/1370#issuecomment-315242544 (quoted as A6.7)

> In containerd project, We start health check grpc server first (to make sure the health check should be first served), And then load data from disk, after all the data done, we register the grpc real service of containerd.

**Start-up vs later.** The rule is itself a line at `Serve`, with the stated reason A6.5. The one late registration reported came after `Serve` on a health server, while the application was still initialising by its own account (A6.6, A6.7). No stated reason was found for making a late registration end the process rather than fail recoverably.

**Unverified.** That `Fatalf` exits under every logger configuration; it was traced only through the default.

### A7. Django (6.1.3)

Tag `6.1.3`. Read 2026-12-02.

**What it does.**

- Defining a model class registers it in the application registry, from the model metaclass, whenever the class statement runs. A second model with the same application label and model name raises `RuntimeError`, unless its class name and module equal the first, which warns with `RuntimeWarning` and replaces the first. "Identical" there means the same class name and module, not an identical definition: a reloaded module whose model changed takes the warning path (Inferred from the code).

  Source: https://github.com/django/django/blob/6.1.3/django/apps/registry.py (quoted as A7.1, A7.2)

  > "Model '%s.%s' was already registered. Reloading models is not "
  >                     "advised as it can lead to inconsistencies, most notably with "
  >                     "related models."

  > raise RuntimeError(
  >                     "Conflicting '%s' models in application '%s': %s and %s."

- **Form of loud:** a catchable `RuntimeError`, raised out of the import of the models module; by default nobody catches it.

**Stated why.** The history: silent before 1.7, then an error, then a warning for reloads. Aymeric Augustin's commit `aff5779` (2013) replaced the silent path with the error, marked in the code as a defensive check:

Source: https://github.com/django/django/commit/aff57793b46e108c6e48d5ce3b889bf90b513df9 (quoted as A7.3)

> +        # Defensive check for extra safety.
> +        if model_name in app_models:
> +            raise RuntimeError(

In Trac ticket #23621, a reload in IPython reported as a regression. Speakers' roles are from Django 1.7's `committers.txt` ("Core developers") as the survey read it; Trac records no association.

Aymeric Augustin, comment 9:

Source: https://code.djangoproject.com/ticket/23621 (quoted as A7.4, A7.5, A7.6, A7.7)

> Going from "fails silently with subtle and inconsistent effects" to "fails loudly with an exception" doesn't count as a regression in my book :-)

Florian Apolloner, comment 2:

> I think it's dangerous to even try supporting module reloads. While this change might work for this special issue, it can't be proven that it will work in every case, leading to hard to debug issues if this ever fails.

Carl Meyer, comment 5:

> I don't like vague FUDy arguments against fixing a regression. Reloading a models module worked in previous versions of Django (to the same extent that it ever works in Python), and I think if we are going to explicitly disallow it starting with Django 1.7 we should at the very least be able to give sound and specific reasons.

Aymeric Augustin, comment 14:

> Considering what Carl just said, I think we should raise a RuntimeWarning (which I believe is loud by default) instead of an exception in the reloading case.

The commit that did it, by Loic Bistuer (role Unverified):

Source: https://github.com/django/django/commit/8c4ca16c65174db63471f12b005f5423b61de073 (quoted as A7.8)

> Previously a RuntimeError was raised every time two models clashed
> in the app registry. This prevented reloading a module in a REPL;
> while it's not recommended to do so, we decided not to forbid this
> use-case by turning the error into a warning.

**Inferred.** The line Django drew is apparent identity (the same class name and module, taken as a reload), not time: `register_model` at `6.1.3` compares those two and reads no start-up or readiness state. A reload comes after the module's first import, not necessarily after the application has finished starting, and any second class statement with the same name in the same module takes the same path, a changed definition included. The case Django softened is a reload in a REPL (A7.8), whenever it happens; a model whose class name or module differs from the registered one's still raises, whenever it happens.

**No stated rationale found.** For a distinction between start-up and later. Read `django/apps/registry.py` and `docs/ref/applications.txt` at `6.1.3`, Trac #22280, #23598 and #23621, commits `aff5779` and `8c4ca16`; a Trac query for "Conflicting" in descriptions; GitHub searches `repo:django/django "already registered" model reload` (0), `repo:django/django reloading models` (15).

**Constraints.** Models register when their modules are imported during `django.setup()`. The registry is process-global, keyed by application label and model name, and models refer to one another.

**Costs and dissent.** Within the project, as quoted: Carl Meyer against the reasons given for forbidding reloads (A7.6); Florian Apolloner against supporting reloads at all (A7.5). The reversal, error to warning for a reload, is A7.8. Chose otherwise: SQLAlchemy offers flags that say what a repeat should do (A8).

**User reports.**

| Link | Date | Reporter | Identical or differing | Who registered | Form of loud | Harm | Outcome |
| --- | --- | --- | --- | --- | --- | --- | --- |
| [Trac #23621](https://code.djangoproject.com/ticket/23621) | 2014-10-08 | Sergey Pashinin (Trac) | Identical by path: a module reload in IPython | Application models | `RuntimeError`, caught and printed by autoreload | Other: module reload failed | A `RuntimeWarning` when name and module match (A7.8) |
| [Trac #22280](https://code.djangoproject.com/ticket/22280) | 2014-03-16 | Daniel Hahler (Trac) | One model reached through two import paths | Application, under the test runner | `RuntimeError` | Other: a test module failed to import | needsinfo, then worksforme |

**Start-up vs later.** None found as a stated reason. The behaviour separates an apparent reload by class name and module, not by time.

**Unverified.** Loic Bistuer's role in 2014.

### A8. SQLAlchemy (rel_2_1_9)

Tag `rel_2_1_9` (released 2026-11-16). Read 2026-12-02.

**What it does.**

- `Table(name, metadata, ...)` for a name already in the `MetaData` returns the existing table if no columns or other positional schema items are given. With such items and neither flag it raises `InvalidRequestError`, even if they match the first definition: the code checks whether positional items were given, not whether they are equal (A8.3). Keyword arguments are not part of that check. A repeat that differs only in them, such as another `comment`, returns the existing table and does not apply them. The parameter documentation says an error is raised for "flags that modify the table's state" as well (A8.4), but the code does not raise for them. All of this was read from the code at `rel_2_1_9`, not run. `keep_existing=True` returns the existing table and ignores the arguments; `extend_existing=True` applies them to it.

  Source: https://github.com/sqlalchemy/sqlalchemy/blob/rel_2_1_9/lib/sqlalchemy/sql/schema.py (quoted as A8.1, A8.3, A8.4)

  > f"Table '{key}' is already defined for this MetaData "
  >                     "instance.  Specify 'extend_existing=True' "

  > if not keep_existing and not extend_existing and bool(other_args):

  > specifies additional columns or other constructs
  >             or flags that modify the table's state, an
  >             error is raised.

- A declarative class with the same name and module as one already registered triggers a warning that it "will be replaced in the string-lookup table" (A8.5). The code keeps both classes. It adds a weak reference to the new class beside the old one (A8.6). A string lookup that finds more than one class raises `InvalidRequestError`, and a module-qualified path does too (A8.7). The earlier class drops out once it is garbage-collected. The registry's test of the warning checks only the warning, not a later lookup. This was read from the code and tests at `rel_2_1_9`, not run.

  Source: https://github.com/sqlalchemy/sqlalchemy/blob/rel_2_1_9/lib/sqlalchemy/orm/clsregistry.py (quoted as A8.5, A8.6, A8.7)

  > "This declarative base already contains a class with the "
  >                 "same class name and module name as %s.%s, and will "
  >                 "be replaced in the string-lookup table."

  > self.contents.add(weakref.ref(item, self._remove_item))

  > 'Multiple classes found for path "%s" '
  >                 "in the registry of this declarative "
  >                 "base. Please use a fully module-qualified path."

- **Form of loud:** for a table, a catchable exception at the call. For a class, a warning at the class statement and, while both classes are alive, a catchable exception at a later string lookup (Inferred from the code).

**Stated why.** The documented purpose of `keep_existing`, at `rel_2_1_9`:

Source: https://github.com/sqlalchemy/sqlalchemy/blob/rel_2_1_9/lib/sqlalchemy/sql/schema.py (quoted as A8.2)

> This is to allow a function that wishes
>             to define a new :class:`_schema.Table` on first call, but on
>             subsequent calls will return the same :class:`_schema.Table`,
>             without any of the declarations (particularly constraints)
>             being applied a second time.

**Inferred.** The flags give the caller the choice an identical repeat needs (return the existing table, or extend it). Without one, a repeat with columns or other positional items is refused, and a repeat with keyword arguments only returns the existing table unchanged.

**No stated rationale found.** For raising `InvalidRequestError` without a flag. Read `sql/schema.py`, `orm/clsregistry.py`, the 0.7 changelog and migration notes at `rel_2_1_9`; issues #2109 and #8531. Searches: `repo:sqlalchemy/sqlalchemy "is already defined for this MetaData instance"` (5), `repo:sqlalchemy/sqlalchemy keep_existing extend_existing` (6), `repo:sqlalchemy/sqlalchemy InvalidRequestError "already defined" reload` (0), and code searches for the warning's text.

**Constraints.** `MetaData` is an in-process collection, usually built at import; tables are also declared in functions that may run repeatedly, which is `keep_existing`'s stated use.

**Costs and dissent.** None found in the issues read.

**User reports.** One read, issue #8531 (2022): an `InvalidRequestError` during an Alembic migration from application mixins; closed with no comments.

**Start-up vs later.** None found.

### A9. OpenTelemetry Java `GlobalOpenTelemetry` (v1.68.0)

Tag `v1.68.0` (released 2026-11-06). Read 2026-12-02. Not a definition of a metric, but the one global in this sample that may be set only once, and only before anything reads it; it is here for its refusal of a `set` that comes too late in that order.

**What it does.**

- `set` throws `IllegalStateException` if a global is already set, including the no-op that an earlier `get()` installs. The exception carries the first caller's stack as its cause. Since 1.57.0, `getOrNoop()` and `isSet()` exist, and `getOrNoop()` does not install the no-op.

  Source: https://github.com/open-telemetry/opentelemetry-java/blob/v1.68.0/api/all/src/main/java/io/opentelemetry/api/GlobalOpenTelemetry.java (quoted as A9.1, A9.2)

  > "GlobalOpenTelemetry.set has already been called. GlobalOpenTelemetry.set must be "
  >                 + "called only once before any calls to GlobalOpenTelemetry.get.

  > This should be called once as
  >    * early as possible in your application initialization logic, often in a {@code static} block in
  >    * your main class. It should only be called once - an attempt to call it a second time will
  >    * result in an error.

- **Form of loud:** a catchable unchecked exception.

**Stated why.** bogdandrutu (`MEMBER`; role Unverified), pull request #2380 (2020, closed unmerged; #2548 followed):

Source: https://github.com/open-telemetry/opentelemetry-java/pull/2380#issuecomment-749276694 (quoted as A9.3)

> I think we should figure out a way to structure the code so that this not happen and we have a strong guarantee that the global is not changed after it was initialized (SPI/Default/User set)

anuraaga (`CONTRIBUTOR`), pull request #2548 (merged 2021), which made a second `set` throw:

Source: https://github.com/open-telemetry/opentelemetry-java/pull/2548#issuecomment-763238743 (quoted as A9.4)

> If registering the SDK late becomes impossible, I definitely want to warn the user.

**Inferred.** The stated why is a guarantee that the global never changes once read, so that no component keeps a stale default (A9.3); the exception enforces it.

**No stated rationale found.** For an unchecked exception rather than a log. Read pull requests #2380, #2396, #2548 and #7819, and issue #4110.

**Constraints.** A process-wide singleton read by instrumentation that may run before the application sets it.

**Costs and dissent.** jkwatson (`CONTRIBUTOR`), issue #4110:

Source: https://github.com/open-telemetry/opentelemetry-java/issues/4110#issuecomment-1020287705 (quoted as A9.5)

> There isn't a way to know. And, in fact, we strongly recommend that you don't utilize the `GlobalOpenTelemetry` class at all unless you have a very strong reason for it.

A partial reversal: `isSet()` and `getOrNoop()` were added in 1.57.0 (pull request #7819).

**User reports.** A search for the exception's message across GitHub returns 347 results; three were read. In trinodb/trino#18348 (2023) a library's `get()` installed the no-op before the application's `set`, and the application's initialisation failed on some environments; in quarkusio/quarkus#49524 (2025) bean creation failed at start-up; in quarkusio/quarkus#58059 (2026) a database driver and the framework both initialised the global. All three are at start-up or initialisation, and in each a third-party library or framework set or read the global first.

**Start-up vs later.** None found as a stated reason. The rule is an order of calls, not a time: `set` throws if a `set`, or a `get()` that installed the no-op, came first, whenever that was, and a first `set` succeeds whenever it comes (Inferred from the code at `v1.68.0`). The documentation asks for the call "as early as possible in your application initialization logic" (A9.2); the stated reason is that the global must not change once initialised (A9.3).

## B. Comparables that went quiet, or stayed quiet

### B1. The OpenTelemetry specification (v1.63.0)

Tag `v1.63.0` (released 2026-11-23); the Java SDK at `v1.68.0`. Read 2026-12-02.

**What it does.**

- A duplicate instrument registration (the same name on one Meter, with different identifying fields) returns a working instrument, and a warning is recommended:

  Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/metrics/sdk.md (quoted as B1.1, B1.2, B1.3)

  > Whenever this occurs, users still need to be able to make measurements with the
  > duplicate instrument. This means that the Meter MUST return a functional
  > instrument that can be expected to export data even if this will cause

  > Additionally, users need to be informed about this error. Therefore, when a
  > duplicate instrument registration occurs, and it is not corrected with a View,
  > a warning SHOULD be emitted.

- An identical repeat is not a conflict; its data is aggregated with the first:

  > the SDK MUST aggregate data from [identical Instruments](api.md#instrument)
  > together in its export pipeline.

- An invalid instrument name gets an error message, and whether a usable instrument comes back is left open:

  Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/metrics/sdk.md (quoted as B1.39)

  > If the instrument name does not conform to this syntax, the Meter SHOULD emit
  > an error notifying the user about the invalid name. It is left unspecified if a
  > valid instrument is also returned.

- The project-wide error-handling principles:

  Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/error-handling.md (quoted as B1.4, B1.5)

  > OpenTelemetry implementations MUST NOT throw unhandled exceptions at runtime.

  > 2. The API or SDK MAY _fail fast_ and cause the application to fail on initialization, e.g. because of a bad user config or environment, but MUST NOT cause the application to fail later at runtime, e.g. due to dynamic config settings received from the Collector.

- The first principle covers incorrect use of the API, invalid arguments included:

  Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/error-handling.md (quoted as B1.40)

  > 1. API methods MUST NOT throw unhandled exceptions when used incorrectly by end users.
  >    The API and SDK SHOULD provide safe defaults for missing or invalid arguments.

- Before 2022 the API specification required an error, as quoted in the opening post of issue #2226 by legendecas (`MEMBER`):

  Source: https://github.com/open-telemetry/opentelemetry-specification/issues/2226 (quoted as B1.6)

  > Meter implementations MUST return an error when multiple Instruments are registered under the same Meter instance using the same name.

  Pull request #2317 by jmacd (`MEMBER`), merged 2022-02-17, replaced it:

  Source: https://github.com/open-telemetry/opentelemetry-specification/pull/2317 (quoted as B1.7)

  > Permits duplicate instrument registration as a first-class feature

- **Form of loud, then and now.** Today none: a warning. Before #2317 the form of "return an error" was left to each language; the Java SDK 0.5.0 threw an unchecked `IllegalArgumentException` from the instrument builder (issue #2561, below).

**Stated why.** Roles: jack-berg is listed as a maintainer of `opentelemetry-java` in its README at `v1.68.0` (today; his role in 2022 was not checked). The specification's CODEOWNERS names only teams, so the others carry their GitHub association only.

*Why the 2022 reversal (issue #2226, pull request #2317).*

- jack-berg (`MEMBER`), on usability and initialisation order:

  Source: https://github.com/open-telemetry/opentelemetry-specification/issues/2226#issuecomment-1023846383 (quoted as B1.8)

  > It's common to ask for the same meter multiple times, and for the same instrument from that meter multiple times. Requiring that the API return an error in this situation reduces API usability, forcing users to think carefully about instrument initialization ordering details and requiring clunky code for correctness.

- anuraaga (`CONTRIBUTOR`), on instrumentation that registers without coordinating, and on code the application does not own:

  Source: https://github.com/open-telemetry/opentelemetry-specification/issues/2226#issuecomment-1023854851 (quoted as B1.9, B1.10)

  > But it's mostly impossible to ensure that the same convention has an instrument instantiated only once, unless the instrumentation itself keeps some state to make sure to return the same instrument - this just pushes the spec non-compliance from the SDK into instrumentation.

  > Anecdotally, I've worked with an internal metrics framework that did prevent duplicate registration and had a flag to suppress the exception - almost every app enabled the flag.

  Source: https://github.com/open-telemetry/opentelemetry-specification/issues/2226#issuecomment-1025412191 (quoted as B1.11, B1.12)

  > If one `queue.size` uses one or the other within the same app, when it compiles but fails to start I think users will be quite confused.

  > if it's an internal library consumed by the app, the app will generally have no good solution to this error.

- jack-berg (`MEMBER`), on the run-time case; this is the comment research 15 quotes as otel-25:

  Source: https://github.com/open-telemetry/opentelemetry-specification/issues/2226#issuecomment-1025974112 (quoted as B1.13)

  > If a violation occurs we shouldn't we should return a no-op instrument and log it. Truly erroring when these situations occur would be an especially bad experience for apps which create new instruments throughout the app's lifecycle. E.g. the app is running fine for days but at some point the conditions are met for the creation of a new instrument and the app crashes - yikes.

  The remedy he proposed there, a no-op instrument and a log, is not what #2317 adopted: a functional instrument and a warning.

- jsuereth (`CONTRIBUTOR`), on the person who meets the conflict:

  Source: https://github.com/open-telemetry/opentelemetry-specification/issues/2226#issuecomment-1028226694 (quoted as B1.14)

  > By DEFAULT the API should *not fail* in this scenario.  The end user may belong to neither of the teams in conflict and jus wants to get their job done.

- jmacd (`MEMBER`, author of #2317), on why a warning rather than silence:

  Source: https://github.com/open-telemetry/opentelemetry-specification/issues/2226#issuecomment-1027490180 (quoted as B1.15)

  > There's no need to return a "registration error" from the API, as a result. Does this still deserve a warning? Yes, because it will generate errors for certain metric-type-aware vendors.

- Oberon00 (`MEMBER`), in 2020, tying a throw on a duplicate name to the error-handling principles (issue #498):

  Source: https://github.com/open-telemetry/opentelemetry-specification/issues/498#issuecomment-594066317 (quoted as B1.16)

  > Regarding the question from the title: I'm pretty sure we don't want to throw exceptions, as that would violate the error handling guidelines: https://github.com/open-telemetry/opentelemetry-specification/blob/master/specification/error-handling.md#basic-error-handling-principles

- Pull request #2270 by jmacd (`MEMBER`), opened 2022-01-18 to fix #2226, proposed an error for a differing registration, at construction:

  Source: https://github.com/open-telemetry/opentelemetry-specification/blob/e70203c2d4e275337b8b54b1d6aa4bbdd6f2241f/specification/metrics/api.md (quoted as B1.41)

  > If the registration is semantically not identical, the
  >   implementation MUST return a registration error to the user when the
  >   instrument is constructed.

  On that line, pichlermarc (`MEMBER`; listed today as a maintainer of OpenTelemetry JavaScript, B2) asked whether that error was allowed by the principle that forbids failing the application later at run time (B1.5, in its wording then):

  Source: https://github.com/open-telemetry/opentelemetry-specification/pull/2270#discussion_r793431797 (quoted as B1.42)

  > I am wondering if instrument registration is considered part of the initialization.

  reyang (`MEMBER`) answered:

  Source: https://github.com/open-telemetry/opentelemetry-specification/pull/2270#discussion_r794977525 (quoted as B1.43)

  > Instrument registration is not part of initialization because libraries can get loaded after the initialization is done, and the library being loaded could register more instruments.

  The answer gives one reason, libraries loaded after initialisation; it says nothing of an instrument the application's own code creates late. jmacd closed #2270 without merging it on 2022-02-02, pointing to the #2226 comment quoted as B1.33, and wrote in the same review thread that the change had moved to #2317 ([r799820805](https://github.com/open-telemetry/opentelemetry-specification/pull/2270#discussion_r799820805)). #2317's body says it supersedes #2270; nothing in #2317 mentions initialisation or cites this exchange. Asked by ocelotl (`CONTRIBUTOR`) whether "return an error" was language-specific, jmacd answered for #2317:

  Source: https://github.com/open-telemetry/opentelemetry-specification/pull/2270#discussion_r799818803 (quoted as B1.44)

  > There's still an error, it's just a question of where it gets surfaced.

*Who added the fail-fast sentence, and why (pull request #153, 2019).* `specification/error-handling.md` was created by the squash of pull request #153 by SergeyKanzhelev (`MEMBER`), which answered issue #141 ("Should span creation operations raise exceptions?"). The sentence is not in the proposal's first commit (`1b6737a`); it first appears in commit `58179c6`, "Reword principles", by Chris Kleinknecht (`c24t`, `MEMBER`), inside #153. The word "later" came from a suggestion by arminru (`MEMBER`). This was established by fetching the file at each commit.

- The original text forbade even a configuration failure from ending the process:

  Source: https://github.com/open-telemetry/opentelemetry-specification/blob/1b6737a9343ef7e184254b6597a9a2f580e34ce3/specification/error-handling.md (quoted as B1.17)

  > 2. SDK must not throw unhandled exceptions for configuration errors. Wrong
  >    configuration file, environment variables or config settings received from
  >    Agent MUST NOT bring the entire process down.

- c24t says the new line answered a review comment by iredelmeier:

  Source: https://github.com/open-telemetry/opentelemetry-specification/pull/153#discussion_r315924031 (quoted as B1.18)

  > New line, added for @iredelmeier's comment at https://github.com/open-telemetry/opentelemetry-specification/pull/153/commits/1b6737a9343ef7e184254b6597a9a2f580e34ce3#r296935968.

  That comment, by iredelmeier (`MEMBER`):

  Source: https://github.com/open-telemetry/opentelemetry-specification/pull/153#discussion_r296935968 (quoted as B1.19)

  > I agree re: failing fast at initialization/construction time, but not in ways that might crash the program (or thread or ____) at runtime.

- Earlier in the same review thread, with two comments between it and B1.19, bogdandrutu (`MEMBER`) argued for failing at initialisation rather than running without monitoring:

  Source: https://github.com/open-telemetry/opentelemetry-specification/pull/153#discussion_r296405627 (quoted as B1.50)

  > Sure, but running a "blind" process with no monitor at all because we cannot export data to the metrics backend, is that better? I feel that fail fast approach should be used here and crashing during the initialization is very good in this case.

  It is a reason to fail at initialisation, not one that separates initialisation from later. That iredelmeier's "I agree re: failing fast" answers it is Inferred: the API attaches every reply in the thread to its first comment, not to the one before it. c24t, the line's author, later answered arminru that a backend that cannot be reached should not fail the application (B1.22).

- The motivation, as carlosalberto (`CONTRIBUTOR`) stated it when arminru objected:

  Source: https://github.com/open-telemetry/opentelemetry-specification/pull/153#discussion_r316182810 (quoted as B1.20, B1.21)

  > @arminru I think the motivation is that, if something fails at start time, you can easily/quickly check what's going on, opposed to suddenly get errors once the application has been running for a while.

  > That being said, we can also probably get more relaxed there, and *only* fail for fatal cases (again, only at the start).

- c24t (`MEMBER`), on what may fail fast:

  Source: https://github.com/open-telemetry/opentelemetry-specification/pull/153#discussion_r316355871 (quoted as B1.22)

  > I think yes if we've got a malformed config, no if the backend can't be reached -- and hopefully we're not making any network requests at startup.

- arminru (`MEMBER`), whose suggestion added "later":

  Source: https://github.com/open-telemetry/opentelemetry-specification/pull/153#discussion_r332491957 (quoted as B1.23)

  > Initialization is also done at run time. It was meant to prohibit crashing _after_ initialization, right?

- SergeyKanzhelev (`MEMBER`), on what a throw costs a request, and on the nature of the library:

  Source: https://github.com/open-telemetry/opentelemetry-specification/pull/153#discussion_r296403329 (quoted as B1.24)

  > If you are smart and haven't read the doc - API will crash and potentially bring this request processing with you.

  Source: https://github.com/open-telemetry/opentelemetry-specification/pull/153#issuecomment-537258255 (quoted as B1.25)

  > Even though it may be hard to control, this is what we believe must simplify operation with the OpenTelemetry given it's nature of a monitoring, not a business critical tool in most cases.

- reyang (`MEMBER`), on an error that appears only later:

  Source: https://github.com/open-telemetry/opentelemetry-specification/pull/153#discussion_r296405420 (quoted as B1.26)

  > We don't want the users to see the application running fine for exporter A, and start to see unhandled exceptions when they switch to exporter B.

- jmacd (`MEMBER`), in a review comment on the draft's section on self-diagnostics (commit `d30f90a`), against an error returned as well as one thrown:

  Source: https://github.com/open-telemetry/opentelemetry-specification/pull/153#discussion_r297810229 (quoted as B1.45, B1.46, B1.47)

  > I believe that user-facing instrumentation APIs should never return errors (or throw them).

  > One reason that users should never receive these, is that the'll be tempted to turn around and call the instrumentation library with the error.

  > The SDK will, however, encounter errors, and it a user has a right to know, but _not with in-line code_. In the opentracing Go library we addressed this by letting the application register a callback for receiving self diagnostics, including errors, that would allow the application to handle self diagnostics in a separate module.

- arminru (`MEMBER`) replied with the practice of the Dynatrace agent SDK, a product outside OpenTelemetry; it is a third party's practice, not OpenTelemetry's stated why:

  Source: https://github.com/open-telemetry/opentelemetry-specification/pull/153#discussion_r298538017 (quoted as B1.48)

  > The SDK API never throws, since we do not want to change the application's behavior and risk crashing it if they don't catch everything properly, just because monitoring wouldn't work.

- As #153 merged it (commit `57978d5`), `error-handling.md` has:

  Source: https://github.com/open-telemetry/opentelemetry-specification/blob/57978d540e5a657b007b3d612cfa35949ae120ba/specification/error-handling.md (quoted as B1.49)

  > SDKs MAY expose callbacks to allow end users to handle self-diagnostics separately from application code.

  The sentence is unchanged at `v1.63.0`. Whether jmacd's comment led to it was not traced. `error-handling.md` at `v1.63.0` forbids unhandled exceptions and allows failing fast on initialisation (B1.4, B1.5); no sentence in it forbids an API from returning an error (searched for `return`).

*Does any OpenTelemetry text tie the fail-fast principle to instrument creation?* In the specification at `v1.63.0`, no sentence was found. The metrics SDK specification cites the initialisation allowance only for View and provider configuration, for example:

Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/metrics/sdk.md (quoted as B1.27)

> can select more than one instrument (i.e. wildcards) the SDK MAY fail fast in
>   accordance with initialization [error handling
>   principles](../error-handling.md#basic-error-handling-principles).

Outside the specification's text, two ties were found: Oberon00's comment of 2020 (B1.16), and, in pull request #2270, which was closed without being merged, pichlermarc's question whether instrument registration is part of initialisation and reyang's answer that it is not (B1.42, B1.43). Issue #2226 and pull request #2317 (body, conversation, 149 review comments, reviews) never cite `error-handling.md` for this; the one match in #2226 is a quoted link to its self-diagnostics section. Where looked: `error-handling.md`, `metrics/api.md`, `metrics/sdk.md`, `metrics/data-model.md`, `metrics/supplementary-guidelines.md` and `library-guidelines.md` at `v1.63.0`, searched for `error-handling`, `fail fast`, `initialization`, `runtime` and `run time`; #2226, #2317 and #153 in full; #2270 in full (body, 3 conversation comments, 34 reviews, 36 review comments), read during the second review.

*Whether an incident lies behind "running fine for days" (B1.13).* The comment is framed as an example ("E.g."), names no user, application or incident, and links nothing. No earlier comment in #2226 describes such a crash. Searches (issue search API, 2026-12-02):

1. `repo:open-telemetry/opentelemetry-specification "fail fast" instrument` (10 results)
2. `repo:open-telemetry/opentelemetry-specification "error-handling" duplicate instrument` (9)
3. `repo:open-telemetry/opentelemetry-java duplicate instrument exception created:2021-01-01..2022-06-30` (2: #3977, #3808)
4. `repo:open-telemetry/opentelemetry-java "already registered" created:2021-01-01..2022-06-30` (3)
5. `repo:open-telemetry/opentelemetry-java instrument crash created:2021-01-01..2022-06-30` (4)
6. `org:open-telemetry "running fine for days"` (2: #2226 itself, and an unrelated collector-contrib issue)
7. `repo:open-telemetry/opentelemetry-java IllegalArgumentException instrument name created:2021-01-01..2022-06-30` (1: #2561)
8. `repo:open-telemetry/opentelemetry-java "duplicate" metric created:2021-06-01..2022-03-31` (26)
9. `repo:open-telemetry/opentelemetry-java-instrumentation duplicate instrument created:2021-06-01..2022-03-31` (11)

No report was found of an application ending because an instrument was created late. The nearest is Java issue #2561 (January 2021): an `IllegalArgumentException` from the instrument builder inside a request path, reported as intermittent, which the application's own handler logged; it went away on upgrading the SDK from 0.5.0 to 0.10.0. It is not linked from #2226, and nothing ties B1.13 to it.

**Inferred.**

- jack-berg's "crash" (B1.13) is the consequence of an unhandled error in a language where the error is a thrown exception, such as Java; the specification only said "return an error". Nothing in the thread says which languages' users would see a crash.
- The principle's line between initialisation and "later at runtime" (B1.5) is stated for "The API or SDK" as a whole; its examples are a bad configuration or environment and dynamic configuration from the Collector. It took the place of the draft's principle on configuration errors (B1.17), and the comment it was added for (B1.18, B1.19) was made in the review thread on the draft's principle about incorrect use of the API, where SergeyKanzhelev's comment on API arguments (B1.24) also sits. The metrics SDK specification at `v1.63.0` cites the principle's allowance to fail fast at initialisation only for configuration: an unsupported `view_matching_mode` (B1.38), a View `name` whose selector can match more than one instrument, and an attribute key both included and excluded. It cites the error-handling document once more, for numerical limits in values received from instruments. Its section on duplicate instrument registration cites neither, and `metrics/api.md` cites neither. No instrument-specific derivation of the duplicate-instrument rule from the principle was found. The principle is stated for the API and SDK as a whole, so the missing citation does not exclude instruments from it. The 2022 reversal applied the same line to instruments only through the participants' arguments, never through the specification's text.

  Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/metrics/sdk.md (quoted as B1.38)

  > If an unsupported value is provided, the SDK MUST either fail fast during
  > initialization in accordance with the [error handling
  > principles](../error-handling.md#basic-error-handling-principles), or emit a
  > warning, ignore the value, and use `independent`.

- jmacd's "call the instrumentation library with the error" (B1.46) is read here as a user recording the error as telemetry through the same library. The comment does not say what harm would follow, and cites no incident.

**No stated rationale found.**

- For the line between initialisation and later, from the author of the line: c24t's comments in pull request #153 say what may fail fast (B1.22), not why the line falls there. Where looked: #153's body, conversation, reviews and review comments in full.
- For leaving it unspecified whether a valid instrument is returned on an invalid name (B1.39): not looked for beyond `metrics/sdk.md` at `v1.63.0`.

**Constraints.**

- OpenTelemetry may be loaded without the developer's involvement:

  Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/error-handling.md (quoted as B1.28, B1.29, B1.30)

  > OpenTelemetry may be enabled via platform extensibility mechanisms, or dynamically loaded at runtime.
  > This makes the use of the library non-obvious for end users, and may even be outside of the application developer's control.

  > We assume that users would prefer to lose telemetry data rather than have the library significantly change the behavior of the instrumented application.

- Instruments are created by shared instrumentation libraries following shared conventions (B1.9), so who registered is often not the application. Libraries loaded after initialisation can register more instruments (B1.43).
- An opt-in stricter mode is provided for:

  > Application developers may want to run with strict error handling in a staging environment to catch invalid uses of the API, or malformed config.

**Costs and dissent.**

- arminru (`MEMBER`) objected to failing even at start-up:

  Source: https://github.com/open-telemetry/opentelemetry-specification/pull/153#discussion_r316135942 (quoted as B1.31)

  > Do we really want to crash the application on startup if there's an issue with the configuration or if the monitoring backend can't be reached?

- jmacd's position in 2019, that user-facing APIs return no errors at all (B1.45), was not adopted whole: the merged principles allow failing fast on initialisation (B1.5), and jmacd's own #2270 proposed in 2022 that a differing registration return an error (B1.41).
- jsuereth (`CONTRIBUTOR`) approved #2317 while predicting harm from letting conflicts through:

  Source: https://github.com/open-telemetry/opentelemetry-specification/pull/2317#discussion_r800953808 (quoted as B1.32)

  > Specifically, I expect in all instances where we let this conflict through, backend errors will replace SDK errors and possibly be harder to diagnose.

- jmacd proposed a strict mode in which the conflict is a run-time error; it is not in the `v1.63.0` SDK text (no match for "strict" in `metrics/sdk.md` and `metrics/api.md`):

  Source: https://github.com/open-telemetry/opentelemetry-specification/issues/2226#issuecomment-1028243274 (quoted as B1.33)

  > _duplicate instrument registration with different instrument kind (including synchronous vs. asynchronous) MUST be permitted, except in strict mode where duplicate-conflicting registration is considered a runtime error_.

- Chose otherwise, as jmacd described the Prometheus Go client:

  Source: https://github.com/open-telemetry/opentelemetry-specification/issues/2226#issuecomment-1028149506 (quoted as B1.34)

  > First, a Prometheus library (Golang) returns error if you try to register the same instrument name, regardless of identical instrument kind or not. If you're using `MustRegister()` you'll panic, if you're not you get an error and the instrument appears to become a no-op.

**User reports.**

| Link | Date | Reporter | Identical or differing | Who registered | Form of loud | Harm | Outcome |
| --- | --- | --- | --- | --- | --- | --- | --- |
| [opentelemetry-java#2561](https://github.com/open-telemetry/opentelemetry-java/issues/2561) | 2021-01-20 | jasonou55 (`NONE`) | Unverified: the message says "different descriptor"; the stack shows the counter built on every transaction | Application | Unchecked `IllegalArgumentException` from the instrument builder, logged at ERROR by the application's own class (B1.37); whether it was caught there or rethrown is not shown | Other: an exception in a request path; whether the request failed not stated | Gone after an SDK upgrade; closed |
| [#498](https://github.com/open-telemetry/opentelemetry-specification/issues/498) | 2020-03-02 | toumorokoshi (`MEMBER`), reporting an internal incident | Differing kinds | Application (internal) | None: no check | Other: wrong data, from silence (B1.36) | Closed |

Source: https://github.com/open-telemetry/opentelemetry-java/issues/2561 (quoted as B1.35)

> Most of the time there is no problem, but a few times you will get this error: java.lang.IllegalArgumentException: Instrument with same name and different descriptor already created.

Source: https://github.com/open-telemetry/opentelemetry-specification/issues/498 (quoted as B1.36)

> We ran into an issue internally where someone used the same key for two different instruments, causing the final value to be incorrect.

Source: https://github.com/open-telemetry/opentelemetry-java/issues/2561#issuecomment-767935791 (quoted as B1.37)

> ERROR [OpenTelemetryTransactionService] An error occurred with exporting data to Open Telemetry

**Start-up vs later.** Yes, at the project level, for the API and SDK, with configuration and the environment as its examples. The principle draws the line (B1.5). In #153 its participants said where the line falls (B1.19, B1.23). bogdandrutu (`MEMBER`) gave a reason to fail at initialisation, in a case the line's author later excluded, and said nothing of later (B1.50, B1.22). In OpenTelemetry's history, the only reason found that separates a failure at start from one later is carlosalberto's (`CONTRIBUTOR`) reading of the motivation: a failure at start can be checked "easily/quickly", as opposed to errors "once the application has been running for a while" (B1.20). It is not a reason the line's author gave (B1.18, B1.22). For instruments, a reason against a failure late in the program's life was given only in discussion, citing no principle (B1.13). The principles were cited as a whole against throwing on a duplicate name, without their line between initialisation and later (B1.16). In pull request #2270, which was closed without being merged, reyang answered that instrument registration is not part of initialisation, because libraries loaded after it can register more instruments (B1.43). None of these is in the specification. jmacd's reason against returning an error from a user-facing API (B1.45, B1.46) draws no line in time. Dissent: anuraaga argued that even a failure at start-up would confuse users when the conflict is in a library the application does not own (B1.11, B1.12).

**Unverified.** Whether the descriptor in Java #2561 really differed, and whether the request failed; jack-berg's role in 2022; which commit changed "run time" to "runtime" in `error-handling.md`; how the Go, Python and .NET SDKs handle a conflicting registration at their latest tags (not read; JavaScript is B2).

### B2. OpenTelemetry JavaScript (`sdk-metrics` 3.1.1)

Release `v3.1.1` (2026-11-09) of `open-telemetry/opentelemetry-js`. Read 2026-12-02.

**What it does.** Read from source, not run:

- Two descriptors are compatible if name (case-insensitive), unit, instrument type and value type are equal. A compatible repeat returns the existing storage, so an identical redefinition shares one stream; if only the description differs, a warning is logged and the longer description wins.
- An incompatible (differing) one is logged as a warning, and a new storage is registered beside the old one. Both are exported; nothing is thrown, and the instrument is usable.

  Source: https://github.com/open-telemetry/opentelemetry-js/blob/v3.1.1/packages/sdk-metrics/src/state/MetricStorageRegistry.ts (quoted as B2.1)

  > // The implementation SHOULD warn about duplicate instrument registration
  >     // conflicts after applying View configuration.

- The warning goes through `api.diag`; with no diagnostic logger set, it goes nowhere:

  Source: https://github.com/open-telemetry/opentelemetry-js/blob/v3.1.1/api/src/api/diag.ts (quoted as B2.2)

  > // shortcut if logger not set
  >       if (!logger) return;

- **Form of loud:** none by default.

**Stated why.** Roles: the README at `v3.1.1` lists legendecas, dyladan and pichlermarc as maintainers. In pull request #2734 (2022), which built today's `sdk-metrics`, legendecas (`MEMBER`) proposed throwing on an incompatible descriptor:

Source: https://github.com/open-telemetry/opentelemetry-js/pull/2734#discussion_r791386868 (quoted as B2.3)

> With the change of https://github.com/open-telemetry/opentelemetry-specification/pull/2270, I think we should throw here if the descriptor is not compatible.

Pull request #2270, which legendecas cites, proposed an error at construction for a differing registration (B1.41); legendecas's comment quotes that text after the sentence above. jmacd closed #2270 without merging it on 2022-02-02 (B1).

dyladan (`MEMBER`), in reply:

Source: https://github.com/open-telemetry/opentelemetry-js/pull/2734#discussion_r793084638 (quoted as B2.4)

> @legendecas are you sure we want to throw here? If we do, would it throw during configuration time or when the user calls `createCounter` or whatever method? If the second one, the spec generally tries to discourage throwing when API methods are called in order to avoid crashing a user program.

pichlermarc (`MEMBER`), in the same thread, naming the specification dyladan meant:

Source: https://github.com/open-telemetry/opentelemetry-js/pull/2734#discussion_r793433606 (quoted as B2.6)

> I think it is this spec [here](https://github.com/open-telemetry/opentelemetry-specification/blob/main/specification/error-handling.md#basic-error-handling-principles).

pichlermarc (`MEMBER`), later, resolving it:

Source: https://github.com/open-telemetry/opentelemetry-js/pull/2734#discussion_r808234535 (quoted as B2.5)

> In https://github.com/open-telemetry/opentelemetry-specification/pull/2317 multiple instrument registrations are allowed even if incompatible. I updated the PR to reflect this, so I'm resolving this conversation for now. :)

pichlermarc had asked on #2270, on 2022-01-27, whether instrument registration is part of initialisation, and reyang answered that it is not (B1.42, B1.43).

**Inferred.** In JavaScript an uncaught exception from `createCounter` reaches the host's code; that is the "crashing a user program" dyladan names (B2.4). Not tested.

**No stated rationale found.** No JavaScript report of a crash from a duplicate instrument was found. Searches: `repo:open-telemetry/opentelemetry-js duplicate instrument registration` (16; read #2734, #3467, #3472), `repo:open-telemetry/opentelemetry-js "already been registered"` (1, not read), `repo:open-telemetry/opentelemetry-js duplicate metric throw` (30; read #474).

**Constraints.** The specification discourages throwing from API calls (B2.4), and pichlermarc named its error-handling principles as the source (B2.6). Those principles give as a constraint that OpenTelemetry may be loaded outside the developer's control (B1.28). B2.4 itself names no library.

**Costs and dissent.** legendecas argued for throwing (B2.3). Silent by default: the warning reaches no one unless a diagnostic logger is set (B2.2). In issue #3467 (2022), mothershipper (`CONTRIBUTOR`) reported duplicated metadata in Prometheus output from instrumentation that created its instruments twice (identical); whether scrapes failed is not stated.

**Start-up vs later.** dyladan (B2.4) contrasts SDK configuration with a call to the API, not an early call with a late one: a `createCounter` made at start-up is still "the second one".

**Unverified.** How #3472 was fixed.

### B3. Micrometer (v1.18.0)

Tag `v1.18.0` (released 2026-11-19); the 1.18 migration guide pinned to wiki revision `8f46ab2`. Read 2026-12-02.

**What it does.**

- Meters are created on demand, at any point, often inside the method that records:

  Source: https://github.com/micrometer-metrics/micrometer/blob/v1.18.0/docs/modules/ROOT/pages/concepts/registry.adoc (quoted as B3.1)

  > When tags need to be determined from local context, you have no choice but to construct or look up the Meter inside your method body.

- Registering is get-or-create: an equal id returns the existing meter. The core registry throws an unchecked `IllegalArgumentException`, in the caller's thread, when an existing id is asked for as another meter type:

  Source: https://github.com/micrometer-metrics/micrometer/blob/v1.18.0/micrometer-core/src/main/java/io/micrometer/core/instrument/MeterRegistry.java (quoted as B3.2)

  > format("There is already a registered meter of a different type (%s vs. %s) with the same name: %s",

- The Prometheus registry inherits that check. It extends the core registry, and the id the check compares is the name and the tags, not the type. A meter asked for under the same name and tags as another type therefore throws there too, by default. The registry's own test asserts it; the same clash under a different tag value raises no exception (read from source and its tests, not run):

  Source: https://github.com/micrometer-metrics/micrometer/blob/v1.18.0/implementations/micrometer-registry-prometheus/src/main/java/io/micrometer/prometheusmetrics/PrometheusMeterRegistry.java (quoted as B3.21)

  > public class PrometheusMeterRegistry extends MeterRegistry {

  Source: https://github.com/micrometer-metrics/micrometer/blob/v1.18.0/micrometer-core/src/main/java/io/micrometer/core/instrument/Meter.java (quoted as B3.22)

  > return name.equals(meterId.name) && tags.equals(meterId.tags);

  Source: https://github.com/micrometer-metrics/micrometer/blob/v1.18.0/implementations/micrometer-registry-prometheus/src/test/java/io/micrometer/prometheusmetrics/PrometheusMeterRegistryTest.java (quoted as B3.23, B3.24)

  > registry.gauge("cache.removals", new AtomicInteger(19));
  >         assertThatThrownBy(() -> registry.counter("cache.removals").increment())
  >             .isInstanceOf(IllegalArgumentException.class)

  > void registerAndScrapeGaugeAndCounterWithSameNameSameTagKeyDifferentTagValueNoException() {

- The Prometheus registry does not throw on its own registration failures. It logs through a warn-then-debug logger and notifies listeners; throwing is opt-in:

  Source: https://github.com/micrometer-metrics/micrometer/blob/v1.18.0/implementations/micrometer-registry-prometheus/src/main/java/io/micrometer/prometheusmetrics/PrometheusMeterRegistry.java (quoted as B3.3)

  > public PrometheusMeterRegistry throwExceptionOnRegistrationFailure() {
  >         config().onMeterRegistrationFailed((id, reason) -> {
  >             throw new IllegalArgumentException(reason);
  >         });

- In 1.18 two conflicts that used to fail every later scrape are refused at registration:

  Source: https://github.com/micrometer-metrics/micrometer/wiki/1.18-Migration-Guide/8f46ab2ad0e7040ce0ba82d43fa89fe8751a9fae (quoted as B3.4, B3.5)

  > Previously, if different meters mapped to the same Prometheus metric family name (for example, registering a `Timer("test")` which generates `test_seconds_max` along with a separate `Gauge("test_seconds_max")`), both meters were accepted at registration time, but subsequent calls to `scrape()` would fail with a `DuplicateLabelsException`.

  > By default, the duplicate meter registration fails gracefully: a warning is logged and the duplicate meter is discarded. Subsequent scrapes succeed and export only the originally registered meter's metrics.

- **History.** Before 1.6 the Prometheus registry threw. 1.6 (#2068) made its own registration failures silent, with a listener and no log; the core registry's type check, which it inherits, still throws (B3.21 to B3.23). Pull request #5228 (1.14) added the warn-then-debug log. A 2025 change (#6470) refused a type-conflicting meter at registration rather than failing the scrape, and 1.18 extended that.
- **Form of loud:** a type clash under the same name and tags, a catchable unchecked exception, in every registry, the Prometheus one included (B3.23); the Prometheus registry's own registration failures, none by default.

**Stated why.** Roles: `shakuzen` (Tommy Ludwig) and `jonatan-ivanov` are `MEMBER`; `jkschneider` is `CONTRIBUTOR` as fetched. The `@author` tags of `MeterRegistry.java` at `v1.18.0` include all three. No maintainers file exists at the tag.

- *Why stop throwing (1.6).* jkschneider (`CONTRIBUTOR`), #2068:

  Source: https://github.com/micrometer-metrics/micrometer/issues/2068 (quoted as B3.6, B3.7, B3.8)

  > This is mainly driven by the significant burden Prometheus' requirement places on everyone for the same metric name to have the same set of tags.

  > Previously, `PrometheusMeterRegistry` threw an `IllegalArgumentException`. Now, we'll _not_ throw an exception but instead silently continue, but inform any callbacks registered that this `Meter.Id` could not be registered.

  > In this way, the user can do whatever they'd like with these problems, including logging or propagating a hard failure if they choose.

  checketts (`CONTRIBUTOR`), in the same thread, on who registers the conflicting meters:

  Source: https://github.com/micrometer-metrics/micrometer/issues/2068#issuecomment-625604449 (quoted as B3.9)

  > The tag mismatch sometimes happens due to two different libraries creating the same meter name and not matching on tags; netty and httpclient I believe hit this at one time.

- *Why not even log by default, and the compromise.* shakuzen (`MEMBER`), #5228:

  Source: https://github.com/micrometer-metrics/micrometer/pull/5228#issuecomment-2212811290 (quoted as B3.10)

  > I understand the usefulness of being able to identify these issues with a log message, but it's important to balance this with the principle that observability impact to your application should be minimal - I think this includes avoiding logging too much. It's better to lose some observability info than cause issues for the application. Logging this is far more reasonable if we're only talking about meter registration failures caused by instrumentation issues in code that users control in their application code, but it's a problem when we're talking about instrumentation issues in code that users don't control (third-party libraries).

- *Why refuse at registration rather than fail the scrape.* shakuzen (`MEMBER`), #6434:

  Source: https://github.com/micrometer-metrics/micrometer/issues/6434#issuecomment-3007532125 (quoted as B3.11)

  > We can avoid the scrape failure by failing to register the second meter with the same name but a different type. See #6470 which does that. Of course that means that the second meter won't be registered, which isn't ideal, but it's better than failing the whole scrape with all other registered metrics.

- *Why the first registration wins, and why one warning per process.* jonatan-ivanov (`MEMBER`), #8141 (2026):

  Source: https://github.com/micrometer-metrics/micrometer/issues/8141#issuecomment-6676892353 (quoted as B3.12, B3.13)

  > Micrometer cannot predict the future and have zero control over the order Meters are registered. If a meter registration comes in, the type will be decided, if two hours later 200 other registrations come in that all demand a different type, Micrometer cannot really fix that but the instrumentation should (Micrometer tells you about the issue in the warning log).

  > This is by design, Micrometer is used by apps with high throughput. You can set the logger level to DEBUG without JVM restart and get all of these events if you want to.

- *Configuration after registration warns.* shakuzen (`MEMBER`), #4920, on meter filters configured after meters are registered (not a definition conflict, but the nearest stated reason about the order of set-up):

  Source: https://github.com/micrometer-metrics/micrometer/issues/4920 (quoted as B3.14)

  > It may also be the case that something out of a user's direct control is causing this situation to happen - a framework or library the user is using may be configuring MeterFilters or registering Meters at timing not controlled by the user.

**Inferred.** Micrometer separates registration time from scrape time, not start-up from later: registration is expected at any time (B3.1; "two hours later", B3.12). The stated reasons for quiet are instrumentation in third-party code the user does not control (B3.9, B3.10, B3.14), that observability should not harm the application (B3.10), and that the order of registrations is not Micrometer's to control (B3.12).

**No stated rationale found.** For keeping the core registry's exception on a type clash under the same name and tags, which the Prometheus registry inherits (B3.23), while the Prometheus registry's own registration failures went quiet. Searches: `repo:micrometer-metrics/micrometer "already a registered meter of a different type"` (0), `repo:micrometer-metrics/micrometer "meter of a different type"` (1, unrelated), `repo:micrometer-metrics/micrometer IllegalArgumentException different type same name` (21; read #813, #877, #2399); #2068, #5228, #6434, #8141 and #2399 read in full.

**Constraints.** A library inside the application's JVM; meters are registered lazily by application code, frameworks and third-party binders, against a shared registry. For Prometheus, a pull: a conflict left to scrape time fails the whole scrape (B3.11).

**Costs and dissent.**

- izeye (`CONTRIBUTOR`), #5228:

  Source: https://github.com/micrometer-metrics/micrometer/pull/5228 (quoted as B3.15)

  > A meter registration failure seems to be an important event for users, but it's not easy for the users to be aware of the failure unless they register a callback for it.

- shakuzen (`MEMBER`), #2399: quiet did not remove the limitation.

  Source: https://github.com/micrometer-metrics/micrometer/issues/2399#issuecomment-786595079 (quoted as B3.16)

  > Not throwing the exception by default was only getting rid of the error; not changing the limitation.

- The reporter of #8141 (`NONE`) listed three changes, any of which would be an improvement on a failed scrape: grouping families by name and shape so that the mismatch surfaces "as a named, skipped family", keeping the generic type on the map, or failing fast at registration and naming the meter (B3.17). The point they gave was diagnosis (B3.31). They did not say what form a failure at registration should take. On 1.18.0-RC1 they called the refusal at registration with a warning the larger half of a fix (B3.32):

  Source: https://github.com/micrometer-metrics/micrometer/issues/8141 (quoted as B3.17, B3.31)

  > * Fail fast at registration, naming the meter whose shape disagrees with its family, instead of at
  >   scrape time naming only two snapshot classes.

  > The practical point is diagnosis. Today the exception names the cast, never the metric.

  Source: https://github.com/micrometer-metrics/micrometer/issues/8141#issuecomment-6598914172 (quoted as B3.32)

  > **The scrape failure is gone.** No `ClassCastException`, no HTTP 500, both exposition formats render.
  > The conflicting meter is refused at registration and the warning names the meter id and both types.
  > That is the larger half of this issue solved, thank you.

- Chose otherwise: OpenTelemetry passes both definitions through (B1); Micrometer's own core registry still throws on a type clash under the same name and tags, in the Prometheus registry too (B3.23).

**User reports.**

| Link | Date | Reporter | Identical or differing | Who registered | Form of loud | Harm | Outcome |
| --- | --- | --- | --- | --- | --- | --- | --- |
| [#813](https://github.com/micrometer-metrics/micrometer/issues/813) | 2018-08-29 | devatherock (`NONE`) | Differing tag keys | Library instrumentation (`TimedAspect` and a legacy Spring binder), at the first run of a scheduled method | `IllegalArgumentException`, caught by Spring's scheduled-task error handler | Other: a scheduled task errored, after start-up | Later quiet by default (#2068) |
| [#1253](https://github.com/micrometer-metrics/micrometer/issues/1253) | 2019-03-01 | stevebakh (`NONE`) | Differing tag keys | Framework (`TimedAspect`), at call time | Swallowed by `TimedAspect`, not logged | Other: a meter silently missing (B3.18) | Listener added in 1.6 |
| [#2399](https://github.com/micrometer-metrics/micrometer/issues/2399) | 2021-01-11 | carbotaniuman (`NONE`) | One tag key, differing values, per the reporter's code (B3.25); shakuzen could not reproduce it | Application, in its constructor (B3.25) | `IllegalArgumentException` from the Prometheus client | Not stated | No exception since 1.6.4; the metric absent (B3.16) |
| [#2399, comment](https://github.com/micrometer-metrics/micrometer/issues/2399#issuecomment-763794850) | 2021-01-20 | tkesling (`NONE`) | Differing tag keys | A reproducer's `main` | Uncaught `IllegalArgumentException` (B3.26) | The reproducer's main thread ended; no application's harm stated | As above |
| [#2399, comment](https://github.com/micrometer-metrics/micrometer/issues/2399#issuecomment-776019080) | 2021-02-09 | phxql (`NONE`) | The same keys with differing values, per the commenter (B3.27), who then suspected `MeterFilter`s had altered them (B3.28) | Application, "under load" | Not shown | Not stated | As above |
| [#2399, comment](https://github.com/micrometer-metrics/micrometer/issues/2399#issuecomment-777138509) | 2021-02-11 | eddified (`NONE`) | Not stated; tag values vary from call to call | Application, registering before every record, seen only in production (B3.29, B3.30) | `IllegalArgumentException`, wrapped in another exception ("Caused by") | Not stated | As above |
| [#2754](https://github.com/micrometer-metrics/micrometer/issues/2754) | 2021-08-17 | gviczai (`NONE`) | Differing: a gauge and a function counter | Third-party: two cache binders (Spring Boot's and Micrometer's) | `IllegalArgumentException` at start-up | Process ended, at start-up (B3.19) | Users disabled the auto-configuration; a flag added later |
| [#6434](https://github.com/micrometer-metrics/micrometer/issues/6434) | 2025-06-20 | PaddyDrury (`NONE`) | Differing: a counter and a gauge | Third-party: the same two cache binders | `ClassCastException` at scrape | Scrape/export failed | Refused at registration instead (#6470) |
| [#8141](https://github.com/micrometer-metrics/micrometer/issues/8141) | 2026-11-02 | KaminskiDaniel0 (`NONE`) | Differing histogram configuration | Framework instrumentation for the family: Spring's `http.server.requests` timers (B3.33, B3.34). Who created the one conflicting meter was not found (B3.35, B3.36). In the reproducer, test code | `ClassCastException` at scrape, HTTP 500 (B3.20) | Scrape/export failed, all families | 1.18 refuses at registration with one warning; closed 2026-11-16 as not planned, the case not reproduced |

Source: https://github.com/micrometer-metrics/micrometer/issues/1253 (quoted as B3.18)

> I had to run the code in debug mode with a break point to discover why my metric was disappearing from the prometheus output.

Source: https://github.com/micrometer-metrics/micrometer/issues/2754#issuecomment-2126645391 (quoted as B3.19)

> "message": "Application run failed","exception":"org.springframework.beans.factory.BeanCreationException: Error creating bean with name

Source: https://github.com/micrometer-metrics/micrometer/issues/8141 (quoted as B3.20)

> The scrape endpoint answers HTTP 500 and returns **no families at all**, not even the healthy ones. The
> process keeps serving traffic and reports itself healthy, so nothing alerts.

Source: https://github.com/micrometer-metrics/micrometer/issues/2399 (quoted as B3.25)

> Running micrometer 1.6.2. I just initialized a bunch of counters with different labels.
>
> In constructor of application,

Source: https://github.com/micrometer-metrics/micrometer/issues/2399#issuecomment-763794850 (quoted as B3.26)

> Exception in thread "main" java.lang.IllegalArgumentException: Collector already registered that provides name: metertest_service_request_seconds_count

Source: https://github.com/micrometer-metrics/micrometer/issues/2399#issuecomment-776019080 (quoted as B3.27)

> I have an application which registers a timer with the same tags (keys are the same, values differ), which is triggering this bug under load.

Source: https://github.com/micrometer-metrics/micrometer/issues/2399#issuecomment-776042990 (quoted as B3.28)

> Ah, it could be that the application has some `MeterFilter`s and that they alter the tag structure somehow.

Source: https://github.com/micrometer-metrics/micrometer/issues/2399#issuecomment-777138509 (quoted as B3.29, B3.30)

> we are always calling `register` (to create a `DistributionSummary` object), just before we call `record()`.

> The interesting thing about this is that I can't reproduce locally in a simple test, even when varying the tags. It only occurs in a more interesting environment (such as production).

Source: https://github.com/micrometer-metrics/micrometer/issues/8141#issuecomment-6598914172 (quoted as B3.33)

> `http.server.requests` is the name Spring gives every request; we do not choose it.

Source: https://github.com/micrometer-metrics/micrometer/issues/8141#issuecomment-6676892353 (quoted as B3.34)

> Meters (`http.server.requests` `Timer`s) are created through the Observation API (`DefaultMeterObservationHandler`)

Source: https://github.com/micrometer-metrics/micrometer/issues/8141#issuecomment-6598914172 (quoted as B3.35)

> A heap dump named that one meter; nothing named its
> creator.

Source: https://github.com/micrometer-metrics/micrometer/issues/8141#issuecomment-6874698041 (quoted as B3.36)

> That is not proof of a single producer, but I found no second registration site.

**Start-up vs later.** None found. The stated reasons separate code the user controls from third-party code (B3.10), production from a local or test environment (the same comment), and registration from scrape (B3.11), but not start-up from later. Where looked: #813, #1253, #2068, #2399, #2754, #4920, #5150, #5228, #6434, #6470, #8141, the 1.18 migration guide, `registry.adoc`, `meters.adoc`, and the registry sources at `v1.18.0`.

**Unverified.** Whether the exception in #2399 ended the reporter's application or a commenter's, and when the reporter's constructor ran; the roles of `jkschneider`, `shakuzen` and `jonatan-ivanov` beyond association and `@author` tags; that #2068's change shipped, which is Inferred from `throwExceptionOnRegistrationFailure` existing at `v1.18.0`.

### B4. .NET `System.Diagnostics.Metrics` (dotnet/runtime v10.0.15)

Tag `v10.0.15`. Read 2026-12-02.

**What it does.**

- Instruments may be created at any time. A repeat with identical arguments returns the cached instrument; a differing one is added beside it, with no error and no log (non-observable instruments):

  Source: https://github.com/dotnet/runtime/blob/v10.0.15/src/libraries/System.Diagnostics.DiagnosticSource/src/System/Diagnostics/Metrics/Meter.cs (quoted as B4.1, B4.2)

  > if (instrument.GetType() == instrumentType && instrument.Unit == unit &&
  >                     instrument.Description == description && DiagnosticsHelper.CompareTags(instrument.Tags as List<KeyValuePair<string, object?>>, tags))

  > instrumentList.Add(newInstrument);

- The checks found at creation, in `Meter.cs`, `Instrument.cs`, `Instrument.common.cs`, `ObservableInstrument.cs` and the instrument classes at `v10.0.15`, are two. A null meter, name or callback throws `ArgumentNullException`. A measurement type other than seven numeric types throws `InvalidOperationException`. The type parameter is constrained only by `struct`, so an unsupported type such as `bool` compiles and fails at run time (read from source, not run). Neither check compares an instrument with another of the same name:

  Source: https://github.com/dotnet/runtime/blob/v10.0.15/src/libraries/System.Diagnostics.DiagnosticSource/src/System/Diagnostics/Metrics/Instrument.common.cs (quoted as B4.6)

  > ValidateTypeParameter<T>();

  Source: https://github.com/dotnet/runtime/blob/v10.0.15/src/libraries/System.Diagnostics.DiagnosticSource/src/System/Diagnostics/Metrics/Instrument.cs (quoted as B4.7)

  > throw new InvalidOperationException(SR.Format(SR.UnsupportedType, type));
- **Form of loud:** none for a differing instrument of the same name. An unsupported measurement type throws `InvalidOperationException` at creation, whatever the name.

**Stated why.** Caching identical instruments was proposed in issue #77514; the proposal's body, as edited by tarekgh:

Source: https://github.com/dotnet/runtime/issues/77514 (quoted as B4.3)

> The Meter will now cache non-Observable instruments internally to prevent re-creation when attempting to recreate the same instrument with identical parameters such as name, unit, tags, and generic type.

It answered reports of repeated identical creation leaking memory. noahfalk (`MEMBER`):

Source: https://github.com/dotnet/runtime/issues/93241#issuecomment-1762240445 (quoted as B4.4)

> Starting in .NET 8 the Meter caches counters by name so that if you call CreateCounter multiple times with the same name you will get back the same object rather than a new object each time.

**Inferred.** Because a differing instrument is simply another object, there is nothing to refuse; any conflict is left to whatever listener or exporter reads the instruments.

**No stated rationale found.** For keeping differing instruments of one name side by side, or for raising no error. Looked in `Meter.cs` and `Instrument.cs` at `v10.0.15`; the .NET instrumentation documentation; the accepted design `accepted/2021/System.Diagnostics/Metrics-Design.md` at `dotnet/designs` `dcdd911`; API issue #44445 and pull request #52685, searched for "same name", "duplicate", "unique", "conflict" and "already exist"; issue #77514 with its 53 comments; and three issue searches in `dotnet/runtime` for "same name" and "duplicate instrument", whose titles were scanned.

**Constraints.** Instruments are created by libraries and the runtime as well as applications; the documentation advises each library to create its own Meter.

**Costs and dissent.** Before the cache, repeated identical creation leaked. slang25 (`CONTRIBUTOR`), #93241:

Source: https://github.com/dotnet/runtime/issues/93241 (quoted as B4.5)

> We've recently ran into a memory leak in production, which ultimately was our fault but could have been saved with an analyzer, and would be an easy thing for other developers to fall into without it.

No dissent found on the absence of a conflict check.

**Start-up vs later.** None found, in the same places.

**Unverified.** What exporters built on `MeterListener`, such as OpenTelemetry .NET, do with two instruments of one name and different types.

### B5. The Rust `metrics` crate (metrics-v0.25.1) and its Prometheus exporter (v0.19.0)

Tags `metrics-v0.25.1` and `metrics-exporter-prometheus-v0.19.0`. Read 2026-12-02.

**What it does.**

- The `Recorder` trait has no error channel for a description or a registration; whether a repeated description has any effect is left to the recorder:

  Source: https://github.com/metrics-rs/metrics/blob/metrics-v0.25.1/metrics/src/recorder/mod.rs (quoted as B5.1, B5.2)

  > Callers may provide the unit or a description of the counter being registered. Whether or not a metric can be
  >     /// re-registered to provide a unit/description, if one was already passed or not, as well as how units/descriptions
  >     /// are used by the underlying recorder, is an implementation detail.

  > fn register_counter(&self, key: &Key, metadata: &Metadata<'_>) -> Counter;

- Metrics of one name but different kinds coexist. In the Prometheus exporter, once a description for a name has been published, later ones are dropped silently; before the first publication the last one wins (read from source and its tests, not run):

  Source: https://github.com/metrics-rs/metrics/blob/metrics-exporter-prometheus-v0.19.0/metrics-exporter-prometheus/src/recorder.rs (quoted as B5.3)

  > /// Sanitized-name collisions keep the last pending description and unit, then ignore updates.

- **Form of loud:** absent; the one fallible call found is installing the global recorder.

**Stated why.** tobz (`MEMBER`), issue #68:

Source: https://github.com/metrics-rs/metrics/issues/68#issuecomment-693658473 (quoted as B5.4)

> We added this in the refactor work, but as mentioned in the original description: it's entirely up to the recorder implementation to do something with it.

**Inferred.** With no `Result` in the trait, a recorder can only ignore, log or panic on a conflict; the exporter ignores.

**No stated rationale found.** For keeping the first published description, for allowing one name across kinds, or for the absence of an error channel. Looked in `lib.rs` and `recorder/mod.rs` at `metrics-v0.25.1`, `recorder.rs` and `formatting.rs` at the exporter's tag, the commit titles for `recorder.rs`, issues #68, #69, #541, #729 and pull request #723, and six searches in `metrics-rs/metrics` for describe, description and same-name conflicts.

**Constraints.** A facade: libraries emit through macros, and the executable chooses one recorder for the process.

**Costs and dissent.** No user report found of a conflicting description causing harm, or of a loud failure.

**Start-up vs later.** None found.

## What loud has cost after start-up

The reports above, sorted by when the refused or conflicting definition was made. "Loud" is the form at the time of the report.

| When | Report | Identical or differing | Who registered | Form | Harm |
| --- | --- | --- | --- | --- | --- |
| After `Serve`, during the application's own initialisation (A6.7) | grpc-go #1370 (A6) | Neither: a new service | Application | No refusal then: the Go runtime's fatal error on a concurrent map write | Process ended |
| After start-up | Micrometer #813 (B3) | Differing | Library instrumentation | Catchable exception, caught by the framework's task handler | Other: a scheduled task errored |
| After start-up | OpenTelemetry Java #2561 (B1) | Unverified | Application | Catchable exception, logged by the application | Other: an exception in a request path |
| After start-up | `client_python` #745 (A2) | Identical | Application | Catchable exception, caught by the reporter | None stated |
| After start-up, Inferred from the code shown: on the loop's second pass, 60 s after the server started, unless one response repeats a name (A2.9) | `client_python` #537 (A2) | Identical | Application | Catchable exception; the code shown has no handler | Not stated |
| After start-up | `client_python` #815 (A2) | Not stated | Application | Catchable exception | Other: metrics stopped being populated |
| After start-up, Inferred from warnings 30 s apart | `client_golang` #733 (A1) | Differing, per the reporter; the error is the one for an equal collector, and the same domains recur (A1) | Application | Returned error, logged | Other: metrics not registered |
| After start-up | Rust `prometheus` #495 (A4) | Identical | Application | Returned error, unwrapped | Not stated; Inferred panic in the request path |
| In the application's constructor, per the reporter | Micrometer #2399 (B3.25) | One tag key, differing values | Application | Catchable exception | Not stated |
| Under load, per a commenter | Micrometer #2399, phxql (B3.27) | The same keys, differing values, perhaps altered by `MeterFilter`s (B3.28) | Application | Not shown | Not stated |
| In production, before each record, per a commenter | Micrometer #2399, eddified (B3.29, B3.30) | Not stated | Application | Catchable exception, wrapped | Not stated |
| In a reproducer's `main` | Micrometer #2399, tkesling (B3.26) | Differing tag keys | A reproducer | Uncaught exception | The reproducer's main thread ended |
| When the plugins were loaded, not stated | Go #24137, plugin comments (A5) | Identical | Third-party library in a plugin | Go panic | Inferred: process ended |
| Not stated | greptimedb#2861 (A4) | Identical | Third-party library | Panic from an unwrapped error | Process ended (Inferred from "crash") |
| Not stated | `client_python` #450 (A2) | Identical: several applications in one process sharing one registry | Application | Catchable exception | None stated |
| At scrape | Micrometer #6434, #8141; `client_java` #1174, #1321, #1712; `client_golang` #1820 | Mostly differing; #1174 identical | Libraries and frameworks, mostly | Exception or error at scrape | Scrape/export failed |
| At start-up | Micrometer #2754; grpc-go #7527; `client_golang` #716; `client_java` #699; Go #24137 | Mixed | Mostly third-party | Exception, `Fatalf` or panic | Process ended, at start-up |
| Reload, re-import, test | `client_python` #993, #1042; `client_java` #279, #359; Django #23621; Rust `prometheus` #386 | Identical, or the same class and module | Mostly application | Exception or error | Other: a reload, a redeploy or a test failed |

Findings, without fit:

- No report was found of a catchable exception or a returned error, refused after start-up, that ended a host. The reports after start-up of a catchable refusal show a task or a request path meeting the exception, caught by a handler (Micrometer #813) or logged by the application's own class, caught or rethrown not shown (OpenTelemetry Java #2561), and metrics lost (`client_python` #815, `client_golang` #733). In `client_python` #537 the refusal comes after start-up, Inferred from the code shown: on the second pass of a loop with no handler, unless one response repeats a name (A2.9). The reporter states the error, not its effect.
- The reports of a process ending other than plainly at start-up are a Go runtime fatal error where no refusal existed, from a registration after `Serve` while containerd was still loading its data (grpc-go #1370, A6.7), and panics from an unwrapped error or a Go panic whose timing is not stated (greptimedb#2861; the Go plugin comments). In Micrometer #2399 an uncaught exception ended a reproducer's own `main` thread (B3.26); it is not a report of an application that had been running.
- jack-berg's "running fine for days" (B1.13) is an example, with no incident found behind it (B1).
- Of the 18 rows of the user-report tables in sections A and B that repeat an identical definition, 6 are reloads, redeploys and tests: `client_python` #993 and #1042, `client_java` #279 and #359, Rust `prometheus` #386, and Django #23621. The other 12 repeat it within one running program:
  - several applications or middlewares sharing one registry: `client_python` #450 and #1071;
  - a definition made again on each pass of a loop or on each request: `client_python` #537 and #745, Rust `prometheus` #495;
  - a component built more than once: `client_java` #1174, opendal#4854, greptimedb#2861;
  - the same counter registered twice in `main`: `client_golang` #716;
  - copies of one package each registering it: Go #24137 and its two plugin comments.

  A comment that reports its own case is counted as its own row.
- Of the 17 rows of those tables with a differing definition:
  - 8 name the application's own code as the registrant: `client_golang` #203, #669 and #733 (differing per the reporter); `client_python` #818; grpc-go #7527; OpenTelemetry specification #498; Micrometer #2399 and phxql's comment on it.
  - 8 name a library, a framework or a library adapter: `client_golang` #1820; `client_java` #1321 and #1712; Micrometer #813, #1253, #2754, #6434 and #8141. For #8141 that holds for the family; who created the one conflicting meter was not found (B3.35, B3.36).
  - 1 is a reproducer: tkesling's comment on Micrometer #2399.

  The five of them that failed a scrape all name a library, a framework or a library adapter, #8141 for its family: `client_golang` #1820, `client_java` #1321 and #1712, Micrometer #6434 and #8141.

## Comparables that chose otherwise

- **Quiet where others are loud.** OpenTelemetry since 2022 (B1), its JavaScript SDK (B2), Micrometer's Prometheus registry since 1.6, for its own registration failures (B3), .NET (B4) and Rust `metrics` (B5). Their stated whys: a conflict at run time must not crash the application (B1.13, B2.4); for failures in general, not in ways that crash the program at run time (B1.19), with a participant's reading that a failure at start is easier to check (B1.20); instrument registration is not part of initialisation, since libraries loaded after it can register more (B1.43); a user-facing API should return no error at all, since users would be "tempted to turn around and call the instrumentation library with the error" (B1.45, B1.46); libraries register without coordinating (B1.9, B3.9, B3.10); it is better to lose telemetry than change the application (B1.29, B3.10); the order of registrations is not the library's to control (B3.12).
- **Loud where others are quiet.** `client_golang` (A1), `client_python` (A2), `client_java` (A3), the Rust `prometheus` crate (A4) and the Go standard library (A5) refuse at any time. Their stated whys: a binary should never expose inconsistent metrics over its lifetime (A1.11, A3.5); a failure at registration is easier to fix than a failed scrape (A3.3, A3.8); picking a winner hides a fault in the program (A5.6); two places sharing one metric is ambiguous (A2.3).
- **A loud refusal softened for one case.** Django turned an error into a warning for a reload of the same class and module (A7.8); a model whose class name or module differs still raises.
- **Quiet moved to registration.** Micrometer 1.18 refuses a conflicting meter at registration, quietly, rather than fail the scrape (B3.4, B3.5, B3.11); the reporter of #8141 listed failing fast at registration, naming the meter, as one of three improvements, for the sake of diagnosis (B3.17, B3.31), and called the 1.18 refusal with a warning the larger half of a fix (B3.32).
- **An identical repeat.** Returned by Micrometer, .NET, OpenTelemetry and SQLAlchemy with `keep_existing`; refused by `client_python`, `client_java` and the Rust `prometheus` crate; refused with the existing collector attached by `client_golang` (A1.2).

## Leads that did not hold

- **Micrometer's Prometheus registry "logs instead" since 1.6.** In part. 1.6 (#2068) stopped throwing but did not log: "silently continue, but inform any callbacks" (B3.7). Logging by default came with pull request #5228, in 1.14.
- **Micrometer #6470 as a 1.18 change.** #6470 (2025) was tested on 1.15 and 1.16 snapshots; the 1.18 change is the broader validation at registration in the migration guide.
- **"Running fine for days" as an incident.** An example; no incident found (B1).
- **The Rust `metrics` exporter: the first description wins silently.** It holds after the first publication; before it, the last pending description wins (B5.3).
- **`client_golang` #715 as beorn7's reason about panicking.** In part: it is about moving the panicking path into `promauto`. The reasoning about panics is in the `promauto` package documentation (A1.8).
- **grpc-go #1370 as "a use case for registering late".** It holds, but the crash it reports came from a grpc-go without the check of #828, a Go runtime fatal error, not from `Fatalf`.
- **OpenTelemetry Java #2548 as the place of the reason.** Its body is empty; the stated why is in #2380 (A9.3) and #2548's comments.
- **Go's `Must` forms say "safe initialization of global variables".** Only `regexp.MustCompile` does; `text/template.Must` says "variable initializations" (A5.1, A5.2). Neither gives a reason that separates initialisation from later; Effective Go names initialisation as a possible counterexample to its reason against a panic (A5.4).
- **The Rust `prometheus` macros panic on a duplicate.** They return the registration's error; they panic only on an invalid definition. The crate's documented `lazy_static` pattern adds the unwrap that panics on a duplicate (A4.2).
- **Rust `prometheus` #386 as the meaning of `AlreadyReg`.** It is about tests and the default registry; what `AlreadyReg` covers was read from the source (A4).
- **Research 15's quotation from `client_golang` pull request #2006.** No longer in the pull request's body (A1, Unverified).

## Candidates not examined

- The OpenTelemetry Go, Python and .NET SDKs' handling of a conflicting instrument at their latest tags (B1, Unverified).
- grpc Python's late registration, which research 15 recorded as a warning; not fetched again here.
- Dropwizard Metrics `MetricRegistry.register`, Go's `expvar.Publish`, and Hibernate and Entity Framework model building: not pursued.

## This client's constraints

This section and the ones after it were written after the first adversarial review. They cite the sections above by quotation label rather than quote them again. Each constraint is taken from `docs/specs/transect-client.allium` at `8e0b4d1`, from `CONTEXT.md` or from `AGENTS.md`; where a step is the author's, it is labelled.

- **L1. Identical and differing.** An identical redeclaration is not refused: it gives back the table that already exists (`RedeclarationReturnsTheSameTable`). Only a declaration that omits the tenant scope, or repeats a namespace and name with any difference, is refused (the comment before `DeclareTable`). A reason or a user report about an identical repeat therefore bears on this client only where the repeat would differ here. One case does: a module reloaded after its definition was edited makes a differing declaration, which is refused here; that is the case Django softened (A7.8). Whether a reload here meets the same confluence, or creates a new one, the specification does not say.
- **L2. Who declares.** The specification names a developer, "at global scope" (the comment before `surface Declaring`, line 1129), declaring tables against a confluence (`DeveloperDeclaresTable`). It says nothing of third-party libraries declaring tables. Research 16 recorded this as its K7, "not established", and the specification at `8e0b4d1` still says nothing of them. A reason that rests on libraries the developer does not control meets this.
- **L3. What loud means here.** A refused declaration fails loudly and changes nothing: "an exception in Python, an error result in Rust, never a panic" (`LoudFailure`). What happens next is the host's to decide. This differs from the process-ending forms in the sample: grpc-go's `Fatalf` (A6), a Go panic (`MustRegister`, `promauto`, `ServeMux`, `flag`; A1, A5), and the panic of an unwrapped error in the Rust `prometheus` crate's documented pattern (A4.2). It has the form of `client_golang`'s `Register` (a returned error), and of `client_python`, `client_java`, Micrometer's core registry, Django and SQLAlchemy (a catchable exception). The two clients differ (Inferred, from the languages, not from a fetched source): an exception the Python host does not catch propagates up the stack of the code that declared, ending that thread or, where a framework catches it, failing that request; a Rust error result ends nothing by itself, and the caller must handle it or discard it. The specification does not say the error result is a `Result`. If it is, a caller that leaves it unused as an expression statement triggers the `unused_must_use` lint, since `Result` is marked `#[must_use]` (https://github.com/rust-lang/rust/blob/1.100.1/library/core/src/result.rs, and the Rust Reference's `src/attributes/diagnostics.md` at `c4b085f`, both read 2026-12-02). The repository's lint policy rejects the panic family outside tests (`AGENTS.md`, invariant 3).
- **L4. "Start-up" is not "a run in force".** The sources speak of start-up, initialisation, `Serve` or a first `get`. The specification speaks of a run, the duration of one establish (`EstablishProductionCore`), and lets a table be declared "with or without a run in force" (`DeclareTable`). Mapping one onto the other is the author's step. A declaration made while a run is in force may still be part of the host's own start-up, for instance in a module imported after establish, or it may come long after (Inferred). A reason about "later at runtime" therefore covers some declarations made while a run is in force and not others.
- **L5. Never harm the host.** `CONTEXT.md` records, among the maintainer's standing guidance, that the client never harms the host application. Opening a handle, closing one and writing never fail and never block (`NeverFailsNeverBlocks`). Declaring is not among them, and may fail loudly (`LoudFailure`). Whether a catchable refusal harms the host is part of the failure posture, which the maintainer delegated (`CONTEXT.md`, "Where a choice was delegated") and which this file does not decide.
- **L6. A push, and no scrape to fail.** On 2026-12-01 the maintainer decided a push (ticket 20, in `CONTEXT.md`). The hand-over carries each run's definitions with its rows (`surface HandOver`). The failure the Prometheus clients move to registration, a scrape that fails whole for one inconsistent family (A1.7, A3.3, A3.8, B3.11), has no counterpart in the specification. A push has a downstream failure of its own: in OpenTelemetry, letting a conflict through was expected to mean "backend errors will replace SDK errors and possibly be harder to diagnose" (B1.32), and errors "for certain metric-type-aware vendors" (B1.15). Here a refused declaration creates no table, so no counters are opened for it and its definition is not among those the hand-over exposes (`DeclareTable`, `OpenCountersForLateTable`, `surface HandOver`). What a quiet alternative would hand over is not defined (L7).
- **L7. No quiet alternative is defined.** The specification defines only the loud refusal. What a quiet refusal would do here (keep the first definition, keep both, return a table that refuses rows, count the refusal) is not defined, and this file does not define one. A comparable's reason that turns on what its quiet alternative did can be weighed here only against a quiet alternative nobody has proposed. The fit marks such a reason as one that cannot be weighed here, not as one that does not hold.
- **L8. One behaviour for Rust and Python** (`CONTEXT.md`, standing guidance), though L3's form of loud differs between them. This file takes a reason that holds for one client's form and not the other's as bearing on the one behaviour for both; that step is the author's. The fit says which client a reason holds for.

## Fit of each comparable

"Holds" lists the constraints behind the comparable's stated why that this client shares. "Does not hold" lists those it does not. "Use" says what the comparable may do for the specification, read strictly as the maintainer chose in ticket 15: **justifies** needs a reason its authors stated and an argument that the reason fits this client, with no Inferred step in that argument; everything else **informs**. The quiet comparables and the loud ones are held to the same standard. Where a row names one client's form of loud, the other client's form differs as L3 says, and L8 applies. A reason that weighs loud against a quiet alternative cannot be weighed here (L7), on either side. That covers a loud comparable's reason that its quiet path did harm, and a quiet comparable's reason that its quiet path costs only telemetry or has a safe default. The row says so, and does not count it as a constraint that fails to hold. A reason that turns on the form of loud alone is weighed against L3.

| Comparable | Its stated why, on a late conflict | Holds here | Does not hold here | Use |
| --- | --- | --- | --- | --- |
| A1 `client_golang` | Check at registration because it "will usually be" at start-up, against scrape time (A1.7), for a collector inconsistent with those already registered (A1.18); one binary never exposes inconsistent metrics over its lifetime (A1.11, A1.12); a panic is "problematic" because an incompatible metric added to an unrelated part of one codebase can make working code panic (A1.8); whoever "wants to play safe, won't use `MustRegister`" (A1.13), which section A1 reads as presenting the error-returning `Register` as the safe form (Inferred) | One definition per name within one confluence, refused if it differs (L1). An error result, not a panic, for Rust (L3). A1.8's hazard lies within one program's own code, so it does not need third-party libraries (L2); that a host's declarations are spread over its modules is Inferred from "at global scope" | A1.7's premise, that registration is usually at start-up, for a declaration made while a run is in force after the host's start-up (L4); its contrast is with a scrape, which has no counterpart here (L6). A1.11 is a reason to refuse a differing definition, not a reason for the refusal to be loud. A1.8 concerns a panic, which this client never uses (L3); a Python exception the host does not catch propagates through the declaring code (L3, Inferred), which A1.8 does not address | Informs. A1.7 is the reason the specification's guidance gives, and research 16 found it fits a declaration at start-up; it does not reach a declaration made after the host's start-up (L4) |
| A2 `client_python` | Two places sharing one metric is ambiguous (A2.3); names are unique within an OpenMetrics exposition (A2.4) | A catchable exception, as in Python here (L3) | A2.3 is given for an identical repeat, which is not refused here (L1). A2.4 is an exposition rule with no counterpart here (L6) | Informs |
| A3 `client_java` | Fail at registration because a failed scrape was hard to debug (A3.3, A3.8); a series should not appear and disappear (A3.5); "an obvious failure at startup" (A3.7) | A catchable exception (L3) | A3.3 and A3.8 rest on a pull scrape (L6). A3.7 assumes start-up (L4). The reloads and redeploys refused there repeat identical definitions (L1) | Informs |
| A4 Rust `prometheus` | None found from its authors. A contributor's objection to a panicking default, that "the choice to panic is explicit" (A4.4), was not adopted or rejected with a reason | A returned error, as in Rust here (L3) | The panics reported come from callers unwrapping the error (A4.2, A4.6), a form this client does not have (L3); the repeats reported are identical (L1) | Informs |
| A5 Go standard library | Libraries "should avoid panic", with initialisation as "one possible counterexample" (A5.4); picking a winner hides a fault that can cause "a significant outage or security vulnerability", in scenarios it says are not difficult to construct, none cited (A5.6); a returned error gives "effectively random behavior" or a panic anyway (A5.15), and a test might ignore it (A5.16); a clear panic is better than "silently installing an inaccessible flag" (A5.13) | A5.6 and A5.13 are reasons about any time, not only start-up. A5.6's fault, two definitions of one name, is a conflicting redeclaration here (L1); A5.13's, an invalid name, is an invalid declaration here. Neither reason turns on the panic: a refusal here is loud too (L3). For Rust, A5.15 and A5.16 weigh the form this client has, an error result the caller may discard (L3) | A5.4 concerns a panic and a library that "truly cannot set itself up", and this client never panics (L3). For Python, an exception is not discarded unless caught (L3, Inferred), and the behaviour is one for both (L8). A5.15 is given on the premise of "too many sources registering handlers", the proposal's case (A5.9; L2). It names two outcomes of a returned error, a winner picked by chance or a panic anyway. Here the host decides what follows (L3), and bsiegert named another outcome, handling it "in an orderly fashion" (A5.10). A5.16 speaks of a Go `error`, which a caller may ignore unmarked (Inferred); if Rust's error result is a `Result`, leaving it unused triggers a lint (L3). A5.6's harm is a server routing to the wrong handler. A5.6 and A5.13 weigh loud against a silent winner or a silent flag, and cannot be weighed here (L7). The dissent rests on large codebases whose registrants nobody controls (A5.9; L2), on a library others depend on registering a bad name (A5.14; L2), and on programs already written (A5.14, A5.17, A5.18), which a specification that no code implements does not have (`AGENTS.md`). ianthehat later accepted a panic for the default flag set (A5.19). rsc then dropped that limit and let the empty name through, and ianthehat was "more okay with that" (A5.20, A5.21). The rule in `flag.go` panics on every flag set (A5.12) | Informs |
| A6 grpc-go | Registration after `Serve` is refused so the handler map can be read without a lock (A6.5) | None | Here a table declared while a run is in force is allowed and usable at once (`OpenCountersForLateTable`); the reason is for refusing the late case, not for its form. `Fatalf` has no stated why and no counterpart (L3) | Informs |
| A7 Django | "Fails loudly with an exception" beats "fails silently with subtle and inconsistent effects" (A7.4); a reload in a REPL is softened to a warning (A7.8) | A catchable exception (L3). A reload after an edit is a differing declaration here too (L1) | A7.4 weighs loud against Django's own silent path, in a registry whose models refer to one another, and tables here do not refer to one another; it cannot be weighed here (L7) | Informs |
| A8 SQLAlchemy | None found for raising; `keep_existing` exists for a function that defines a table on each call (A8.2) | A catchable exception (L3) | An identical repeat is returned here without a flag (L1) | Informs |
| A9 OpenTelemetry Java `GlobalOpenTelemetry` | The global must not change once it has been read (A9.3) | A declared table does not change: a differing redeclaration is refused (L1). A catchable exception, as in Python here (L3) | A9.3 concerns readers holding a stale default instance, a global with no counterpart among tables; the conflicts reported come from libraries and frameworks setting or reading it first (L2) | Informs |
| B1 OpenTelemetry specification | MAY fail fast on initialisation, MUST NOT fail the application later (B1.5), a line added for a reviewer's comment (B1.18, B1.19); in the same thread, a member's reason to crash during initialisation rather than run a "blind" process (B1.50), in a case the line's author later excluded (B1.22); in OpenTelemetry's history, the only reason found that separates start from later is carlosalberto's (`CONTRIBUTOR`) reading, that a failure at start can be checked "easily/quickly", unlike errors "once the application has been running for a while" (B1.20); API methods must not throw "when used incorrectly by end users" (B1.40); users "would prefer to lose telemetry data" (B1.29); instrument registration is not part of initialisation, because libraries loaded after it can register more (B1.43); a user-facing API should neither return nor throw an error, with diagnostics through a callback instead (B1.45 to B1.47); a duplicate instrument must not error because instruments are created throughout the app's life, given as an example with no incident found (B1.13), and libraries cannot coordinate (B1.9) | The standing guidance that the client never harms the host (L5), though whether a catchable refusal harms it is not decided (L5). B1.13's premise, instruments created throughout the program's life: a table may be declared at any time (`DeclareTable`). For Python, the concern of B1.4, B1.5 and B1.40's first sentence: an exception from a declaration that the host does not catch reaches its code, as a thrown exception does in OpenTelemetry's languages (L3, Inferred), and the behaviour is one for both (L8). B1.20 separates start-up from later in the terms the specification's own guidance uses for start-up. B1.43's conclusion, that instrument registration is not part of initialisation, has a counterpart here: a table may be declared at any time, not only at start-up (`DeclareTable`), though reading "initialisation" as "before a run is in force" is the author's step (L4) | For Rust, a returned error is not a throw and fails nothing by itself; the host decides (L3). B1.13's "crashes" is the consequence of a thrown error left unhandled (B1, Inferred), which a Rust error result does not have (L3); its remedy, a no-op instrument and a log, is a quiet alternative not defined here (L7). B1.20 is a participant's reading, not its authors' reason. B1.50 is a reason to fail at initialisation, not one that separates it from later. B1.29 weighs loud against losing telemetry, and B1.40's "safe defaults for missing or invalid arguments" presuppose a default. What a quiet refusal would cost here, and what a safe default for an omitted tenant scope or a differing redeclaration would be, are not defined, so neither can be weighed here (L7). B1.9 and B1.28 rest on libraries and agents the developer does not control (L2). The principle's examples are configuration, and the specification does not apply it to instruments in its text (B1). B1.43's premise rests on libraries loaded after initialisation (L2). B1.45 and B1.46 name a returned error, so L3 does not answer them; read as a host recording the error through this client (Inferred, B1), they rest on a precondition this file does not establish. jmacd himself later proposed an error for a differing registration (B1.41), and withdrew it for #2317, saying "it's just a question of where it gets surfaced" (B1.44) | Informs |
| B2 OpenTelemetry JavaScript | Throwing from an API call is discouraged "in order to avoid crashing a user program" (B2.4), by the specification's error-handling principles (B2.6) | For Python, an exception from a declaration reaches the host's code (L3, Inferred), and the behaviour is one for both (L8). B2.4 covers any call to the API, whenever made, and names no library | For Rust, a returned error is not a throw (L3). The principles B2.4 defers to give as a constraint that OpenTelemetry may be loaded outside the developer's control (B1.28; L2); B2.4 itself does not rest on it | Informs |
| B3 Micrometer | Third-party code the user does not control registers meters (B3.9, B3.14); in a comment on logging by default, "better to lose some observability info than cause issues for the application", with logging "far more reasonable" for code users control and a problem for third-party code (B3.10); Micrometer cannot control the order of registrations, which may come "two hours later", so the first decides and the instrumentation must fix the rest (B3.12); refusing at registration is better than failing the whole scrape (B3.11) | B3.10's principle matches the standing guidance (L5). B3.12's constraint holds: this client does not control the order of declarations either (Inferred), and here too a differing later declaration is refused and the first kept (L1, `LoudFailure`). The core registry's type clash throws a catchable exception, as in Python here (L3) | B3.9 and B3.14 rest on third-party code (L2), and so does B3.10's case against logging by default; B3.10 weighs how much to log, not whether to refuse loudly. Read as a principle against a loud refusal, its "better to lose some observability info" assumes the quiet path costs only that. What a quiet refusal would cost here is not defined, so it cannot be weighed here (L7). B3.12 says why the first registration wins, not why the later one is refused with a warning rather than an exception. B3.11 rests on a scrape (L6). Its core registry still throws on a type clash, for which no reason was found (B3) | Informs |
| B4 .NET | Caching identical instruments, against leaks from repeated creation (B4.3, B4.4) | An identical repeat gives back the same object (L1) | No stated why found for keeping differing instruments side by side. It throws for a null name and for an unsupported measurement type (B4.6, B4.7), for which section B4 records no stated why | Informs |
| B5 Rust `metrics` | None found for having no error channel | None | No stated why | Informs |

No comparable justifies either posture for a declaration made while a run is in force. Each stated why that bears on it informs.

## Start-up and later

**Yes, in one project's own text. Effective Go, published by the Go project, names initialisation as a possible counterexample to its reason against a panic, for a library that "truly cannot set itself up" (A5.4). OpenTelemetry's error-handling principles draw the same line (B1.5). In their history a member gave a reason to fail at initialisation without speaking of later (B1.50), and the only reason found that separates the two is a participant's reading (B1.20). Neither text is about a conflicting or invalid definition. In OpenTelemetry's discussions the line was applied to one: for a conflicting instrument, a participant in the 2022 reversal gave a reason against a failure late in the program's life, citing no principle (B1.13), and a member answered that instrument registration is not part of initialisation (B1.43).**

- **OpenTelemetry's error-handling principles** (B1). The API or SDK "MAY _fail fast_ and cause the application to fail on initialization", but "MUST NOT cause the application to fail later at runtime" (B1.5). In pull request #153, c24t added the line for iredelmeier's comment (B1.18), which agrees with failing fast "at initialization/construction time, but not in ways that might crash the program ... at runtime" (B1.19). arminru, whose suggestion added "later", read it as meant "to prohibit crashing _after_ initialization" (B1.23). Those say where the line falls. Earlier in the same review thread, bogdandrutu (`MEMBER`) argued for crashing during initialisation rather than running a "blind" process when data cannot be exported (B1.50). It is a reason to fail at initialisation, not one that separates it from later, and it concerns a case the line's author excluded (B1.22). In OpenTelemetry's history, the only reason found that separates the two was given by carlosalberto (`CONTRIBUTOR`), as his reading of the motivation: a failure at start can be checked "easily/quickly", as opposed to "suddenly get errors once the application has been running for a while" (B1.20). c24t, the line's author, answered the same objection with what may fail fast, not why (B1.22). Research 16 likewise found that OpenTelemetry permits failing fast at initialisation without giving a reason. The principle is stated for the API and SDK as a whole, with configuration as its examples. The specification's text does not apply it to instrument creation. Oberon00 cited the principles as a whole in 2020 against throwing on a duplicate instrument name, without their line between initialisation and later (B1.16). In discussion the line was applied to a conflicting definition: asked on pull request #2270, which proposed an error for a differing registration (B1.41), whether instrument registration is part of initialisation (B1.42), reyang answered that it is not, because libraries can be loaded after initialisation and register more instruments (B1.43). The pull request was closed without being merged, and the specification's text still does not apply the principle to instruments.
- **Effective Go** (A5.4). Library functions "should avoid panic", and "One possible counterexample is during initialization". It is about a panic, and about a library that "truly cannot set itself up". The reason it gives turns on whether "the problem can be masked or worked around", and initialisation is where it places a library that cannot set itself up.
- **jack-berg, on a conflicting instrument** (B1.13). Erroring "would be an especially bad experience for apps which create new instruments throughout the app's lifecycle", the app "running fine for days" until a new instrument is created and it crashes. It is an example, with no incident found (B1), and it cites no principle. In the same comment he would "return a no-op instrument and log it" whenever a violation occurs, so it does not say a failure at start-up is acceptable.

What the other sources state is narrower:

- **Registration against scrape, with start-up assumed.** `client_golang` (A1.7), `client_java` (A3.3, A3.7, A3.8) and Micrometer (B3.11) contrast a refusal at registration with a failure at scrape. A1.7 and A3.7 assume registration happens at start-up; neither says what a registration made later should do. A1.7 is the reason closest to the specification's guidance.
- **Configuration against an API call.** dyladan (B2.4) contrasts throwing at configuration time with throwing from `createCounter`, whenever that is called.
- **A boundary of the library's own.** grpc-go refuses registration after `Serve` (A6.5); `GlobalOpenTelemetry` refuses a `set` after a `get` (A9.2). Each is an order of calls, not a time in the host's life.
- **Assumes start-up.** neild: a panic shows up "generally at program start time" (A5.6).
- **Against an error at any time.** jmacd argues that a user-facing instrumentation API should neither return nor throw an error, at start-up or later (B1.45, B1.46); OpenTelemetry did not adopt it whole (B1, "Costs and dissent").

How "start-up" in these sources maps onto "a run in force" is the author's step (L4).

## The verdict

The one behaviour judged: **a declaration refused while a run is in force fails loudly, and changes nothing: an exception in Python, an error result in Rust, never a panic** (`LoudFailure`, `DeclareTable`, `OpenCountersForLateTable`). The rule is research 16's, which the maintainer kept on 2026-11-24: it rests on a stated why that fits this client; it rests on a stated why that does not transfer; or it rests on no stated why. The verdict takes first the reason the record gives, then any other comparable's stated why found in this file.

**It rests on no stated why.**

- **The record's reason.** "Declaring fails loudly because it runs at start-up, where the developer can see it" (`surface Declaring`, `@guidance`). For a conflicting redeclaration it is, in substance, `client_golang`'s stated why (A1.7), as research 16 also found, and research 16 found A1.7 fits a declaration at start-up. Its premise is that the declaration runs at start-up. A declaration made while a run is in force may not (L4), and for that case the reason does not hold by its own terms. For this cause alone, the behaviour would rest on a stated why that does not transfer. carlosalberto gave the same reason as his reading of OpenTelemetry's fail-fast line, and with it a reason for not failing the application later (B1.20). It is a participant's reading, not a reason the line's author gave (B1).
- **An omitted tenant scope.** A1.7 gives its reason for inconsistencies, which the same paragraph describes as a collector incompatible or inconsistent with those already registered (A1.18), not for a definition invalid on its own. `Register` also returns an error for an invalid descriptor (A1), and no reason was found that `client_golang` gives for that. For this cause the record's reason is no comparable's stated why found here. The one stated why found for refusing an invalid definition loudly at any time is rsc's, a clear panic over "silently installing an inaccessible flag" (A5.13). It does not turn on the panic, and it cannot be weighed here, since what an invalid declaration would do if it were not refused is not defined (L7). It informs this cause and does not cover it. This cause rests on no stated why, as research 16 found for establish failing loudly.
- **Other stated whys for refusing loudly at any time.** None is shown to transfer. Each rests on a constraint this client does not share, or cannot be weighed against a quiet alternative that is not defined, or is a reason for something narrower than the whole behaviour:
  - `client_golang`'s consistency over a binary's lifetime (A1.11, A1.12) is a reason to refuse a differing definition, not for the refusal to be loud.
  - `client_java`'s and Micrometer's preference for registration over a failed scrape (A3.3, A3.8, B3.11) rests on a scrape (L6).
  - neild's "picking a winner" (A5.6) weighs loud against a silent winner, and cannot be weighed here (L7). His reasons against a returned error (A5.15, A5.16) meet the form Rust has here, an error result the caller may discard (L3). A5.15 is given on the premise of many uncoordinated registrants (A5.9; L2). It names two outcomes of a returned error, where here the host decides what follows (L3), and bsiegert named another (A5.10). A Python exception is not discarded unless caught (L3, Inferred), and the behaviour is one for both (L8).
  - Django's loud over "subtle and inconsistent effects" (A7.4) weighs loud against Django's own silent path, in a registry of models that refer to one another, and cannot be weighed here (L7).
- **The part that rests on a rule of this repository.** "Never a panic" follows from the repository's lint policy (`AGENTS.md`, invariant 3). `client_golang`'s authors inform it: a panic is "problematic" when an unrelated change can make working code panic (A1.8), and whoever "wants to play safe, won't use `MustRegister`" (A1.13), which section A1 reads as presenting the error-returning form as the safe one (Inferred). That covers the form of the refusal, not the choice to refuse loudly while a run is in force.

So by research 16's rule, which asks a stated why for the whole behaviour, the verdict is the third: a conflicting redeclaration rests on a stated why that does not transfer, and an omitted tenant scope on none. The rule does not itself settle a case in which the record's reason is a comparable's for one cause only; the maintainer chose this reading on 2026-12-01, after being told that the second and the third verdict change nothing else in this file and imply no posture.

The verdict says what the behaviour rests on. It does not say the behaviour is wrong, and it does not favour a quiet refusal. The stated whys against a loud refusal after start-up do not transfer whole either, for the reasons in the fit table. OpenTelemetry's principles (B1.4, B1.5, B1.40's first sentence) and dyladan's reason (B2.4) hold for Python's exception (L3, Inferred) and not for Rust's error result (L3), and the behaviour is one for both (L8). jack-berg's "crashes" (B1.13) is the consequence of a thrown error left unhandled (B1, Inferred), which a Rust error result does not have (L3). Micrometer's case against logging by default (B3.10) rests on third-party code (L2), and it weighs how much to log, not whether to refuse. reyang's answer that registration is not part of initialisation (B1.43) rests on libraries loaded later (L2) and maps onto a run in force only by the author's step (L4). jmacd's reason against returning an error from a user-facing API at all (B1.45, B1.46) is not answered by the form of the refusal (L3), since it names a returned error; read as a host recording the error through this client (Inferred, B1), it rests on a precondition this file does not establish, and it covers a declaration at start-up too. jmacd himself later proposed an error for a differing registration (B1.41), and withdrew it for #2317's warning (B1.44). carlosalberto's reason (B1.20) is a participant's reading, and its line between start-up and later maps onto a run in force only by the author's step (L4). On both sides, a reason that weighs loud against what a quiet path costs cannot be weighed here, since no quiet alternative is defined (L7). On the loud side that is A5.6, A5.13 and A7.4. On the quiet side it is B1.29, B3.10 read as a principle, and B1.40's safe defaults. A reason that turns on the form of loud alone is weighed against the form this client defines (L3). The findings on harm do not settle it: no report was found of a catchable exception or a returned error, refused after start-up, that ended a host ("What loud has cost after start-up").

The verdict covers both causes of a refusal the specification names, a conflicting redeclaration and an omitted tenant scope. The sample's reasons concern conflicts more than invalid definitions. On invalid definitions the sample records what comparables do: `client_golang`'s `Register` returns an error for an invalid descriptor (A1), the Rust `prometheus` macros panic on an invalid definition (A4), `ServeMux` panics on an invalid pattern (A5.3), `flag` panics on an invalid name (A5.12), .NET throws for a null name and for an unsupported measurement type (B4.6, B4.7), and OpenTelemetry emits an error for an invalid instrument name and leaves open whether an instrument comes back (B1.39). It records one rule, that API methods "MUST NOT throw unhandled exceptions when used incorrectly by end users" and should "provide safe defaults for missing or invalid arguments" (B1.40). It records one stated why, rsc's (A5.13), with ianthehat's dissent. The dissent rests on programs already written (A5.14, A5.17, A5.18) and on a library others depend on (A5.14; L2). The rule Go adopted met it in part, by letting the empty name through on every flag set (A5.19 to A5.21; A5.12, read from source). beorn7 sets a conflict apart from input that the caller provides and that is invalid on its own (A1.8), and does not say what should happen to the latter. The verdict would need taking again if open question 20 adds causes.

## What the findings bear on in the specification

This section reports. It decides nothing, proposes no wording, and answers no open question.

- **`surface Declaring`, its `@guidance`.** The reason it gives covers a declaration at start-up, and for a conflicting redeclaration it is `client_golang`'s (A1.7). A declaration made while a run is in force may still be part of the host's start-up (L4). For one that is not, this file found no stated why that transfers for a conflicting redeclaration, and none at all for an omitted tenant scope (the verdict above).
- **`LoudFailure`.** Its "never a panic" rests on the repository's lint policy and is informed by A1.8 and A1.13. Whether its "fails loudly" should hold the same way for a declaration made while a run is in force is the failure posture that `CONTEXT.md` records as delegated to the agent; this file does not answer it.
- **`RedeclarationReturnsTheSameTable`.** Most of the identical repeats users reported are not refused here (L1). A module reloaded after an edit is (L1, A7.8).
- **Open question 20, what makes a declaration valid** (ticket 21 researches it). Each cause of refusal it adds is also a way a declaration made while a run is in force can be refused. The sample's evidence on invalid definitions is listed at the end of the verdict above.
- **Who declares.** The quiet comparables' reasons rest most often on libraries the developer does not control (L2; B1.9, B1.28, B1.43, B3.9, B3.10, B3.14). Whether third-party libraries will declare tables is not recorded anywhere in the specification or `CONTEXT.md`.
