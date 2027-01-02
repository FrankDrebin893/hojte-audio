# Scripts

What each script in this folder does, and the detail behind the rules in `CLAUDE.md`.

- `install.ps1` - Builds the VST3 bundles from this checkout (or with `-main`, from the latest `origin/main`) and installs them on Windows (see Install)
- `check.sh` - What CI runs, run before a push (see Testing); `quick` is the script modes, the long-line check, format and clippy
- `pedal-art.py` - Renders the boxes of the amp's Distortion, Buzzsaw, Swell and Freeze in 3D (Blender from PyPI), into
  `crates/suite_common/assets/art/pedals/`; a new pedal is a print and a line in it
- `make-art.py` - Makes the pedals' artwork in `crates/suite_common/assets/art/`
- `make_badge.py` - Draws the Højte badge: `site/hojt.svg`, `site/favicon.svg` and, with `--png`, the social image,
  the apple touch icon and `favicon-32.png` (headless Chrome), from Bebas Neue's outlines and the spacing rules
  written at its top (needs fontTools); `make-icon.py` takes its geometry
- `amp-room.py` - Renders the room the Guitar Amp stands in and the plate of its strip in 3D, with Blender's Cycles from
  PyPI (`bpy`); how to install it, and the places it shares with the editor, are written at its top
- `bloom-art.py` - Renders the head and the cabinet of the amp Bloom in 3D with the same Blender, `head_bloom.png` and
  `cab_bloom.png` of `crates/suite_common/assets/art/amps/`. The pictures of every amp but Bloom and Folk were made elsewhere
- `folk-art.py` - Renders the head and the cabinet of the Guitar Amp's Folk in 3D, the same way:
  `folk-art.py head` and `folk-art.py cab` write the two pictures in `crates/suite_common/assets/art/amps/`
  (about 15 seconds each). `amp_art.py` is what such a script shares with the next amp's: the studio, the materials, the
  parts every amp has and the render
- `make-icon.py` - Makes the standalone amp's icon, `plugins/amp/assets/amp.ico`, from the badge's geometry, one
  drawing per size (16 to 256); `make-icon.py <out.ico>` also writes a PNG per size beside it, for looking
- `screenshots.ps1` - Takes the page's screenshots (`site/img/`) of the standalone windows, on Windows
- `site-shots.sh` - Screenshots of the site's own pages at 1440 and 390 wide into `target/shots/`, for
  `/design` and `/page` to look at (not published; needs Node with Playwright)
- `package.sh` - Packs the bundles into the zips of a release
- `test-linux-install.sh` - Packs stand-in bundles with `package.sh linux`, unpacks `HojtDSP-linux.zip` (the suite zip
  with `installer/linux/install.sh`), installs it into a temporary `HOME`, checks `--only`, `--ask` and `--uninstall`,
  and runs `shellcheck` when it is installed; CI runs it on Linux (`ci.yml`, `release.yml`) and `check.sh` too
- `test-macos-pkg.sh` - Runs `installer/macos/build-pkg.sh` over stand-in bundles with stand-ins for `pkgbuild` and
  `productbuild`, checks their calls, the `distribution.xml` (`xmllint`) and `installer/macos/check-payload.sh` on good and bad
  payload lists; CI runs it on Linux (`ci.yml`) and `check.sh` too. The real package is built by the macOS job of `release.yml`
- `build-installer.sh` - Builds `dist/HojtDSP-Setup.exe` from the bundles with Inno Setup (Installer below)
- `build-standalones.sh` - Builds the six standalone programs to `target/standalone/<BundleName>.exe`; `smoke-standalones.ps1` starts each with the dummy backend (`RUST_BACKTRACE=1`) and checks its icon, printing a program's output when it exits at start; with `-MesaDir` (from `fetch-mesa.ps1`, a pinned and SHA-256-checked Mesa software OpenGL, used for that step only) each program runs from a temp copy beside Mesa's DLLs with `GALLIUM_DRIVER=llvmpipe`, so a runner without a GPU still opens the real window; without it a graphics-context panic (a runner without OpenGL) is a NOTE, any other start-up panic fails (Windows job of `release.yml`)
- `checksums.sh` - Writes `SHA256SUMS.txt` for the files of a folder, as `release.yml` does for a release
- `site-audio.sh` - Makes the page's sound examples from the render tests
- `sound-reports.sh` - The sound reports without their timings, for comparing two builds; they run side by side,
  one per core (`SOUND_JOBS=<n>` for another number); a report whose line in the script carries a full test path runs
  as that one test (`--exact`), so a report whose name is part of another test's (`fingerprint_report`,
  `slot_fingerprint_report`) does not interleave with it
- `test-check-toolchain.sh` - Tests that `check.sh` runs its test steps as `cargo +<version>` with the version `ci.yml`
  pins (a notice where rustup lacks it), and skips `test-macos-pkg.sh` with a notice where `cpio` is missing and `CI` is not set
