# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Users

Guitarists, producers, and self-taught piano players looking for free, low-latency VST3/CLAP audio plugins, a Windows MIDI piano harmony visualizer, and free browser-based chord and progression practice tools.

## Product Purpose

Present Højte Audio's two desktop products (**Højte DSP** — six free Rust/nih-plug VST3/CLAP plugins: Guitar Amp, Pitch Shifter, Drum Synth, Bass Synth, Shimmer Pad, Glass Bells — and **Højte Piano**, a Windows MIDI harmony visualization app) plus free interactive learning tools (`site/resources/`: Guitar Chord Atlas, Piano Chords, Chord Progressions, Strumming Trainer), letting visitors inspect real renders, audition real audio demos, and download installers or bundles directly.

## Positioning

Hardware-inspired free instruments and practice tools built by an independent maker — no accounts, no DRM, no visitor analytics, real plugin renders and audio demos, low-latency DSP.

## Operating Context

Plain static HTML, CSS, and vanilla JS in `site/` (no build step), published by GitHub Pages at `https://hojte.net/hojte-audio/` (`index.html`, `dsp/`, `piano/`, `resources/`).

## Capabilities and Constraints

- Plain static HTML, CSS, and vanilla JS in `site/` (no bundler required).
- No visitor analytics (decided 2026-10-26).
- No rendered or synthetic audio demos: audio examples are real recordings from `site-sources/`.
- Product screenshots must come from `scripts/screenshots.ps1` and `piano/tools/readme-screenshots/`.
- Never use real hardware makers' names or trademarks.
- Never invent testimonials, user counts, download numbers, or press.

## Brand Commitments

- Brand name: **Højte Audio** (products: **Højte DSP**, **Højte Piano**).
- Existing Højte badge: `site/hojt.svg`.
- Voice: plain and dry with at most one dry or warm remark per section, factual sentences about what is heard and seen, no internals, no marketing fluff ("zero friction", "beginner-friendly"), no taglines or punchlines, no em-dashes, addresses "you".

## Evidence on Hand

- Real plugin renders in `site/img/` (`guitar-amp.png`, `pitch-shifter.png`, `drum-synth.png`, `bass-synth.png`, `shimmer-pad.png`, `glass-bells.png`).
- Real piano screenshots in `site/piano/screenshots/`.
- Real audio demos in `site/audio/` (sourced from `site-sources/`).
- Interactive tools in `site/resources/`.
- No user counts, testimonials, reviews, or press exist.

## Product Principles

1. Show the real instrument, never stock fluff.
2. Let players hear and try before downloading.
3. Speak in concrete musician terms, never marketing hype.
4. Respect the visitor: fast static pages, no accounts, no tracking.
