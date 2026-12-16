#!/usr/bin/env node
// Checks every fingering of the Guitar Chord Atlas (site/resources/guitar-chords/data.js) in all
// 12 keys: each sounding note belongs to the chord, every defining tone is there, the root is
// there, the frets are on the neck, and the hand can play it (four fingers, a barre only
// over strings that are pressed). Exits non-zero and says which shape if one fails.
//   node scripts/check-guitar-chords.js
'use strict';
const fs = require('fs');
const path = require('path');

const src = fs.readFileSync(path.join(__dirname, '..', 'site/resources/guitar-chords/data.js'), 'utf8');
const A = new Function(src + '\nreturn { OPEN_PC, OPEN_SHAPES, OPEN_MORE, TYPES, FAMILIES, shapesFor, degreesOf, chordFromHash };')();

let shapes = 0;
const errors = [];
function fail(msg) { if (errors.length < 60) errors.push(msg); }

function playable(shape) {
  const notes = [];
  shape.frets.forEach((f, s) => { if (f !== null && f > 0) notes.push({ s, f, finger: shape.fingers[s] }); });
  if (!notes.length) return null;
  if (notes.some((n) => !(n.finger >= 1 && n.finger <= 4))) return 'a pressed string has no finger 1-4';
  const byFinger = {};
  notes.forEach((n) => { (byFinger[n.finger] = byFinger[n.finger] || []).push(n); });
  for (const k in byFinger) {
    const ns = byFinger[k];
    const fr = new Set(ns.map((n) => n.f));
    if (fr.size > 1) return 'finger ' + k + ' on two frets';
    const f = ns[0].f;
    const lo = Math.min(...ns.map((n) => n.s)), hi = Math.max(...ns.map((n) => n.s));
    for (let s = lo; s <= hi; s++) {
      const x = shape.frets[s];
      if (x === null || x < f) return 'finger ' + k + ' lies over a string that is muted or lower';
    }
  }
  // fingers go up the neck with the frets
  const ks = Object.keys(byFinger).map(Number).sort((a, b) => a - b);
  for (let i = 1; i < ks.length; i++) if (byFinger[ks[i]][0].f < byFinger[ks[i - 1]][0].f) return 'fingers cross';
  const fs2 = notes.map((n) => n.f);
  if (Math.max(...fs2) - Math.min(...fs2) > 3) return 'wider than four frets';
  if (shape.barre) {
    const b = shape.barre;
    for (let s = b.from; s <= b.to; s++) {
      const x = shape.frets[s];
      if (x === null || x < b.fret) return 'barre over a muted or lower string';
    }
    if (!notes.some((n) => n.finger === b.finger && n.f === b.fret)) return 'barre finger not on its fret';
  }
  return null;
}

// No card shows the same frets twice, in either voicing set (a movable shape at the nut is the open chord, kept as "Open")
A.TYPES.forEach((t) => {
  for (let root = 0; root < 12; root++) {
    [false, true].forEach((all) => {
      const seen = new Map();
      const list = A.shapesFor(t.id, root, all);
      const opens = [A.OPEN_SHAPES[root] && A.OPEN_SHAPES[root][t.id], all && A.OPEN_MORE[root] && A.OPEN_MORE[root][t.id]].filter(Boolean);
      opens.forEach((o) => {
        if (!list.some((sh) => sh.open && sh.frets.map((f) => f === null ? 'x' : f).join(' ') === o[0])) fail(t.id + ' root ' + root + ': open shape ' + o[0] + ' is missing');
      });
      list.forEach((sh) => {
        const k = sh.frets.map((f) => f === null ? 'x' : f).join(' ');
        if (seen.has(k)) fail(t.id + ' root ' + root + (all ? ' (all voicings)' : ' (essential)') + ': ' + k + ' shown twice, as ' + seen.get(k) + ' and ' + sh.label);
        else seen.set(k, sh.label);
      });
    });
  }
});

