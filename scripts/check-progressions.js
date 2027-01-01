#!/usr/bin/env node
// Checks the theory of the Chord Progressions tool (site/resources/chord-progressions/theory.js)
// against the Guitar Chord Atlas data (site/resources/guitar-chords/data.js): every key and mode
// gives seven diatonic chords made of notes of the scale, the next-chord table names chords of
// its mode and has every function, every function and mood has its plain words, the mood presets stay inside their mode and the row limit,
// the share fragment round-trips and a broken one falls back, the MIDI file matches known bytes, the WAV header and the
// look-ahead scheduling (audio.js) hold, and every chord the page can name
// has a guitar shape in the chosen key, drawn in its easiest (beginner) shape, and the starting points (loops and songs)
// are the chords they are named for. Exits non-zero and says which one fails.
//   node scripts/check-progressions.js
'use strict';
const fs = require('fs');
const path = require('path');

const site = path.join(__dirname, '..', 'site', 'resources');
const T = require(path.join(site, 'chord-progressions', 'theory.js'));
const A = new Function(
  fs.readFileSync(path.join(site, 'guitar-chords', 'data.js'), 'utf8') + '\nreturn { TYPES, OPEN_PC, shapesFor, beginnerShape: typeof beginnerShape === \'function\' ? beginnerShape : null, isBeginnerShape: typeof isBeginnerShape === \'function\' ? isBeginnerShape : null };'
)();

const errors = [];
let checks = 0;
function check(ok, msg) { checks++; if (!ok && errors.length < 60) errors.push(msg); }

const LETTER_PC = { C: 0, D: 2, E: 4, F: 5, G: 7, A: 9, B: 11 };
function notePc(name) {
  let pc = LETTER_PC[name.charAt(0)];
  for (const ch of name.slice(1)) pc += ch === '♯' ? 1 : ch === '♭' ? -1 : NaN;
  return ((pc % 12) + 12) % 12;
}
const typeOf = (id) => A.TYPES.find((t) => t.id === id);

check(T.KEYS.length === 12 && T.KEYS.every((k, i) => k.pc === i), 'keys: not the twelve pitch classes in order');
check(new Set(T.KEYS.map((k) => k.token)).size === 12, 'keys: share tokens are not unique');
check(['maj', 'min', 'dor', 'mix'].every((id) => T.modeById(id)), 'modes: Major, Minor, Dorian or Mixolydian missing');

// the plain words: a role for each function, a line for each mood
check(!!T.ROLES && T.FUNCTIONS.every((fn) => typeof T.ROLES[fn] === 'string' && T.ROLES[fn].length > 0), 'roles: a function has no plain word');
check(!!T.ROLES && new Set(T.FUNCTIONS.map((fn) => T.ROLES[fn])).size === T.FUNCTIONS.length, 'roles: two functions share a plain word');
T.MOODS.forEach((m) => check(typeof m.note === 'string' && m.note.trim().length > 0, 'mood ' + m.id + ': has no line'));
check(new Set(T.MOODS.map((m) => m.note)).size === T.MOODS.length, 'moods: two moods share a line');

