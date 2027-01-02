//! The automation (`docs/agents/automation.md`) keeps the owner's approval: the approval
//! list approves only for him and only open specs, `health.yml` writes only the `metrics` branch,
//! and the skills the scheduled tasks run never approve and stop on `Pause automation`

use std::path::Path;

fn read(path: &str) -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    std::fs::read_to_string(root.join(path)).unwrap().replace("\r\n", "\n")
}

/// A file with every run of whitespace collapsed to one space, for a test that only asks whether a
/// skill's text contains a phrase: the phrase may then be re-wrapped across lines and still match
fn read_flat(path: &str) -> String {
    read(path).split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The jobs of a workflow, each as its text from its name to the next job's
fn jobs(yml: &str) -> Vec<String> {
    let body = &yml[yml.find("\njobs:\n").expect("no jobs")..];
    let mut jobs = Vec::new();
    for line in body.lines().skip(2) {
        if line.starts_with("  ") && !line.starts_with("   ") && line.ends_with(':') {
            jobs.push(String::new());
        }
        if let Some(job) = jobs.last_mut() {
            job.push_str(line);
            job.push('\n');
        }
    }
    jobs
}

/// A build's renders that the pull request cannot hold (the site's shots are not committed) go to
/// `/mnt/project-files/design/<issue>-build/` and the description lists them; `/spec` asks for
/// "listed in the pull request", never "posted on" it (retro on the chord progressions build)
#[test]
fn test_a_builds_renders_go_to_the_build_folder_and_are_listed() {
    for path in [".claude/skills/design/SKILL.md", ".claude/skills/next/SKILL.md"] {
        let flat = read_flat(path);
        assert!(
            flat.contains("/mnt/project-files/design/<issue>-build/"),
            "{path} lost <issue>-build/"
        );
    }
    let design = read_flat(".claude/skills/design/SKILL.md");
    assert!(design.contains("before-<page>-<width>.png"), "/design lost the render names");
    let spec = read_flat(".claude/skills/spec/SKILL.md");
    assert!(
        spec.contains("listed in the pull request"),
        "/spec lost \"listed in the pull request\""
    );
    assert!(
        !spec.contains("Done when includes the renders"),
        "/spec asks for renders \"posted on\" the pull request again"
    );
    let next = read_flat(".claude/skills/next/SKILL.md");
    assert!(
        next.contains("never from a copy of its expression"),
        "the builder's list lost the rule that a page check calls the page's own function"
    );
    assert!(
        next.contains("re-states the page's expression instead of calling it"),
        "the reviewer's rubric lost the finding for a re-stated page expression"
    );
}

/// A failed `Changed files` fails `Test (<os>)` and `Format and clippy` instead of skipping them
/// (a skipped required check counts as passed, and auto-merge goes on while they run)
#[test]
fn test_a_failed_changed_files_fails_the_required_jobs() {
    let ci = read(".github/workflows/ci.yml");
    let ci_jobs = jobs(&ci);
    for name in [
        "Test (windows-latest)",
        "Test (macos-latest)",
        "Test (ubuntu-latest)",
        "Format and clippy",
    ] {
        let job = ci_jobs
            .iter()
            .find(|j| j.contains(&format!("    name: {name}\n")))
            .unwrap_or_else(|| panic!("ci.yml has no job named `{name}`"));
        assert!(
            job.contains("if: ${{ !cancelled() }}"),
            "`{name}` can be skipped when `changes` fails"
        );
        assert!(
            job.contains("needs.changes.result") && job.contains("Changed files passed"),
            "`{name}` lost its step `Changed files passed` reading `needs.changes.result`"
        );
        assert!(
            job.contains("shell: bash"),
            "`{name}`: the step `Changed files passed` is bash, and a Windows runner defaults to PowerShell"
        );
    }
}

/// A test of a spec's numeric criterion asserts it as written, and `/spec` says what a host's
/// undo does to a persisted field (retro #688: a click test with a `+ 0.5` tolerance the spec
/// did not give; undo that restored parameters but not the persisted A/B text)
#[test]
fn test_a_numeric_criterion_is_asserted_as_written_and_undo_of_a_persisted_field_is_said() {
    let next = read_flat(".claude/skills/next/SKILL.md");
    for phrase in [
        "asserts it as the spec writes it",
        "the test holds the measured bound",
        "with a tolerance or alternative the spec does not give",
    ] {
        assert!(next.contains(phrase), "/next lost \"{phrase}\"");
    }
    let spec = read_flat(".claude/skills/spec/SKILL.md");
    assert!(
        spec.contains("an undo puts back parameters, never a persisted field"),
        "/spec **Ids** lost what undo does to a persisted field"
    );
}

/// `Part of` is only for a change of the spec still to build, and a review the spec asks for is run
/// before auto-merge (retro #750: the last milestone said `Part of` with nothing left to build)
#[test]
fn test_a_part_of_pull_request_names_what_is_left_to_build() {
    let text = read(".claude/skills/next/SKILL.md");
    let orchestrator = text.find("## The orchestrator").expect("no orchestrator section");
    let builder = text.find("## The builder").expect("no builder section");
    let reviewer = text.find("## The reviewer").expect("no reviewer section");
    let flat = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    for (who, section, phrase) in [
        (
            "builder",
            &text[builder..reviewer],
            "only for a change of the spec that this pull request leaves to build",
        ),
        ("builder", &text[builder..reviewer], "not a reason for `Part of`"),
        (
            "orchestrator",
            &text[orchestrator..builder],
            "is run before auto-merge, on this pull request",
        ),
        (
            "orchestrator",
            &text[orchestrator..builder],
            "never listed as a Departure or left to a later one",
        ),
        ("reviewer", &text[reviewer..], "names no change of the spec left to build is a finding"),
        // `/track` scores with this rubric, and its pull requests always say `Part of`
        ("reviewer", &text[reviewer..], "A track pull request is exempt"),
    ] {
        assert!(flat(section).contains(phrase), "/next's {who} lost \"{phrase}\"");
    }
}

#[test]
fn test_a_proof_runs_on_the_pull_requests_own_branch_and_a_scratch_branch_is_deleted() {
    let text = read(".claude/skills/next/SKILL.md");
    let builder = &text[text.find("## The builder").expect("no builder section")
        ..text.find("## The reviewer").expect("no reviewer section")];
    let flat = builder.split_whitespace().collect::<Vec<_>>().join(" ");
    for phrase in [
        "own branch",
        "shown again after any later move",
        "`scratch/*` branch is pushed only when it can be deleted",
        "a local test of the step's script",
    ] {
        assert!(flat.contains(phrase), "/next's builder lost \"{phrase}\"");
    }
    let orchestrator = &text[text.find("## The orchestrator").expect("no orchestrator section")
        ..text.find("## The builder").expect("no builder section")];
    let flat = orchestrator.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(
        flat.contains("needs the engineer to delete:"),
        "/next's end-of-run report lost the leftover scratch branch line"
    );
}

/// A take the owner has to record is an issue without a state, closed by him or by the session he
/// gives the take to: it is on his list, and no session picks it up as work. The form is public,
/// so only his own hold work back
#[test]
fn test_a_recording_waits_for_the_owner() {
    let form = read(".github/ISSUE_TEMPLATE/recording.yml");
    assert!(form.contains(r#"labels: ["kind:recording"]"#), "the form sets another label");
    assert!(read("scripts/sync-labels.sh").contains("kind:recording|"), "the label is not synced");
    let script = read("scripts/approvals.sh");
    assert!(
        script.contains("--label kind:recording --author FrankDrebin893"),
        "the list does not show them, or shows anybody's"
    );
    assert!(script.contains("$(waiting; recordings)"), "the list leaves the recordings out");
    let next = read_flat(".claude/skills/next/SKILL.md");
    let never = &next[next.find("- **Never:** an active issue").expect("no Never list")..];
    let never = &never[..never.find("- **Start of a run").expect("the Never list has no end")];
    for rule in
        ["`kind:recording`", "Waits for", "closed as not planned", "it is built with the answer"]
    {
        assert!(never.contains(rule), "`/next` may build past a recording: no `{rule}`");
    }
    let track = read_flat(".claude/skills/track/SKILL.md");
    assert!(
        track.contains("An open `kind:recording` issue that the owner's account opened"),
        "a track is built past a recording, or stopped by anybody's"
    );
}

/// A pull request that removes a constant or a drawn part takes the code only it reached with it,
/// and says what was searched (retro #749: the strip's branch no editor took was left behind)
#[test]
fn test_a_removal_takes_its_dead_code_with_it() {
    let text = read(".claude/skills/next/SKILL.md");
    let builder = &text[text.find("## The builder").expect("no builder section")
        ..text.find("## The reviewer").expect("no reviewer section")];
    let flat = builder.split_whitespace().collect::<Vec<_>>().join(" ");
    for phrase in [
        "deletes the code only reachable through it in the same pull request",
        "the description says what was searched for dead code",
        "the callers of each helper it touched",
    ] {
        assert!(flat.contains(phrase), "/next's builder lost \"{phrase}\"");
    }
}

/// A rule that depends on GitHub's or the runner's behaviour is checked against a real
/// response before it is written
#[test]
fn test_a_rule_on_github_behaviour_is_checked_against_a_real_response() {
    let spec = read_flat(".claude/skills/spec/SKILL.md");
    for phrase in ["a rule that depends on GitHub's behaviour", "a real response"] {
        assert!(spec.contains(phrase), "/spec lost `{phrase}`");
    }
    let next = read_flat(".claude/skills/next/SKILL.md");
    let builder = &next[next.find("## The builder").expect("no builder section")..];
    assert!(
        builder.contains("checked against a real response or run on this pull request"),
        "the builder lost checking a GitHub or runner rule against a real response"
    );
    let track = read_flat(".claude/skills/track/SKILL.md");
    assert!(track.contains("--jq .auto_merge"), "/track step 6 does not read auto-merge back");
}

/// A timing bound in a spec is one a shared runner can show: two measurements of the same run
/// (retro #750: a bound in microseconds on the worst block could not be shown)
#[test]
fn test_a_timing_criterion_is_one_a_shared_runner_can_show() {
    let spec = read_flat(".claude/skills/spec/SKILL.md");
    for phrase in [
        "compares two measurements of the same run",
        "never a bound in microseconds and never the worst block",
        "the median block against the median without the feature",
        "the block that takes the press, against the median ordinary block",
        "`test_closed_gate_and_silence_are_not_slower`",
    ] {
        assert!(spec.contains(phrase), "/spec **Proof** lost \"{phrase}\"");
    }
}

/// A claim names its measurement (retro #677: a range or edge written wider than what was
/// measured, twice in one pull request), and `/spec` evaluates its own formula at the control's
/// ends before posting (the Width spec's formula broke its own bounds)
#[test]
fn test_claims_name_their_measurement_and_a_spec_formula_is_checked_at_its_ends() {
    let next = read_flat(".claude/skills/next/SKILL.md");
    let builder = &next[next.find("## The builder").expect("no builder section")
        ..next.find("## The reviewer").expect("no reviewer section")];
    for phrase in [
        "name the measurement behind each end and each edge",
        "**Claims**",
        "checked again the same way",
        "Write each number in it from the report's output",
    ] {
        assert!(builder.contains(phrase), "the builder lost {phrase:?}");
    }
    let spec = read_flat(".claude/skills/spec/SKILL.md");
    for phrase in [
        "evaluate it with the spec's own constants at each end",
        "never left for the builder to re-derive",
    ] {
        assert!(spec.contains(phrase), "`/spec` lost its formula check {phrase:?}");
    }
}

#[test]
fn test_health_writes_only_the_metrics_branch() {
    let yml = read(".github/workflows/health.yml");
    let pushes: Vec<_> = yml.lines().filter(|l| l.contains("git push")).map(str::trim).collect();
    assert_eq!(pushes, ["git push origin metrics"]);
    for forbidden in ["state:approved", "gh pr ", "pull-requests: write"] {
        assert!(!yml.contains(forbidden), "health.yml contains `{forbidden}`");
    }
}

/// The merge path of every kind of pull request a role opens, and the PC-side rules of `/spec` and
/// `/next`, stay written down
#[test]
fn test_merge_paths_and_pc_work_rules_are_pinned() {
    let next = read_flat(".claude/skills/next/SKILL.md");
    let reviewer = &next[next.find("## The reviewer").expect("no reviewer section")..];
    assert!(
        reviewer.contains("says who reviews it and whether auto-merge goes on")
            && reviewer.contains("`tracks/*/score.sh`"),
        "the reviewer lost its merge-path check"
    );
    assert!(
        reviewer.contains("(`tracks/*/score.sh`, `tracks/*/score.py`,")
            && reviewer.contains("`tracks/*/test-score.py`, `approval-guard.yml`"),
        "the reviewer's files that decide what is scored lost `score.py` or `test-score.py`"
    );
    assert!(
        next.contains("call `list_devices` once")
            && next.contains("on \"Checks on a real machine\""),
        "`/next` lost its device check before PC work"
    );
    let spec = read_flat(".claude/skills/spec/SKILL.md");
    assert!(
        spec.contains("who reviews it") && spec.contains("whether auto-merge goes on"),
        "`/spec` lost its per-kind review and auto-merge line"
    );
    assert!(
        spec.contains("**repo side**")
            && spec.contains("**PC side**")
            && spec.contains("probe to run first on the PC"),
        "`/spec` lost its repo-side and PC-side split or its probe rule"
    );
    let track = read_flat(".claude/skills/track/SKILL.md");
    assert!(
        track.contains("fresh independent reviewer session (never the coach's)")
            && track.contains(
                "`baseline.json`-only coach pull request keeps the light path: auto-merge at once"
            ),
        "`/track` lost who reviews a `score.sh` change or the light path's merge rule"
    );
}

/// A pull request lands on `main`: Accept reads the base before auto-merge, a merge counts only on
/// `main` (the merge event and both sweeps), and the builder and `/track` open with base `main`
#[test]
fn test_next_checks_the_base_before_auto_merge_and_the_merge_on_main() {
    let next = read_flat(".claude/skills/next/SKILL.md");
    let accept = &next[next.find("- **Accept**").expect("no Accept step")..];
    let base = accept.find("base.ref").expect("Accept does not read the base");
    let merge = accept.find("set_auto_merge").expect("Accept names no auto-merge call");
    assert!(base < merge, "Accept turns on auto-merge before it reads the base");
    // A retarget starts no run: Accept gets a fresh one on base `main` and waits for the required
    // checks to have run, not skipped, before auto-merge; never by close-and-reopen or an empty
    // commit
    let before_merge = &accept[..merge];
    for phrase in [
        "update-branch",
        "`Base is main` with `success`",
        "never `skipped`",
        "`Changed files`",
        "`queued` or `in_progress`",
        "/rerun",
        "never push an empty commit",
        "refuses for a conflict, the pull request goes back to the builder to rebase",
        "The verdict carries over to a new head made only by `update-branch`",
    ] {
        assert!(
            before_merge[base..].contains(phrase),
            "Accept lost `{phrase}` between reading the base and turning on auto-merge"
        );
    }
    // Auto-merge goes on while the required checks run, never after them (GitHub refuses a
    // `clean` pull request), and is read back
    assert!(accept.contains("--jq .auto_merge"), "Accept does not read `auto_merge` back");
    assert!(
        !accept.contains("until they have run, wait"),
        "Accept waits for the required checks to finish before auto-merge: GitHub then refuses it"
    );
    // The base check is a job of its own that no required job needs, so a wrong base never
    // skips `Test` or `Format and clippy`; and no `edited` event reruns CI on a title or body edit
    let ci = read(".github/workflows/ci.yml");
    let ci_jobs = jobs(&ci);
    let base_job = ci_jobs
        .iter()
        .find(|job| job.contains("A pull request goes to main"))
        .expect("ci.yml lost the step `A pull request goes to main`");
    assert!(base_job.starts_with("  base:\n"), "the base check left its own job `base`");
    for job in &ci_jobs {
        assert!(
            !job.lines().any(|l| l.trim().starts_with("needs:") && l.contains("base")),
            "a job of ci.yml needs `base`: a wrong base would skip it, and a skipped required check passes"
        );
    }
    let on = &ci[..ci.find("\njobs:\n").unwrap()];
    assert!(!on.contains("edited"), "ci.yml runs on `edited`: a title or body edit would rerun CI");
    for marker in [
        "- **Blocked on a merge is not done.**",
        "- **Sweep, merged sub-issue:**",
        "- **Sweep, finished retro:**",
    ] {
        let start = next.find(marker).unwrap_or_else(|| panic!("no {marker}"));
        let rest = &next[start + marker.len()..];
        let item = &rest[..rest.find(" - **").unwrap_or(rest.len())];
        assert!(
            item.contains("merge-base --is-ancestor") || item.contains("base.ref"),
            "{marker} counts a merge without checking it is on `main`"
        );
    }
    let builder = &next[next.find("## The builder").expect("no builder section")..];
    assert!(
        builder.contains("with base `main`"),
        "the builder lost opening its pull request with base `main`"
    );
    let track = read_flat(".claude/skills/track/SKILL.md");
    assert!(
        track.contains("with base `main`"),
        "`/track` lost opening its pull request with base `main`"
    );
}

#[test]
fn test_next_keeps_the_scope_and_windows_render_rules() {
    let next = read_flat(".claude/skills/next/SKILL.md");
    for rule in ["Left to", "workflow_dispatch", "piano-snapshot-diffs"] {
        assert!(next.contains(rule), "`/next` lost its rule `{rule}`");
    }
    let spec = read_flat(".claude/skills/spec/SKILL.md");
    assert!(spec.contains("Left to others"), "`/spec` lost its `Left to others` line");
}

/// Auto-merge follows a verdict: the Accept step of `/next` names `Verdict: accept` before it names
/// the call that turns auto-merge on
#[test]
fn test_next_reads_the_verdict_before_it_turns_on_auto_merge() {
    let next = read(".claude/skills/next/SKILL.md");
    let accept = &next[next.find("- **Accept**").expect("no Accept step")..];
    let verdict = accept.find("Verdict: accept").expect("Accept names no verdict");
    let merge = accept.find("set_auto_merge").expect("Accept names no auto-merge call");
    assert!(verdict < merge, "Accept turns on auto-merge before it reads the verdict");
}

/// A report that takes minutes is run with `scripts/run-report.sh`, and a new smoothing's click
/// test comes before the filter code
#[test]
fn test_next_runs_long_reports_in_the_background_and_tests_a_smoothing_first() {
    let next = read(".claude/skills/next/SKILL.md");
    let gates = &next[next.find("The reports named in the spec").expect("no reports line")..];
    let line = &gates[..gates.find("\n   - ").unwrap_or(gates.len())];
    assert!(line.contains("scripts/run-report.sh"), "the reports line lost `run-report.sh`");
    assert!(
        next.contains("write its click or step test first, before the filter code"),
        "`/next` lost the click test first"
    );
}

#[test]
fn test_only_the_owner_approves_through_the_list() {
    let yml = read(".github/workflows/approve-specs.yml");
    let approving: Vec<_> = jobs(&yml)
        .into_iter()
        .filter(|job| job.contains("approvals.sh approve") || job.contains("approvals.sh ticked"))
        .collect();
    assert_eq!(approving.len(), 2, "the ticks and the comment approve, nothing else");
    for job in &approving {
        let condition = &job[job.find("if:").expect("an approving job without a condition")
            ..job.find("runs-on").unwrap()];
        assert!(
            condition.contains("== 'FrankDrebin893'"),
            "a job approves without checking that the owner acted:\n{job}"
        );
    }
    assert!(
        !yml.contains("${{ github.event.comment.body }}\n        run"),
        "a comment goes into a script only through env"
    );
}

#[test]
fn test_snapshots_are_regenerated_whole_and_proofs_are_reachable() {
    for path in [
        ".claude/skills/next/SKILL.md",
        ".claude/skills/design/SKILL.md",
        "crates/suite_common/src/ui/STYLE.md",
    ] {
        let flat = read_flat(path);
        assert!(
            !flat.contains("UPDATE_SNAPSHOTS=1 cargo"),
            "{path} tells a builder to type UPDATE_SNAPSHOTS=1 cargo by hand again"
        );
        assert!(
            flat.contains("scripts/update-snapshots.sh"),
            "{path} lost scripts/update-snapshots.sh"
        );
    }
    let next = read_flat(".claude/skills/next/SKILL.md");
    for phrase in [
        "Before the first `cargo` command",
        "for each exemption",
        "shown to fail on such an overlap",
    ] {
        assert!(next.contains(phrase), "/next lost \"{phrase}\"");
    }
    let spec = read_flat(".claude/skills/spec/SKILL.md");
    assert!(spec.contains("names a harness that captures"), "/spec Proof lost the harness line");
}

/// `/spec` reads the comments of the issues it cites, and `/next` makes a deliberately unbuilt
/// change `Part of`
#[test]
fn test_spec_reads_cited_comments_and_next_leaves_unbuilt_changes_part_of() {
    let spec = read(".claude/skills/spec/SKILL.md");
    assert!(
        spec.contains("gh issue view <n> --comments"),
        "`/spec` lost its read of the cited issues' comments"
    );
    let next = read(".claude/skills/next/SKILL.md");
    assert!(
        next.contains("A change left out on purpose")
            && next.contains("the pull request says `Part of #<n>`, not `Closes`"),
        "`/next` lost its `Part of` rule for an unbuilt change"
    );
}

/// `/spec` runs a family's guard tests against a name or a numeric target before it states one
#[test]
fn test_spec_runs_the_guard_tests_before_it_states_a_target() {
    let spec = read_flat(".claude/skills/spec/SKILL.md");
    for rule in ["guard tests", "Never left for the builder", "line number"] {
        assert!(spec.contains(rule), "`/spec` lost its guard-tests rule `{rule}`");
    }
}

/// The orchestrator tells the builder what became of the seed; the builder names the cause of a
/// cold gate
#[test]
fn test_the_brief_says_what_became_of_the_seed() {
    let next = read_flat(".claude/skills/next/SKILL.md");
    for phrase in [
        "`Seed: copied | refused under the floor (<N> GB free) | none (wait exited 1) | not run`",
        "**Cold because:**",
        "`unknown: the brief did not say`",
    ] {
        assert!(next.contains(phrase), "/next lost {phrase:?}");
    }
}

/// `/next`'s builder is told before it builds that a scorecard change comes alone (retro #659): the
/// gate track's first pull request put the scorecard and the bench code together, and
/// `scripts/check-scorecard-alone.sh` refused it
#[test]
fn test_the_builder_brings_a_scorecard_change_alone() {
    let text = read(".claude/skills/next/SKILL.md");
    let builder = &text[text.find("## The builder").expect("no builder section")
        ..text.find("## The reviewer").expect("no reviewer section")];
    let flat = builder.split_whitespace().collect::<Vec<_>>().join(" ");
    for phrase in [
        "`scripts/check-scorecard-alone.sh`",
        "`tracks/<track>/score.sh`",
        "comes in a pull request with no code outside `tracks/`",
        "its own pull request",
        "says in its description which one it follows",
    ] {
        assert!(flat.contains(phrase), "the builder's scorecard line lost {phrase:?}");
    }
}

/// `/next`'s builder greps a replaced value over the whole tree, not a list of folders (retro #676:
/// the per-kind grep missed the `ci.yml` comment naming only `score.sh`), and assigns nobody nor
/// removes the platform's assignee
#[test]
fn test_the_builder_greps_the_whole_tree_and_assigns_nobody() {
    let text = read(".claude/skills/next/SKILL.md");
    let builder = &text[text.find("## The builder").expect("no builder section")
        ..text.find("## The reviewer").expect("no reviewer section")];
    let flat = builder.split_whitespace().collect::<Vec<_>>().join(" ");
    for phrase in [
        "git grep -n -I -F '<old value>'",
        "`.github/`",
        "each old member where it stands alone",
        "names the old values grepped",
        "`git grep -n -w '<name>'` over the whole tree",
        "do not remove an assignee",
    ] {
        assert!(flat.contains(phrase), "the builder lost {phrase:?}");
    }
    for old in
        ["`grep` for the old number in", "`grep` its name across `src/`, `notes/` and the tests"]
    {
        assert!(!flat.contains(old), "the builder's per-kind grep is back: {old:?}");
    }
    let flat_all = text.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(
        flat_all.contains("The brief adds no instruction that contradicts \"The builder\""),
        "step 3 lost its rule that the brief does not contradict the builder"
    );
}

/// A spec that states a rule and lists instances is built to the rule: the builder searches the
/// rule's other wordings and says what it searched (retro of the notes' position claims)
#[test]
fn test_the_builder_searches_a_rules_other_wordings() {
    let next = read_flat(".claude/skills/next/SKILL.md");
    for phrase in [
        "the list and the pattern are where to start, not the scope",
        "the synonyms the spec's **Risks** name",
        "read each hit by hand",
        "a heading **Searched**",
        "A line that proves a rule is met by the rule, not by the pattern",
    ] {
        assert!(next.contains(phrase), "/next lost {phrase:?}");
    }
}

#[test]
fn test_the_list_approves_only_open_specs_and_says_which_run() {
    let script = read("scripts/approvals.sh");
    assert!(script.contains(r#"!= *",state:spec,"*"#), "approves an issue that is not a spec");
    assert!(script.contains("select(.state == \"OPEN\")"), "approves a closed issue");
    assert!(script.contains("approved-by-run: ${RUN_URL"), "the comment `/next` checks is missing");
    let next = read_flat(".claude/skills/next/SKILL.md");
    assert!(
        next.contains("approved-by-run") && next.contains("triggering_actor"),
        "`/next` does not check the run"
    );
}

#[test]
fn test_the_scheduled_skills_never_approve_and_can_be_paused() {
    for skill in ["scout", "specwriter"] {
        let text = read(&format!(".claude/skills/{skill}/SKILL.md"));
        assert!(
            text.contains("`Pause automation`"),
            "/{skill} does not stop on `Pause automation`"
        );
        assert!(text.contains("Never"), "/{skill} does not say what it never does");
        for line in text.lines().filter(|l| l.contains("state:approved")) {
            assert!(
                line.contains("Never") || line.contains("never"),
                "/{skill} may approve: {line}"
            );
        }
    }
}

/// `/spec` tests the rule as approved, not only the pattern, and a named risk gets a line
#[test]
fn test_the_spec_tests_the_rule_not_only_the_pattern() {
    let spec = read_flat(".claude/skills/spec/SKILL.md");
    for phrase in [
        "tests the rule as the owner approved it under **Questions**",
        "the pattern is never the whole of the acceptance",
        "A miss the Risks name must show up as a line of **Done when** or **Proof**",
    ] {
        assert!(spec.contains(phrase), "/spec lost {phrase:?}");
    }
}

/// The tests of this file stand in name order, so two pull requests that each add one do not both
/// add it at the end and conflict (retro #688)
#[test]
fn test_the_tests_stand_in_name_order() {
    let text = read("xtask/tests/automation.rs");
    let mut lines = text.lines();
    let mut names = Vec::new();
    while lines.any(|line| line == "#[test]") {
        let name = lines.find_map(|line| line.strip_prefix("fn ")).expect("a test without a `fn`");
        names.push(name.split('(').next().unwrap());
    }
    let mut sorted = names.clone();
    sorted.sort_unstable();
    if let Some((there, belongs)) =
        names.iter().zip(&sorted).find(|(there, belongs)| there != belongs)
    {
        panic!(
            "`{belongs}` is out of place: move it above `{there}`, never to the end of the file"
        );
    }
}

/// `/track` never approves, stops on `Pause automation`, forbids the builder to edit a scorecard
/// file (`score.sh`, `score.py`, `test-score.py`), sends the evaluator to revise on one and keeps
/// the coach's off auto-merge, and `/next` leaves `track/` pull requests to the evaluator
#[test]
fn test_track_never_approves_and_the_builder_may_not_edit_the_scorecard() {
    let text = read(".claude/skills/track/SKILL.md");
    assert!(text.contains("`Pause automation`"), "/track does not stop on `Pause automation`");
    for line in text.lines().filter(|l| l.contains("state:approved") || l.contains("/approve")) {
        assert!(line.contains("Never") || line.contains("never"), "/track may approve: {line}");
    }
    let coach = &text[text.find("## coach").expect("no coach entry")
        ..text.find("## nightly").expect("no nightly entry")];
    let coach_flat = coach.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(
        coach_flat.contains("the coach always turns on auto-merge on its own pull requests")
            && coach_flat.contains("never goes through `/track evaluate`")
            && coach_flat.contains("fresh independent reviewer session"),
        "the coach lost its rule to always auto-merge, or its reviewer for a scorecard-file change"
    );
    assert!(
        coach_flat.contains(
            "no scorecard file (`score.sh`, `score.py`, `test-score.py`) in a pull request that also changes anything but that track's `baseline.json`"
        ) && coach_flat.contains(
            "changes only the scorecard files (`tracks/<track>/score.sh`, `score.py`, `test-score.py`, nothing else"
        ),
        "the coach's intro or its scorecard fix lost `score.py` or `test-score.py`"
    );
    assert!(
        read_flat("docs/agents/track-tasks.md")
            .contains("always turn on auto-merge on every pull request the coach opens")
            && read_flat("docs/agents/track-tasks.md")
                .contains("never goes through the evaluator's accept path"),
        "the coach prompt lost its auto-merge rule or its scorecard-file reviewer"
    );
    let build = &text[text.find("## build <track>").expect("no build entry")
        ..text.find("## evaluate <pull request>").expect("no evaluate entry")];
    let squash = |t: &str| t.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(
        squash(build).contains(
            "Never edit the scorecard files (`tracks/<track>/score.sh`, `score.py`, `test-score.py`)"
        ),
        "the builder's brief lost its ban on editing a scorecard file"
    );
    let evaluate = &text[text.find("## evaluate <pull request>").expect("no evaluate entry")
        ..text.find("## coach").expect("no coach entry")];
    assert!(
        squash(evaluate).contains(
            "the scorecard files (`tracks/<track>/score.sh`, `score.py`, `test-score.py`). A change to any of them is a `Verdict: revise` at once"
        ),
        "the evaluator lost its revise on a changed scorecard file"
    );
    let flat = read_flat(".claude/skills/next/SKILL.md");
    assert!(
        flat.contains("branch starts with `track/`") && flat.contains("`/track evaluate`"),
        "`/next` lost its hand-off of `track/` pull requests"
    );
    for prompt in ["Højte tracks", "Højte coach"] {
        assert!(read("docs/agents/automation.md").contains(prompt), "automation.md lacks {prompt}");
        assert!(read("docs/agents/track-tasks.md").contains(prompt), "no prompt for {prompt}");
    }
}

#[test]
fn test_waiting_on_the_owner_is_a_label_only_his_own_words_clear() {
    let yml = read(".github/workflows/needs-owner.yml");
    assert!(yml.contains("== 'FrankDrebin893'"), "anyone could clear the label");
    assert!(yml.contains("Generated by [Claude Code]"), "the agent's own comments could clear it");
    assert!(
        yml.contains("!endsWith(github.event.comment.body, 'Generated by [Claude Code]"),
        "the footer must be checked at the end, or an answer that quotes an agent comment is ignored"
    );
    assert!(!yml.contains("state:approved"), "needs-owner.yml must never touch approval");
    assert!(read("scripts/approvals.sh").contains("needs:engineer"), "the list does not show it");
    assert!(read("scripts/sync-labels.sh").contains("needs:engineer"), "the label is not synced");
    let next = read_flat(".claude/skills/next/SKILL.md");
    for rule in ["Part of #<n>", "needs:engineer", "Waits for", "Generated by [Claude Code]"] {
        assert!(next.contains(rule), "`/next` lost its rule `{rule}`");
    }
}