- `test-page-hook.sh` - Tests that `page-check.sh hook` judges the work tree of the hook input's `cwd`, not its own checkout
- `sync-labels.sh` - The backlog's labels on GitHub
- `move-issue.sh` - Moves an issue to a state: its label and its place on the board
- `weekly-checks.sh` - The weekly run of `weekly.yml`: files `state:idea` issues for stale
  `state:building`/`state:review`, newer dependencies, the nih-plug pin and the pinned Rust, and
  instructions that name missing files (each filed once, no digest issue); tidies the
  state label of a closed issue. `--dry-run` prints what it would do. It needs no model or key
- `health.sh` - The project's health as one line of JSON (Health below); `health-digest.sh` turns the
  last two lines of the history into the Monday digest
- `approvals.sh` - The approval list of `approve-specs.yml`: writes the pinned "Specs to approve" and
  approves what the owner ticked or named, and lists the issues labelled `needs:engineer` under
  "Awaiting engineer decision" and those labelled `kind:recording` under "To record"
- `board-state.sh` - Sets an issue's State on the board without touching its label (`move-issue.sh`
  and `board-sync.yml` use it)
- `page-check.sh` - Whether `/page` has looked at what changed since `main`, and whether
  the page's links hold, its downloads against the names a release makes (the zips of `bundler.toml`, the
  installer of `installer/hojt-dsp.iss`, `SHA256SUMS.txt`). The end-of-session hook runs it

## Workflows

What each file of `.github/workflows/` does (`CLAUDE.md` names the ones a rule depends on):

- `ci.yml` - the tests; its job `Base is main`, which no other job needs, fails a pull request whose base is not `main`
  (one merged into another branch never reaches `main`); `release.yml` - the plugins, on `vX.Y.Z`
