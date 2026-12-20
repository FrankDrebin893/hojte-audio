# Prompts of the improvement loop's scheduled tasks

The two scheduled tasks of the improvement loop (`docs/agents/automation.md`) are created on claude.ai by the owner, who pastes
the prompt below into each one. A task's prompt is not read from this repository: when a prompt here changes, the task
needs the new text pasted in. Each prompt only starts `/track` (`.claude/skills/track/SKILL.md`), which holds the rules.

## Højte tracks

Nightly, in the Builder's slot after its run. Model: the same as the Builder's.

```text
Work in the repository FrankDrebin893/hojte-audio. If an open issue titled "Pause automation" exists, stop at once with one
line saying so. Otherwise run the skill /track with the argument "nightly". Follow it exactly: it reads the coach's latest plan,
takes the first track that is not asleep and then the second at most, starts a fresh session for each build and a fresh one for
each evaluation, and never builds or evaluates in this session. Never set state:approved, never comment /approve, never merge
by hand, never name a person. End with a short report that names each pull request by its title and link, gives its verdict, and
says whether anything needs the engineer and exactly what.
```

## Højte coach

Sunday morning. Model: the account's default.

```text
Work in the repository FrankDrebin893/hojte-audio. If an open issue titled "Pause automation" exists, stop at once with one
line saying so. Otherwise run the skill /track with the argument "coach". Follow it exactly: it reads the ledger on the issue
"Improvement tracks", moves dropped hypotheses to each track's "Don't try again", spot-checks one kept change per track for
gaming, refreshes the baselines, posts the "Plan" comment on the ledger issue, and runs /retrospective on a week that had a
revise. It changes no DSP, and no scorecard file (score.sh, score.py, test-score.py) in a pull request that also changes
anything but that track's baseline.json. The engineer's standing rule: always turn on auto-merge on every pull request the coach opens, and never wait for or ask for his comment first. A pull request that changes a scorecard file (score.sh, score.py or test-score.py), or the audit code a scorecard counts with, never goes through the evaluator's accept path: your own run starts a fresh reviewer session for it, never yourself, and auto-merge goes on when it says Verdict: accept; report what the scorecard change is and why as information in the plan, not as a question. README-only and baseline-only pull requests keep the light path: auto-merge goes on at once, with no reviewer. Never set state:approved, never
comment /approve, never merge by hand, never name a person. End with the link to the plan comment and anything that truly needs the
engineer, with the exact question.
```
