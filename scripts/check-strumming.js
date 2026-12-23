#!/usr/bin/env node
// Checks the plan of the Strumming Trainer (site/resources/strumming-trainer/strum.js): every preset fits
// its meter, the share fragment round-trips and a broken one falls back to Island, a stroke falls where it
// should at 40, 60 and 160 BPM (straight and swung), the strings of a stroke never run into the next stroke,
// a down and an up sound the chord's notes in the right order, the click is one a beat with beat 1 accented,
// and the loop does not drift (the look-ahead of chord-progressions/audio.js hands out pass 600 where
// pass 0 plus 600 bars says). Plain Node, no packages.
//   node scripts/check-strumming.js
'use strict';
const fs = require('fs');
const path = require('path');

const site = path.join(__dirname, '..', 'site', 'resources');
const S = require(path.join(site, 'strumming-trainer', 'strum.js'));
const Audio = require(path.join(site, 'chord-progressions', 'audio.js'));
const A = new Function(
  fs.readFileSync(path.join(site, 'guitar-chords', 'data.js'), 'utf8') + '\nreturn { TYPES, beginnerShape };'
)();

const errors = [];
let checks = 0;
function check(ok, msg) { checks++; if (!ok && errors.length < 60) errors.push(msg); }
const near = (a, b) => Math.abs(a - b) < 1e-9;
const TEMPOS = [40, 60, 160];

// presets
check(S.PRESETS.length === 5, 'presets: expected five');
S.PRESETS.forEach((pr) => {
  check(S.validPattern(pr.pattern, pr.meter), pr.id + ': the pattern does not fit its meter');
  check(/^[DU-]+$/.test(pr.pattern) && pr.pattern.length === S.slotsOf(pr.meter), pr.id + ': wrong slots or letters');
  check(S.countLabels(pr.meter).length === pr.pattern.length, pr.id + ': the count does not match the grid');
});
check(S.countLabels(4).join(' ') === '1 & 2 & 3 & 4 &', 'count in 4/4');
check(S.countLabels(3).join(' ') === '1 & 2 & 3 &', 'count in 3/4');
check(S.presetById('shuffle').swing === true && S.presetById('island').swing === false, 'swing: Shuffle on, Island off');
check(S.presetById('waltz').meter === 3, 'waltz is 3/4');

// the share fragment
function randomPattern(meter, seed) {
  let x = seed, out = '';
  for (let i = 0; i < S.slotsOf(meter); i++) { x = (x * 1103515245 + 12345) & 0x7fffffff; out += 'DU-'[x % 3]; }
  return out;
}
const states = [];
S.PRESETS.forEach((pr) => states.push({ pattern: pr.pattern, meter: pr.meter, tempo: 60, swing: pr.swing, chord: null }));
[4, 3].forEach((m) => states.push({ pattern: randomPattern(m, 7 * m), meter: m, tempo: 133, swing: true, chord: { root: 11, type: 'sus4' } }));
states.push({ pattern: 'DUDUDUDU', meter: 4, tempo: 40, swing: false, chord: { root: 0, type: 'maj' } });
states.forEach((st) => {
  const h = S.encodeShare(st);
  check(JSON.stringify(S.decodeShare(h)) === JSON.stringify(st), 'share: ' + h + ' does not round-trip');
});
check(S.encodeShare({ pattern: 'D-DU-UDU', meter: 4, tempo: 60, swing: false, chord: null }) === '#p=D-DU-UDU&m=4&t=60&s=0', 'share: the address of Island');
const island = JSON.stringify(S.defaults());
check(S.defaults().pattern === 'D-DU-UDU' && S.defaults().tempo === 60, 'defaults are Island at 60');
['', '#', '#zzz', '#p=D-DU-UD&m=4', '#p=D-DU-UDUD&m=4', '#p=D-DU-UDX&m=4', '#p=D-DU-UDU&m=5', '#p=D-DU-UDU&m=3',
  '#p=D-DU-UDU&m=4&t=39', '#p=D-DU-UDU&m=4&t=161', '#p=D-DU-UDU&m=4&t=abc', '#p=D-DU-UDU&m=4&s=2',
  '#p=D-DU-UDU&m=4&c=12.maj', '#p=D-DU-UDU&m=4&c=0.nonsense', '#p=D-DU-UDU&p=D-DU-UDU', '#p=D-DU-UDU&x=1',
  '#' + 'p=D-DU-UDU&m=4&t=60&s=0&c=0.maj&' + 'a'.repeat(200), '#p=%E0%A4%A', '#p=D-DU-UDU&m=4&t=60.5'
].forEach((bad) => check(JSON.stringify(S.decodeShare(bad)) === island, 'share: "' + bad.slice(0, 40) + '" is not the Island fallback'));
check(S.decodeShare('#p=D-D-D-D-').meter === 4 && S.decodeShare('#p=D-D-D-D-').pattern === 'D-D-D-D-', 'share: only p given, meter defaults to 4');