T.MODES.forEach((mode) => {
  check(mode.steps.length === 7 && mode.types.length === 7 && mode.numerals.length === 7,
    mode.id + ': not seven degrees');
  check(new Set(mode.numerals.map((n) => n.replace('°', 'o'))).size === 7, mode.id + ': numerals are not unique');
  for (let key = 0; key < 12; key++) {
    const where = mode.id + ' in key ' + key;
    const scale = new Set(mode.steps.map((s) => (key + s) % 12));
    const chords = T.diatonic(key, mode.id);
    check(chords.length === 7, where + ': not seven diatonic chords');
    const letters = new Set(chords.map((c) => c.root.charAt(0)));
    check(letters.size === 7, where + ': the scale repeats a letter (' + chords.map((c) => c.root).join(' ') + ')');
    chords.forEach((c, i) => {
      const w = where + ' degree ' + (i + 1) + ' (' + c.name + ')';
      check(/^[A-G][♯♭]?(m|dim)?$/.test(c.name), w + ': name has a double accidental or is not a chord name');
      check(c.notes.length === 3 && c.notes.every((n) => !Number.isNaN(notePc(n)) && scale.has(notePc(n))),
        w + ': a note is not in the scale');
      const t = typeOf(c.typeId);
      check(!!t, w + ': chord type ' + c.typeId + ' is not in the atlas');
      if (t) {
        const want = t.iv.map((x) => (c.rootPc + x) % 12).filter((x, j) => j < 3).sort((a, b) => a - b).join();
        const got = c.notes.map(notePc).sort((a, b) => a - b).join();
        check(want === got, w + ': notes ' + c.notes.join(' ') + ' are not the triad ' + t.id);
        check(notePc(c.root) === c.rootPc, w + ': root name and pitch class differ');
        // every chord the page can name has an atlas shape in this key
        check(A.shapesFor(c.typeId, c.rootPc, false).length > 0, w + ': the atlas has no shape for it');
        check(A.shapesFor(c.typeId, c.rootPc, true).length > 0, w + ': the atlas has no shape (all voicings)');
      }
      // next chords: names a chord of the mode, each function present
      const next = T.nextChords(mode.id, c.degree);
      check(T.FUNCTIONS.every((fn) => next.some((n) => n.fn === fn)), w + ': a function has no suggestion');
      next.forEach((n) => {
        check(n.degree >= 1 && n.degree <= 7 && n.numeral === mode.numerals[n.degree - 1],
          w + ': suggestion ' + n.degree + ' is not a chord of the mode');
        check(n.fn === T.FUNCTION_OF[n.degree], w + ': suggestion ' + n.numeral + ' carries the wrong function');
      });
      check(new Set(next.map((n) => n.degree)).size === next.length, w + ': a suggestion is listed twice');
    });
  }
  // moods (the line of Sad says it starts on a minor chord)
  const sad = T.moodRow(mode.id, 'sad');
  check(mode.types[sad[0] - 1] === 'min', mode.id + ' mood sad: starts on ' + mode.numerals[sad[0] - 1] + ', not a minor chord');
  T.MOODS.forEach((mood) => {
    const w = mode.id + ' mood ' + mood.id;
    const row = T.moodRow(mode.id, mood.id);
    check(row.length > 0 && row.every((d) => Number.isInteger(d) && d >= 1 && d <= 7), w + ': does not parse into the mode');
    check(T.fitsRow(row.length, 1), w + ': longer than the row limit');
    for (let d = 1; d <= 7; d++) {
      const plain = T.nextChords(mode.id, d), mooded = T.nextChords(mode.id, d, mood.id);
      const key = (l) => l.map((n) => n.degree).sort().join();
      check(key(plain) === key(mooded), w + ': changes which chords are suggested after degree ' + d);
      const firstUnused = mooded.findIndex((n) => row.indexOf(n.degree) === -1);
      check(firstUnused === -1 || mooded.slice(firstUnused).every((n) => row.indexOf(n.degree) === -1),
        w + ': chords of the preset are not first after degree ' + d);
    }
    // the preset survives the share fragment
    const s = { keyPc: 9, modeId: mode.id, tempo: 90, perChord: 1, row };
    check(JSON.stringify(T.decodeShare(T.encodeShare(s))) === JSON.stringify(s), w + ': does not round-trip through a link');
  });
});

