# Tracks

Each track of the improvement loop has a folder here (`scripts/README.md`, "Tracks").

## The private corpus

The audio the tracks measure against lives in the project files, `listen/corpus/`, and is never committed, never on the page:

- `guitar-di/` - dry guitar takes copied from the REAPER folder, chosen by `scripts/corpus.py select`
- `amp-ref/` - the bench's references plus the renders of the dry takes through the owner's tones, named `<take>__<tone>.wav`
- `split.json` - `train` or `heldout` for every file; a new file never moves an old one

Rebuild and check it with the commands in `scripts/README.md`, "The private corpus". A track's `score.sh --set train` uses only
`train` files and `--set heldout` only `heldout` ones; `corpus.py list --train-cases <case files>` fails when a held-out file is in a training case.
The references are made through a commercial amp plugin: they train our own models and are never published (ADR 0004: our names stay our own).
