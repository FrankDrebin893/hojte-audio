// The sound and the files of the Chord Progressions page: the plan of one pass of the loop (which
// string sounds when), the look-ahead scheduling on the audio clock, a plucked-string voice, the
// click, the WAV and the MIDI writers. Everything that decides a time or a byte is a plain
// function with no DOM, so scripts/check-progressions.js loads this file in Node and checks it;
// only `makeEngine`, `pluck`, `click` and `renderWav` touch Web Audio, and only through a context
// they are given. Nothing here makes an AudioContext before a tap, and nothing is sent anywhere.
var ProgAudio = (function () {
  'use strict';

  var OPEN_MIDI = [40, 45, 50, 55, 59, 64]; // low E to high E, standard tuning (E2 A2 D3 G3 B3 E4)
  var BEATS_PER_BAR = 4;
  var STRUM_S = 0.025;       // a downstrum: each next string sounds this much later
  var SLOW_STRUM_S = 0.35;   // the Guitar Chord Atlas's slow strum: one string at a time, to hear each
  var LOOKAHEAD_S = 0.1;     // events are handed to the audio clock this far ahead
  var TICK_MS = 25;          // how often the scheduler looks
  var SAMPLE_RATE = 44100;
  var TAIL_S = 0.5;          // the WAV runs this long past one pass, for the last chord to die away
  var PPQ = 480;             // MIDI ticks per quarter note
  var VELOCITY = 90;
  var GM_STEEL_GUITAR = 25;  // General MIDI "Acoustic Guitar (steel)", zero-based

  // ---------- the plan of one pass ----------
  function beatSeconds(tempo) { return 60 / tempo; }
  function barSeconds(tempo) { return BEATS_PER_BAR * beatSeconds(tempo); }

  // The pitches a shape sounds, low string first: [{ string, midi }]. A muted string (null) is skipped.
  function voicing(shape) {
    var out = [];
    shape.frets.forEach(function (f, s) { if (f !== null && f !== undefined) out.push({ string: s, midi: OPEN_MIDI[s] + f }); });
    return out;
  }

  // One strum of a shape, for the Guitar Chord Atlas: [{ string, midi, t }], low string first,
  // `t` seconds from the first note, a muted string skipped. `gap` is STRUM_S or SLOW_STRUM_S.
  function strumPlan(shape, gap) {
    return voicing(shape).map(function (v, k) { return { string: v.string, midi: v.midi, t: k * gap }; });
  }

  // One pass of the loop, in seconds from its start. `shapes` is one atlas shape per chord of the
  // row; each chord is held for `perChord` bars. The click is listed whatever the page's switch
  // says: the player leaves it out, the files never carry it.
  function plan(shapes, perChord, tempo) {
    var bar = barSeconds(tempo), beat = beatSeconds(tempo);
    var bars = shapes.length * perChord, notes = [], clicks = [];
    shapes.forEach(function (shape, i) {
      var t0 = i * perChord * bar, end = (i + 1) * perChord * bar;
      voicing(shape).forEach(function (v, k) {
        notes.push({ t: t0 + k * STRUM_S, end: end, midi: v.midi, chord: i });
      });
    });
    for (var b = 0; b < bars * BEATS_PER_BAR; b++) clicks.push({ t: b * beat, accent: b % BEATS_PER_BAR === 0 });
    return { tempo: tempo, perChord: perChord, bars: bars, seconds: bars * bar, notes: notes, clicks: clicks, chords: shapes.length };
  }

  // ---------- scheduling on the audio clock ----------
  // The events of a plan that fall in [from, to), as { time, kind, ev, pass }, with the plan's first
  // pass starting at `start`. The time of an event is start + pass * length + its own time, one
  // multiplication and no running sum, so a loop that runs for an hour is as exact as its first
  // pass: nothing drifts. Consecutive windows share a border, so every event comes out exactly once.
  // `passes` limits the passes (1 plays the row once); omit it to loop.
  function windowEvents(p, start, from, to, passes) {
    var out = [];
    if (!(p.seconds > 0) || !(to > from)) return out;
    var n = Math.max(0, Math.floor((from - start) / p.seconds) - 1);
    for (; start + n * p.seconds < to; n++) {
      if (passes && n >= passes) break;
      var base = start + n * p.seconds;
      [['note', p.notes], ['click', p.clicks]].forEach(function (g) {
        g[1].forEach(function (ev) {
          var time = base + ev.t;
          if (time >= from && time < to) out.push({ time: time, kind: g[0], ev: ev, pass: n });
        });
      });
    }
    return out;
  }

  // Where a loop is `elapsed` seconds after its start: the chord, the bar of the whole row (from 0)
  // and the beat in the bar (from 0). Before the start it is null.
  function position(p, elapsed, loop) {
    if (!(p.seconds > 0) || elapsed < 0) return null;
    if (!loop && elapsed >= p.seconds) return null;
    var t = elapsed % p.seconds, bar = Math.floor(t / barSeconds(p.tempo));
    return {
      chord: Math.min(p.chords - 1, Math.floor(bar / p.perChord)),
      bar: bar,
      beat: Math.floor((t - bar * barSeconds(p.tempo)) / beatSeconds(p.tempo))
    };
  }

  // ---------- the WAV ----------
  function u16(a, v) { a.push(v & 255, (v >> 8) & 255); }
  function u32(a, v) { a.push(v & 255, (v >>> 8) & 255, (v >>> 16) & 255, (v >>> 24) & 255); }
  function ascii(a, s) { for (var i = 0; i < s.length; i++) a.push(s.charCodeAt(i)); }

  // The 44 bytes in front of `dataBytes` bytes of 16 bit mono PCM.
  function wavHeader(dataBytes, rate) {
    var h = [];
    ascii(h, 'RIFF'); u32(h, 36 + dataBytes); ascii(h, 'WAVE');
    ascii(h, 'fmt '); u32(h, 16); u16(h, 1); u16(h, 1); u32(h, rate); u32(h, rate * 2); u16(h, 2); u16(h, 16);
    ascii(h, 'data'); u32(h, dataBytes);
    return h;
  }

  // Samples in -1..1 (anything outside is clipped) to a complete WAV file.
  function encodeWav(samples, rate) {
    var n = samples.length, out = new Uint8Array(44 + n * 2);
    out.set(wavHeader(n * 2, rate), 0);
    for (var i = 0; i < n; i++) {
      var v = Math.max(-1, Math.min(1, samples[i] || 0));
      var q = Math.round(v < 0 ? v * 32768 : v * 32767);
      out[44 + i * 2] = q & 255;
      out[45 + i * 2] = (q >> 8) & 255;
    }
    return out;
  }

  function wavFrames(p) { return Math.ceil((p.seconds + TAIL_S) * SAMPLE_RATE); }

  // ---------- the MIDI file: type 0, one track, the guitar on channel 1 ----------
  function vlq(v) {
    var bytes = [v & 127];
    while ((v >>= 7) > 0) bytes.unshift((v & 127) | 128);
    return bytes;
  }
  function ticks(seconds, tempo) { return Math.round(seconds * tempo / 60 * PPQ); }

  // A type 0 file with the tempo, 4/4, the notes of one pass and an end of track exactly at the end
  // of the loop, so a DAW takes it in at the right length. No click, no tail.
  function midiFile(p) {
    var ev = [];
    p.notes.forEach(function (n, i) {
      ev.push({ tick: ticks(n.t, p.tempo), off: 0, i: i, midi: n.midi });
      ev.push({ tick: ticks(n.end, p.tempo), off: 1, i: i, midi: n.midi });
    });
    // note-offs first at the same tick, then the order they were made in
    ev.sort(function (a, b) { return a.tick - b.tick || b.off - a.off || a.i - b.i; });
    var tr = [], name = 'Progression', last = 0, us = Math.round(60000000 / p.tempo);
    tr.push(0, 0xFF, 0x03, name.length);
    for (var c = 0; c < name.length; c++) tr.push(name.charCodeAt(c));
    tr.push(0, 0xFF, 0x51, 0x03, (us >> 16) & 255, (us >> 8) & 255, us & 255);
    tr.push(0, 0xFF, 0x58, 0x04, BEATS_PER_BAR, 2, 24, 8);
    tr.push(0, 0xC0, GM_STEEL_GUITAR);
    ev.forEach(function (e) {
      Array.prototype.push.apply(tr, vlq(e.tick - last));
      last = e.tick;
      tr.push(e.off ? 0x80 : 0x90, e.midi, e.off ? 64 : VELOCITY);
    });
    var end = Math.max(last, ticks(p.seconds, p.tempo));
    Array.prototype.push.apply(tr, vlq(end - last));
    tr.push(0xFF, 0x2F, 0x00);
    // MThd, length 6, format 0, one track, PPQ ticks per quarter (all big endian)
    var head = [0x4D, 0x54, 0x68, 0x64, 0, 0, 0, 6, 0, 0, 0, 1, (PPQ >> 8) & 255, PPQ & 255];
    var mt = [0x4D, 0x54, 0x72, 0x6B, (tr.length >>> 24) & 255, (tr.length >>> 16) & 255, (tr.length >>> 8) & 255, tr.length & 255];
    return new Uint8Array(head.concat(mt, tr));
  }

  // The name of a download, from the key's share token, the mode's id and the tempo.
  function fileName(keyToken, modeId, tempo, ext) {
    return 'chord-progression-' + keyToken + '-' + modeId + '-' + tempo + 'bpm.' + ext;
  }

  // ---------- the voices (Web Audio, given a context) ----------
  function pluck(ctx, dest, when, end, midi) {
    var f = 440 * Math.pow(2, (midi - 69) / 12);
    var o = ctx.createOscillator(), lp = ctx.createBiquadFilter(), env = ctx.createGain(), gate = ctx.createGain();
    o.type = 'sawtooth';
    o.frequency.value = f;
    lp.type = 'lowpass';
    lp.Q.value = 0.7;
    lp.frequency.setValueAtTime(Math.min(7000, f * 9), when);
    lp.frequency.exponentialRampToValueAtTime(Math.max(500, f * 1.6), when + 0.6);
    env.gain.setValueAtTime(0.0001, when);
    env.gain.linearRampToValueAtTime(0.1, when + 0.004);
    env.gain.setTargetAtTime(0.0001, when + 0.004, 0.7);
    var stop = Math.max(end, when + 0.05);
    gate.gain.setValueAtTime(1, stop);
    gate.gain.linearRampToValueAtTime(0, stop + 0.12);
    o.connect(lp); lp.connect(env); env.connect(gate); gate.connect(dest);
    o.start(when);
    o.stop(stop + 0.15);
  }
  function click(ctx, dest, when, accent) {
    var o = ctx.createOscillator(), g = ctx.createGain();
    o.type = 'square';
    o.frequency.value = accent ? 1500 : 1000;
    g.gain.setValueAtTime(accent ? 0.16 : 0.1, when);
    g.gain.exponentialRampToValueAtTime(0.0001, when + 0.04);
    o.connect(g); g.connect(dest);
    o.start(when);
    o.stop(when + 0.05);
  }

  // The loop rendered once, to a complete WAV file (a Promise of a Uint8Array). Strum only: a click
  // in a backing track would be recorded into whatever it is played into.
  function renderWav(p) {
    var Off = typeof OfflineAudioContext !== 'undefined' ? OfflineAudioContext : (typeof webkitOfflineAudioContext !== 'undefined' ? webkitOfflineAudioContext : null);
    if (!Off) return Promise.reject(new Error('no OfflineAudioContext'));
    var ctx = new Off(1, wavFrames(p), SAMPLE_RATE);
    p.notes.forEach(function (n) { pluck(ctx, ctx.destination, n.t, n.end, n.midi); });
    return ctx.startRendering().then(function (buf) { return encodeWav(buf.getChannelData(0), SAMPLE_RATE); });
  }

  // ---------- playback ----------
  // opts: getPlan() the plan to play now, clickOn(), loopOn(), onStop() when it ends by itself,
  // onSuspended() when the browser still holds the context after the tap. Start only from a tap.
  function makeEngine(opts) {
    var ctx = null, master = null, timer = null, start = 0, from = 0, p = null, running = false;

    function fadeOut(node) {
      try {
        node.gain.cancelScheduledValues(ctx.currentTime);
        node.gain.setTargetAtTime(0, ctx.currentTime, 0.015);
        setTimeout(function () { try { node.disconnect(); } catch (e) { /* gone */ } }, 300);
      } catch (e) { /* ignore */ }
    }
    function tick() {
      var to = ctx.currentTime + LOOKAHEAD_S;
      if (to <= from) return;
      var loop = opts.loopOn(), passes = loop ? 0 : 1;
      windowEvents(p, start, from, to, passes).forEach(function (e) {
        if (e.kind === 'note') pluck(ctx, master, e.time, start + e.pass * p.seconds + e.ev.end, e.ev.midi);
        else if (opts.clickOn()) click(ctx, master, e.time, e.ev.accent);
      });
      from = to;
      if (!loop && from > start + p.seconds + 0.2) stop(true);
    }
    function begin() {
      p = opts.getPlan();
      master = ctx.createGain();
      master.connect(ctx.destination);
      start = ctx.currentTime + 0.08;
      from = start;
      running = true;
      timer = setInterval(tick, TICK_MS);
    }
    function stop(byItself) {
      if (!running) return;
      clearInterval(timer);
      running = false;
      fadeOut(master);
      if (byItself && opts.onStop) opts.onStop();
    }
    return {
      isPlaying: function () { return running; },
      // From a tap only: the context is made here.
      play: function () {
        if (running) return;
        if (!ctx) {
          var C = typeof AudioContext !== 'undefined' ? AudioContext : (typeof webkitAudioContext !== 'undefined' ? webkitAudioContext : null);
          if (!C) { if (opts.onSuspended) opts.onSuspended(); return; }
          ctx = new C();
        }
        var r = ctx.resume && ctx.resume();
        if (r && r.catch) r.catch(function () { /* the check below tells the player */ });
        begin();
        setTimeout(function () { if (running && ctx.state !== 'running' && opts.onSuspended) opts.onSuspended(); }, 700);
      },
      stop: function () { stop(false); },
      // The row, tempo or bars changed while it plays: start the new plan from its first bar.
      replan: function () {
        if (!running) return;
        clearInterval(timer);
        fadeOut(master);
        begin();
      },
      position: function () {
        if (!running) return null;
        return position(p, ctx.currentTime - start, opts.loopOn());
      }
    };
  }

  var api = {
    OPEN_MIDI: OPEN_MIDI, BEATS_PER_BAR: BEATS_PER_BAR, STRUM_S: STRUM_S, SLOW_STRUM_S: SLOW_STRUM_S, LOOKAHEAD_S: LOOKAHEAD_S, TICK_MS: TICK_MS,
    SAMPLE_RATE: SAMPLE_RATE, TAIL_S: TAIL_S, PPQ: PPQ,
    beatSeconds: beatSeconds, barSeconds: barSeconds, voicing: voicing, strumPlan: strumPlan, plan: plan, pluck: pluck, click: click,
    windowEvents: windowEvents, position: position,
    wavHeader: wavHeader, encodeWav: encodeWav, wavFrames: wavFrames, renderWav: renderWav,
    midiFile: midiFile, vlq: vlq, fileName: fileName, makeEngine: makeEngine
  };
  if (typeof module !== 'undefined' && module.exports) module.exports = api;
  return api;
})();
