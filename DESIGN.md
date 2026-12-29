---
name: Højte site
description: The public page of Højte Audio (hojte.net/hojte-audio/), extending Guitar Amp 1.0's physical studio room onto the web — warm acoustic cream plaster (#EFE8DC) in espresso editorial type (#1C1815), anchored by a persistent walnut-trimmed matte-charcoal studio bar (#171513) and recessed walnut-framed instrument alcoves.
colors:
  plaster: "#EFE8DC"
  plaster-bright: "#F7F3EB"
  plaster-deep: "#E4DBCC"
  espresso: "#1C1815"
  espresso-dim: "#574C43"
  link-plaster: "#9A3309"
  walnut-dark: "#3E2516"
  walnut: "#6E452B"
  walnut-light: "#8A5838"
  alcove: "#171513"
  alcove-well: "#0E0D0B"
  alcove-raised: "#24201D"
  alcove-hover: "#2D2824"
  alcove-ink: "#F4EEE4"
  alcove-muted: "#BEB5A7"
  tape: "#E6DFD2"
  ink: "#0C0B0A"
  brand-orange: "#EB6228"
  brand-orange-hover: "#F4733C"
  paint-orange: "#DE561E"
  paint-teal: "#1D8282"
  paint-oxblood: "#7C1C20"
  paint-cobalt: "#1E409C"
  paint-plum: "#602C78"
  paint-pine: "#1C683C"
  paint-scarlet: "#A8131C"
  led-on: "#FF442B"
  tone-blue: "#8EA6E6"
  color-teal: "#3FB3A8"
typography:
  editorial:
    fontFamily: "Source Serif 4"
    use: "Page mastheads, section headings (h1, h2, h3), editorial introductions"
  body:
    fontFamily: "Source Sans 3"
    fontSize: "var(--step-0)"
    lineHeight: 1.6
    use: "Reading prose, buttons, chord names where M vs m case matters"
  display:
    fontFamily: "Bebas Neue"
    use: "Persistent top studio bar, footer nav, nameplate badges (.band)"
  model:
    fontFamily: "Bowlby One SC"
    use: "Hardware model lettering where needed"
  mono:
    fontFamily: "IBM Plex Mono"
    fontWeight: 500
    use: "Facts and measurements only: model codes, ranges, BPM, chord formulas, file paths"
layout:
  container: "1180px"
  gutter: "max(22px, safe-area inset)"
  phone-break: "680px"
---

# Design System: Højte site (Walnut Bench)

The site's source of truth for its look. `site/hojt.css` holds the shared tokens and chrome across all 8 pages; this file records why they are what they are and the checkable rules every page obeys. It sits outside `site/` so it is not published. Changes to the look go through `/design` (`.claude/skills/design/SKILL.md`).

## Overview

**Walnut Bench (Direction C, picked 2026-12-29):**
Every page in `site/` (`index.html`, `dsp/`, `piano/`, `resources/`, and the four browser practice tools) lives in the physical studio world of **Guitar Amp 1.0**:
- **Warm acoustic cream plaster (`--plaster: #EFE8DC`, `--plaster-bright: #F7F3EB`)** carries reading text, chord cards, and editorial copy in high-contrast deep espresso ink (`--espresso: #1C1815`, 13.5:1) so long reading and chord-chart sessions stay effortless.
- **Walnut-framed matte-charcoal studio alcoves (`.alcove`, `--alcove: #171513` framed in `5px solid --walnut: #553520`)** hold the instruments, pedal shelves, live keybeds, fretboard/keyboard wells, audio audition decks, and interactive practice racks.
- **One persistent 6-item sticky header (`.site-bar`)** anchors every page without exception.

## Colors & Contrast

- **Plaster surfaces:** `--plaster` (`#EFE8DC`), `--plaster-bright` (`#F7F3EB`), `--plaster-deep` (`#E4DBCC`), with `--espresso` (`#1C1815`) primary text and `--espresso-dim` (`#574C43`, 6.8:1) secondary text. Inline links on plaster use `--link-plaster` (`#9A3309`, 6.6:1).
- **Walnut & Alcove surfaces:** `--walnut` (`#553520`) frames `--alcove` (`#171513`) and `--alcove-well` (`#0E0D0B`), carrying `--alcove-ink` (`#F4EEE4`, 14.0:1) and `--alcove-muted` (`#BEB5A7`, 8.1:1).
- **Signal orange (`--brand-orange: #EB6228`)** is reserved for primary actions (`Donate`, primary downloads, active key/tab selections) with `--ink` (`#0C0B0A`, 5.02:1 WCAG AA at all sizes).
- **Product paints** mark their own instruments (`--paint-oxblood` Guitar Amp, `--paint-teal` Drum Synth, `--paint-orange` Pitch Shifter, `--paint-cobalt` Bass Synth, `--paint-plum` Shimmer Pad, `--paint-pine` Glass Bells, `--paint-scarlet` Højte Piano; plugin paint rules in `crates/suite_common/src/ui/STYLE.md`).

