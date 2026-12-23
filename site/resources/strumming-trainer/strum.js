// The plan of the Strumming Trainer: the presets, the timed strokes of one bar, the share
// fragment and the count under the grid. Everything here is a plain function with no DOM and no
// clock, so scripts/check-strumming.js loads this file in Node and checks it; trainer.js is the
// page. The notes of a chord are the guitar voicing of chord-progressions/audio.js (ProgAudio),
// and a stroke is listed in the same shape as that file's notes, so its windowEvents schedules
// the bar exactly once per event with no drift.
var StrumPlan = (function () {
  'use strict';

  var MIN_TEMPO = 40, MAX_TEMPO = 160, DEFAULT_TEMPO = 60;
  var STRUM_GAP_MAX_S = 0.025;  // the gap between two strings of one stroke, as in the Chord Progressions strum
  var UP_DROPPED = 2;           // an up stroke leaves out the lowest two strings of the chord
  var SWING_OFFBEAT = 2 / 3;    // where the off-beat eighth falls in the beat when swung (straight is 1/2)

  // meter: beats in the bar. Two eighth-note slots to a beat.
  var METERS = { 4: { beats: 4, slots: 8 }, 3: { beats: 3, slots: 6 } };

  // The chord types of the picker: the beginner shapes of the Guitar Chord Atlas, by its type id.
  var CHORD_TYPES = ['maj', 'min', '7', 'm7', 'maj7', 'sus2', 'sus4'];

  var PRESETS = [
    { id: 'down', name: 'All downs', pattern: 'D-D-D-D-', meter: 4, swing: false },
    { id: 'downup', name: 'Down-up', pattern: 'DUDUDUDU', meter: 4, swing: false },
    { id: 'island', name: 'Island', pattern: 'D-DU-UDU', meter: 4, swing: false },
    { id: 'shuffle', name: 'Shuffle', pattern: 'D-DUD-DU', meter: 4, swing: true },
    { id: 'waltz', name: 'Waltz', pattern: 'D-DUDU', meter: 3, swing: false }
  ];

  function presetById(id) { return PRESETS.filter(function (p) { return p.id === id; })[0] || null; }

  function defaults() {
    var p = presetById('island');
    return { pattern: p.pattern, meter: p.meter, tempo: DEFAULT_TEMPO, swing: p.swing, chord: null };
  }

  function slotsOf(meter) { return METERS[meter] ? METERS[meter].slots : 0; }
  function beatsOf(meter) { return METERS[meter] ? METERS[meter].beats : 0; }
  function validPattern(pattern, meter) {
    return typeof pattern === 'string' && pattern.length === slotsOf(meter) && /^[DU-]+$/.test(pattern);
  }

  // The count under the grid: 1 & 2 & 3 & 4 &
  function countLabels(meter) {
    var out = [];
    for (var b = 1; b <= beatsOf(meter); b++) out.push(String(b), '&');
    return out;
  }

  // A pattern for another meter: cut, or filled up with misses.
  function resize(pattern, meter) {
    var n = slotsOf(meter), p = pattern.slice(0, n);
    while (p.length < n) p += '-';
    return p;
  }

  // ---------- time ----------
  function beatSeconds(tempo) { return 60 / tempo; }
  function barSeconds(meter, tempo) { return beatsOf(meter) * beatSeconds(tempo); }
  // Seconds from the start of the bar to a slot: slot 2k is on beat k, slot 2k+1 half a beat later,
  // or two thirds of a beat later when swung.
  function slotTime(slot, tempo, swing) {
    var beat = Math.floor(slot / 2), off = slot % 2 === 1;
    return (beat + (off ? (swing ? SWING_OFFBEAT : 0.5) : 0)) * beatSeconds(tempo);
  }
  // The gap between the strings of one stroke: 25 ms, less at the top tempos so six strings fit in
  // a third of a beat (the shortest distance between two strokes is the swung one).
  function strokeGap(tempo) { return Math.min(STRUM_GAP_MAX_S, beatSeconds(tempo) / 18); }

  // ---------- one stroke ----------
  // The notes of a stroke of `voicing` ([{string, midi}] low string first, ProgAudio.voicing's
  // list): a down is the list as it is, an up is it reversed with the lowest two left out.
  function strokeNotes(voicing, dir) {
    if (dir === 'D') return voicing.slice();
    var keep = voicing.slice(Math.min(UP_DROPPED, Math.max(0, voicing.length - 2)));
    return keep.reverse();
  }

  function audio() {
    if (typeof ProgAudio !== 'undefined') return ProgAudio;
    return require('../chord-progressions/audio.js');
  }

  // One bar. `shape` is a Guitar Chord Atlas shape, or null for the muted "chk" (a stroke with no
  // pitch). Returns, in seconds from the start of the bar:
  //   notes   {t, end, midi, dir, slot, vel}  one per sounding string (midi null: the chk of a muted stroke)
  //   clicks  {t, accent}                     one per beat, beat 1 accented
  //   slotTimes  the start of each slot, for the lit arrow
  // plus tempo, seconds (the bar), chords and perChord (1, so ProgAudio's engine can read it).
  function plan(pattern, meter, tempo, swing, shape) {
    var n = slotsOf(meter), bar = barSeconds(meter, tempo), gap = strokeGap(tempo);
    var voicing = shape ? audio().voicing(shape) : null;
    var strokes = [], notes = [], clicks = [], slotTimes = [];
    for (var s = 0; s < n; s++) {
      var t = slotTime(s, tempo, swing);
      slotTimes.push(t);
      var d = pattern.charAt(s);
      if (d === 'D' || d === 'U') strokes.push({ slot: s, t: t, dir: d });
    }
    strokes.forEach(function (st, i) {
      // a chord rings until the next stroke, which damps it; the last one until the first of the next bar
      var next = i + 1 < strokes.length ? strokes[i + 1].t : strokes[0].t + bar;
      var end = Math.max(st.t + 0.05, next);
      var vel = st.dir === 'D' ? 1 : 0.6;
      if (!voicing) {
        notes.push({ t: st.t, end: end, midi: null, dir: st.dir, slot: st.slot, vel: vel });
        return;
      }
      strokeNotes(voicing, st.dir).forEach(function (v, k) {
        notes.push({ t: st.t + k * gap, end: end, midi: v.midi, dir: st.dir, slot: st.slot, vel: vel });
      });
    });
    for (var b = 0; b < beatsOf(meter); b++) clicks.push({ t: b * beatSeconds(tempo), accent: b === 0 });
    return { tempo: tempo, meter: meter, seconds: bar, notes: notes, clicks: clicks, slotTimes: slotTimes, chords: 1, perChord: 1, strokes: strokes };
  }

  // The slot that is lit `elapsed` seconds into a loop of `p`: the last slot that has started.
  // Null before the start.
  function slotAt(p, elapsed) {
    if (!(p.seconds > 0) || elapsed < 0) return null;
    var t = elapsed % p.seconds, at = 0;
    for (var i = 0; i < p.slotTimes.length; i++) if (p.slotTimes[i] <= t) at = i;
    return at;
  }

  // ---------- the share fragment: #p=D-DU-UDU&m=4&t=60&s=0&c=0.maj ----------
  function encodeShare(s) {
    var out = 'p=' + s.pattern + '&m=' + s.meter + '&t=' + s.tempo + '&s=' + (s.swing ? 1 : 0);
    if (s.chord) out += '&c=' + s.chord.root + '.' + s.chord.type;
    return '#' + out;
  }

  // The state of a fragment. Anything broken (a pattern of the wrong length or with another letter,
  // a meter or tempo out of range, a chord that is not on the list, a repeated or unknown key) is
  // the Island preset at 60 BPM, whole: a half-read link would play something nobody shared.
  function decodeShare(hash) {
    var bad = defaults();
    var h = String(hash || '').replace(/^#/, '');
    if (!h || h.length > 120) return bad;
    var kv = {};
    var parts = h.split('&');
    for (var i = 0; i < parts.length; i++) {
      var eq = parts[i].indexOf('=');
      if (eq < 1) return bad;
      var k = parts[i].slice(0, eq), v = parts[i].slice(eq + 1);
      if (!/^[pmtsc]$/.test(k) || Object.prototype.hasOwnProperty.call(kv, k)) return bad;
      kv[k] = v;
    }
    if (!kv.p || !/^[1-9]\d*$/.test(kv.m || '4') || !METERS[kv.m || '4']) return bad;
    var meter = +(kv.m || '4');
    if (!validPattern(kv.p, meter)) return bad;
    var tempo = DEFAULT_TEMPO;
    if (kv.t !== undefined) {
      if (!/^\d{1,3}$/.test(kv.t)) return bad;
      tempo = +kv.t;
      if (tempo < MIN_TEMPO || tempo > MAX_TEMPO) return bad;
    }
    var swing = false;
    if (kv.s !== undefined) {
      if (kv.s !== '0' && kv.s !== '1') return bad;
      swing = kv.s === '1';
    }
    var chord = null;
    if (kv.c !== undefined) {
      var m = /^(\d{1,2})\.([A-Za-z0-9]+)$/.exec(kv.c);
      if (!m || +m[1] > 11 || CHORD_TYPES.indexOf(m[2]) < 0) return bad;
      chord = { root: +m[1], type: m[2] };
    }
    return { pattern: kv.p, meter: meter, tempo: tempo, swing: swing, chord: chord };
  }

  var api = {
    MIN_TEMPO: MIN_TEMPO, MAX_TEMPO: MAX_TEMPO, DEFAULT_TEMPO: DEFAULT_TEMPO, STRUM_GAP_MAX_S: STRUM_GAP_MAX_S,
    UP_DROPPED: UP_DROPPED, SWING_OFFBEAT: SWING_OFFBEAT, METERS: METERS, CHORD_TYPES: CHORD_TYPES, PRESETS: PRESETS,
    presetById: presetById, defaults: defaults, slotsOf: slotsOf, beatsOf: beatsOf, validPattern: validPattern,
    countLabels: countLabels, resize: resize, beatSeconds: beatSeconds, barSeconds: barSeconds, slotTime: slotTime,
    strokeGap: strokeGap, strokeNotes: strokeNotes, plan: plan, slotAt: slotAt, encodeShare: encodeShare, decodeShare: decodeShare
  };
  if (typeof module !== 'undefined' && module.exports) module.exports = api;
  return api;
})();
