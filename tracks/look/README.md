# Track: look

Find and fix the measurable faults of the editors: controls that overlap, text that is clipped, text too faint to read, controls too small
to hit. Track issue: #623 (parent #614). The loop is `.claude/skills/track/SKILL.md`; how a scorecard is read is `scripts/README.md`,
"Tracks". The counters are `crates/suite_common/src/ui/audit.rs`; nothing here is a judgement of taste.

A fix stays inside `crates/suite_common/src/ui/STYLE.md`. A fix that would need a new layout, a new component or a change of style is not
built: the coach files it as a `/design` issue. Every kept pull request carries the renders before and after, from
`AUDIT_OUT=<dir> cargo test -p <plugin> --lib audit_report -- --ignored --nocapture` (a picture of each state with a box round each fault),
and `python3 -I scripts/snapshot-diff.py <plugin>` for what moved.

## What is drawn and scored

Each editor is drawn off screen by the harness of `suite_common::ui::snapshot` (Mesa's software Vulkan driver, so Linux only), in the states
its snapshot tests draw. The `audit_report` test of each plugin draws them all and prints one `AUDIT` line a state; `score.py` reads the lines.

| Set | Plugin and states |
|-----|-------------------|
| train | bass, pitch_shifter, drums: `default`, `update` (the update line shown). amp: `default` (the design size), `smallest` (the smallest window), `update`, `tuner`, `metronome` (plate open), `settings` (plate open), `amp_drawer`, `more` (the More side of two pedals, at zoom 0.8) |
| heldout | pad, bells: `default`, `update`. amp: `default_zoom`, `dual` (a second amp), `wah`, `looper` (plate open, playing), `audio_panel` (the standalone's plate), `presets` (plate open), `cabinet_drawer`, `more_smallest` (More side in the smallest window) |

The builder works on the train states; the evaluator also scores the held-out ones, which it did not look at while it worked. The editors share
their pieces (`suite_common::ui`), so a fix that is general moves both, which is as it should be; one that moves only the train states is a fix
for the states, not for the fault.

## The scorecard (`score.sh --set train|heldout|all`)

Every number is a count, summed over the states of the set, and lower is better (`_lower`). Counts do not vary between runs, so the spread is 0
and any change of a number counts for `scorecard-compare.py`.

| Name | What is counted |
|------|-----------------|
| `overlaps_lower` | Pairs of widgets that sense a click or a drag, in the same egui layer, whose hit rectangles share more than 4 square points and of which neither holds the other (a plate with buttons set into it is layered on purpose). The hit rectangle is the widget's rectangle clipped to the window |
| `clipped_lower` | Pieces of text that egui shortened, or that stand more than 0.75 point past the clip rectangle they were painted through (the window's edge is one: scrolled content cut by it counts, and the amp's `smallest` state has three such, which no fix is expected to remove) |
| `faint_lower` | Pieces of text whose WCAG contrast ratio is under 4.5:1, or under 3:1 when the text is 24 points or more. The text colour (with its alpha, mixed over the backdrop) is taken from the paint call; the backdrop is the mean of the pixels in the most crowded bucket of a 16 by 16 by 16 grid of colours in the text's box grown by 2 points, leaving out pixels within 40 per channel of the text's own colour when it is solid |
| `small_lower` | Widgets that sense a click or a drag whose hit rectangle has a side under 24 points (WCAG 2.2, 2.5.8) |

What is left out on purpose, so that a count is not inflated by what cannot be seen or reached: a widget with a layer of a higher order on top of it
at its middle (a plate over the face under it); a text with an opaque rectangle painted over all of it afterwards; a text that is the shadow of
another (the same string drawn first, a few points off, then again over it). A measurement that cannot be made stops the run with a message
(a state not drawn or drawn twice, a count that is not a whole number, a window with no text or no widget that takes a click): nothing is
dropped or turned into a number.

Guards (may not get worse): `ids_ok` (1 when the `ids::ids` test of all six plugins passes), `snapshots_ok` (1 when every `editor::` test of all
six plugins passes, the snapshot tests among them: a fix that changes a picture must update its snapshot, after looking at it, in the same pull request).

**Not scored here: the design review.** The spec asked for a soft number too, the median of three fresh scorings of each render against
`.claude/skills/design/REVIEW.md`. That needs a model, which `score.sh` cannot call, so it is not in the scorecard. The evaluator scores the
renders of a pull request against REVIEW.md as part of its review, and the number never decides a verdict; the counters do.

## Known limits of the reading

- A widget that only senses hover is not a target, and neither is anything drawn without egui's widget record. The pictures printed on the pedals'
  faces (the art) are not text, so print that is part of the art is not read.
- The backdrop is a colour read from the picture, not the exact pixel under each glyph. On a textured face (the brass of the Wah, the grain of a
  pedal) it can be a little off in either direction, so a text near the limit can flip with an unrelated change. Read the boxed picture before
  trusting a single count.
- Light print on a mid-tone face is most of the faint count (the pedals' captions in cream on teal, brass or orange). Whether a fix there is a
  defect fix or a change of the paint (`STYLE.md`) is a call for the evaluator; a new colour for a whole family of captions is a `/design` issue.
- The window sizes are the ones the snapshot tests use; a window between them is not drawn.

## Baseline

`baseline.json` is the train set on `main` when the track was made (three runs, spread 0). The held-out set then: `overlaps_lower` 13,
`clipped_lower` 0, `faint_lower` 85, `small_lower` 45. Both sets together: 29, 3, 237 and 73.

Where the counts come from, read with `AUDIT_VERBOSE=1` on the day the track was made: the faint count is mostly the amp's pedal captions in
cream on orange and brass (Drive, Tone, Level; the Wah's Toe, Heel, Bite, Sens and Rocker), the small tag "Dynamic" under the mic type, "Model"
on the pedal editors, and the update line (three words in a translucent grey at 3.1:1, in every editor that shows it). The small targets are the
update line's close cross (16 by 26, in each editor that shows the line) and the rows of label tape of the amp's plates (20 to 22 high). The
overlaps are two pairs in each state of the amp, hit rectangles of the line's widgets that meet by a point or so (the same two in every state),
and one more pair in the More side.

## First hypotheses

1. The update line's text, in every editor: it is the same three words at 3.1:1 against its tape. A brighter print on the same tape stays inside `STYLE.md`
   if the tape's colour is not changed; the close cross is a 16 by 26 hit rectangle that can be made 24 wide without moving what is drawn.
2. The two overlaps in every amp state: find the pair with `AUDIT_VERBOSE=1`; a hit rectangle that is a point or two larger than what is drawn can be trimmed.
3. The rows of label tape in the amp's plates are 22 high: 2 more points of hit area, drawn the same.

## Don't try again

Nothing yet.