// the time of a stroke
TEMPOS.forEach((tempo) => [false, true].forEach((swing) => S.PRESETS.concat([{ pattern: 'DUDUDUDU', meter: 4 }]).forEach((pr) => {
  const p = S.plan(pr.pattern, pr.meter, tempo, swing, null);
  const beat = 60 / tempo;
  let k = 0;
  for (let s = 0; s < pr.pattern.length; s++) {
    const want = (Math.floor(s / 2) + (s % 2 ? (swing ? 2 / 3 : 1 / 2) : 0)) * beat;
    check(near(p.slotTimes[s], want), 'slot ' + s + ' at ' + tempo + ' swing ' + swing + ': ' + p.slotTimes[s] + ' not ' + want);
    if (pr.pattern[s] !== '-') {
      check(near(p.notes[k].t, want) && p.notes[k].slot === s, 'the stroke of slot ' + s + ' is not at its slot');
      k++;
    }
  }
  check(p.notes.length === pr.pattern.replace(/-/g, '').length, 'one muted note per stroke');
  check(near(p.seconds, S.beatsOf(pr.meter) * beat), 'the bar is not whole beats long');
  check(p.clicks.length === S.beatsOf(pr.meter) && p.clicks.every((c, i) => near(c.t, i * beat) && c.accent === (i === 0)),
    'clicks: one a beat, beat 1 accented, at ' + tempo + ' in ' + pr.meter);
})));
// 0.5 s a slot at 60 BPM, 0.75 at 40, 0.1875 at 160
check(near(S.slotTime(1, 60, false), 0.5) && near(S.slotTime(1, 40, false), 0.75) && near(S.slotTime(1, 160, false), 0.1875), 'the straight slot lengths');
check(near(S.slotTime(1, 60, true), 2 / 3), 'the swung off-beat at 60 is 2/3 s');

// the strings of a stroke stay inside the shortest gap between strokes, at every tempo
for (let tempo = S.MIN_TEMPO; tempo <= S.MAX_TEMPO; tempo++) {
  const beat = 60 / tempo, gap = S.strokeGap(tempo);
  const spread = 5 * gap, shortest = beat / 3; // six strings; the swung off-beat to the next beat is a third of a beat
  check(gap <= 0.025 + 1e-12 && spread < shortest, 'spread ' + spread + ' is not under ' + shortest + ' at ' + tempo);
}
check(near(S.strokeGap(160) * 5, 0.10416666666666667), 'the spread at 160 is 0.104 s');
check(near(S.strokeGap(40), 0.025) && near(S.strokeGap(60), 0.025), 'the gap at 40 and 60 is 25 ms');

