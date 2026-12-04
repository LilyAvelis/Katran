# Build and release discipline

Owner decision, 2026-11-10: optimize release delivery and agent time across projects. Global behavioral rules are installed in `~/.codex/AGENTS.md`; this document provides Katran-specific execution guidance. The global file is local user configuration, not part of the distributed application.

## What caused the long 2.0 release

The original workflow used a fresh Windows runner for checks and another for release compilation, with no Cargo/target cache or binary artifact handoff. Repeated infrastructure fixes restarted both stages. One recorded release compile alone took 6m49s in [run 42888269192](https://github.com/LilyAvelis/Katran/actions/runs/42888269192). That successful compile was followed by a license-metadata failure: release-only compilation had not downloaded every manifest required by offline Cargo metadata. There was no surviving binary artifact to reuse. A moving stable toolchain also introduced new Clippy warnings after local validation.

Agent orchestration added avoidable overhead: repeated clean runs, duplicate branch/tag checks, and minute-by-minute status turns. Those are distinct from compiler runtime and must be addressed separately. The owner reported a two-hour release session; that is not a measured duration of one compilation.

## Recurring lesson and accepted release scope

The owner reports the same pattern previously occurred in Afio. This is a recurring process defect: a newly noticed inaccuracy led to a complete release rebuild, even when it did not invalidate the binary. The repeated Afio case is owner testimony, not a new audit of that project.

The owner explicitly accepts releasing a working version with known bounded shortcomings and fixing them in patches. Do not add optional pre-release work merely to obtain reassurance. A concrete defect must be connected to the affected behavior; unease alone is not a reason to invalidate successful checks.

Before another expensive command, identify the changed input, the evidence it invalidates, the minimum affected stage, and the existing result that remains reusable. No changed input or concrete new defect means no full rebuild. This is a work-selection rule, not an additional approval gate.

The global entry point also requires reading `~/.codex/guides/devops.md` before release/CI work. [Notion lesson and principle](https://app.notion.com/p/41449fda32968163a218d5a0184af262). Instructions improve discoverability but do not mechanically prevent a new full dispatch. The implemented artifact/job boundaries remove compilation from package/publish retries; they are not a universal guarantee against repeated agent work.

## Execution contract

1. Identify the product SHA and build inputs: Windows x64, Rust 1.95.0, Cargo.lock, `ui,clipboard-events`, and profile. For workflow_dispatch, the workflow/main SHA is different from the product tag SHA; use the checked source output, never assume github.sha is the product revision.
2. Before expensive compilation, verify tag/version, required packaging tools, locked dependency availability, license metadata and notice generation. Keep errors visible. The checks gate remains mandatory.
3. Reuse the existing local `target/build` and CI dependency/target caches. Caches are disposable accelerators, not evidence of a particular successful release. Never cache .env, credentials, user data or exports.
4. Save exact built binaries and notices as an immutable artifact with the checked source revision and hashes. Packaging consumes that artifact; publication consumes the prepared package artifact. A cache miss must not change product semantics.
5. For a transient packaging/publication failure, rerun the failed job and its dependents. Do not restart passed checks/build jobs. A workflow-definition change and a new dispatch are a new run: cross-run artifact reuse is not automatic and needs separately verified producer/artifact identity. Do not claim that capability unless implemented.
6. Keep already-published tags/assets immutable. Current release workflow runs finish using their original definition; optimizing the next definition does not justify cancelling a release in progress.

## Verification by change

| Change | Required next action |
| --- | --- |
| Product Rust, dependency lock, features, toolchain or compiled assets | Relevant API tests and required CI checks; rebuild affected artifact |
| Packaging script / installer definition | Packaging contract and affected package; reuse an identical verified binary artifact |
| Publication/network only | Retry publication of existing verified packages |
| Docs only | Review links/text and diff; no product rebuild |
| CI cache/job wiring only | Parse workflow, review SHA handoff, conditions, permissions and artifact paths; observe the next real run |

Do not weaken mandatory checks to make a pipeline green. Once they pass, repeat them only for a changed input, a failure or a specific unresolved concern. Batch infrastructure corrections before retrying. After two failed attempts at the same stage, diagnose the cause instead of launching another blind full cycle.

## Waiting and completion

Use completion events or one bounded background watcher when supported. Do useful independent work while machines run. Do not spend an LLM turn on each status poll or send repeated unchanged commentary. Do not create a recurring automation to monitor one run. If the environment cannot wake the chat, state that limitation and leave the run URL plus the exact remaining action; do not promise a future message.

A passed check, published tag, generated package and published release are separate states. Confirm the required outcome once. For Katran 2.0, publication is followed by a bounded official-asset hash check and an isolated updater smoke using synthetic data, without launching the GUI or installer. Never describe those pending steps as already passed.

## Measuring improvement

Use job/step elapsed times for setup/download, compilation, tests, packaging and publication. Compare equivalent cold/warm inputs. No numerical speedup is claimed before a real warm run. Artifact reuse should remove compilation from a package/publish retry structurally; cache benefits depend on hits and restore overhead.

Prefer hosted-runner caches and artifact reuse first. Installing a self-hosted runner/service on the owner's machine is a separate explicitly approved decision, not an automatic release optimization.

Sources: [Codex global instructions](https://learn.chatgpt.com/docs/agent-configuration/agents-md), [GitHub caches versus artifacts](https://docs.github.com/en/actions/concepts/workflows-and-actions/dependency-caching), [rerunning failed jobs](https://docs.github.com/en/actions/how-tos/manage-workflow-runs/re-run-workflows-and-jobs).

## Test review · 2026-12-04

The second 4.4.6 attempt reached 1,066 passes and one failure. The log-rotation
test combined 80 records, many filesystem rotations, and a five-second wait
for a worker. The runner took 6m34s to compile test targets. The full test step
took nearly 12 minutes, followed by an unsuccessful save of a 14 GB cache.
[Runner log](https://github.com/LilyAvelis/Katran/actions/runs/47286502807/job/144903749603)

The regular Windows test command still runs the library, UI and integration
suites. `tests/suites/` registers the shelf, file, media and host modules so
Cargo links seven integration executables instead of 142. Add new integration
modules to the matching suite.
The emoji runtime discovery executable is separate because it changes its
process environment. The documented latency probe and QuickLook bridge retain
their dedicated targets. To run one integration module, pass its Rust module
name as the test filter:

```powershell
cargo test --locked --features ui,clipboard-events --target-dir target/build --test shelf_tests tag_slots_api::
```

Real FFmpeg extraction, remux and video background tests are explicit smoke
tests. Their fixture requires a compatible runtime and fails clearly if an
explicit smoke run cannot locate one. Synthetic cases and the release's exact
FFmpeg archive, executable and hardware-acceleration checks stay in CI.
Ordinary branch and PR runs prepare the Apple emoji bundle used by the build.

```powershell
cargo test --locked --features ui,clipboard-events --target-dir target/build --test media_tests audio_extract_api:: -- --ignored
cargo test --locked --features ui,clipboard-events --target-dir target/build --test media_tests video_background -- --ignored
cargo test --locked --features ui,clipboard-events --target-dir target/build --lib remux_removes_audio_without_changing_original -- --ignored
```

The rotation test now checks the writer directly, including exact retained
records, rollover and reopening. The integration smoke still covers the
background queue and redaction. The recycling and emoji worker tests use the
existing channels and operation receipts to prove that other commands can
complete while work is held. Duplicate settings checks share profile
roundtrips. Decorative icon coverage no longer gates a release.

Local verification on Rust 1.95.0 with the pinned Apple bundle passed 1,049
Katran tests, 20 collection tests, Clippy on all targets and the packaging
contracts. The seven moved FFmpeg smoke cases also passed separately. CI
timings for the new layout remain unmeasured.

The review kept distinct checks for persistent settings and migrations, source
revision guards, interrupted filesystem operations, clipboard ownership and
selection, playback leases, and update artifact integrity.

In the diagnostics writer, rotation closes the current file before moving the
archives. A filesystem error during that series can leave the writer without
an open file for the rest of the session. This is a separate runtime recovery
gap. The failed CI assertion reported a false flush result, which by itself
does not identify whether the wait expired or the writer returned an error.

## Local build storage budget · owner incident 2026-11-18

The owner found roughly 400 GiB in the checkout. Inventory measured **387.59 GiB
in target**, including 248.58 GiB in target/build and a duplicate 132.73 GiB
in target/debug. The canonical debug directory held 132.03 GiB of PDB symbols,
26.51 GiB of executable outputs and 73.23 GiB of incremental state. These are
development outputs, not dependencies needed by the installed application.

Canonical Cargo directory is **target/build** for both tests and builds. Do not
create another root target/debug or change profiles/features/target-dir casually.
Keep dependency caches, but enforce retention rather than accumulating unlimited
linked test executables, symbols and incremental sessions.

`scripts/maintain-build-cache.ps1` defaults to a read-only plan. `-Apply` prunes
oldest eligible outputs to a **32 GiB target budget** and an **8 GiB incremental
budget**. It removes the duplicate default debug tree under pressure, old
incremental directories and oldest paired hashed debug test EXE/PDB outputs.
Dependency rlib/rmeta/proc-macro files, canonical release outputs and evidence
logs are retained. It never deletes runtime, local-experiments or katran-data.
If protected outputs alone exceed the budget, it reports this rather than
silently widening deletion. The budget is therefore a guarded pruning target,
not an unconditional disk quota.

The normal `scripts/build-working.ps1` runs maintenance after successful install.
For manual Cargo/test/staging workflows, run the read-only plan after a work batch
and apply when needed; do not run cargo clean after every command. A maintenance
failure warns without invalidating the installed artifact or rebuilding it.

Before mutation, the script verifies the installed runtime hash, obtains a real
Windows process snapshot, refuses active Cargo/compiler/linker work or running
candidate executables, and validates every deletion stays in approved target
categories with no reparse points. Failure to enumerate processes defers cleanup.
One receipt is written to ignored target/build-cache-last.json. No background
service, scheduled task or public release is involved. Use native PowerShell
Remove-Item -LiteralPath; do not build shell deletion strings.

Verification: synthetic planner checks cover budget/age/pairing, read-only plans,
dependency/release preservation and explicit over-budget reporting; PowerShell
syntax is checked without a product rebuild. The current binary and its prior
runtime/backup are independent and verified before the initial cleanup. Reusing
cached Rust libraries does not require retaining every historical test EXE/PDB.

### Initial cleanup result · 2026-11-18

Verified current runtime efc8c786e60f and prior cb740a2f72e7 against their
manifests, plus the independent schema-v13 backup hash. Real process snapshot
showed Katran running from runtime/versions/efc8c786e60f, no Cargo/compiler work.
Cleanup removed **381,930,576,630 bytes (355.70 GiB)** of eligible build outputs,
with **zero failed entries**. target decreased from **387.59 to 31.89 GiB**.
A fresh read-only inventory then proposed **zero additional removals**.
Installed executable and previous runtime/backup hashes remained unchanged;
no process was stopped, no personal data/model directories were touched.

Planner synthetic suite 2/2 and PowerShell syntax checks passed. Python 3.10
compatibility was corrected during the read-only preflight (reparse attributes
instead of newer is_junction methods), before any deletion. No Rust compilation
or release publication was performed for maintenance. Existing UI acceptance
remains the owner's «Всё работает» for Tags sorting and image retention.