// starting points: loops and traditional songs, one bar a chord in Major. The chords of a named song are facts, so
// they are written out here a second time
(function () {
  const starts = T.STARTS || [];
  const want = {
    pop: 'I V vi IV',
    oldies: 'I vi IV V',
    blues: 'I I I I IV IV I I V IV I I',
    mary: 'I I V I I I V I',
    world: 'I I V V I I V I',
    saints: 'I I I I I I V V I I IV IV I V I I'
  };
  const tempo = { pop: 90, oldies: 90, blues: 100, mary: 100, world: 100, saints: 120 };
  check(starts.map((s) => s.id).join() === Object.keys(want).join(), 'starts: ids are ' + starts.map((s) => s.id).join());
  check(new Set(starts.map((s) => s.id)).size === starts.length, 'starts: an id is there twice');
  check(new Set(starts.map((s) => s.row.join())).size === starts.length, 'starts: two have the same chords');
  const maj = T.modeById('maj');
  starts.forEach((s) => {
    const w = 'start ' + s.id;
    check(s.row.every((d) => Number.isInteger(d) && d >= 1 && d <= 7), w + ': a degree is not 1 to 7');
    check(s.row.map((d) => maj.numerals[d - 1]).join(' ') === want[s.id], w + ': the chords are ' + s.row.join(' '));
    check(T.fitsRow(s.row.length, 1), w + ': longer than the row');
    check(s.tempo === tempo[s.id] && s.tempo >= T.MIN_TEMPO && s.tempo <= T.MAX_TEMPO, w + ': the tempo is ' + s.tempo);
    check(!!s.name && typeof s.note === 'string' && s.note.trim().length > 0, w + ': has no name or no line');
    check(T.startOf('maj', 1, s.row) === s.id, w + ': is not found from its row');
    T.MODES.forEach((m) => check(m.id === 'maj' || T.startOf(m.id, 1, s.row) === null, w + ': is found in ' + m.name));
    check(T.startOf('maj', 2, s.row) === null, w + ': is found at 2 bars per chord');
    check(T.startOf('maj', 1, s.row.slice(0, -1)) === null, w + ': is found with its last chord gone');
    check(T.startOf('maj', 1, [s.row[0] % 7 + 1].concat(s.row.slice(1))) === null, w + ': is found with its first chord changed');
    for (let key = 0; key < 12; key++) {
      const x = { keyPc: key, modeId: 'maj', tempo: s.tempo, perChord: 1, row: s.row };
      check(JSON.stringify(T.decodeShare(T.encodeShare(x))) === JSON.stringify(x), w + ': does not round-trip through a link in key ' + key);
    }
  });
  check(!!T.startOf && T.startOf('maj', 1, []) === null, 'starts: an empty row is found');
})();