- `test-parts.yml` - the tests of one system, split over machines side by side; `ci.yml` calls it for each system, and its
  jobs `Test (<os>)` pass when every part did (the Mac's has one exception, see `rerun-mac.yml`). `test-part.sh <part>` is
  what a part runs, and `test-shard.sh <k>/<n>` one
  n-th of a crate's unit tests (`test-test-shard.sh` tests it; `slow-tests.txt` only evens the parts out). A part starts
  from two caches: the libraries (rust-cache), and the compiler's state of `main` (`target/*/incremental`), so it compiles
  only what changed. To see how even the parts are, compare the `Test` step of each; when one suite is slower
  than the others, raise its `<n>` in `ci.yml` (`xtask/tests/ci_parts.rs` holds that no part is missing). GitHub runs
  20 jobs at once, and the 5 Mac parts count while they wait for a Mac: more parts than are there now wait for each other
- `rerun-mac.yml` - GitHub cancels a Mac job that got no Mac in 15 minutes. A pull request does not wait for one: its
  `Test (macos-latest)` passes with a warning that names the parts that were not tested, and still fails when a part ran
  and failed, also when a re-run of it got no Mac (`scripts/mac-verdict.sh`). When a `Test` run on `main` ends without a
  Mac, this workflow runs the missing parts again, at most 20 times or until newer code is merged, whose own run tests
  it all; a real failure is left red (`scripts/rerun-unacquired.sh`). A release needs its own Mac tests to pass, with no
  exception (`release.yml`)
- `piano.yml` - builds the piano viz when `piano/` changes, releases it on `piano-vX.Y.Z`
- `pages.yml` - publishes `site/`; `approval-guard.yml` - takes `state:approved` off anyone but the owner
- `sound.yml` - what a plugin's reports say changed against `main`
- `weekly.yml` - a weekly run that only files `state:idea` issues (`scripts/weekly-checks.sh`)
- `health.yml` - the weekly health numbers (Health below; the routines' timetable is `docs/agents/automation.md`)
- `approve-specs.yml` - the approval list
- `needs-owner.yml` - clears `needs:engineer` when he answers
- `release-ready.yml` - the check `Release ready` on a `release/*` pull request: fails while a box under "## Ready to ship" is open (`scripts/release-ready.sh`; `.claude/skills/release/RELEASING.md`, Readiness)
- `board-sync.yml` - the board's State follows the label

`.github/ISSUE_TEMPLATE/` and `pull_request_template.md` say what an issue and a pull request ask for.

## Install

On Windows run `scripts/install.ps1` (all six, or name some: `scripts/install.ps1 amp drums`). Pass `-main`
(`scripts/install.ps1 -main`) to fetch `origin/main` first and build from a clean checkout of it (fast-forwarding a clean
`main` checkout, or using a clean detached worktree under `%LOCALAPPDATA%\HojtAudio` when the current checkout is on
another branch or has local changes). It pins the build folder to the built checkout, refuses a bundle that
`cargo xtask check-art` does not pass, installs, and checks every installed file against the build. Close the DAW first.

Plugins in a DAW once lost their artwork this way: nih-plug's own bundler takes the outermost folder with a
`Cargo.toml` for the workspace, which for a worktree under `.claude/worktrees` is the main checkout, so worktrees
built and installed the main checkout's old sources. `xtask/src/main.rs` now bundles the workspace it belongs to,
and `check-art` stops a build like that before it is installed or released. Install with the script, or run
`cargo xtask check-art` before copying by hand:

Copy VST3 to system folder:
```
xcopy /E /I /Y "target\bundled\HojtPitchShifter.vst3" "C:\Program Files\Common Files\VST3\HojtPitchShifter.vst3"
xcopy /E /I /Y "target\bundled\HojtDrumSynth.vst3" "C:\Program Files\Common Files\VST3\HojtDrumSynth.vst3"
xcopy /E /I /Y "target\bundled\HojtGuitarAmp.vst3" "C:\Program Files\Common Files\VST3\HojtGuitarAmp.vst3"
xcopy /E /I /Y "target\bundled\HojtBassSynth.vst3" "C:\Program Files\Common Files\VST3\HojtBassSynth.vst3"
xcopy /E /I /Y "target\bundled\HojtShimmerPad.vst3" "C:\Program Files\Common Files\VST3\HojtShimmerPad.vst3"
xcopy /E /I /Y "target\bundled\HojtGlassBells.vst3" "C:\Program Files\Common Files\VST3\HojtGlassBells.vst3"
```

## Installer

`installer/hojt-dsp.iss` is the Windows installer: one setup with a component page (each plugin, VST3 and
CLAP, all ticked), for the whole machine (admin): VST3 to `Common Files\VST3`, CLAP to `Common Files\CLAP`, the
licences under `Program Files\Hojt Audio\HOJT DSP`, an uninstaller. Its `AppId` never changes, so a newer
setup upgrades in place; bundle names and ids are untouched (Versioning), so projects keep their settings.
`CloseApplications` asks to close a DAW that holds the files, and a restart is offered only if a file stays
locked. `scripts/build-installer.sh` (Git Bash, after `cargo xtask bundle` and `build-standalones.sh`) reads the version from `Cargo.toml`
and stops if a bundle of `bundler.toml` is missing or not in the script (`xtask/tests/installer.rs` holds the
latter on every system). The Windows job of `release.yml` builds it after `package.sh`, then
`installer/test-installer.ps1` installs it silently into temp folders (`/DIR` for the licences and
`/PLUGINROOT=<folder>` for VST3 and CLAP: the machine's plugin folders are not touched), checks every file and
the version, uninstalls, upgrades over the previous release's zips copied in by hand (or a made-up older build
where there is none) and uninstalls again, failing if anything is wrong or left behind. The installer is
unsigned: setting `HOJT_SIGN_COMMAND` in the build step signs it. `scripts/install.ps1` stays the developer's
local install. A release's `SHA256SUMS.txt` is made by `scripts/checksums.sh` in the publish job.

## Testing

A pull request that touches the plugins gets a comment from `sound.yml`: every report of
`scripts/sound-reports.sh` before and after, or that nothing changed. A pull request whose sound
changed is `kind:sound` or says why it changed; one that must not change the sound shows
none. The renders before and after are the run's `renders` artifact.

**Always run `scripts/check.sh` before pushing.** It runs every step of `ci.yml`: `cargo fmt --all --check`,
`cargo clippy --workspace --all-targets -- -D warnings` (on Rust 1.100 (1.100.1 today), pinned in `ci.yml`, when rustup has it),
`cargo test --workspace` and `cargo test -p amp -p bass --profile optimised` (both also on Rust 1.100 when rustup has it,
else with a notice: the default toolchain of a cloud image crashes the amp's tests). Where `cpio` is missing and `CI` is
not set, the step `test-macos-pkg.sh` is skipped with a notice and the later steps run. On Linux it first names the packages the build needs
that are missing. A hook (`.claude/settings.json`) runs `scripts/check.sh quick` before every
`git commit` and stops a commit that fails it. A step added to `ci.yml` is added to `scripts/check.sh` too, which
`xtask/tests/check_mirrors_ci.rs` holds.
`check.sh notes` (part of `quick` and a step of CI's lint job) holds that every `plugins/amp/notes/*.md` is linked from
the amp's router, `plugins/amp/CLAUDE.md`, that every `notes/` link there exists, and that no note and no file of
`plugins/amp/src` claims where an id sits ("the very last id", "the last two ids", "last in `GuitarAmpParams`": the order
test in `lib.rs` and `ids.txt` hold the order, and such a claim goes stale with the next id) (`scripts/test-check-notes.sh` tests its
failures on copies and is a step of `check.sh` and CI).
`check.sh names` (part of `quick`, so of the commit hook, and the step `Document names` of CI's lint job, also for a change of only
markdown) fails when `plugins/*/notes/*.md`, `plugins/*/DESIGN.md`, `plugins/amp/CLAUDE.md` or `ui/STYLE.md` names something in
backticks that is no longer in the code, naming the document, the line and the name. It reads code spans without a space,
outside fenced blocks; a name is `UPPER_CASE`, `snake_case`, `CamelCase` or a word right before a `(`, and it is found as a
whole word in any tracked file that is not markdown, outside comment lines. A removed name that is still a word elsewhere
passes, and single words (`badge`, `CLIP`) are not checked. A name of somebody else's goes into `scripts/doc-names-allow.txt`
with its reason; an entry without one, or that is no longer needed, fails (`scripts/test-check-doc-names.sh` tests its cases
in a scratch repository and is a step of `check.sh` and CI).
`check.sh long-lines [base]` (part of `quick`, so of the commit hook, and the step `Long comment lines` of CI's lint job, which
passes the pull request's base) fails when a comment line added in a `*.rs` file is over 100 characters, naming each
`file:line` and its length: `rustfmt.toml` does not wrap comments. It reads the lines added since the merge base of the base
given, or of `${CHECK_BASE:-origin/main}` (committed, uncommitted and untracked files); a line counts when it starts with
`//` or holds a `//` with an even number of `"` before it, and its length is in characters, not bytes. Code lines are
rustfmt's and long lines already on `main` pass until somebody edits them; with no base it prints a line and passes
(`scripts/test-check-long-lines.sh` tests its cases in a scratch repository and is a step of `check.sh` and CI).
`check.sh quick` also runs the page's two Node checks (`check.sh` skips them with a line where Node is missing; a step of CI's lint job too, which runs them
unconditionally): `scripts/check-guitar-chords.js` (every fingering of the Guitar Chord Atlas, read from
`site/resources/guitar-chords/data.js`) and `scripts/check-progressions.js` (the theory of the Chord Progressions tool,
`site/resources/chord-progressions/theory.js`: diatonic chords, next-chord table, the plain words for roles and moods, mood presets, the starting points, the share link, and an atlas
shape for every chord in all 12 keys; and `chord-progressions/audio.js`: the MIDI file byte for byte for a known row, the WAV header
and samples, and the look-ahead scheduling over two minutes with late wake-ups, which must hand over every event once on the beat grid),
and `scripts/check-strumming.js` (the Strumming Trainer's `strum.js`: presets, share fragment, stroke times straight and swung, the strum order of a down and an up, the click, no drift at pass 600).
`check.sh quick` then runs `scripts/check-site-tools.js`, the page's tools in a real browser (a step of CI's lint job, which
installs the pinned `playwright-core` and uses the runner's Google Chrome): it opens the Chord Progressions page from `file://` and
drives mood, the starting points, add, repeat, key and mode change, the share link round trip, corrupt links, Play and Stop, the WAV and MIDI downloads and
the empty row, loads the two chord atlases, and drives the Strumming Trainer (its grid and presets, tempo, the share link, Play and Stop with the audio stubbed, no AudioContext before a tap); it fails on a `console.error`, a page error, a failed request for a file of the page, or
a `var(--name)` that no linked stylesheet declares (it reads the files, not `document.styleSheets`). It prints one line per step.
`SITE_DIR` points it at a copy of `site/resources` (how its breakages are tried). It needs Node, `playwright-core` or `playwright`
(from `NODE_PATH` or the global modules) and Chromium or Chrome; without them it exits 3 and `check.sh` skips it with a line, except
where `CI` is set, where that fails. `scripts/test-check-site-tools.sh` tests the skip path. A skipped step is named on the last line (`== All of CI's steps pass (skipped here: scripts/check-site-tools.js; CI runs it)`), so a gate line quotes that line, not "check.sh passes". A page change that adds behaviour adds
its steps to the same file.
Every tracked `scripts/*.sh` must be mode 100755 in git's index (`check.sh modes`, part of `quick` and a step of
CI's lint job): make a new one so with `git update-index --chmod=+x scripts/<name>.sh`. `check.sh` prints
`== <command>` as each step starts, so a session waiting on it reads the output file with one `tail` and does not
poll; the long step is `cargo test --workspace`, which shows no progress of its own until it ends. The two long steps
(`cargo test --workspace` and the optimised amp and bass tests) print their expected time when they start, also in quiet
mode (`== cargo test --workspace --locked (expected about 5 min warm, about 30 min cold)`): plan one wait from it. The
numbers are constants at the top of `check.sh`.
`check.sh` and `check.sh quick` always end with one last line on stdout, `CHECK DONE rc=<exit code>` (`rc=0` a pass,
`rc=1` a failed step or a stop at the disk or target check; the exit code itself is unchanged), quiet or verbose, so a run
started in the background and redirected to a file is waited on with `scripts/wait-check.sh <file> [seconds]`: it polls
for the line, prints the last 12 lines and exits 0 on `rc=0`, 1 on any other rc, 2 when it is still running after the limit
(default 540 s, under the Bash tool's 10 minutes; it prints `STILL RUNNING: <step>` and is called again), 3 when the file
does not exist (`scripts/test-wait-check.sh` tests it, a step of `check.sh` and CI). A report that takes minutes is
started the same way with `scripts/run-report.sh <log> <command...>`, which ends its log with the same line
(`CHECK DONE rc=<the command's exit code>`), so `wait-check.sh` waits for it too (`scripts/test-run-report.sh`, a step of
`check.sh` and CI). `python3 -I scripts/snapshot-diff.py <plugin>` lists each render under `plugins/<plugin>/tests/snapshots`
that differs from `HEAD` with the bounding box and count of its differing pixels (it only reports, `PIL` is needed;
`scripts/test-snapshot-diff.sh`, a step of `check.sh` and CI). `hook`,
`scope` and the one-line modes do not print it (`scripts/test-check-quiet.sh` holds this).
`check.sh fmt` formats the workspace (`cargo fmt --all`) with the toolchain `ci.yml` pins; unlike `quick`, which only checks,
it rewrites files, and `quick`'s failure hint points to it. `scripts/test-check-fmt.sh` tests it and is a step of `check.sh` and CI.
`check.sh edit-hook` is the second PreToolUse hook (`.claude/settings.json`): it refuses a python, `cat >` or `tee` heredoc
that rewrites a tracked file (exit 2, "use Edit or Write") and lets everything else, and its own errors, through;
`scripts/test-edit-hook.sh` tests it and is a step of `check.sh` and CI.
Measured in a cloud session (`time` around the run): `check.sh quick` takes about 35 s on a cold build cache and
about 1 s warm. A full run takes about 30 minutes or more cold (re-measured from builder runs, 2026-11-24: a worktree's own
`target/` is cold on its first run) and about 11 minutes warm (2026-12-23: 303 s for `cargo test --workspace` plus 281 s for
the optimised amp and bass tests).
A full run says up front whether `target/` is cold or warm. Start the full run once in the background and wait for it, do not poll in a loop. A cloud session's start hook
(`.claude/hooks/session-start.sh`) installs CI's packages, `shellcheck`, `cpio` and the pinned Rust first; where
it did not run, `scripts/check.sh deps` installs the missing packages (`quick` and the full run name them and
stop when they are missing, they never install on their own).
`scripts/pin-nih-plug.sh <rev>` moves the pin of the nih-plug fork: it replaces the old rev in `Cargo.toml`,
`Cargo.lock` and the commit `CLAUDE.md` names, and prints what it changed (`plugins/README.md`, "A change in the
nih-plug fork"). `scripts/test-pin-nih-plug.sh` tests it on a copy and is a step of `check.sh` and CI.
A branch that changes only light paths (the page and its Node checks `scripts/check-guitar-chords.js`, `check-progressions.js`,
`check-strumming.js` and `check-site-tools.js`, markdown, `.claude/`, the licences and the issue forms, listed once in
`scripts/light-paths.txt`, which the `changes` job of `ci.yml` reads too) gets from `scripts/check.sh` what CI gives it:
`quick`, `scripts/page-check.sh links`, `scripts/test-check-site-tools.sh`, and `cargo test -p xtask` when a skill changed. `scripts/check.sh full` forces every
step; `scripts/check.sh scope` prints `light`, `skills` or `full`. Rust files under `xtask/tests/` also give `skills`
(listed in `scripts/xtask-test-paths.txt`, which only `check.sh` reads: CI's `Test` still runs in full for any `.rs` file,
and `xtask/src/**` stays `full`). Every run's first line is `== Scope: <scope>`, and for `full` `because <first file that is
neither light nor an xtask test>` (`scripts/check.sh scope-line` prints it). `scripts/test-check-light.sh` tests the choice on a
temporary repo and checks that neither `ci.yml` nor `check.sh` holds a list of its own; it is a step of `check.sh` and CI.
**The seed** (`scripts/seed-target.sh`, issue 466): a worktree's own `target/` is cold on a builder's first run. A cloud
session's start hook therefore starts one detached build of the workspace in the main checkout (`target/`, which no
builder uses): `cargo test --workspace --no-run` and the optimised amp and bass build, with its log in `target/seed.log`.
`seed-target.sh wait` blocks until it ends (exit 1 and the log's last line when there is no finished seed for this Rust
and `Cargo.lock`); `seed-target.sh copy <worktree>` copies it into the worktree's `target/` (`cp -a`, without
`incremental` and `check-logs`; a plain copy, not hardlinks, since cargo rewrites files in place) unless that `target/`
is warm already. Nobody names the seed as `CARGO_TARGET_DIR`. `start` skips itself without `CLAUDE_CODE_REMOTE=true`, under
the cold disk floor, while a build runs, and when `target/.seed-done` matches the Rust and `Cargo.lock`. A copy still
recompiles the workspace's own crates (another path), not egui, wgpu, naga and image. The disk: the seed and each copy
are a cold build in size (2 to 7 GB). `SEED_CARGO_JOBS=2` limits the seed build's cores. Not yet measured in a cloud
session (seed wall time, sizes, copy time, a copied worktree's first `cargo test --workspace --no-run`): the first
builder to use it writes the figures here. `scripts/test-seed-target.sh` tests it with a stub `cargo` and is a step of
`check.sh` and CI.
A full run starts by printing the free disk space and stops under 8 GB when the checkout's `target/` is cold (no
`target/debug/deps`) and under 2 GB when it is warm; `CHECK_MIN_FREE_GB=<n>` overrides both for a person whose disk is
large. When it stops it lists the `target/` of the main checkout and of every worktree with its size, largest first and the
total, and names what to free (`cargo clean` in your own worktree, `git worktree remove` for a merged branch).
`scripts/check.sh space` is that check alone and always lists the sizes; `scripts/test-check-space.sh` tests it with a
stubbed `df` and `du` in a temporary repo with two worktrees and is a step of `check.sh` and CI. A cold `target/` is 2 to
7 GB per worktree, so a 252 GB volume holds only so many at once: `/next` checks `space` before it starts a session and
deletes the `target/` of accepted and merged worktrees (`.claude/skills/next/SKILL.md`). A full run also prints the target directory and the number of other cargo processes, and stops at once when
`CARGO_TARGET_DIR` points outside the checkout (two sessions on one directory fight over cargo's build lock): the fix is
`unset CARGO_TARGET_DIR`, or `CHECK_SHARED_TARGET=1` on a machine that is yours alone, or in a cloud session whose environment presets a warm one
(`scripts/check.sh target` says warm and no other cargo process runs) (`scripts/check.sh target` is that check
alone; `scripts/test-check-target.sh` tests it and is a step of `check.sh` and CI).
Under an agent (Claude Code sets `CLAUDECODE=1`; `CI` unset) `check.sh` is quiet: each step keeps its output in
`target/check-logs/NN-<command>.log` and prints one line, `== <command>: passed in <n> s, log <path>`; a step that fails
prints `== Failed: ...`, its failing lines (`FAILED`, `panicked`, `error`) and the last 60 lines of its log, and exits 1.
That is about 8 lines for a full run instead of about 1,100. A terminal, CI and the commit hook print everything as
before, and `scripts/check.sh --verbose` (or `CHECK_VERBOSE=1`) forces the full output under an agent.
`scripts/test-check-quiet.sh` tests it with stub steps and is a step of `check.sh` and CI.
The tests are compiled optimised (`[profile.test]` in the root `Cargo.toml`, level 1, and level 3 for the amp,
`suite_common` and the libraries; debug assertions still on): unoptimised, the amp's tests alone took 25 minutes on
CI. A test that plays sound costs seconds either way, so keep what it plays short, play what several checks need
once, and play many sounds that do not depend on each other with `on_all_cores` (`plugins/amp/src/test_util.rs`).
Lints that clash with DSP code are allowed in the root `Cargo.toml`, each with its reason.

Each editor's snapshot test draws it into `plugins/<name>/tests/snapshots/` on Linux (it needs
`mesa-vulkan-drivers`): a change of look fails it and leaves `.new.png` and `.diff.png` to open; accept
one with `scripts/update-snapshots.sh <plugin>` only after looking at it (`crates/suite_common/src/ui/STYLE.md`). The script
runs every snapshot test of each named plugin (all plugins with none named) in one unfiltered `UPDATE_SNAPSHOTS=1 cargo test
-p <plugin> --lib`, refuses a test name or `--`, and ends with `SNAPSHOTS DONE rc=<n>`; `scripts/test-update-snapshots.sh`
tests it with a stub cargo (a step of `check.sh` and CI).

The pitch shifter is scored on recorded playing with `scripts/pitch-bench/run.sh` (and its
`bench.py`): every take of a folder, alone and through a driven rig, against the true shifted
signal. With `KEEP_TONE=1` the true signal keeps the guitar's tone where it was (`keep_tone.py`),
which is the one to judge the balance of low and high by. Not part of CI; it needs python with numpy,
scipy and soundfile. How to read its table: `plugins/pitch_shifter/CLAUDE.md`.

## Tracks

A track is one thing to improve, scored by numbers (the improvement loop, parent issue "Improvement loop: measure every
part of Højte DSP and keep making it better"). Its files are in `tracks/<track>/`:

- `README.md` - the goal, the numbers and their targets, the guards, and "Don't try again";
- `score.sh` - called as `score.sh --set <train|heldout|all>`, prints one JSON object,
  `{"target": {"name": 1.0}, "guards": {"name": 1.0}, "set": "train"}`. A number whose name ends in `_lower` is better
  when it is lower, any other when it is higher. Guards are the numbers that may not get worse (CPU, loudness, a test's 0 or 1);
- `baseline.json` - the same object, as scored on `main` when the track was last kept.

The tracks so far: `pitch` (the pitch shifter, `tracks/pitch/README.md`; its `score.sh` needs `CORPUS_DIR`, the private corpus); `natural` (the bass and the drums on synthetic lines and grooves, `tracks/natural/README.md`; no corpus, about two minutes); `amp` (the amps' tone against reference tones on takes they were not tuned on, `tracks/amp/README.md`; its `score.sh` needs `CORPUS_DIR`, or `AMP_TRACK_SYNTHETIC=1` for made-up takes that prove only the plumbing; about a quarter of an hour a run); `site` (the page's speed and accessibility, measured with Lighthouse, `tracks/site/README.md`; no corpus, needs Node and Chromium, about ten minutes a scorecard run); `gate` (the amp's gate: hiss taken out of the gaps against attack, tail and chatter kept, on rhythm and solo takes through Thunder, `tracks/gate/README.md`; its `score.sh` needs `CORPUS_DIR`, or `GATE_TRACK_SYNTHETIC=1` for made-up takes that prove only the plumbing; about a minute a run; `python3 -I tracks/gate/test-score.py` tests it); `look` (the editors' overlaps, clipped text, faint text and small hit targets, counted by `suite_common::ui::audit`; `tracks/look/README.md`; Linux only, no corpus; `python3 -I tracks/look/test-score.py` tests its parsing).

To add a track: make the folder with those three files, then run `scripts/scorecard.sh <track> --set train --repeat 3`.

- `scorecard.sh <track> [--set train|heldout|all] [--repeat <n>] [--out <dir>]` runs `score.sh` n times (default 3) and
  writes `<dir>/<set>.json` (default `target/scorecard/<track>`): the mean and the spread (largest minus smallest) of every number.
  The spread of one run is 0, so measure the noise floor with a repeat of 3 or more
- `scorecard-compare.py <before> <after>` (the files `scorecard.sh` wrote, or a `baseline.json`) prints a table and a last
  line, the verdict. A number counts as better or worse only past twice the larger spread of the two. The verdict is `better`,
  `no change`, `worse: <name>` (a target got worse; exit 0) or `guard broken: <name>` (exit 1)
- `check-scorecard-alone.sh <base> <head>` is a step of the `changes` job of `ci.yml`: a pull request that changes
  a scorecard file (`tracks/<track>/score.sh`, `score.py` or `test-score.py`; not `baseline.json` or `README.md`) and code outside `tracks/` (anything that is not a light path) fails. A scorecard change comes alone
- `test-scorecard.sh` tests all three on a made-up track and a scratch repository; it is a step of `check.sh` and CI
- `test-tracks.sh` runs every track's own tests, `python3 -I tracks/<track>/test-score.py` (a glob, so a new track needs no
  edit), names each track and exits 1 when one fails; it is a step of `check.sh` and of CI's job `Scripts`. A track whose
  Python imports `numpy`, `scipy` or `soundfile` where it cannot be imported (missing, or present but raising on import, as
  apt's `scipy` does against `/usr/local`'s numpy in a cloud session: found by importing it) is skipped with a line
  (`skipped natural: missing scipy soundfile`), and `check.sh` names it on its last line; the three (`python3-numpy`, `python3-scipy`,
  `python3-soundfile`) are in the one list of Linux packages every job of `ci.yml` installs, so `check.sh` asks for them on
  Debian-like Linux (`scripts/check.sh deps`) and the cloud start hook installs them, and with `CI` set a missing one fails. `test-scorecard.sh` shellchecks and tests it on made-up tracks

### The private corpus

`corpus.py` (stdlib Python, tested by `test-corpus.py` on made-up audio, a step of `check.sh` and CI) holds the repository's part of the
improvement loop's private audio corpus. The audio is never in the repository: it lives in the project files, `listen/corpus/`
(`guitar-di/`, `amp-ref/`, `split.json`; `tracks/README.md`). Four commands, run on the PC that has the REAPER folder:

- `corpus.py select <takes dir> [--count 40] [--kinds kinds.json] [--out selection.json] [--copy-to <dir>]` measures every
  `.wav` under the folder, skips the silent (peak under -60 dBFS) and the clipped (5 or more samples at 0.999 of full scale), sorts the rest
  into kinds by the tokens of the file name (`palm`, `chord`, `note`, `acoustic`, `solo`, `rhythm`; `--kinds` replaces the table) and takes in turn
  from each kind, so each is covered. A take of no kind only fills what is left. It prints how many fell in each kind and exits 1 when a kind has no take
  (then add tokens with `--kinds`). The thresholds are chosen, not measured on the owner's takes: look at `skipped` in the output
- `corpus.py split <corpus dir>` writes `split.json`: a file goes to `train` when a hash of its name, 0 to 99, is under 70, else to `heldout`.
  A file already in `split.json` keeps its set, so a new file never moves an old one. A reference named `<take stem>__<tone>.wav` takes its take's set
- `corpus.py list <corpus dir> [--train-cases bench/cases/x.json ...] [--jobs jobs.json] [--min-refs 30]` prints each file with its set, length,
  RMS and peak, and exits 1 on a file without a set, a file in both, a name in `split.json` not on disk, a held-out file named in a given case file
  (`di` or `ref`, compared by file name), fewer references than `--min-refs`, or a take with fewer renders than the job has tracks
- `corpus.py reaper-job <selection.json> <template.rpp> <out dir> [--tones Clean,Crunch]` writes one `.rpp` per chosen take and a `jobs.json`. The template is
  a copy of the practice project: its tracks that are named in `--tones` (all, by default) are kept with their FX chains and selected, their own items are
  replaced by the take at position 0, everything else of the project (render settings included) is kept

To render on the PC (not yet tried on it; the first run there confirms each step): copy the practice project, set Render once by hand to
selected tracks as stems with the file name `$project__$track` into `amp-ref/`, and check the plugin on each tone has its time effects off.
Then `python scripts/corpus.py reaper-job selection.json template.rpp jobs/`, and for each project `reaper.exe -nosplash -renderproject jobs\<take>.rpp`
(REAPER may need to be closed first). Finish with `split` and `list --jobs jobs/jobs.json --min-refs 30`.

The ledger is the standing issue "Improvement tracks". The coach writes one comment a week, and each attempt adds one line:
`date | track | hypothesis | pull request or branch | before -> after | kept or dropped`.

## Health

`health.yml` runs `health.sh --sound` every Monday (and by hand with "Run workflow"), adds the line
to `health/history.jsonl` on the `metrics` branch, and comments `health-digest.sh`'s summary on the
issue "Project health". Nothing in it changes `main`.

| Field | What it is |
|-------|------------|
| `flow.wip` | Open issues per state label |
| `flow.merged_7d`, `merged_28d` | Pull requests merged in the last 7 and 28 days |
| `flow.specs_waiting`, `oldest_spec_wait_h` | Open specs, and the hours the oldest has waited since it became a spec |
| `flow.approval_wait_h_median` | Issues done in the last 28 days: median hours from `state:spec` to `state:approved` |
| `flow.build_h_median` | The same issues: median hours from `state:approved` to closed |
| `flow.scout` | `from:scout` issues filed, approved (or built), declined (closed as not planned), and the hit rate approved ÷ decided |
| `ci.main_pass_pct`, `main_red_now` | The last 30 finished `ci.yml` runs on `main`: share green, and whether the latest is red |
| `ci.pr_pass_pct`, `pr_minutes_median` | The last 60 on pull requests: share green, median minutes a run takes |
| `releases` | The last release, days since, and the entries under `Unreleased` in `CHANGELOG.md` |
| `releases.downloads`, `downloads_total` | Every file of every published release with GitHub's download count so far, and their sum |
| `plugins.cpu` | Every `% of a core` line of the reports that time a block, and each amp model playing at 48 kHz from `amp_report`, with the numbers taken out of `what` so weeks compare |
| `plugins.loudness` | Every render of `render_wavs`: integrated loudness (LUFS) and true peak (dB), by ffmpeg's `ebur128` |
| `plugins.tests` | The number of tests in the workspace |

The digest lists under **Look at** what crossed a line: `main` green under 90% of the time or red
now, a spec waiting over a week, changes unreleased more than 30 days after the last release, a
timed line more than 10% dearer than the week before, a render more than 1 LU louder or quieter,
and the release cycle: **release possibly due** when count and age say a release may be due (`/release-prep` checks the content)
(at least one entry under `Unreleased` and 7 or more days since the last release, or 5 or more
entries; it cannot see the content, such as a fix to something that sounds wrong), and **release not reviewed** when the
last release is 7 or more days old and the issue "Release reviews" has no 7-day review of it.
`releases.reviewed` lists the reviews found (`null` when the lookup failed: unknown, so no "not reviewed" line) (`"v0.2.1 7d"`), read from the markers
`<!-- release-review: <tag> <age>d -->` that `/release-review` puts in its comments. The
Monday digest is written before the review runs (04:37 and 07:15 UTC), so on the Monday a release
turns 7 days old the line shows until the review has run; if it is still there a week later, the cycle stalled.

## Release cycle

Two scheduled tasks (CLAUDE.md, "Automation and health") run it, their prompts in
`automation/scheduled-tasks.md` of the project files: the Release Manager (`/release-prep`, Fridays
06:30 UTC) prepares a `release/<version>` pull request when a release is due, with auto-merge off,
and somebody merges it and tags; the Release Analyst (`/release-review`, Mondays 07:15 UTC) writes a
review per release at 7 and 28 days on the issue "Release reviews" and files at most 3 `from:review`
ideas. `scripts/sync-labels.sh` creates the label `from:review`. `xtask/tests/release_cycle.rs`
holds that the skills never tag or approve and that the digest shows the two lines.

