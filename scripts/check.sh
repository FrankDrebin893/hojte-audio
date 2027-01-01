#!/usr/bin/env bash
# What CI runs (.github/workflows/ci.yml), run here before a push.
#
#   scripts/check.sh            every step of CI: format, clippy, the tests, the amp's tests
#                               optimised. Exits 1 at the first step that fails
#                               when the branch changes only light paths (scripts/light-paths.txt: the page,
#                               markdown, .claude/...) it does what CI does for them: quick, the page's links,
#                               and xtask's tests if a skill changed
#   scripts/check.sh full       every step, whatever the diff
#   scripts/check.sh scope      prints light, skills or full: what the run above would do
#   scripts/check.sh scope-line prints the `== Scope: ...` line a run starts with (full says because of which file)
#   scripts/check.sh quick      the package check, the script modes, the notes and names checks, the long-line check, format and clippy only
#   scripts/check.sh fmt        formats the workspace (cargo fmt --all) with the toolchain CI pins; rewrites files, quick only checks
#   scripts/check.sh deps       installs the Linux packages CI installs that are missing (sudo apt-get, no sudo
#                               as root); quick and the full run only name them when they are missing
#   scripts/check.sh space      only the disk-space check a full run starts with: prints the free space and every worktree's
#                               target/ size, stops under 8 GB (cold target/) or 2 GB (warm); CHECK_MIN_FREE_GB overrides
#   scripts/seed-target.sh copy <worktree>   (a separate script) starts a cold target/ from a copy of the machine's seed
#   scripts/check.sh notes      only that every plugins/amp/notes/*.md is linked from the amp's router and every link exists,
#                               and that no note or amp source claims where an id sits ("the last two ids")
#   scripts/check.sh names      only that every name of the code written in backticks in the plugins' notes, their DESIGN.md and
#                               STYLE.md is in the code, or in scripts/doc-names-allow.txt with a reason; part of quick
#   scripts/check.sh modes      only that every tracked scripts/*.sh is executable in git's index
#   scripts/check.sh long-lines [base]  only that no comment line added in a *.rs file since the merge base of base
#                               (default origin/main) is over 100 characters; part of quick, scripts/test-check-long-lines.sh
#   scripts/check.sh --verbose  (before any mode) the full output of every step, also under an agent: where
#                               CLAUDECODE=1 and CI is not set, a step prints one line (passed, seconds, its log
#                               in target/check-logs) and, when it fails, the failing lines and the log's tail
#                               full and quick end with one line, `CHECK DONE rc=<exit code>`, pass or fail
#   scripts/check.sh hook       the Claude Code PreToolUse hook (.claude/settings.json): the quick
#                               part before a `git commit`, blocking the commit when it fails
#                               in the tree the commit is made in (a worktree's own, not this checkout's)
#   scripts/check.sh edit-hook  the second PreToolUse hook: refuses a heredoc rewrite (python, cat >, tee) of a tracked
#                               file with exit 2, "use Edit or Write"; anything else, and any error of its own, exits 0
#
# On Linux it first says which of the packages CI installs are missing. Format and clippy run on
# the Rust that ci.yml pins when rustup has it, as CI does; otherwise it says so and uses the default.
# Runs from Git Bash on Windows too.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"
ci=.github/workflows/ci.yml

# The packages CI installs on Linux, read from ci.yml so they are listed in one place.
linux_packages() {
    grep -m1 'apt-get install -y' "$ci" | sed 's/.*apt-get install -y//'
}