// beginner shapes: the easiest shape of the atlas for each chord the page can name
const fretsOf = (s) => s.frets.map((f) => (f === null ? 'x' : String(f))).join(' ');
(function () {
  check(!!A.beginnerShape && !!A.isBeginnerShape, 'beginner: data.js has no beginnerShape or isBeginnerShape');
  if (!A.beginnerShape || !A.isBeginnerShape) return;
  T.MODES.forEach((mode) => {
    for (let key = 0; key < 12; key++) {
      T.diatonic(key, mode.id).forEach((c) => {
        const w = 'beginner: ' + mode.id + ' in key ' + key + ' ' + c.name;
        const all = A.shapesFor(c.typeId, c.rootPc, true);
        const got = A.beginnerShape(c.typeId, c.rootPc);
        check(!!got && Array.isArray(got.frets), w + ': no shape returned');
        if (!got) return;
        if (all.some((s) => s.open)) check(!!got.open, w + ': the atlas has an open shape but ' + fretsOf(got) + ' is returned');
        if (all.some(A.isBeginnerShape)) check(A.isBeginnerShape(got), w + ': a beginner shape exists but ' + fretsOf(got) + ' is not one');
        const t = typeOf(c.typeId);
        const want = [...new Set(t.iv.map((x) => (c.rootPc + x) % 12))].sort((a, b) => a - b).join();
        const pcs = [...new Set(got.frets.map((f, i) => (f === null ? null : (A.OPEN_PC[i] + f) % 12)).filter((x) => x !== null))].sort((a, b) => a - b).join();
        check(pcs === want, w + ': ' + fretsOf(got) + ' sounds pitch classes ' + pcs + ', not the triad ' + want);
      });
    }
  });
  const named = (keyPc, modeId, name) => {
    const c = T.diatonic(keyPc, modeId).find((x) => x.name === name);
    return c ? fretsOf(A.beginnerShape(c.typeId, c.rootPc)) : 'no chord ' + name;
  };
  check(named(0, 'maj', 'F') === 'x x 3 2 1 1', 'beginner: F in C major is ' + named(0, 'maj', 'F') + ', not x x 3 2 1 1');
  check(named(0, 'maj', 'Bdim') === 'x 2 3 4 3 x', 'beginner: Bdim in C major is ' + named(0, 'maj', 'Bdim') + ', not x 2 3 4 3 x');
  check(named(2, 'maj', 'Bm') === 'x 2 4 4 3 x', 'beginner: Bm in D major is ' + named(2, 'maj', 'Bm') + ', not x 2 4 4 3 x');
  check(named(5, 'maj', 'Gm') === '3 1 0 0 x x', 'beginner: Gm in F major is ' + named(5, 'maj', 'Gm') + ', not 3 1 0 0 x x');
  const cs = T.diatonic(0, 'maj');
  T.moodRow('maj', 'sad').forEach((d) => {
    const c = cs[d - 1], s = A.beginnerShape(c.typeId, c.rootPc);
    check(A.isBeginnerShape(s), 'beginner: ' + c.name + ' of Sad in C major is ' + fretsOf(s) + ', not a beginner shape');
  });
  // the limits: an inversion, a barre over four strings or a fret above 5 is not a beginner shape
  check(!A.isBeginnerShape({ frets: [1, 3, 3, 2, 1, 1], barre: { fret: 1, from: 0, to: 5 } }), 'beginner: the six-string barre F passes');
  check(A.isBeginnerShape({ frets: [null, null, 3, 2, 1, 1], barre: { fret: 1, from: 4, to: 5 } }), 'beginner: x x 3 2 1 1 does not pass');
  check(!A.isBeginnerShape({ frets: [null, 4, 6, 6, 5, null], barre: null }), 'beginner: a shape up to fret 6 passes');
  check(!A.isBeginnerShape({ frets: [null, 3, 2, 0, 1, 0], barre: null, bass: '3rd' }), 'beginner: an inversion passes');
  check(A.isBeginnerShape({ frets: [null, 3, 2, 0, 1, 0], barre: null, open: true }), 'beginner: an open shape does not pass');
})();

// the share fragment
(function () {
  const s = { keyPc: 6, modeId: 'min', tempo: 133, perChord: 2, row: [1, 6, 3, 7] };
  const frag = T.encodeShare(s);
  check(frag === 'k=Fs&m=min&t=133&b=2&p=i,VI,III,VII', 'share: unexpected fragment ' + frag);
  check(JSON.stringify(T.decodeShare('#' + frag)) === JSON.stringify(s), 'share: encode then decode is not equal');
  const dim = { keyPc: 0, modeId: 'maj', tempo: 40, perChord: 1, row: [1, 7, 5] };
  check(JSON.stringify(T.decodeShare(T.encodeShare(dim))) === JSON.stringify(dim), 'share: a diminished chord does not round-trip');
  for (let key = 0; key < 12; key++) for (const m of T.MODES) {
    const x = { keyPc: key, modeId: m.id, tempo: 100, perChord: 1, row: [1, 2, 3, 4, 5, 6, 7] };
    check(JSON.stringify(T.decodeShare(T.encodeShare(x))) === JSON.stringify(x), 'share: key ' + key + ' ' + m.id + ' does not round-trip');
  }
  const empty = T.defaults();
  ['', '#', 'junk', '#k=&m=&t=&p=', 'k=Z&m=lyd&t=abc&b=x&p=!!', '%E0%A4%A', null, undefined, 42].forEach((bad) => {
    let got;
    try { got = T.decodeShare(bad); } catch (e) { got = 'threw ' + e.message; }
    check(JSON.stringify(got) === JSON.stringify(empty), 'share: a broken fragment (' + String(bad) + ') does not fall back: ' + JSON.stringify(got));
  });
  check(T.decodeShare('k=A&m=min&p=i,VI,XX').row.length === 0, 'share: a row with an unknown chord is not emptied');
  check(T.decodeShare('k=A&m=maj&p=i').row.length === 0, 'share: a chord of another mode is accepted');
  check(T.decodeShare('k=A&m=maj&t=9999').tempo === T.MAX_TEMPO && T.decodeShare('k=A&t=1').tempo === T.MIN_TEMPO, 'share: tempo is not clamped');
  check(T.decodeShare('k=A&m=maj&b=9').perChord === T.MAX_PER_CHORD, 'share: bars per chord are not clamped');
  check(T.decodeShare('k=A&m=maj&b=4&p=' + new Array(5).join('I,') + 'I').row.length === 0, 'share: a row over the bar limit is accepted');
  check(T.decodeShare('k=A&m=maj&b=1&p=' + new Array(16).join('I,') + 'I').row.length === 16, 'share: a row of exactly the limit is refused');
})();

