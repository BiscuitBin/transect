# Rules for this work

You are given one or more cards in `cards/`. Each asks a question about how some software behaves. Answer each by your own experiment.

1. **Your own work.** Design the experiment yourself and write your own code, from the card and the public documentation and source of the crates it names. Do not look for an existing answer: no other branch of this repository, no other repository, no issue, article or page about the question. The machine may already hold a clone of this or other repositories under `~/BiscuitBin`; do not open, list or search anything in them. If you come across an existing answer, stop work on that card, say so in `RESULTS.md`, and mark the card CONTAMINATED.
2. **No expected answer.** You are not told what anyone expects, and no one gains from either result. Every answer is worth the same, including "it does not", "it depends" and "I could not tell".
3. **Plan first.** Before you run an experiment, commit `PLAN.md`: for each card the design, which result would answer the question each way, the controls, and the number of repetitions. Push it. Then run. You may change the plan after seeing data; list every such change, with the reason, under "Changes after seeing data" in `RESULTS.md`.
4. **Controls.** Each experiment has a variant in which the effect must be absent and one in which it must be present, to show that the test can tell them apart. Choose controls whose outcome is certain whatever the answer to the card is (for example, a deliberate allocation that a counter must see), and name them and what they must show in `PLAN.md`.
5. **Doubt your own result.** Look for what would make it wrong (a warm cache, a loop the optimiser removed, a timer that fires late, an unfair comparison, a test that cannot fail) and test the likeliest.
6. **Raw logs.** Save the complete, unedited output of every run under `logs/<card>/`, and commit it. Each log starts with: the command, the commit, date and time, OS and kernel, CPU model, number of cores, memory, load average, `rustc --version`; and ends with the exit code and the load average. Write one script that does this. Every number in `RESULTS.md` names the log file and line it comes from. Report all runs, the failed and odd ones too.
7. **Versions.** Rust 1.99.1: `rust-toolchain.toml` is in this branch, and `rustup` will fetch it. Use the exact crate versions the card gives and commit the lockfile. Each card is its own crate in `<card>/` with its own `[workspace]` table, so that they do not affect each other.
8. **Mac.** Where a card says "this Mac", make the code build and run on macOS (Apple silicon) too. Put one command per card in `MAC.md` that runs the whole measurement there and prints its output, for example `./k99/run.sh`. It must finish within about 10 minutes after compiling, need nothing but Rust (and what the card names), write only below its own directory and the system's temporary directory, use the network only to fetch the pinned packages, and clean up after itself. You cannot run it there; the coordinator will, and will send nothing back but build errors.
9. **Long builds.** One command may run for at most about 10 minutes on this machine, and the bundled DuckDB takes longer than that. Start such a build detached, with its output in a log and few parallel jobs (`nohup cargo build --release -j 2 > build.log 2>&1 &`), and look at the log from time to time. Keep the build directory.
10. **One measurement at a time.** Do not run unrelated work while a timing runs. Load that the card itself asks for is allowed and is logged.
11. **Push.** Commit and push early and often, to this branch only. Never force-push, never push another branch, never open a pull request or an issue. No build output in commits. After each push print `PUSHED <short sha>`. When everything is finished print `DONE <short sha>`.
12. **No answers.** Nobody answers questions of substance. Where a card leaves something open, choose, and write the choice down.

## Files to deliver

- `PLAN.md`, `MAC.md`, `logs/`, the code.
- `RESULTS.md`: for each card and part, the answer in one or two sentences; a table of the numbers with their log lines; the controls and what they showed; what could still make this wrong; choices the card left open; changes after seeing data; what you did not do.

## First steps

1. Print `pwd` and `ls -a`, and the branch and commit you have checked out, and save them in `logs/start.txt`.
2. Check that you can push: commit `logs/start.txt` and push it.
3. Write and push `PLAN.md`.