// a down and an up
const shapes = [];
A.TYPES.filter((t) => S.CHORD_TYPES.includes(t.id)).forEach((t) => { for (let r = 0; r < 12; r++) shapes.push(A.beginnerShape(t.id, r)); });
check(S.CHORD_TYPES.every((id) => A.TYPES.some((t) => t.id === id)), 'a chord type of the picker is not in the atlas');
check(shapes.length === 12 * S.CHORD_TYPES.length && shapes.every((s) => s && Audio.voicing(s).length >= 3), 'every picker chord needs a shape of 3 or more strings');
shapes.forEach((shape) => {
  const v = Audio.voicing(shape).map((x) => x.midi);
  const p = S.plan('DU------', 4, 80, false, shape);
  const down = p.notes.filter((n) => n.dir === 'D'), up = p.notes.filter((n) => n.dir === 'U');
  check(JSON.stringify(down.map((n) => n.midi)) === JSON.stringify(v), 'a down is not the voicing low to high: ' + v);
  // the lowest two are left out, but never so many that fewer than two strings sound (a 3-string chord drops one)
  const dropped = Math.min(S.UP_DROPPED, v.length - 2);
  const wantUp = v.slice(dropped).reverse();
  check(JSON.stringify(up.map((n) => n.midi)) === JSON.stringify(wantUp), 'an up is not the voicing high to low without the lowest two: ' + v);
  check(up.length === v.length - dropped && up.every((n) => v.includes(n.midi)), 'an up uses other notes than the down');
  check(down.every((n, i) => i === 0 || n.t > down[i - 1].t) && up.every((n, i) => i === 0 || n.t > up[i - 1].t), 'strings of a stroke are not in time order');
  check(up.every((n) => n.vel < 1) && down.every((n) => n.vel === 1), 'an up must be softer than a down');
});
check(JSON.stringify(S.strokeNotes([{ midi: 1 }, { midi: 2 }], 'U').map((x) => x.midi)) === '[2,1]', 'an up of two strings keeps both');

// the strings of a stroke end before the next stroke begins (a sounding one at most)
TEMPOS.concat([100]).forEach((tempo) => shapes.slice(0, 20).forEach((shape) => {
  const p = S.plan('D-DUDUDU', 4, tempo, true, shape);
  const starts = p.strokes.map((s) => s.t);
  p.notes.forEach((n) => {
    const st = p.strokes.find((s) => s.slot === n.slot);
    const next = starts[(starts.indexOf(st.t) + 1) % starts.length] + (starts.indexOf(st.t) + 1 >= starts.length ? p.seconds : 0);
    check(n.t < next, 'a string of slot ' + n.slot + ' starts after the next stroke at ' + tempo);
  });
}));

// the loop does not drift: pass 600 is pass 0 plus 600 bars, by the look-ahead's own rule
TEMPOS.forEach((tempo) => {
  const p = S.plan('D-DU-UDU', 4, tempo, false, A.beginnerShape('min', 4));
  const start = 5.5;
  const first = Audio.windowEvents(p, start, start, start + p.seconds, 0);
  const late = Audio.windowEvents(p, start, start + 600 * p.seconds, start + 601 * p.seconds, 0);
  check(first.length === p.notes.length + p.clicks.length && late.length === first.length, 'the events of a pass are not all handed out once at ' + tempo);
  first.forEach((e, i) => check(near(late[i].time, e.time + 600 * p.seconds) && late[i].pass === 600, 'drift at pass 600, ' + tempo + ' BPM'));
  // consecutive windows hand out every event exactly once
  let n = 0, t = start;
  while (t < start + 3 * p.seconds) { n += Audio.windowEvents(p, start, t, t + 0.1, 0).length; t += 0.1; }
  const all = Audio.windowEvents(p, start, start, t, 0).length;
  check(n === all, 'windows of 0.1 s hand out ' + n + ' events, one window ' + all);
});

// the lit slot
const lp = S.plan('D-DU-UDU', 4, 60, false, null);
check(S.slotAt(lp, -1) === null && S.slotAt(lp, 0) === 0 && S.slotAt(lp, 0.6) === 1 && S.slotAt(lp, 4.0) === 0 && S.slotAt(lp, 3.9) === 7, 'slotAt');

if (errors.length) {
  console.error('check-strumming: ' + errors.length + ' of ' + checks + ' checks failed');
  errors.forEach((e) => console.error('  ' + e));
  process.exit(1);
}
console.log('check-strumming: all ' + checks + ' checks pass');