// ---------- sound and files (chord-progressions/audio.js) ----------
const P = require(path.join(site, 'chord-progressions', 'audio.js'));
const hex = (bytes) => Array.from(bytes).map((b) => b.toString(16).padStart(2, '0')).join(' ');
const near = (a, b) => Math.abs(a - b) < 1e-9;

// The tuning the voices use is the atlas's: every open string agrees with OPEN_PC.
(function () {
  const open = new Function(fs.readFileSync(path.join(site, 'guitar-chords', 'data.js'), 'utf8') + '\nreturn OPEN_PC;')();
  check(P.OPEN_MIDI.length === 6 && P.OPEN_MIDI.every((m, i) => m % 12 === open[i]), 'audio: open-string pitches differ from the atlas OPEN_PC');
})();

// MIDI: a known row, byte for byte. Two chords of one bar at 120 BPM (a bar is 1920 ticks, the
// strum offset of 25 ms is 24 ticks): A and high E open, then low E fret 3 and D open.
(function () {
  const shapes = [{ frets: [null, 0, null, null, null, 1] }, { frets: [3, null, 0, null, null, null] }];
  const expected = [
    '4d 54 68 64 00 00 00 06 00 00 00 01 01 e0',
    '4d 54 72 6b 00 00 00 47',
    '00 ff 03 0b 50 72 6f 67 72 65 73 73 69 6f 6e',
    '00 ff 51 03 07 a1 20', '00 ff 58 04 04 02 18 08', '00 c0 19',
    '00 90 2d 5a', '18 90 41 5a',
    '8e 68 80 2d 40', '00 80 41 40', '00 90 2b 5a', '18 90 32 5a',
    '8e 68 80 2b 40', '00 80 32 40', '00 ff 2f 00'
  ].join(' ');
  check(hex(P.midiFile(P.plan(shapes, 1, 120))) === expected, 'midi: bytes for the known row differ:\n' + hex(P.midiFile(P.plan(shapes, 1, 120))) + '\n' + expected);
  // the same row held two bars each at 90 BPM: the end of track is exactly four bars after the start
  const m = P.midiFile(P.plan(shapes, 2, 90));
  check(hex(m.slice(-3)) === 'ff 2f 00', 'midi: no end of track');
  check(hex(m.slice(0, 14)) === '4d 54 68 64 00 00 00 06 00 00 00 01 01 e0', 'midi: header differs at 90 BPM');
  check(hex(m.slice(37, 44)) === '00 ff 51 03 0a 2c 2b', 'midi: 90 BPM is not 666667 microseconds a quarter note: ' + hex(m.slice(37, 44)));
  check(P.vlq(0).join() === '0' && P.vlq(127).join() === '127' && P.vlq(128).join() === '129,0' && P.vlq(1896).join() === '142,104', 'midi: variable length numbers are wrong');
})();

