// The theory behind the Chord Progressions tool: keys, modes, the diatonic chords of a key, the
// "what usually comes next" table by function, the mood presets, the starting points and the share fragment.
// Pure functions and tables, no DOM, no network, no clock: scripts/check-progressions.js loads
// this file in Node and checks it, and the page loads it as a plain script (global `Theory`).
//
// Everything here is a hand-written table, not an analysis: a mood is a preset, a suggestion is a
// row of a table. The page says so.
var Theory = (function () {
  'use strict';

  var MAX_BARS = 16;                 // bars in the whole row
  var MIN_TEMPO = 40, MAX_TEMPO = 200;
  var MAX_PER_CHORD = 4;             // 1 to 4 bars per chord
  var DEFAULT_TEMPO = 90;

  var LETTERS = 'CDEFGAB';
  var LETTER_PC = [0, 2, 4, 5, 7, 9, 11];

  // The twelve keys by pitch class. `token` is the ASCII form in the share fragment (s = sharp).
  // `flat` and `sharp` are the names used for it: a flat-side name for major and Mixolydian, a
  // sharp-side one for minor and Dorian where the two differ (C-sharp minor, not D-flat minor),
  // so that no key needs a double sharp or a double flat.
  var KEYS = [
    { pc: 0, token: 'C', flat: 'C', sharp: 'C' },
    { pc: 1, token: 'Cs', flat: 'D♭', sharp: 'C♯' },
    { pc: 2, token: 'D', flat: 'D', sharp: 'D' },
    { pc: 3, token: 'Ds', flat: 'E♭', sharp: 'E♭' },
    { pc: 4, token: 'E', flat: 'E', sharp: 'E' },
    { pc: 5, token: 'F', flat: 'F', sharp: 'F' },
    { pc: 6, token: 'Fs', flat: 'F♯', sharp: 'F♯' },
    { pc: 7, token: 'G', flat: 'G', sharp: 'G' },
    { pc: 8, token: 'Gs', flat: 'A♭', sharp: 'G♯' },
    { pc: 9, token: 'A', flat: 'A', sharp: 'A' },
    { pc: 10, token: 'As', flat: 'B♭', sharp: 'B♭' },
    { pc: 11, token: 'B', flat: 'B', sharp: 'B' }
  ];

  // Modes. `id` is the `m=` of the share fragment. `steps` are the scale in semitones from the
  // tonic; `types` the atlas chord type (guitar-chords/data.js TYPES id) of each diatonic triad;
  // `numerals` how the page writes them (capital: major, small: minor, ° diminished).
  var MODES = [
    { id: 'maj', name: 'Major', sharpNames: false,
      steps: [0, 2, 4, 5, 7, 9, 11],
      types: ['maj', 'min', 'min', 'maj', 'maj', 'min', 'dim'],
      numerals: ['I', 'ii', 'iii', 'IV', 'V', 'vi', 'vii°'] },
    { id: 'min', name: 'Minor', sharpNames: true,
      steps: [0, 2, 3, 5, 7, 8, 10],
      types: ['min', 'dim', 'maj', 'min', 'min', 'maj', 'maj'],
      numerals: ['i', 'ii°', 'III', 'iv', 'v', 'VI', 'VII'] },
    { id: 'dor', name: 'Dorian', sharpNames: true,
      steps: [0, 2, 3, 5, 7, 9, 10],
      types: ['min', 'min', 'maj', 'maj', 'min', 'dim', 'maj'],
      numerals: ['i', 'ii', 'III', 'IV', 'v', 'vi°', 'VII'] },
    { id: 'mix', name: 'Mixolydian', sharpNames: false,
      steps: [0, 2, 4, 5, 7, 9, 10],
      types: ['maj', 'min', 'dim', 'maj', 'min', 'min', 'maj'],
      numerals: ['I', 'ii', 'iii°', 'IV', 'v', 'vi', 'VII'] }
  ];

  var TYPE_SYM = { maj: '', min: 'm', dim: 'dim' };

  // Function of each degree (1 to 7). The same split in every mode, a simplification: the tonic
  // side (1 3 6), the subdominant side (2 4) and the dominant side (5 7).
  var FUNCTIONS = ['tonic', 'subdominant', 'dominant'];
  var FUNCTION_OF = [null, 'tonic', 'subdominant', 'tonic', 'subdominant', 'dominant', 'tonic', 'dominant'];

  // The everyday word for each function. The page says it first, with the term after it.
  var ROLES = { tonic: 'home', subdominant: 'away', dominant: 'tension' };

  // What usually comes next, by degree of the chord just played: per function, the degrees that
  // follow it, most usual first. Hand-written, one table per mode; every function is non-empty.
  function row(t, s, d) { return { tonic: t, subdominant: s, dominant: d }; }
  var NEXT = {
    maj: [null,
      row([6, 3], [4, 2], [5, 7]),
      row([1, 6], [4], [5, 7]),
      row([6, 1], [4, 2], [5]),
      row([1, 6], [2], [5, 7]),
      row([1, 6], [4, 2], [7]),
      row([3, 1], [4, 2], [5]),
      row([1, 3], [2, 4], [5])],
    min: [null,
      row([6, 3], [4, 2], [7, 5]),
      row([1, 6], [4], [5, 7]),
      row([6, 1], [4], [7, 5]),
      row([1, 6], [2], [5, 7]),
      row([1, 6], [4], [7]),
      row([3, 1], [4, 2], [7, 5]),
      row([3, 1, 6], [4], [5])],
    dor: [null,
      row([6, 3], [4, 2], [7, 5]),
      row([1], [4], [7, 5]),
      row([1, 6], [4, 2], [7]),
      row([1, 6], [2], [7, 5]),
      row([1, 6], [4], [7]),
      row([1, 3], [4, 2], [7, 5]),
      row([1, 3], [4], [5])],
    mix: [null,
      row([6, 3], [4, 2], [7, 5]),
      row([1, 6], [4], [5, 7]),
      row([6, 1], [4], [7]),
      row([1, 6], [2], [7, 5]),
      row([1, 6], [4], [7]),
      row([1, 3], [4, 2], [7, 5]),
      row([1, 6], [4], [5])]
  };

  // Mood presets: a stock progression per mode, as degrees. A preset puts its progression on the
  // row and moves the chords it uses to the front of the next-chord list. Nothing else.
  // `note` is how it sounds, one line for all four modes, so it claims little about the chords.
  var MOODS = [
    { id: 'bright', name: 'Bright', note: 'cheerful and open.' },
    { id: 'sad', name: 'Sad', note: 'wistful, it starts on a minor chord.' },
    { id: 'tense', name: 'Tense', note: 'uneasy, as if something is about to happen.' },
    { id: 'dreamy', name: 'Dreamy', note: 'soft and floating, in no hurry.' },
    { id: 'driving', name: 'Driving', note: 'keeps moving and comes round again, good for steady strumming.' }
  ];
  var PRESETS = {
    maj: { bright: [1, 5, 6, 4], sad: [6, 4, 1, 5], tense: [2, 7, 3, 5], dreamy: [4, 1, 3, 6], driving: [1, 4, 5, 4] },
    min: { bright: [3, 7, 6, 7], sad: [1, 6, 3, 7], tense: [1, 2, 5, 5], dreamy: [6, 3, 7, 1], driving: [1, 7, 6, 7] },
    dor: { bright: [1, 4, 7, 4], sad: [1, 5, 7, 1], tense: [1, 2, 6, 5], dreamy: [1, 3, 4, 2], driving: [1, 7, 4, 1] },
    mix: { bright: [1, 7, 4, 1], sad: [6, 5, 4, 1], tense: [1, 3, 4, 5], dreamy: [1, 6, 2, 4], driving: [1, 4, 7, 4] }
  };

  // Starting points: loops and traditional songs a beginner knows, as degrees of Major, one bar a
  // chord. Traditional only: their chords can be checked against the tune and nothing is to clear.
  var START_MODE = 'maj', START_PER_CHORD = 1;
  var STARTS = [
    { id: 'pop', name: 'Pop four chords', tempo: 90, row: [1, 5, 6, 4],
      note: 'The four chords of many pop songs.' },
    { id: 'oldies', name: 'Oldies four chords', tempo: 90, row: [1, 6, 4, 5],
      note: 'The same four in another order, heard in many songs of the 1950s.' },
    { id: 'blues', name: 'Twelve-bar blues', tempo: 100, row: [1, 1, 1, 1, 4, 4, 1, 1, 5, 4, 1, 1],
      note: 'Twelve bars, then round again. Played here with plain chords, not sevenths.' },
    { id: 'mary', name: 'Mary Had a Little Lamb', tempo: 100, row: [1, 1, 5, 1, 1, 1, 5, 1],
      note: 'Start singing with the first strum.' },
    { id: 'world', name: 'He\'s Got the Whole World', tempo: 100, row: [1, 1, 5, 5, 1, 1, 5, 1],
      note: 'One chord for each line, except the last, which changes half way.' },
    { id: 'saints', name: 'When the Saints', tempo: 120, row: [1, 1, 1, 1, 1, 1, 5, 5, 1, 1, 4, 4, 1, 5, 1, 1],
      note: 'Sing "Oh when the" first: the first strum of the song lands on "saints".' }
  ];

  // The id of the starting point the row is, or null. The key and the tempo may be any.
  function startOf(modeId, perChord, row) {
    if (modeId !== START_MODE || perChord !== START_PER_CHORD) return null;
    for (var i = 0; i < STARTS.length; i++) if (STARTS[i].row.join() === row.join()) return STARTS[i].id;
    return null;
  }

  function modeById(id) {
    for (var i = 0; i < MODES.length; i++) if (MODES[i].id === id) return MODES[i];
    return null;
  }
  function keyByToken(t) {
    for (var i = 0; i < KEYS.length; i++) if (KEYS[i].token === t) return KEYS[i];
    return null;
  }
  function accStr(a) { return a === 0 ? '' : a > 0 ? '♯'.repeat(a) : '♭'.repeat(-a); }

  // The name of the key as shown, for example 'A♭' (major) or 'G♯' (minor).
  function keyName(keyPc, modeId) {
    var k = KEYS[keyPc], m = modeById(modeId);
    return m.sharpNames ? k.sharp : k.flat;
  }

  // Note name of the scale degree `i` (0 to 6): the letters go in order, so no letter repeats.
  function spell(keyPc, modeId, i) {
    var m = modeById(modeId);
    var root = keyName(keyPc, modeId);
    var rootLetter = LETTERS.indexOf(root.charAt(0));
    var letter = (rootLetter + i) % 7;
    var pc = (keyPc + m.steps[i]) % 12;
    var acc = (((pc - LETTER_PC[letter]) % 12) + 18) % 12 - 6;
    return LETTERS.charAt(letter) + accStr(acc);
  }

  // The seven diatonic chords of a key in a mode.
  function diatonic(keyPc, modeId) {
    var m = modeById(modeId);
    return m.steps.map(function (st, i) {
      var type = m.types[i];
      var root = spell(keyPc, modeId, i);
      var third = spell(keyPc, modeId, (i + 2) % 7), fifth = spell(keyPc, modeId, (i + 4) % 7);
      return {
        degree: i + 1,
        numeral: m.numerals[i],
        name: root + TYPE_SYM[type],
        root: root,
        rootPc: (keyPc + st) % 12,
        typeId: type,
        notes: [root, third, fifth],
        fn: FUNCTION_OF[i + 1]
      };
    });
  }

  // The chords that usually follow `degree`, grouped in order tonic, subdominant, dominant; each
  // { degree, numeral, fn }. With a mood, the chords of its preset come first (the order inside
  // the two halves is kept).
  function nextChords(modeId, degree, moodId) {
    var m = modeById(modeId), t = NEXT[modeId] && NEXT[modeId][degree];
    if (!m || !t) return [];
    var out = [];
    FUNCTIONS.forEach(function (fn) {
      t[fn].forEach(function (d) { out.push({ degree: d, numeral: m.numerals[d - 1], fn: fn }); });
    });
    var preset = moodId && PRESETS[modeId] && PRESETS[modeId][moodId];
    if (preset) {
      var used = out.filter(function (c) { return preset.indexOf(c.degree) !== -1; });
      var rest = out.filter(function (c) { return preset.indexOf(c.degree) === -1; });
      out = used.concat(rest);
    }
    return out;
  }

  // A mood's stock progression as a row of degrees (a copy).
  function moodRow(modeId, moodId) {
    var p = PRESETS[modeId] && PRESETS[modeId][moodId];
    return p ? p.slice() : [];
  }

  function clamp(n, lo, hi) { return Math.min(hi, Math.max(lo, n)); }
  function fitsRow(chordCount, perChord) { return chordCount * perChord <= MAX_BARS; }

  // ---------- the share fragment: k=A&m=min&t=90&b=1&p=i,VI,III,VII ----------
  function numeralToken(n) { return n.replace('°', 'o'); }

  // state: { keyPc, modeId, tempo, perChord, row: [degree...] }
  function encodeShare(s) {
    var m = modeById(s.modeId);
    var p = s.row.map(function (d) { return numeralToken(m.numerals[d - 1]); }).join(',');
    return 'k=' + KEYS[s.keyPc].token + '&m=' + s.modeId + '&t=' + s.tempo + '&b=' + s.perChord + '&p=' + p;
  }

  // Anything that is not a valid fragment gives the defaults; a broken row gives an empty row.
  function defaults() { return { keyPc: 0, modeId: 'maj', tempo: DEFAULT_TEMPO, perChord: 1, row: [] }; }
  function decodeShare(frag) {
    var s = defaults();
    if (typeof frag !== 'string') return s;
    var q = {};
    frag.replace(/^#/, '').split('&').forEach(function (kv) {
      var i = kv.indexOf('=');
      if (i > 0) { try { q[kv.slice(0, i)] = decodeURIComponent(kv.slice(i + 1)); } catch (e) { /* skip */ } }
    });
    var key = keyByToken(q.k);
    if (key) s.keyPc = key.pc;
    var m = modeById(q.m);
    if (m) s.modeId = m.id;
    if (/^\d+$/.test(q.t || '')) s.tempo = clamp(parseInt(q.t, 10), MIN_TEMPO, MAX_TEMPO);
    if (/^\d+$/.test(q.b || '')) s.perChord = clamp(parseInt(q.b, 10), 1, MAX_PER_CHORD);
    if (q.p) {
      var mode = modeById(s.modeId);
      var row = q.p.split(',').map(function (tok) {
        for (var i = 0; i < mode.numerals.length; i++) if (numeralToken(mode.numerals[i]) === tok) return i + 1;
        return 0;
      });
      if (row.length && row.every(function (d) { return d > 0; }) && fitsRow(row.length, s.perChord)) s.row = row;
    }
    return s;
  }

  var api = {
    MAX_BARS: MAX_BARS, MIN_TEMPO: MIN_TEMPO, MAX_TEMPO: MAX_TEMPO, MAX_PER_CHORD: MAX_PER_CHORD,
    DEFAULT_TEMPO: DEFAULT_TEMPO,
    KEYS: KEYS, MODES: MODES, MOODS: MOODS, FUNCTIONS: FUNCTIONS, FUNCTION_OF: FUNCTION_OF, ROLES: ROLES,
    NEXT: NEXT, PRESETS: PRESETS,
    STARTS: STARTS, START_MODE: START_MODE, START_PER_CHORD: START_PER_CHORD, startOf: startOf,
    modeById: modeById, keyName: keyName, diatonic: diatonic, nextChords: nextChords, moodRow: moodRow,
    fitsRow: fitsRow, encodeShare: encodeShare, decodeShare: decodeShare, defaults: defaults
  };
  if (typeof module !== 'undefined' && module.exports) module.exports = api;
  return api;
})();
