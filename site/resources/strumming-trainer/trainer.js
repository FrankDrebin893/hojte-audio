// The Strumming Trainer page: the grid, the big arrows, the controls, the address and the playback.
// What decides a time or a note is in strum.js (StrumPlan); the voices and the exactly-once look-ahead
// scheduling are chord-progressions/audio.js (ProgAudio: windowEvents, pluck, click); the shapes are
// the Guitar Chord Atlas's (guitar-chords/data.js). No network, no storage: the state is the address.
// No AudioContext is made before the tap on Play.
(function () {
  'use strict';

  var ROOT_NAMES = ['C', 'D♭', 'D', 'E♭', 'E', 'F', 'F♯', 'G', 'A♭', 'A', 'B♭', 'B'];
  var SLOT_NEXT = { '-': 'D', D: 'U', U: '-' };
  var SLOT_WORD = { '-': 'miss', D: 'down', U: 'up' };
  var SLOT_GLYPH = { '-': '·', D: '↓', U: '↑' };
  var CHK_HZ = 190;

  function el(tag, cls, text) {
    var e = document.createElement(tag);
    if (cls) e.className = cls;
    if (text != null) e.textContent = text;
    return e;
  }
  function $(id) { return document.getElementById(id); }
  function typeOf(id) { return TYPES.filter(function (t) { return t.id === id; })[0]; }
  function chordName(c) { return ROOT_NAMES[c.root] + typeOf(c.type).sym; }

  // ---------- state ----------
  var state = StrumPlan.decodeShare(location.hash);
  var clickOn = true;
  var lastChord = state.chord || { root: 0, type: 'maj' };

  function shape() { return state.chord ? beginnerShape(state.chord.type, state.chord.root) : null; }
  function currentPlan() { return StrumPlan.plan(state.pattern, state.meter, state.tempo, state.swing, shape()); }

  // ---------- the voices ----------
  // A stroke with no chord: a short damped thud, so the rhythm is heard without a pitch.
  function chk(ctx, dest, when, vel) {
    var o = ctx.createOscillator(), g = ctx.createGain();
    o.type = 'sawtooth';
    o.frequency.value = CHK_HZ;
    g.gain.setValueAtTime(0.16 * vel, when);
    g.gain.exponentialRampToValueAtTime(0.0001, when + 0.06);
    o.connect(g); g.connect(dest);
    o.start(when);
    o.stop(when + 0.08);
  }

  // ---------- the engine: the bar looped on the audio clock ----------
  var ctx = null, master = null, timer = null, raf = 0, start = 0, from = 0, p = null, running = false;

  function fadeOut(node) {
    try {
      node.gain.cancelScheduledValues(ctx.currentTime);
      node.gain.setTargetAtTime(0, ctx.currentTime, 0.015);
      setTimeout(function () { try { node.disconnect(); } catch (e) { /* gone */ } }, 300);
    } catch (e) { /* ignore */ }
  }
  function tick() {
    var to = ctx.currentTime + ProgAudio.LOOKAHEAD_S;
    if (to <= from) return;
    ProgAudio.windowEvents(p, start, from, to, 0).forEach(function (e) {
      if (e.kind === 'note') {
        var g = ctx.createGain();
        g.gain.value = e.ev.vel;
        g.connect(master);
        if (e.ev.midi === null) chk(ctx, g, e.time, e.ev.vel);
        else ProgAudio.pluck(ctx, g, e.time, start + e.pass * p.seconds + e.ev.end, e.ev.midi);
      } else if (clickOn) {
        ProgAudio.click(ctx, master, e.time, e.ev.accent);
      }
    });
    from = to;
  }
  function begin() {
    p = currentPlan();
    master = ctx.createGain();
    master.connect(ctx.destination);
    start = ctx.currentTime + 0.08;
    from = start;
    running = true;
    timer = setInterval(tick, ProgAudio.TICK_MS);
    frame();
  }
  function stopPlay() {
    if (!running) return;
    clearInterval(timer);
    cancelAnimationFrame(raf);
    running = false;
    fadeOut(master);
    light(null);
    drawPlay();
  }
  function startPlay() {
    if (running) return;
    if (!ctx) {
      var C = typeof AudioContext !== 'undefined' ? AudioContext : (typeof webkitAudioContext !== 'undefined' ? webkitAudioContext : null);
      if (!C) { $('st-note').textContent = 'No sound? This browser has no Web Audio.'; return; }
      ctx = new C();
    }
    var r = ctx.resume && ctx.resume();
    if (r && r.catch) r.catch(function () { /* the check below tells the player */ });
    begin();
    drawPlay();
    setTimeout(function () {
      if (running && ctx.state !== 'running') $('st-note').textContent = 'No sound? Your browser is holding the audio back: tap Play again, and check the volume and the silent switch.';
    }, 700);
  }
  // The pattern, tempo, swing or chord changed while it plays: the new bar starts from its first beat.
  function replan() {
    if (!running) return;
    clearInterval(timer);
    fadeOut(master);
    begin();
  }
  function frame() {
    if (!running) return;
    light(StrumPlan.slotAt(p, ctx.currentTime - start));
    raf = requestAnimationFrame(frame);
  }

  // ---------- the grid & live monitor ----------
  var gridEl = $('st-grid'), monEl = $('st-monitor'), monSpecEl = $('st-monitor-spec'), slotEls = [], monEls = [], litSlot = null;

  function drawGrid() {
    var n = StrumPlan.slotsOf(state.meter), labels = StrumPlan.countLabels(state.meter);
    gridEl.className = 'st-grid m' + state.meter;
    gridEl.replaceChildren();
    if (monEl) monEl.replaceChildren();
    slotEls = [];
    monEls = [];
    for (var b = 0; b < StrumPlan.beatsOf(state.meter); b++) {
      var beat = el('div', 'st-beat');
      var monBeat = monEl ? el('div', 'st-mon-beat') : null;
      for (var k = 0; k < 2; k++) (function (i) {
        var cell = el('div', 'st-cell');
        var btn = el('button', 'st-slot');
        btn.type = 'button';
        btn.addEventListener('click', function () {
          state.pattern = state.pattern.slice(0, i) + SLOT_NEXT[state.pattern.charAt(i)] + state.pattern.slice(i + 1);
          changed(); drawSlot(i);
          btn.focus();
        });
        cell.appendChild(btn);
        cell.appendChild(el('span', 'st-no', labels[i]));
        beat.appendChild(cell);
        slotEls.push(btn);
        if (monBeat) {
          var ms = el('div', 'st-mon-slot');
          ms.appendChild(el('b', '', '·'));
          ms.appendChild(el('small', '', labels[i]));
          monBeat.appendChild(ms);
          monEls.push(ms);
        }
      })(b * 2 + k);
      gridEl.appendChild(beat);
      if (monEl && monBeat) monEl.appendChild(monBeat);
    }
    for (var i = 0; i < n; i++) drawSlot(i);
    litSlot = null;
  }
  function drawSlot(i) {
    var d = state.pattern.charAt(i), btn = slotEls[i], labels = StrumPlan.countLabels(state.meter);
    btn.textContent = SLOT_GLYPH[d];
    btn.dataset.stroke = d;
    btn.setAttribute('aria-label', 'On ' + labels[i] + ': ' + SLOT_WORD[d] + '. Tap to change.');
    if (monEls[i]) {
      monEls[i].dataset.stroke = d;
      monEls[i].firstChild.textContent = SLOT_GLYPH[d];
    }
  }
  function light(i) {
    if (litSlot !== null && slotEls[litSlot]) slotEls[litSlot].classList.remove('now');
    if (litSlot !== null && monEls[litSlot]) monEls[litSlot].classList.remove('now');
    litSlot = i;
    var arrow = $('st-arrow'), count = $('st-count');
    if (i === null) {
      arrow.textContent = '\u00a0'; arrow.className = 'st-arrow'; count.textContent = '\u00a0';
      return;
    }
    slotEls[i].classList.add('now');
    if (monEls[i]) monEls[i].classList.add('now');
    var d = state.pattern.charAt(i);
    arrow.textContent = d === '-' ? '·' : SLOT_GLYPH[d];
    arrow.className = 'st-arrow ' + (d === 'D' ? 'down' : d === 'U' ? 'up' : 'miss');
    count.textContent = StrumPlan.countLabels(state.meter)[i];
  }

  // ---------- the controls ----------
  function tab(label) {
    var b = el('button', 'st-tab');
    b.type = 'button';
    b.appendChild(el('i', 'st-led'));
    b.appendChild(el('span', '', label));
    return b;
  }
  function setOn(b, on) {
    b.setAttribute('aria-pressed', String(on));
    b.firstChild.className = 'st-led' + (on ? ' on' : '');
  }
  function setLabel(b, text) { b.lastChild.textContent = text; }

  var presetBtns = StrumPlan.PRESETS.map(function (pr) {
    var b = tab(pr.name);
    b.addEventListener('click', function () {
      state.pattern = pr.pattern; state.meter = pr.meter; state.swing = pr.swing;
      drawGrid(); changed();
    });
    $('st-presets').appendChild(b);
    return b;
  });
  var meterBtns = [4, 3].map(function (m) {
    var b = tab(m + '/4');
    b.addEventListener('click', function () {
      if (state.meter === m) return;
      state.pattern = StrumPlan.resize(state.pattern, m); state.meter = m;
      drawGrid(); changed();
    });
    $('st-meters').appendChild(b);
    return b;
  });

  var swingBtn = $('st-swing'), clickBtn = $('st-click'), chordBtn = $('st-chordon');
  [swingBtn, clickBtn, chordBtn].forEach(function (b) { b.appendChild(el('i', 'st-led')); b.appendChild(el('span')); });
  swingBtn.addEventListener('click', function () { state.swing = !state.swing; changed(); });
  clickBtn.addEventListener('click', function () { clickOn = !clickOn; changed(); });
  chordBtn.addEventListener('click', function () {
    state.chord = state.chord ? null : { root: lastChord.root, type: lastChord.type };
    changed();
  });
  var rootSel = $('st-root'), typeSel = $('st-type');
  ROOT_NAMES.forEach(function (n, i) { var o = el('option', '', n); o.value = String(i); rootSel.appendChild(o); });
  StrumPlan.CHORD_TYPES.forEach(function (id) { var o = el('option', '', typeOf(id).name); o.value = id; typeSel.appendChild(o); });
  function chordFromSelects() {
    lastChord = { root: +rootSel.value, type: typeSel.value };
    state.chord = { root: lastChord.root, type: lastChord.type };
    changed();
  }
  rootSel.addEventListener('change', chordFromSelects);
  typeSel.addEventListener('change', chordFromSelects);

  var tempoEl = $('st-tempo'), tempoN = $('st-tempo-n');
  function setTempo(v) {
    v = Math.round(+v);
    if (!(v >= StrumPlan.MIN_TEMPO)) v = StrumPlan.MIN_TEMPO;
    if (v > StrumPlan.MAX_TEMPO) v = StrumPlan.MAX_TEMPO;
    state.tempo = v;
    changed();
  }
  tempoEl.addEventListener('input', function () { setTempo(tempoEl.value); });
  tempoN.addEventListener('change', function () { setTempo(tempoN.value); });

  var copyNote = $('st-copynote');
  $('st-copy').addEventListener('click', function () {
    var url = location.href;
    var done = function () { copyNote.textContent = 'Link copied'; };
    if (navigator.clipboard && navigator.clipboard.writeText) navigator.clipboard.writeText(url).then(done, function () { copyNote.textContent = 'Copy the address from the bar'; });
    else copyNote.textContent = 'Copy the address from the bar';
  });

  var playBtn = $('st-play');
  playBtn.addEventListener('click', function () { if (running) stopPlay(); else startPlay(); });
  function drawPlay() {
    playBtn.setAttribute('aria-pressed', String(running));
    playBtn.setAttribute('aria-label', running ? 'Stop' : 'Play');
  }

  // ---------- redraw ----------
  function changed() {
    try { history.replaceState(null, '', StrumPlan.encodeShare(state)); } catch (e) { /* a saved copy may refuse */ }
    copyNote.textContent = '';
    draw();
    replan();
  }
  function draw() {
    StrumPlan.PRESETS.forEach(function (pr, i) { setOn(presetBtns[i], pr.pattern === state.pattern && pr.meter === state.meter && pr.swing === state.swing); });
    meterBtns.forEach(function (b, i) { setOn(b, state.meter === [4, 3][i]); });
    setOn(swingBtn, state.swing); setLabel(swingBtn, 'Swing');
    setOn(clickBtn, clickOn); setLabel(clickBtn, 'Click');
    setOn(chordBtn, !!state.chord); setLabel(chordBtn, state.chord ? 'Strum ' + chordName(state.chord) : 'Strum chord');
    rootSel.value = String(lastChord.root); typeSel.value = lastChord.type;
    if (monSpecEl) monSpecEl.textContent = state.meter + '/4 · ' + state.tempo + ' BPM' + (state.swing ? ' · swing' : '') + (state.chord ? ' · ' + chordName(state.chord) : '');
    tempoEl.value = tempoN.value = String(state.tempo);
    var pct = ((state.tempo - StrumPlan.MIN_TEMPO) / (StrumPlan.MAX_TEMPO - StrumPlan.MIN_TEMPO)) * 100;
    tempoEl.style.setProperty('--pos', pct.toFixed(1) + '%');
    tempoEl.setAttribute('aria-valuetext', state.tempo + ' beats per minute');
    for (var i = 0; i < slotEls.length; i++) drawSlot(i);
  }

  window.addEventListener('hashchange', function () {
    if (location.hash === StrumPlan.encodeShare(state)) return;
    var s = StrumPlan.decodeShare(location.hash);
    if (s.chord) lastChord = s.chord;
    var meterChanged = s.meter !== state.meter;
    state = s;
    if (meterChanged) drawGrid();
    draw(); replan();
  });

  drawGrid();
  draw();
  drawPlay();
})();
