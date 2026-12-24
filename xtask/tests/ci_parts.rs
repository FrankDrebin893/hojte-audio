//! CI splits the tests over machines (`.github/workflows/test-parts.yml`), `scripts/check.sh` runs
//! them whole. Held here: the parts `ci.yml` asks for are, for each system, all of what the script
//! runs, and the jobs `main`'s protection asks for wait for them

use std::collections::BTreeMap;
use std::path::Path;

fn read(path: &str) -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    std::fs::read_to_string(root.join(path)).unwrap().replace("\r\n", "\n")
}

/// What is wrong with a system's list of parts, if anything
fn missing(parts: &[String]) -> Option<String> {
    // Per suite, its `<k>/<n>`
    let mut split: BTreeMap<&str, Vec<(usize, usize)>> = BTreeMap::new();
    let mut whole = Vec::new();
    for part in parts {
        let Some((suite, share)) = part.split_once(' ') else {
            whole.push(part.as_str());
            continue;
        };
        let share =
            share.split_once('/').and_then(|(k, n)| Some((k.parse().ok()?, n.parse().ok()?)));
        match share {
            Some(share) => split.entry(suite).or_default().push(share),
            None => return Some(format!("`{part}` is not `<suite> <k>/<n>`")),
        }
    }
    if whole != ["the-rest"] {
        return Some(format!("the parts that are not split are {whole:?}"));
    }
    if split.keys().copied().collect::<Vec<_>>() != ["amp", "amp-optimised"] {
        return Some(format!("the split suites are {:?}", split.keys()));
    }
    for (suite, mut shares) in split {
        shares.sort_unstable();
        let count = shares.len();
        if shares != (1..=count).map(|k| (k, count)).collect::<Vec<_>>() {
            return Some(format!("{suite} is split into {shares:?}"));
        }
    }
    None
}

/// The lists in `parts: '[...]'`, with the runner above each
fn lists(ci: &str) -> Vec<(String, Vec<String>)> {
    let mut os = String::new();
    let mut lists = Vec::new();
    for line in ci.lines().map(str::trim) {
        if let Some(name) = line.strip_prefix("os: ") {
            os = name.to_string();
        } else if let Some(list) = line.strip_prefix("parts: '[") {
            let list = list.trim_end_matches("]'").split(", ").map(|part| part.trim_matches('"'));
            lists.push((os.clone(), list.map(String::from).collect()));
        }
    }
    lists
}

#[test]
fn test_every_system_runs_every_part() {
    let lists = lists(&read(".github/workflows/ci.yml"));
    let systems: Vec<&str> = lists.iter().map(|(os, _)| os.as_str()).collect();
    assert_eq!(systems, ["windows-latest", "macos-latest", "ubuntu-latest"]);
    for (os, parts) in &lists {
        assert_eq!(missing(parts), None, "{os}");
    }
}

#[test]
fn test_a_part_left_out_is_found() {
    let list = |parts: &[&str]| parts.iter().map(|part| part.to_string()).collect::<Vec<_>>();
    let all = ["amp 1/2", "amp 2/2", "amp-optimised 1/1", "the-rest"];
    assert_eq!(missing(&list(&all)), None);
    for left_out in 0..all.len() {
        let mut parts = list(&all);
        parts.remove(left_out);
        assert!(missing(&parts).is_some(), "without {}", all[left_out]);
    }
    assert!(missing(&list(&["amp 1/3", "amp 2/3", "amp-optimised 1/1", "the-rest"])).is_some());
    assert!(missing(&list(&["amp 1/2", "amp 1/2", "amp-optimised 1/1", "the-rest"])).is_some());
}

/// The parts together are `cargo test --workspace`, and the amp and the bass on the `optimised`
/// profile: what `check.sh` runs. The crate `the-rest` leaves out is the one the other parts run
#[test]
fn test_the_parts_are_what_the_check_runs() {
    let check = read("scripts/check.sh");
    for whole in ["test --workspace --locked", "test -p amp -p bass --profile optimised --locked"] {
        assert!(check.contains(&format!("step cargo $tc {whole}\n")), "check.sh lost `{whole}`");
    }
    let part = read("scripts/test-part.sh");
    for command in [
        "\"amp \"*) unit_tests -p amp --lib ;;",
        "\"amp-optimised \"*) unit_tests -p amp --lib --profile optimised ;;",
        "beside_the_unit_tests -p amp\n",
        "run --workspace --exclude amp\n",
        "beside_the_unit_tests -p amp --profile optimised\n",
        "run -p bass --profile optimised\n",
        "run \"$@\" --bins --test '*'\n",
        "run \"$@\" --doc\n",
    ] {
        assert!(part.contains(command), "test-part.sh lost `{command}`");
    }
}

/// `Test (<os>)` waits for its system's parts and reads how they ended
#[test]
fn test_the_required_jobs_read_the_parts() {
    let ci = read(".github/workflows/ci.yml");
    for (job, os) in
        [("windows", "windows-latest"), ("macos", "macos-latest"), ("linux", "ubuntu-latest")]
    {
        let start = ci.find(&format!("  test-{job}:\n    name: Test ({os})\n")).expect(os);
        let block = ci[start..].split("\n\n").next().unwrap();
        let needs = block.lines().find(|line| line.trim().starts_with("needs:")).unwrap();
        assert!(needs.contains("changes") && needs.contains(job), "{os}: {needs}");
        assert!(block.contains(&format!("RESULT: ${{{{ needs.{job}.result }}}}")), "{os}");
        assert!(ci.contains(&format!("  {job}:\n    name: {os}\n")), "{os} has no parts");
    }
    // Only the Mac's reads why a part has no result, and only to pass one that never got a Mac
    assert_eq!(ci.matches("scripts/mac-verdict.sh \"$RUN\"").count(), 1);
    assert!(
        ci.contains("RESULT: ${{ needs.scripts.result }}"),
        "nothing reads how the scripts ended"
    );
}