check_linux_packages() {
    [[ "$(uname -s)" == Linux ]] || return 0
    command -v dpkg-query > /dev/null || {
        echo "Not a Debian-like system: make sure the equivalents of these are installed:$(linux_packages)"
        return 0
    }
    local missing=()
    for p in $(linux_packages); do
        dpkg-query -W -f='${Status}' "$p" 2> /dev/null | grep -q 'install ok installed' || missing+=("$p")
    done
    if ((${#missing[@]})); then
        echo "Missing Linux packages, which the build needs:" >&2
        echo "  sudo apt-get install -y ${missing[*]}" >&2
        echo "  or: scripts/check.sh deps" >&2
        exit 1
    fi
}

# Installs the packages CI installs that are missing (sudo unless already root). Never run on its own by
# another mode: an unasked apt-get before every commit would be a surprise.
deps() {
    if [[ "$(uname -s)" != Linux ]] || ! command -v apt-get > /dev/null; then
        echo "scripts/check.sh deps: needs a Debian-like Linux with apt-get" >&2
        exit 1
    fi
    local missing=() sudo=""
    for p in $(linux_packages); do
        dpkg-query -W -f='${Status}' "$p" 2> /dev/null | grep -q 'install ok installed' || missing+=("$p")
    done
    if ((${#missing[@]} == 0)); then
        echo "== All of CI's Linux packages are installed"
        return 0
    fi
    if [[ "$(id -u)" != 0 ]]; then
        command -v sudo > /dev/null || {
            echo "scripts/check.sh deps: not root and no sudo; install as root: apt-get install -y ${missing[*]}" >&2
            exit 1
        }
        sudo=sudo
    fi
    step $sudo apt-get update -qq
    DEBIAN_FRONTEND=noninteractive step $sudo apt-get install -y -qq --no-install-recommends "${missing[@]}"
}

# The toolchain of the lint job ("dtolnay/rust-toolchain@1.100"), as `+1.100` if rustup has it.
lint_toolchain() {
    local version
    version="$(grep -o 'rust-toolchain@[0-9][0-9.]*' "$ci" | head -1 | cut -d@ -f2)"
    if [[ -n "$version" ]] && rustup run "$version" rustc --version > /dev/null 2>&1; then
        echo "+$version"
    else
        echo "Rust $version, which CI lints with, is not installed (rustup toolchain install $version" \
            "--component rustfmt clippy); format and clippy run on the default toolchain, whose clippy may" \
            "report lints CI does not" >&2
    fi
}

# The toolchain of the test jobs (the same pin: the default one, 1.93 on a cloud image, crashes the amp's tests), as
# `+1.100` if rustup has it; otherwise a notice on stderr and the default toolchain runs the tests (issue 541).
test_toolchain() {
    local version
    version="$(grep -o 'rust-toolchain@[0-9][0-9.]*' "$ci" | head -1 | cut -d@ -f2)"
    if [[ -n "$version" ]] && rustup run "$version" rustc --version > /dev/null 2>&1; then
        echo "+$version"
    else
        echo "Rust $version, which CI tests with, is not installed (rustup toolchain install $version);" \
            "the tests run on the default toolchain, which may crash where CI's does not" >&2
    fi
}

# The macOS package's script test needs `cpio`, which Windows and some cloud images lack. Skipped there with a
# notice so the later steps run; never skipped in CI (CI is set), where a missing `cpio` must fail.
macos_pkg_step() {
    if ! command -v cpio > /dev/null 2>&1 && [[ -z "${CI:-}" ]]; then
        echo "== scripts/test-macos-pkg.sh skipped: cpio is not installed (CI runs it)"
        return 0
    fi
    step bash scripts/test-macos-pkg.sh
}

# Quiet mode, for an agent (issue 376): Claude Code sets CLAUDECODE=1 in its shell. A step then keeps its
# output in a log and prints one line; a person's terminal, CI (CI is set) and --verbose / CHECK_VERBOSE=1
# print everything as before.
quiet_steps() {
    [[ "${CLAUDECODE:-}" == 1 && -z "${CI:-}" && "${CHECK_VERBOSE:-}" != 1 ]]
}

# The expected times of the long steps, in minutes, written once: the start line of a step (STEP_EXPECT) and the
# cold-target message both read them. Measured in scripts/README.md, Testing; "about", since the suite grows.
EXPECT_TEST_WARM_MIN=5
EXPECT_OPT_WARM_MIN=5
EXPECT_COLD_MIN=30

step_number=0

# The log of a quiet step: <log dir>/NN-<the command, as a slug>.log. The log dir is target/check-logs (not committed).
step_log() {
    local slug
    slug="$(printf '%s' "$*" | tr -c 'A-Za-z0-9.\n' '-' | tr -s '-' | cut -c1-40)"
    printf '%s/%02d-%s.log' "${CHECK_LOG_DIR:-target/check-logs}" "$step_number" "${slug#-}"
}

# One extra line when a failed step's log holds cargo's lock-file error (a dependency changed without `cargo update`).
lock_hint() {
    if grep -q 'needs to be updated but --locked was passed' "$1"; then
        echo "Cargo.lock is out of date: run cargo update -p <package> --offline (the package you changed), then run the gate again" >&2
    fi
}

# Stops at the first failure itself: `set -e` does not hold inside the hook's `if`.
# An optional STEP_EXPECT text (set on the line before the call, the step clears it) is the step's expected time: printed with the start line, which
# a quiet step otherwise does not have.
step() {
    local expect=""
    [[ -z "${STEP_EXPECT:-}" ]] || expect=" (expected ${STEP_EXPECT})"
    STEP_EXPECT=
    if ! quiet_steps; then
        echo "== $*$expect"
        local vlog
        vlog="$(mktemp)"
        if ! "$@" 2>&1 | tee "$vlog"; then
            echo "== Failed: $*" >&2
            lock_hint "$vlog"
            rm -f "$vlog"
            exit 1
        fi
        rm -f "$vlog"
        return 0
    fi
    local log started
    step_number=$((step_number + 1))
    log="$(step_log "$@")"
    mkdir -p "$(dirname "$log")"
    [[ -z "$expect" ]] || echo "== $*$expect"
    started=$SECONDS
    if "$@" > "$log" 2>&1; then
        echo "== $*: passed in $((SECONDS - started)) s, log $log"
    else
        echo "== Failed: $* (after $((SECONDS - started)) s, log $log)" >&2
        echo "-- Failing lines:" >&2
        { grep -E 'FAILED|panicked|error' "$log" || true; } | head -n 40 >&2
        echo "-- Last 60 lines of the log:" >&2
        tail -n 60 "$log" >&2
        lock_hint "$log"
        exit 1
    fi
}

# Every tracked scripts/*.sh has mode 100755 in the index, so it runs without `bash` in front. Read from
# the index (`git ls-files -s`), not the file system, so it holds on Windows too.
script_modes() {
    local bad=0 mode path
    while read -r mode _ _ path; do
        if [[ "$mode" != 100755 ]]; then
            echo "scripts/check.sh: $path is mode $mode, not 100755; fix it with: git update-index --chmod=+x $path" >&2
            bad=1
        fi
    done < <(git ls-files -s -- 'scripts/*.sh')
    ((bad == 0)) || exit 1
    echo "== Every scripts/*.sh is executable"
}

# The amp's router (plugins/amp/CLAUDE.md) and its topic files (plugins/amp/notes/*.md, issue 370): every
# topic file is named in the router, and every `notes/<name>.md` the router names is there.
amp_notes() {
    local dir="${AMP_NOTES_DIR:-plugins/amp}" bad=0 f name router
    router="$dir/CLAUDE.md" # AMP_NOTES_DIR: a copy, for scripts/test-check-notes.sh
    for f in "$dir"/notes/*.md; do
        name="notes/$(basename "$f")"
        if ! grep -Fq "\`$name\`" "$router"; then
            echo "scripts/check.sh: $name is not linked from $router; add it to the index" >&2
            bad=1
        fi
    done
    # shellcheck disable=SC2016 # the backticks are literal: the router writes its links in code spans
    while IFS= read -r name; do
        if [[ ! -f "$dir/$name" ]]; then
            echo "scripts/check.sh: $router names $name, which does not exist" >&2
            bad=1
        fi
    done < <(grep -o '`notes/[A-Za-z0-9_.-]*\.md`' "$router" | tr -d '`' | sort -u)
    # A claim of where an id sits ("the very last id") goes stale with the next id (retro 659): the order is held by
    # the order test in lib.rs and ids.txt, so the notes and the code never say it. A copy without src/ checks the notes.
    local claim='very last|last of all|the last( [a-z]+)? (id|ids|param|parameter|parameters)([^[:alnum:]_]|$)|among the last|last in .?GuitarAmpParams'
    local hit
    local where=("$dir"/notes/*.md)
    [[ -d "$dir/src" ]] && where+=("$dir/src")
    while IFS= read -r hit; do
        echo "scripts/check.sh: $hit" >&2
        echo "  a position claim goes stale with the next id: point to the order test in lib.rs" >&2
        bad=1
    done < <(grep -rniE --include='*.md' --include='*.rs' "$claim" "${where[@]}" || true)
    ((bad == 0)) || exit 1
    echo "== The amp's router and its topic files agree, and claim no id's position"
}

# Every name of the code that the amp's notes and the design documents write in backticks is still in the code (issue 749:
# a rename or a removal leaves the document behind, and a grep for the old wording misses a document that only names the
# thing). Two passes: the names out of the documents, then the words of the tracked files against them, with
# scripts/doc-names-allow.txt taken off. scripts/test-check-doc-names.sh tests it.
#   Read: inline code spans with no whitespace, outside fenced blocks (a span with a space is a command).
#   A name: a word that starts with a letter and is UPPER_CASE, snake_case, CamelCase (two humps or more), or stands right
#   before a `(`. A word that ends in `_` is a prefix and is left alone.
#   Found: a whole word on a line that is no comment (`//` first in a .rs file, `#` first in any other) of a tracked file that
#   is not markdown, the allow list or this check's own test.
doc_names() {
    local allow=scripts/doc-names-allow.txt docs=() doc named report
    while IFS= read -r doc; do
        [[ -f "$doc" ]] && docs+=("$doc")
    done < <(git ls-files -- ':(glob)plugins/*/notes/*.md' ':(glob)plugins/*/DESIGN.md' \
        plugins/amp/CLAUDE.md crates/suite_common/src/ui/STYLE.md)
    if ((${#docs[@]} == 0)); then
        echo "scripts/check.sh: names: none of the documents it reads is there" >&2
        exit 1
    fi
    if [[ ! -f "$allow" ]]; then
        echo "scripts/check.sh: $allow is missing" >&2
        exit 1
    fi
    # `<document>:<line> <name>`. A span may go on over a line's end, and so holds whitespace, so a block (a paragraph, a
    # list item, a table row) is read as one text
    named="$(LC_ALL=C awk '
        function names(span, line,    word, after) {
            while (match(span, /[A-Za-z0-9_]+/)) {
                word = substr(span, RSTART, RLENGTH)
                after = substr(span, RSTART + RLENGTH, 1)
                span = substr(span, RSTART + RLENGTH)
                if (word !~ /^[A-Za-z]/ || word ~ /_$/) continue
                if (after == "(" || word ~ /^[A-Z][A-Z0-9]*_[A-Z0-9_]+$/ || word ~ /^[a-z][a-z0-9]*_[a-z0-9_]+$/ ||
                    word ~ /^[A-Z][A-Za-z0-9]*[a-z0-9][A-Z][A-Za-z0-9]*$/) print file ":" line " " word
            }
        }
        function newlines(s) { return gsub(/\n/, "", s) }
        function flush(    text, line, rest, run, size, span, closed) {
            text = block
            line = first
            while (match(text, /`+/)) {
                size = RLENGTH
                line += newlines(substr(text, 1, RSTART - 1))
                text = substr(text, RSTART + size)
                # The next run of as many backticks ends the span; with none these are only characters
                rest = text
                span = ""
                closed = 0
                while (!closed && match(rest, /`+/)) {
                    run = RLENGTH
                    closed = run == size
                    span = span substr(rest, 1, RSTART - 1 + (closed ? 0 : run))
                    rest = substr(rest, RSTART + run)
                }
                if (!closed) continue
                if (span !~ /[ \t\n]/) names(span, line)
                line += newlines(span)
                text = rest
            }
            block = ""
        }
        FNR == 1 { flush(); file = FILENAME; fence = "" }
        { sub(/\r$/, "") }
        match($0, /^[ \t]*(```+|~~~+)/) {
            mark = substr($0, RSTART + RLENGTH - 1, 1)
            if (fence == "") { flush(); fence = mark; next }
            if (fence == mark) { fence = ""; next }
        }
        fence != "" { next }
        /^[ \t]*$/ { flush(); next }
        /^[ \t]*([-*+]|[0-9]+[.)])[ \t]/ || /^[ \t]*[|#]/ { flush() }
        { if (block == "") { first = FNR; block = $0 } else block = block "\n" $0 }
        END { flush() }
    ' "${docs[@]}")"
    if [[ -z "$named" ]]; then
        echo "== The documents name nothing of the code"
        return 0
    fi
    # Every line goes to awk, which looks the words up: `git grep -w -F -f` with some hundred names takes 14 s, this 1
    report="$({
        git -c grep.lineNumber=false -c grep.column=false grep -I --no-color --full-name '' -- \
            ':!*.md' ":!$allow" ':!scripts/test-check-doc-names.sh' || echo "== failed"
        echo "== names"
        printf '%s\n' "$named"
        echo "== allow"
        cat "$allow"
    } | LC_ALL=C awk -v allow="$allow" '
        $0 == "== failed" { failed = 1; next }
        $0 == "== names" || $0 == "== allow" { part = $2; next }
        part == "" {
            at = index($0, ":")
            path = substr($0, 1, at - 1)
            text = substr($0, at + 1)
            if (path ~ /\.rs$/ ? text ~ /^[ \t]*\/\// : text ~ /^[ \t]*#/) next
            n = split(text, words, /[^A-Za-z0-9_]+/)
            for (i = 1; i <= n; i++) code[words[i]] = 1
            next
        }
        part == "names" { where[++count] = $1; name[count] = $2; if (!($2 in code)) missing[$2] = 1; next }
        {
            row++
            sub(/\r$/, "")
            if ($0 ~ /^[ \t]*(#|$)/) next
            if (NF < 2) print allow ":" row ": " $1 " has no reason; write it after the name"
            if (!($1 in missing)) print allow ":" row ": " $1 " is no longer needed (it is in the code, or no document names it); remove the line"
            allowed[$1] = 1
        }
        END {
            if (failed) print "git grep failed: the names were looked up in only a part of the code, or in none"
            for (i = 1; i <= count; i++) if (name[i] in missing && !(name[i] in allowed)) {
                print where[i] ": `" name[i] "` is not in the code; fix the line, or allow the name with a reason in " allow
            }
        }
    ')"
    if [[ -n "$report" ]]; then
        while IFS= read -r doc; do echo "scripts/check.sh: $doc"; done <<< "$report" >&2
        exit 1
    fi
    echo "== Every name of the code in the amp's notes and the design documents is in the code"
}

# A comment line added in this change is at most 100 characters (retro 677: rustfmt.toml does not wrap comments, so a
# 151-character line went through two reviews). Only lines added against the base count: the merge base of $1 (a sha or
# ref, as CI passes it) or of ${CHECK_BASE:-origin/main}; committed, uncommitted and untracked *.rs files all count. A
# line counts when it holds a comment: trimmed it starts with //, or it holds a // with an even number of " before it.
# Characters, not bytes: UTF-8 continuation bytes are dropped before the count, so Git Bash on Windows counts the same.
long_lines() {
    local ref="${1:-${CHECK_BASE:-origin/main}}" base added hits f
    base="$(git merge-base "$ref" HEAD 2> /dev/null)" ||
        base="$(git rev-parse --verify --quiet "$ref^{commit}" 2> /dev/null)" || base=""
    if [[ -z "$base" ]]; then
        echo "== No base to compare with: skipping the long-line check"
        return 0
    fi
    # On its own, so that a diff that fails is not read as one without lines: CI's checkout fetches the contents then
    if ! added="$(git diff -U0 --no-color --no-ext-diff --src-prefix=a/ --dst-prefix=b/ "$base" -- '*.rs')"; then
        echo "check.sh: git diff against $base failed: the long-line check did not run" >&2
        return 1
    fi
    hits="$({
        printf '%s\n' "$added"
        while IFS= read -r f; do
            [[ -f "$f" ]] || continue
            printf '+++ b/%s\n@@ -0,0 +1 @@\n' "$f"
            sed 's/^/+/' "$f"
        done < <(git ls-files --others --exclude-standard -- '*.rs')
    } | LC_ALL=C awk '
        /^\+\+\+ / { file = substr($0, 7); next }
        /^@@ / { split($3, a, ","); line = substr(a[1], 2) + 0; next }
        /^\+/ {
            s = substr($0, 2)
            sub(/\r$/, "", s)
            n = s
            gsub(/[\200-\277]/, "", n)
            len = length(n)
            if (len > 100 && is_comment(s)) printf "%s:%d: %d characters\n", file, line, len
            line++
        }
        function is_comment(s,    t, i, q, c) {
            t = s
            sub(/^[ \t]+/, "", t)
            if (substr(t, 1, 2) == "//") return 1
            gsub(/\\\\/, "", s)
            gsub(/\\"/, "", s)
            q = 0
            for (i = 1; i < length(s); i++) {
                c = substr(s, i, 1)
                if (c == "\"") q++
                else if (c == "/" && substr(s, i + 1, 1) == "/" && q % 2 == 0) return 1
            }
            return 0
        }
    ')"
    if [[ -n "$hits" ]]; then
        {
            echo "scripts/check.sh: comment lines over 100 characters added since ${base:0:12}:"
            while IFS= read -r f; do echo "  $f"; done <<< "$hits"
            echo "  wrap the comment at 100 characters (\`rustfmt.toml\` does not wrap comments)"
        } >&2
        exit 1
    fi
    echo "== No added comment line is over 100 characters"
}

# What a run did not do here, for the last line of `full`: site_data and site_browser append to it where they skip.
skipped_steps=()

# ` (skipped here: a, b; CI runs it)` when something was skipped, nothing otherwise, so a gate line cannot cite a step that
# did not run.
skipped_note() {
    ((${#skipped_steps[@]} > 0)) || return 0
    local IFS=,
    local list="${skipped_steps[*]}"
    printf ' (skipped here: %s; CI runs it)' "${list//,/, }"
}

# The page's data checks (plain Node, no packages): the guitar chord atlas's fingerings and the chord
# progressions tool's theory (issue 533). Skipped, with a line saying so, where Node is not installed.
site_data() {
    if ! command -v node > /dev/null; then
        echo "== Node is not installed: skipping scripts/check-guitar-chords.js, scripts/check-progressions.js and scripts/check-strumming.js"
        skipped_steps+=(scripts/check-guitar-chords.js scripts/check-progressions.js scripts/check-strumming.js)
        return 0
    fi
    step node scripts/check-guitar-chords.js
    step node scripts/check-progressions.js
    step node scripts/check-strumming.js
}

# The page's tools in a real browser (issue 558): scripts/check-site-tools.js. Skipped, with a line saying so, where Node,
# playwright-core or a Chromium is missing (its --probe says exit 3); never skipped in CI (CI is set), where a missing
# piece must fail.
site_browser() {
    local why=0
    if command -v node > /dev/null; then
        node scripts/check-site-tools.js --probe > /dev/null 2>&1 || why=$?
    else
        why=3
    fi
    if ((why == 3)) && [[ -z "${CI:-}" ]]; then
        echo "== Node, playwright-core or Chromium is not installed: skipping scripts/check-site-tools.js"
        skipped_steps+=(scripts/check-site-tools.js)
        return 0
    fi
    step node scripts/check-site-tools.js
}

# Every track's scorecard tests (scripts/test-tracks.sh). A track it skips here for a missing Python package (CI
# installs them) is named on the last line, like the page's checks above.
tracks_tests() {
    local t
    for t in $(bash scripts/test-tracks.sh --skips); do
        skipped_steps+=("$t")
    done
    step bash scripts/test-tracks.sh
}

# Formats the workspace with the toolchain CI checks it with (issue 518). Unlike `quick`, which only checks, this
# rewrites files.
fmt() {
    local tc
    tc="$(lint_toolchain)"
    # $tc is `+1.100` or empty, so it stays unquoted
    # shellcheck disable=SC2086
    cargo $tc fmt --all
}

quick() {
    local tc
    check_linux_packages
    script_modes
    amp_notes
    doc_names
    long_lines
    site_data
    site_browser
    tc="$(lint_toolchain)"
    # $tc is `+1.100` or empty, so it stays unquoted
    # shellcheck disable=SC2086
    step cargo $tc fmt --all --check
    # shellcheck disable=SC2086
    step cargo $tc clippy --workspace --all-targets --locked -- -D warnings
}

# What a run has to do, from the files this branch changes against origin/main (CHECK_BASE, to test it):
#   light   only light paths (scripts/light-paths.txt, the list the `changes` job of ci.yml reads too)
#   skills  light, and some of it under .claude/skills/, which xtask's tests read, or xtask's own test files
#           (scripts/xtask-test-paths.txt: read here only, never by ci.yml, whose Test runs in full for a .rs file)
#   full    anything else, no diff, or no base to compare with
# Committed, uncommitted and untracked files all count.
scope() {
    local base files rest
    [[ "${1:-}" == full ]] && {
        echo full
        return 0
    }
    base="$(git merge-base "${CHECK_BASE:-origin/main}" HEAD 2> /dev/null)" || {
        echo full
        return 0
    }
    files="$({
        git diff --name-only "$base"
        git ls-files --others --exclude-standard
    } | sort -u)"
    if [[ -z "$files" ]]; then
        echo full
        return 0
    fi
    rest="$(printf '%s\n' "$files" | grep -vEf scripts/light-paths.txt -f scripts/xtask-test-paths.txt || true)"
    if [[ -n "$rest" ]]; then
        echo full
    elif printf '%s\n' "$files" | grep -qEf scripts/xtask-test-paths.txt -e '^\.claude/skills/'; then
        echo skills
    else
        echo light
    fi
}

# The first line of a run: the scope, and for full why (the first changed file that is neither a light path nor an
# xtask test, or no diff, or no base). Shares scope()'s reading of the diff.
scope_line() {
    local kind base first
    kind="$(scope "${1:-}")"
    if [[ "$kind" != full ]]; then
        echo "== Scope: $kind"
        return 0
    fi
    if [[ "${1:-}" == full ]]; then
        echo "== Scope: full because it was forced (scripts/check.sh full)"
        return 0
    fi
    base="$(git merge-base "${CHECK_BASE:-origin/main}" HEAD 2> /dev/null)" || {
        echo "== Scope: full because no base to compare with"
        return 0
    }
    first="$({
        git diff --name-only "$base"
        git ls-files --others --exclude-standard
    } | sort -u | grep -vEf scripts/light-paths.txt -f scripts/xtask-test-paths.txt | head -n 1 || true)"
    echo "== Scope: full because ${first:-no diff}"
}

# Prints one line per target/ directory of the main checkout and every worktree, largest first, then the total
# (`du -sk`, no network): what to free first, without reading du by hand.
list_worktree_targets() {
    local path kb total=0 rows=""
    while IFS= read -r path; do
        [[ -d "$path/target" ]] || continue
        kb="$(du -sk "$path/target" 2> /dev/null | awk '{print $1}')"
        [[ "$kb" =~ ^[0-9]+$ ]] || continue
        total=$((total + kb))
        rows+="$kb $path/target"$'\n'
    done < <(git worktree list --porcelain 2> /dev/null | sed -n 's/^worktree //p')
    echo "== target/ directories of the worktrees, largest first:"
    if [[ -z "$rows" ]]; then
        echo "   (none)"
        return 0
    fi
    printf '%s' "$rows" | sort -rn | awk '{ k = $1; sub(/^[0-9]+ /, ""); printf "  %5.1f GB  %s\n", k / 1024 / 1024, $0 }'
    awk -v k="$total" 'BEGIN { printf "  %5.1f GB  total\n", k / 1024 / 1024 }'
}

# Prints the free disk space of the checkout's file system and stops under a floor: a full build fills a disk
# mid-test otherwise (every issue with a target directory of its own did exactly that). The floor is 8 GB when the
# checkout's target/ is cold (no debug/deps) and 2 GB when it is warm. One cold build is 2 to 7 GB, with its .rmeta
# and incremental data; an incremental rebuild needs little. CHECK_MIN_FREE_GB overrides both. The sizes of every
# worktree's target/ are printed when it stops, and ($1 = list, the `space` mode) also when it does not.
check_disk_space() {
    local kind=warm floor_gb=2 min_kb avail_kb gb
    if target_is_cold "$root/target"; then kind=cold floor_gb=8; fi
    if [[ "${CHECK_MIN_FREE_GB:-}" =~ ^[0-9]+$ ]]; then floor_gb="$CHECK_MIN_FREE_GB"; fi
    min_kb=$((floor_gb * 1024 * 1024))
    avail_kb="$(df -Pk "$root" 2> /dev/null | awk 'NR==2 {print $4}')"
    if [[ ! "$avail_kb" =~ ^[0-9]+$ ]]; then
        echo "== Free disk space: unknown (df gave no number), going on"
        return 0
    fi
    gb="$(awk -v k="$avail_kb" 'BEGIN { printf "%.1f", k / 1024 / 1024 }')"
    echo "== Free disk space: $gb GB free (floor $floor_gb GB, target/ $kind)"
    if ((avail_kb < min_kb)); then
        {
            echo "scripts/check.sh: only $gb GB free, a $kind target/ needs $floor_gb GB or more. Free some first:"
            list_worktree_targets
            echo "  - the largest first: cargo clean in your own worktree (a build uses its worktree's own target/, never a directory another session can name)"
            echo "  - a worktree whose branch is merged: git worktree remove <path>"
            echo "  - cargo's cache: rm -rf ~/.cargo/registry/cache"
            echo "  - a person whose disk is large: CHECK_MIN_FREE_GB=<n> scripts/check.sh"
        } >&2
        exit 1
    fi
    if [[ "${1:-}" == list ]]; then list_worktree_targets; fi
}

# Succeeds when the target directory ($1) is cold: no debug/deps, so the test step compiles everything. The one
# test check_cold_target and check_disk_space share.
target_is_cold() { [[ ! -d "$1/debug/deps" ]]; }

# Says whether the target directory ($1) is cold. Only prints.
check_cold_target() {
    if ! target_is_cold "$1"; then
        echo "== Target directory is warm"
    else
        echo "== Target directory is cold: the test step compiles the whole workspace from scratch (about ${EXPECT_COLD_MIN} minutes in a cloud session)."
        echo "   For a change confined to some crates: scripts/check.sh quick, then cargo test -p <touched crates>; CI's Test is the proof of the rest."
    fi
}

# Prints the target directory in use and how many other cargo processes run, and stops when CARGO_TARGET_DIR
# points outside the checkout: two sessions naming one directory fight over cargo's build lock (a 45-minute
# gate). CHECK_SHARED_TARGET=1 is for a person whose machine is theirs alone, and for a cloud session whose
# environment presets a warm CARGO_TARGET_DIR (`check.sh target` says warm, no other cargo process runs).
check_target_dir() {
    local target="${CARGO_TARGET_DIR:-$root/target}" abs
    if [[ "$target" == /* ]]; then abs="$target"; else abs="$PWD/$target"; fi
    abs="$(realpath -m "$abs" 2> /dev/null || echo "$abs")"
    echo "== Target directory: $abs"
    if command -v pgrep > /dev/null; then
        echo "== Other cargo processes running: $(pgrep -x cargo | wc -l | tr -d ' ')"
    fi
    check_cold_target "$abs"
    if [[ -n "${CARGO_TARGET_DIR:-}" && "$abs" != "$root" && "$abs" != "$root"/* && "${CHECK_SHARED_TARGET:-}" != 1 ]]; then
        {
            echo "scripts/check.sh: CARGO_TARGET_DIR is $abs, outside this checkout ($root)."
            echo "  Another session can name the same directory and hold cargo's build lock for the whole gate."
            echo "  Fix: unset CARGO_TARGET_DIR (the checkout's own target/ is used)."
            echo "  On a machine that is yours alone, or in a cloud session whose preset target is warm and no other"
            echo "  cargo process runs: CHECK_SHARED_TARGET=1 scripts/check.sh"
        } >&2
        exit 1
    fi
}

full() {
    local kind tc
    scope_line "${1:-}"
    kind="$(scope "${1:-}")"
    if [[ "$kind" != full ]]; then
        echo "== Only light paths changed against origin/main: the same as CI, no Rust tests (scripts/check.sh full forces them)"
        quick
        step bash scripts/page-check.sh links
        step bash scripts/test-check-site-tools.sh
        [[ "$kind" == skills ]] && step cargo test -p xtask --locked
        echo "== All of CI's steps for this change pass$(skipped_note)"
        return 0
    fi
    check_target_dir
    check_disk_space
    quick
    STEP_EXPECT="about ${EXPECT_TEST_WARM_MIN} min warm, about ${EXPECT_COLD_MIN} min cold"
    tc="$(test_toolchain)"
    # $tc is `+1.100` or empty, so it stays unquoted
    # shellcheck disable=SC2086
    step cargo $tc test --workspace --locked
    # The clippers' two-at-a-time path is only compiled in optimised x86-64 builds, and the bass's
    # cost bound only means something optimised
    STEP_EXPECT="about ${EXPECT_OPT_WARM_MIN} min warm, about ${EXPECT_COLD_MIN} min cold"
    # shellcheck disable=SC2086
    step cargo $tc test -p amp -p bass --profile optimised --locked
    [[ "$(uname -s)" == Linux ]] && step bash scripts/test-linux-install.sh
    macos_pkg_step
    step bash scripts/test-pin-nih-plug.sh
    step bash scripts/test-check-light.sh
    step bash scripts/test-check-space.sh
    step bash scripts/test-seed-target.sh
    step bash scripts/test-check-target.sh
    step bash scripts/test-check-notes.sh
    step bash scripts/test-check-doc-names.sh
    step bash scripts/test-check-long-lines.sh
    step bash scripts/test-check-site-tools.sh
    step bash scripts/test-check-quiet.sh
    step bash scripts/test-check-fmt.sh
    step bash scripts/test-check-toolchain.sh
    step bash scripts/test-page-hook.sh
    step bash scripts/test-wait-check.sh
    step bash scripts/test-mac-verdict.sh
    step bash scripts/test-rerun-unacquired.sh
    step bash scripts/test-run-report.sh
    step bash scripts/test-snapshot-diff.sh
    step bash scripts/test-update-snapshots.sh
    step bash scripts/test-edit-hook.sh
    step bash scripts/test-scorecard.sh
    step bash scripts/test-test-shard.sh
    tracks_tests
    step python3 -I scripts/test-corpus.py
    echo "== All of CI's steps pass$(skipped_note)"
}

# Claude Code passes the tool call (Bash or PowerShell) as JSON on stdin; only a `git commit`
# (or `git -C <dir> commit`) is checked, not `git commit-tree`. Exit 2 blocks the commit and hands
# what failed back to the agent.
#
# The tree that is checked is the one the commit is made in: `git -C <dir>` when the command names
# one, otherwise the tool's working directory (`cwd`). A session in a worktree has this script's
# own checkout as its project directory, and that one may hold another branch altogether.
hook() {
    local input out dir top
    export CHECK_VERBOSE=1 # the output is reported only on a failure, and its tail is cut below
    input="$(cat)"
    grep -Eq '"command".*git( +-C +[^ ]+)? +commit([^-a-z]|$)' <<< "$input" || exit 0
    dir="$(sed -nE 's/.*"command".*git +-C +\\?"?([^ "\\]+).* +commit([^-a-z].*|$)/\1/p' <<< "$input" | head -1)"
    [[ -n "$dir" ]] || dir="$(sed -nE 's/.*"cwd" *: *"(([^"\\]|\\.)*)".*/\1/p' <<< "$input" | head -1)"
    dir="${dir//\\\\//}" # JSON writes a Windows path's backslash twice; Git Bash takes D:/a/b
    if [[ -n "$dir" ]] && top="$(git -C "$dir" rev-parse --show-toplevel 2> /dev/null)" &&
        [[ -f "$top/scripts/check.sh" && -f "$top/$ci" ]]; then
        cd "$top"
    fi
    if ! out="$(quick 2>&1)"; then
        {
            echo "scripts/check.sh quick failed in $PWD, so the commit was stopped. Fix this, then commit again"
            echo "(\`scripts/check.sh fmt\` fixes the format):"
            echo "$out" | tail -n 60
        } >&2
        exit 2
    fi
}

if [[ "${1:-}" == --verbose ]]; then
    export CHECK_VERBOSE=1
    shift
fi

# The second PreToolUse hook (.claude/settings.json, issue 512): refuses a heredoc rewrite of a tracked file, a python
# heredoc whose body writes a file, or `cat >`/`tee` with a heredoc, aimed at a path `git ls-files` lists in the tool's
# working directory. Exit 2 hands "use Edit or Write" back; everything else exits 0, and so does an error of its
# own (no jq, no git, no input): it never blocks anything it cannot read. scripts/test-edit-hook.sh tests it.
edit_hook() {
    local input cmd dir list p esc
    command -v jq > /dev/null 2>&1 || exit 0
    input="$(cat)" || exit 0
    cmd="$(jq -r '.tool_input.command // empty' <<< "$input" 2> /dev/null)" || exit 0
    [[ "$cmd" == *"<<"* ]] || exit 0
    dir="$(jq -r '.cwd // empty' <<< "$input" 2> /dev/null)" || exit 0
    [[ -n "$dir" ]] || dir="$PWD"
    list="$(git -C "$dir" ls-files 2> /dev/null)" || exit 0
    [[ -n "$list" ]] || exit 0
    local python_write=0 cat_write=0
    if grep -Eq 'python3?([ ]+-[A-Za-z]+)*[ ]+(-[ ]+)?<<' <<< "$cmd" &&
        grep -Eq 'write_text\(|\.write\(|open\([^)]*[,][ ]*[^)]*["'"'"'][wax][bt+]*["'"'"']' <<< "$cmd"; then
        python_write=1
    fi
    while IFS= read -r p; do
        [[ -n "$p" && "$cmd" == *"$p"* ]] || continue
        if ((python_write)); then
            cat_write=1
        else
            esc="$(sed -e 's/[][\.*^$+?(){}|/]/\\&/g' <<< "$p")"
            if grep -Eq "(cat[ ]+>>?|tee([ ]+-a)?)[ ]+[\"']?(\./)?$esc([\"' ;|&]|\$)" <<< "$cmd"; then
                cat_write=1
            fi
        fi
        ((cat_write)) && break
    done <<< "$list"
    if ((cat_write)); then
        echo "use Edit or Write; a heredoc rewrite of a tracked file is refused ($p)" >&2
        exit 2
    fi
    exit 0
}

# Runs a gate ($@) and ends with one line on stdout whatever happens, a pass, a failed step or a stop at the disk or
# target check: `CHECK DONE rc=<exit code>`. A run started in the background and redirected to a file is waited on
# with `scripts/wait-check.sh <file>` (.claude/skills/next/SKILL.md, "The builder", "Commands in the worktree"). The exit
# code is unchanged.
# Only the modes that run a gate use it: `scope` is parsed by other scripts, `hook` reports to the commit hook.
gate() {
    trap 'echo "CHECK DONE rc=$?"' EXIT
    "$@"
}

case "${1:-}" in
"") gate full ;;
full) gate full full ;;
scope) scope "${2:-}" ;;
scope-line) scope_line "${2:-}" ;;
quick) gate quick ;;
modes) script_modes ;;
notes) amp_notes ;;
names) doc_names ;;
long-lines) long_lines "${2:-}" ;;
space) check_disk_space list ;;
target) check_target_dir ;;
deps) deps ;;
hook) hook ;;
fmt) fmt ;;
edit-hook) edit_hook ;;
test-toolchain) test_toolchain ;; # what the test steps are prefixed with, what scripts/test-check-toolchain.sh runs
site-browser) # the page's browser check on its own and then the note it adds to the last line, what scripts/test-check-site-tools.sh runs
    site_browser
    echo "note:[$(skipped_note)]"
    ;;
skipped-note) echo "note:[$(skipped_note)]" ;; # the note with nothing skipped: empty
macos-pkg-step) macos_pkg_step ;; # the macOS package step on its own, likewise
step) # one step on its own, what scripts/test-check-quiet.sh runs
    shift
    step "$@"
    ;;
gate-step) # one step on its own inside `gate`, what scripts/test-check-quiet.sh runs to test the last line
    shift
    gate step "$@"
    ;;
*)
    echo "usage: scripts/check.sh [--verbose] [full|quick|scope|modes|notes|names|long-lines [base]|space|deps|hook|edit-hook|fmt]" >&2
    exit 64
    ;;
esac