// A beginner starts with the open shape: when a card has one, it comes first, and no open shape follows a movable one
A.TYPES.forEach((t) => {
  for (let root = 0; root < 12; root++) {
    [false, true].forEach((all) => {
      const list = A.shapesFor(t.id, root, all);
      if (!list.some((sh) => sh.open)) return;
      const where = t.id + ' root ' + root + (all ? ' (all voicings)' : ' (essential)');
      if (!list[0].open) fail(where + ': the first shape is ' + list[0].label + ', not the open one');
      const firstMovable = list.findIndex((sh) => !sh.open);
      if (firstMovable !== -1 && list.slice(firstMovable).some((sh) => sh.open)) fail(where + ': an open shape comes after a movable one');
    });
  }
});

A.TYPES.forEach((t) => {
  const degs = A.degreesOf(t);
  // The natural 5th may be left out of a chord of four tones or more, and the 9th out of a 13th
  const has13 = degs.some((d) => d.n === 13);
  const need = degs.filter((d) => !d.optional && !(d.n === 5 && d.acc === 0 && t.iv.length >= 4) && !(has13 && d.n === 9 && d.acc === 0));
  const allowed = new Set(degs.map((d) => d.semis % 12));
  for (let root = 0; root < 12; root++) {
    A.shapesFor(t.id, root, true).forEach((sh, i) => {
      shapes++;
      const where = t.id + ' root ' + root + ' shape ' + i + ' (' + sh.label + ') ' + sh.frets.map((f) => f === null ? 'x' : f).join(' ');
      const pcs = new Set();
      sh.frets.forEach((f, s) => {
        if (f === null) return;
        if (f < 0 || f > 17) fail(where + ': fret ' + f + ' off the neck');
        const rel = ((A.OPEN_PC[s] + f - root) % 12 + 12) % 12;
        if (!allowed.has(rel)) fail(where + ': string ' + s + ' sounds ' + rel + ' semitones above the root, not in the chord');
        pcs.add(rel);
      });
      need.forEach((d) => { if (!pcs.has(d.semis % 12)) fail(where + ': missing ' + d.label); });
      if (!pcs.has(0)) fail(where + ': no root');
      if (!sh.bass && !sh.open) {
        const lowest = sh.frets.findIndex((f) => f !== null);
        if (((A.OPEN_PC[lowest] + sh.frets[lowest] - root) % 12 + 12) % 12 !== 0) fail(where + ': labelled as a root shape but the bass is not the root');
      }
      const sounding = sh.frets.filter((f) => f !== null).length;
      if (sounding < 2) fail(where + ': fewer than two strings');
      if (sh.bass) {
        const lowest = sh.frets.findIndex((f) => f !== null);
        const rel = ((A.OPEN_PC[lowest] + sh.frets[lowest] - root) % 12 + 12) % 12;
        const d = degs.find((x) => x.label.replace(/^bb/, '♭♭').replace(/^b/, '♭').replace(/^#/, '♯') === sh.bass);
        if (!d) fail(where + ': label says ' + sh.bass + ' in bass, which is not in the chord');
        else if (rel !== d.semis % 12) fail(where + ': bass is ' + rel + ' semitones above the root, label says ' + sh.bass);
      }
      const p = playable(sh);
      if (p) fail(where + ': ' + p);
    });
  }
});

// The link from the Chord Progressions page: a good hash names a root, a type and its family; a bad one is ignored
(function () {
  const ok = A.chordFromHash('#c=9.min');
  const minor = A.TYPES.find((t) => t.id === 'min');
  if (!ok || ok.root !== 9 || ok.type !== 'min' || ok.fam !== minor.fam) fail('#c=9.min does not open A minor: ' + JSON.stringify(ok));
  const dim = A.chordFromHash('#c=11.dim');
  if (!dim || dim.root !== 11 || dim.type !== 'dim') fail('#c=11.dim does not open B diminished');
  ['', '#', '#c=', '#c=99.x', '#c=12.min', '#c=3.nope', '#c=-1.min', '#c=3.%E0%A4%A', '#c=3.min&x=1', '#k=A', null, undefined].forEach((bad) => {
    if (A.chordFromHash(bad) !== null) fail('a broken atlas link (' + String(bad) + ') is not ignored');
  });
})();

if (errors.length) { console.error(errors.join('\n')); console.error(errors.length + ' problem(s)'); process.exit(1); }
console.log('guitar chords: ' + shapes + ' fingerings in ' + A.TYPES.length + ' chord types x 12 keys, all fine');