// MIDI: every row the page can make has a track whose length field is its real length, and whose
// notes balance (each on has its off).
(function () {
  if (!A.beginnerShape) return; // already reported above
  for (const mode of T.MODES) for (const per of [1, 2, 3, 4]) {
    const row = T.moodRow(mode.id, 'sad').slice(0, Math.floor(16 / per));
    const cs = T.diatonic(9, mode.id);
    const shapes = row.map((d) => A.beginnerShape(cs[d - 1].typeId, cs[d - 1].rootPc));
    const m = P.midiFile(P.plan(shapes, per, 100));
    const len = (m[18] << 24) | (m[19] << 16) | (m[20] << 8) | m[21];
    check(m.length === 22 + len, 'midi: ' + mode.id + ' x' + per + ': track length field is wrong');
    check(m[m.length - 3] === 0xff && m[m.length - 2] === 0x2f && m[m.length - 1] === 0, 'midi: ' + mode.id + ' x' + per + ': does not end with an end of track');
    const p = P.plan(shapes, per, 100);
    check(p.notes.length > 0 && p.notes.every((n) => n.midi >= 40 && n.midi <= 64 + 24), 'audio: ' + mode.id + ' x' + per + ': a note is outside the guitar');
    check(near(p.seconds, row.length * per * 4 * 60 / 100), 'audio: ' + mode.id + ' x' + per + ': the loop length is not bars x 4 beats');
  }
})();

// WAV: the header (RIFF, 16 bit mono, lengths) and the samples of a short render
(function () {
  const w = P.encodeWav([0, 1, -1, 0.5, 2, -2], 44100);
  check(w.length === 44 + 12, 'wav: length is not header plus two bytes a sample');
  check(String.fromCharCode(...w.slice(0, 4)) === 'RIFF' && String.fromCharCode(...w.slice(8, 16)) === 'WAVEfmt ' && String.fromCharCode(...w.slice(36, 40)) === 'data', 'wav: chunk names are wrong');
  const dv = new DataView(w.buffer);
  check(dv.getUint32(4, true) === w.length - 8, 'wav: RIFF size is not the file length minus 8');
  check(dv.getUint32(16, true) === 16 && dv.getUint16(20, true) === 1 && dv.getUint16(22, true) === 1, 'wav: not PCM mono');
  check(dv.getUint32(24, true) === 44100 && dv.getUint32(28, true) === 88200 && dv.getUint16(32, true) === 2 && dv.getUint16(34, true) === 16, 'wav: rate, byte rate, block align or 16 bit is wrong');
  check(dv.getUint32(40, true) === 12, 'wav: data size is wrong');
  check([0, 1, 2, 3, 4, 5].map((i) => dv.getInt16(44 + i * 2, true)).join() === '0,32767,-32768,16384,32767,-32768', 'wav: samples are not scaled and clipped to 16 bit');
  const p = P.plan([{ frets: [0, 0, 0, 0, 0, 0] }], 1, 120);
  check(P.wavFrames(p) === Math.ceil((2 + P.TAIL_S) * 44100), 'wav: one pass at 120 BPM plus the tail is not 2.5 seconds of frames');
  check(P.fileName('Fs', 'min', 133, 'wav') === 'chord-progression-Fs-min-133bpm.wav', 'audio: file name');
})();