### Named Rules

- **One Paint per Product.** A product paint appears only in its product's section, dot, or active shelf selector; multiple paints sit side by side only on a multi-product shelf or matrix.
- **Body Text Never on Paint.** Paint is an indicator dot, active border, or ambient hardware glow inside an alcove well—never a background block behind reading prose.
- **Mono Is for Facts.** `IBM Plex Mono` is strictly for factual data (model numbers, parameter ranges, BPM, MIDI notes, chord formulas, file paths), never for sentences or marketing labels.
- **The Render Is the Hero.** Real product screenshots and playable hardware bays lead the viewport at generous scale without nested card-in-card wrappers.
- **No Native Chrome.** Audio players (`.deck`), sliders, and dropdowns (`<select>`) are drawn in the studio's own hardware vocabulary rather than browser defaults.

## Persistent Navigation & Connected Practice Bench

- **Persistent Top Bar (`.site-bar`):** Identical across all 8 HTML files in `site/`:
  1. `HØJTE` badge (`site/hojt.svg`, links to Home)
  2. `Højte DSP` (`site/dsp/`)
  3. `Højte Piano` (`site/piano/`)
  4. `Resources` (`site/resources/`)
  5. `Source` (always `https://github.com/FrankDrebin893/hojte-audio`)
  6. `Donate` (always present, signal-orange pill linking to `https://ko-fi.com/hojte`)
  On narrow viewports (`<= 680px`), `.site-bar` arranges into a clean 2-tier console strip so all 6 elements remain visible in one tap without ragged wrapping or hidden menus.
- **Connected Practice Bench (`.tool-top` + `.bench-nav` + `site/resources/bench.js`):** Every browser tool (`guitar-chords/`, `piano-chords/`, `chord-progressions/`, `strumming-trainer/`) shares a persistent 4-tool switcher bar that carries the player's active root key, chord quality, and tempo across tools, alongside direct chord handoff links (`Guitar Atlas →`, `Piano Atlas →`, `Progression →`, `Strum at BPM →`).

## Typography & Scale

All fonts are self-hosted in `site/fonts/` under the SIL Open Font License:
- `Source Serif 4` (`--editorial`): mastheads and section headings (`h1`, `h2`, `h3`).
- `Source Sans 3` (`--body`): reading text, buttons, and case-sensitive chord names (`Cm9` vs `CM9`).
- `Bebas Neue` (`--display`): top studio bar, footer nav, and `.band` nameplates.
- `Bowlby One SC` (`--model`): hardware model lettering.
- `IBM Plex Mono` (`--mono`): facts, ranges, BPM, intervals, and code.

Fluid type (`--step--3` to `--step-7`) and spacing (`--space-3xs` to `--space-3xl`) live on `:root` in `site/hojt.css`, scaling smoothly from `390px` to `1440px`.

## Voice

Plain and dry with quiet warmth:
- Concrete facts about what is heard and seen; no internals, no real hardware makers' names or trademarks.
- Addresses "you" directly; no taglines, no em-dashes in prose, no vague marketing phrases ("zero friction", "beginner-friendly").
- At most one dry remark per section.

## Decided Against

- **No visitor analytics** on the site (decided 2026-10-26).
- **No synthetic or rendered plugin audio demos** (decided 2026-11-14): plugin `Listen` decks play only real DAW recordings from `site-sources/`.

## Where the Pages Live

Published from `site/` (plain HTML, CSS, and vanilla JS, no build step) by GitHub Pages at `https://hojte.net/hojte-audio/`:
- `site/index.html` — Dual-flagship interactive Home (`Højte DSP` shelf + playable `Højte Piano` keybed + live 4-tool `Practice Bench`)
- `site/dsp/index.html` — `Højte DSP` editorial catalog & OS-tabbed install workbench
- `site/piano/index.html` — `Højte Piano` showcase, 5-view app tour, and C-minor harmony inspector
- `site/resources/index.html` — `Højte Practice Bench` hub with 12-key quick-launcher
- `site/resources/guitar-chords/`, `piano-chords/`, `chord-progressions/`, `strumming-trainer/` — The four connected browser practice tools