// Scheduling arithmetic: two minutes of a 4 bar loop at 97 BPM, the scheduler waking every 25 ms
// but up to 40 ms late (a busy page), looking 100 ms ahead. Every event is handed over exactly
// once, at its exact time, and the last click sits on the beat grid: nothing drifts.
(function () {
  const shapes = [{ frets: [null, 0, 2, 2, 1, 0] }, { frets: [1, 3, 3, 2, 1, 1] }];
  const p = P.plan(shapes, 2, 97), start = 0.08;
  let from = start, now = 0, seed = 7;
  const got = [];
  while (now < 120) {
    seed = (seed * 1103515245 + 12345) % 2147483648;
    now += P.TICK_MS / 1000 + (seed % 41) / 1000;
    const to = now + P.LOOKAHEAD_S;
    if (to <= from) continue;
    P.windowEvents(p, start, from, to).forEach((e) => got.push(e));
    from = to;
  }
  const passes = Math.floor((from - start) / p.seconds);
  const want = [];
  for (let n = 0; n <= passes + 1; n++) for (const kind of ['note', 'click']) for (const ev of (kind === 'note' ? p.notes : p.clicks)) {
    const time = start + n * p.seconds + ev.t;
    if (time < from) want.push(time);
  }
  check(got.length === want.length && got.length > 0, 'schedule: ' + got.length + ' events handed over, ' + want.length + ' expected');
  check(got.every((e) => e.time >= start && e.time < from), 'schedule: an event outside the window');
  const clicks = got.filter((e) => e.kind === 'click'), beat = 60 / 97;
  clicks.sort((a, b) => a.time - b.time);
  check(clicks.every((e, i) => near(e.time, start + i * beat)), 'schedule: a click is off the beat grid (drift)');
  check(clicks.length > 190, 'schedule: fewer clicks than two minutes at 97 BPM hold');
  check(clicks.filter((e) => e.ev.accent).length === Math.ceil(clicks.length / 4), 'schedule: the accent is not on every fourth click');
  check(P.windowEvents(p, start, start, start + 1000, 1).filter((e) => e.kind === 'click').length === 16, 'schedule: one pass of 4 bars is not 16 clicks');
  check(P.windowEvents(p, 0, 0, 1e9, 1).every((e) => e.pass === 0), 'schedule: a single pass runs twice');
  const pos = P.position(p, 2 * 4 * 60 / 97 + 0.01, true);
  check(pos && pos.chord === 1 && pos.bar === 2 && pos.beat === 0, 'schedule: position after two bars is not the second chord');
  check(P.position(p, p.seconds + 1, false) === null && P.position(p, -1, true) === null, 'schedule: position outside a single pass is not null');
})();

// The Guitar Chord Atlas strums a shape with the same voicing: low string first, muted strings
// skipped, one gap between strings (the fast strum of this page, or the atlas's slow one).
(function () {
  const C = { frets: [null, 3, 2, 0, 1, 0] }, G = { frets: [3, 2, 0, 0, 0, 3] };
  const c = P.strumPlan(C, P.STRUM_S), g = P.strumPlan(G, P.STRUM_S), slow = P.strumPlan(G, P.SLOW_STRUM_S);
  check(c.length === 5 && c.map((n) => n.string).join() === '1,2,3,4,5', 'strumPlan: open C is not strings 1 to 5');
  check(c.map((n) => n.midi).join() === '48,52,55,60,64', 'strumPlan: open C is not C3 E3 G3 C4 E4');
  check(c.every((n, k) => near(n.t, k * P.STRUM_S)), 'strumPlan: the notes of open C are not one strum gap apart');
  check(g.length === 6 && g.map((n) => n.midi).join() === '43,47,50,55,59,67', 'strumPlan: open G is not G2 B2 D3 G3 B3 G4');
  check(P.SLOW_STRUM_S === 0.35 && slow.every((n, k) => near(n.t, k * 0.35)), 'strumPlan: the slow strum is not 0.35 s per string');
  check(P.strumPlan({ frets: [null, null, null, null, null, null] }, 0.1).length === 0, 'strumPlan: a fully muted shape makes a note');
  check(P.strumPlan(C, P.STRUM_S).map((n) => n.midi).join() === P.voicing(C).map((v) => v.midi).join(), 'strumPlan: differs from the progressions voicing');
})();

if (errors.length) { console.error(errors.join('\n')); console.error(errors.length + ' problem(s)'); process.exit(1); }
console.log('chord progressions: ' + checks + ' checks (4 modes x 12 keys x 7 chords, 5 moods, 6 starting points, the beginner shapes, the share link, the MIDI and WAV files, the scheduling), all fine');
