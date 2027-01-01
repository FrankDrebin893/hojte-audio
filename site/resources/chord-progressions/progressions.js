// The Chord Progressions page: key and mode, a row of bars, what usually comes next, mood presets,
// starting points (loops and songs), guitar shapes from the Guitar Chord Atlas and a share link. The theory is in theory.js, the
// shapes in ../guitar-chords/data.js and diagram.js; this file only reads and draws them.
// No network, no cookie: the row lives in the URL fragment, a few settings in localStorage.
(function () {
  'use strict';

  // ---------- storage (a convenience: the link is the source of truth) ----------
  function load(k, def) { try { var v = localStorage.getItem(k); return v === null ? def : v; } catch (e) { return def; } }
  function save(k, v) { try { localStorage.setItem(k, v); } catch (e) { /* ignore */ } }

  function el(tag, cls, text) {
    var e = document.createElement(tag);
    if (cls) e.className = cls;
    if (text != null) e.textContent = text;
    return e;
  }
  function tabButton(label) {
    var b = el('button', 'tab');
    b.type = 'button';
    b.appendChild(el('i', 'led'));
    b.appendChild(el('span', '', label));
    return b;
  }

  // ---------- state ----------
  var state = Theory.defaults();
  state.mood = null;
  var preview = null;       // degree shown in the preview, or null for the default
  var focusSel = null;      // what to focus after a redraw

  function fromFragment() {
    var s = Theory.decodeShare(location.hash);
    if (!/[?&#]?k=/.test(location.hash)) {
      // No link: the last settings used here
      var k = parseInt(load('cp-key', ''), 10), t = parseInt(load('cp-tempo', ''), 10);
      if (k >= 0 && k < 12) s.keyPc = k;
      if (Theory.modeById(load('cp-mode', ''))) s.modeId = load('cp-mode', '');
      if (t >= Theory.MIN_TEMPO && t <= Theory.MAX_TEMPO) s.tempo = t;
    }
    return s;
  }
  (function () { var s = fromFragment(); for (var k in s) state[k] = s[k]; })();

  function chords() { return Theory.diatonic(state.keyPc, state.modeId); }
  function barsUsed() { return state.row.length * state.perChord; }
  function canAdd() { return Theory.fitsRow(state.row.length + 1, state.perChord); }
  function modeName() { return Theory.modeById(state.modeId).name; }

  // ---------- shapes ----------
  function typeOf(id) { return TYPES.filter(function (t) { return t.id === id; })[0]; }
  // The easiest shape the atlas has: open, else inside the first five frets with no full barre
  function shapeOf(chord) {
    return beginnerShape(chord.typeId, chord.rootPc);
  }
  // The keys of this mode in which every chord of the row has a beginner shape
  function easyKeys() {
    return Theory.KEYS.filter(function (k) {
      var cs = Theory.diatonic(k.pc, state.modeId);
      return state.row.every(function (d) { return isBeginnerShape(shapeOf(cs[d - 1])); });
    }).map(function (k) { return Theory.keyName(k.pc, state.modeId); });
  }
  function figure(chord) {
    var degs = degreesOf(typeOf(chord.typeId)), pcInfo = {};
    degs.forEach(function (d, i) {
      pcInfo[(chord.rootPc + d.semis) % 12] = { role: d.semis === 0 ? 'root' : 'tone', deg: d.label, note: chord.notes[i] };
    });
    return diagram(shapeOf(chord), pcInfo, 'fingers');
  }
  function atlasHref(chord) { return '../guitar-chords/#c=' + chord.rootPc + '.' + chord.typeId; }

  // ---------- the settings: tape tabs, drawn once, updated in place ----------
  var keysEl = document.getElementById('keys'), modesEl = document.getElementById('modes'), moodsEl = document.getElementById('moods');
  var keyBtns = Theory.KEYS.map(function (k) {
    var b = tabButton('');
    b.addEventListener('click', function () { state.keyPc = k.pc; save('cp-key', String(k.pc)); update(); });
    keysEl.appendChild(b);
    return b;
  });
  var modeBtns = Theory.MODES.map(function (m) {
    var b = tabButton(m.name);
    b.addEventListener('click', function () { state.modeId = m.id; save('cp-mode', m.id); update(); });
    modesEl.appendChild(b);
    return b;
  });
  var moodBtns = Theory.MOODS.map(function (m) {
    var b = tabButton(m.name);
    b.addEventListener('click', function () {
      if (state.mood === m.id) { state.mood = null; } else {
        state.mood = m.id;
        var r = Theory.moodRow(state.modeId, m.id);
        if (Theory.fitsRow(r.length, state.perChord)) state.row = r;
        else state.perChord = 1, state.row = r;
      }
      update();
    });
    moodsEl.appendChild(b);
    return b;
  });
  // The line under the moods: the pressed one's, or what index.html says when none is pressed
  var moodNote = document.getElementById('moodNote'), noMood = moodNote.textContent;
  function drawMoodNote() {
    var m = Theory.MOODS.filter(function (m) { return m.id === state.mood; })[0];
    moodNote.textContent = m ? m.name + ': ' + m.note : noMood;
  }
  // Starting points: a whole row with its mode and tempo, in the player's key. Mode and tempo are not
  // saved, so what the player set for their own rows comes back
  var startsEl = document.getElementById('starts');
  var startBtns = Theory.STARTS.map(function (s) {
    var b = tabButton(s.name);
    b.addEventListener('click', function () {
      state.modeId = Theory.START_MODE;
      state.perChord = Theory.START_PER_CHORD;
      state.tempo = s.tempo;
      state.mood = null;
      state.row = s.row.slice();
      update();
    });
    startsEl.appendChild(b);
    return b;
  });
  // Lit is read from the row, not remembered: a link lights it too, and an edit puts it out
  var startNote = document.getElementById('startNote'), noStart = startNote.textContent;
  function drawStarts() {
    var id = Theory.startOf(state.modeId, state.perChord, state.row), note = noStart;
    Theory.STARTS.forEach(function (s, i) {
      setOn(startBtns[i], s.id === id);
      if (s.id === id) note = s.note;
    });
    startNote.textContent = note;
  }
  function setOn(b, on) {
    b.setAttribute('aria-pressed', String(on));
    b.firstChild.className = 'led' + (on ? ' on' : '');
  }

  // ---------- the chord keys ----------
  var palEl = document.getElementById('palette');
  var palBtns = [];
  for (var i = 0; i < 7; i++) (function (i) {
    var b = el('button', 'pk');
    b.type = 'button';
    b.appendChild(el('span', 'n'));
    b.appendChild(el('span', 'r'));
    b.appendChild(el('span', 'r f'));
    b.appendChild(el('span', 'term'));
    b.appendChild(el('i', 'led'));
    b.addEventListener('click', function () { add(i + 1); focusSel = '#palette .pk:nth-child(' + (i + 1) + ')'; });
    function show() { preview = i + 1; drawPreview(); }
    function hide() { preview = null; drawPreview(); }
    b.addEventListener('mouseenter', show); b.addEventListener('focus', show);
    b.addEventListener('mouseleave', hide); b.addEventListener('blur', hide);
    palEl.appendChild(b);
    palBtns.push(b);
  })(i);

  // ---------- the row ----------
  function add(degree) {
    if (!canAdd()) return;
    state.row.push(degree);
    update();
  }
  var rowEl = document.getElementById('row');
  function drawRow() {
    var cs = chords(), frag = document.createDocumentFragment();
    state.row.forEach(function (d, i) {
      var c = cs[d - 1], first = i * state.perChord + 1;
      var cell = el('li', 'step' + (i === state.row.length - 1 ? ' last' : ''));
      var no = el('div', 'no');
      no.appendChild(el('span', '', state.perChord > 1 ? 'Bars ' + first + ' to ' + (first + state.perChord - 1) : 'Bar ' + first));
      no.appendChild(el('span', '', c.numeral));
      cell.appendChild(no);
      var l = el('div', 'who');
      l.appendChild(el('div', 'nm', c.name));
      l.appendChild(el('div', 'fn', Theory.ROLES[c.fn]));
      l.appendChild(el('div', 'term', c.fn));
      cell.appendChild(l);
      cell.appendChild(figure(c));
      var a = el('a', 'atlas', 'In the atlas');
      a.href = atlasHref(c);
      cell.appendChild(a);
      var ctl = el('div', 'ctl');
      [['left', '◀', 'Move ' + c.name + ' earlier'], ['right', '▶', 'Move ' + c.name + ' later'],
       ['dup', '＋', 'Repeat ' + c.name], ['del', '×', 'Remove ' + c.name]].forEach(function (a) {
        var b = el('button', '', a[1]);
        b.type = 'button';
        b.setAttribute('aria-label', a[2] + ', bar ' + first);
        b.dataset.act = a[0];
        if ((a[0] === 'left' && i === 0) || (a[0] === 'right' && i === state.row.length - 1) || (a[0] === 'dup' && !canAdd())) b.disabled = true;
        b.addEventListener('click', function () { act(a[0], i); });
        ctl.appendChild(b);
      });
      cell.appendChild(ctl);
      frag.appendChild(cell);
    });
    var empty = el('li', 'step empty', state.row.length ? '' : 'Your progression is empty. Click a highlighted chord below, pick a mood, or start from a loop or a song above.');
    if (!state.row.length) frag.appendChild(empty);
    rowEl.replaceChildren(frag);
    document.getElementById('count').textContent = barsUsed() + ' of ' + Theory.MAX_BARS + ' bars';
  }
  function act(what, i) {
    var r = state.row, d = r[i], at = i;
    if (what === 'left' && i > 0) { r[i] = r[i - 1]; r[i - 1] = d; at = i - 1; }
    else if (what === 'right' && i < r.length - 1) { r[i] = r[i + 1]; r[i + 1] = d; at = i + 1; }
    else if (what === 'dup' && canAdd()) { r.splice(i + 1, 0, d); at = i + 1; }
    else if (what === 'del') { r.splice(i, 1); at = Math.min(i, r.length - 1); }
    focusSel = at < 0 ? '#palette .pk' : '#row .step:nth-child(' + (at + 1) + ') [data-act="' + (what === 'dup' ? 'dup' : what === 'del' ? 'del' : what) + '"]';
    update();
  }

  // ---------- what usually comes next ----------
  var nextEl = document.getElementById('next'), nextLead = document.getElementById('nextLead');
  function suggestions() {
    if (!state.row.length) return [{ degree: 1, numeral: Theory.modeById(state.modeId).numerals[0], fn: 'tonic' }];
    return Theory.nextChords(state.modeId, state.row[state.row.length - 1], state.mood);
  }
  function drawNext() {
    var cs = chords(), list = suggestions(), frag = document.createDocumentFragment();
    nextLead.textContent = state.row.length
      ? 'Common chords after ' + cs[state.row[state.row.length - 1] - 1].name
      : 'Home chord';
    list.forEach(function (n) {
      var li = el('li'), b = el('button', 'sg');
      b.type = 'button';
      b.appendChild(el('span', 'n', cs[n.degree - 1].name));
      b.appendChild(el('small', '', n.numeral + ' ' + Theory.ROLES[n.fn]));
      b.disabled = !canAdd();
      b.addEventListener('click', function () { add(n.degree); focusSel = '#next li:nth-child(' + (list.indexOf(n) + 1) + ') button'; });
      li.appendChild(b);
      frag.appendChild(li);
    });
    nextEl.replaceChildren(frag);
    return list;
  }

  // ---------- the chord under the cursor ----------
  var previewEl = document.getElementById('preview');
  function drawPreview() {
    var cs = chords();
    var d = preview || (state.row.length ? state.row[state.row.length - 1] : 1);
    var c = cs[d - 1];
    var frag = document.createDocumentFragment();
    frag.appendChild(figure(c));
    var t = el('div', 'txt');
    t.appendChild(el('div', 'nm', c.name));
    t.appendChild(el('div', 'nt', c.numeral + ' · ' + Theory.ROLES[c.fn] + ' (' + c.fn + ')'));
    t.appendChild(el('div', 'nt', c.notes.join(' ')));
    var links = el('div', 'preview-links');
    var aG = el('a', '', 'Guitar Chord Atlas →');
    aG.href = atlasHref(c);
    links.appendChild(aG);
    var aP = el('a', '', 'Piano Chord Atlas →');
    aP.href = '../piano-chords/#c=' + c.rootPc + '.' + c.typeId;
    links.appendChild(aP);
    var stTempo = Math.min(160, Math.max(40, state.tempo || 90));
    var stQual = c.typeId === 'min' || c.typeId === 'dim' ? 'min' : 'maj';
    var aS = el('a', '', 'Strum ' + c.name + ' at ' + stTempo + ' BPM →');
    aS.href = '../strumming-trainer/#p=D-DU-UDU&m=4&t=' + stTempo + '&s=0&c=' + c.rootPc + '.' + stQual;
    links.appendChild(aS);
    t.appendChild(links);
    frag.appendChild(t);
    previewEl.replaceChildren(frag);
  }

  // ---------- tempo: a tape slider ----------
  var slider = document.getElementById('tempo'), thumb = slider.querySelector('.thumb'), tempoOut = document.getElementById('tempoOut');
  function setTempo(v) {
    v = Math.min(Theory.MAX_TEMPO, Math.max(Theory.MIN_TEMPO, Math.round(v)));
    state.tempo = v;
    save('cp-tempo', String(v));
    update();
  }
  slider.setAttribute('aria-valuemin', Theory.MIN_TEMPO);
  slider.setAttribute('aria-valuemax', Theory.MAX_TEMPO);
  slider.addEventListener('keydown', function (e) {
    var step = e.shiftKey ? 10 : 1, k = e.key;
    if (k === 'ArrowRight' || k === 'ArrowUp') setTempo(state.tempo + step);
    else if (k === 'ArrowLeft' || k === 'ArrowDown') setTempo(state.tempo - step);
    else if (k === 'PageUp') setTempo(state.tempo + 10);
    else if (k === 'PageDown') setTempo(state.tempo - 10);
    else if (k === 'Home') setTempo(Theory.MIN_TEMPO);
    else if (k === 'End') setTempo(Theory.MAX_TEMPO);
    else return;
    e.preventDefault();
  });
  function fromPointer(e) {
    var r = slider.getBoundingClientRect(), f = (e.clientX - r.left) / r.width;
    setTempo(Theory.MIN_TEMPO + Math.min(1, Math.max(0, f)) * (Theory.MAX_TEMPO - Theory.MIN_TEMPO));
  }
  slider.addEventListener('pointerdown', function (e) {
    slider.focus();
    slider.setPointerCapture(e.pointerId);
    fromPointer(e);
    function move(ev) { fromPointer(ev); }
    function up() { slider.removeEventListener('pointermove', move); slider.removeEventListener('pointerup', up); slider.removeEventListener('pointercancel', up); }
    slider.addEventListener('pointermove', move); slider.addEventListener('pointerup', up); slider.addEventListener('pointercancel', up);
    e.preventDefault();
  });

  // ---------- bars per chord ----------
  var perEl = document.getElementById('per');
  var perBtns = [1, 2, 3, 4].map(function (n) {
    var b = tabButton(String(n));
    b.addEventListener('click', function () { state.perChord = n; update(); });
    perEl.appendChild(b);
    return b;
  });

  // ---------- play, click, loop ----------
  var playBtn = document.getElementById('play'), playNote = document.getElementById('playNote'), whereEl = document.getElementById('where');
  var dock = document.getElementById('dock'), dockBtn = document.getElementById('dockPlay'), dockWhere = document.getElementById('dockWhere');
  var clickTab = document.getElementById('clickTab'), loopTab = document.getElementById('loopTab');
  var clickOn = load('cp-click', '1') !== '0', loopOn = load('cp-loop', '1') !== '0';
  [[clickTab, 'Click'], [loopTab, 'Loop']].forEach(function (p) {
    p[0].appendChild(el('i', 'led'));
    p[0].appendChild(el('span', '', p[1]));
  });
  clickTab.addEventListener('click', function () { clickOn = !clickOn; save('cp-click', clickOn ? '1' : '0'); update(); });
  loopTab.addEventListener('click', function () { loopOn = !loopOn; save('cp-loop', loopOn ? '1' : '0'); update(); });

  function shapes() { var cs = chords(); return state.row.map(function (d) { return shapeOf(cs[d - 1]); }); }
  function currentPlan() { return ProgAudio.plan(shapes(), state.perChord, state.tempo); }
  var engine = ProgAudio.makeEngine({
    getPlan: currentPlan,
    clickOn: function () { return clickOn; },
    loopOn: function () { return loopOn; },
    onStop: function () { setPlaying(false); },
    onSuspended: function () {
      playNote.textContent = 'No sound? Your browser blocked audio playback. On iPhone, make sure the silent switch is off and volume is up, then press Play again.';
    }
  });
  var playingSig = '';
  function sig() { return [state.keyPc, state.modeId, state.tempo, state.perChord, state.row.join(',')].join('|'); }
  var raf = 0;
  function frame() {
    var pos = engine.position();
    markNow(pos ? pos.chord : -1);
    whereEl.textContent = pos ? 'Bar ' + (pos.bar + 1) + ' of ' + state.row.length * state.perChord + ', beat ' + (pos.beat + 1) : '\u00a0';
    dockWhere.textContent = whereEl.textContent;
    raf = engine.isPlaying() ? requestAnimationFrame(frame) : 0;
  }
  function markNow(i) {
    var cells = rowEl.children;
    for (var k = 0; k < cells.length; k++) cells[k].classList.toggle('now', k === i);
  }
  function setPlaying(on) {
    [playBtn, dockBtn].forEach(function (b) {
      b.setAttribute('aria-pressed', String(on));
      b.setAttribute('aria-label', on ? 'Stop' : 'Play the row');
    });
    if (!on) { markNow(-1); whereEl.textContent = '\u00a0'; dockWhere.textContent = '\u00a0'; }
  }
  function togglePlay() {
    if (engine.isPlaying()) { engine.stop(); setPlaying(false); return; }
    if (!state.row.length) return;
    playNote.textContent = '';
    playingSig = sig();
    engine.play();
    setPlaying(true);
    if (!raf) raf = requestAnimationFrame(frame);
  }
  playBtn.addEventListener('click', togglePlay);
  dockBtn.addEventListener('click', togglePlay);

  // Space is the footswitch from anywhere on the page. Only a button reached with Tab, or a field that takes text, keeps
  // it: a button that was clicked is still focused, and Space would press it again (a mood off, a chord twice).
  // :focus-visible cannot tell the two apart once a key is pressed, so how focus last moved is remembered here
  var byPointer = false, spaceTaken = false;
  document.addEventListener('pointerdown', function () { byPointer = true; }, true);
  function keepsSpace(t) {
    if (t.isContentEditable || t.closest('input, textarea, select')) return true;
    return !byPointer && !!t.closest('button');
  }
  document.addEventListener('keydown', function (e) {
    if (e.key === 'Tab') byPointer = false;
    if (e.key !== ' ') return;
    // held down: the first press decided
    if (e.repeat) { if (spaceTaken) e.preventDefault(); return; }
    spaceTaken = !e.defaultPrevented && !e.shiftKey && !e.ctrlKey && !e.altKey && !e.metaKey &&
      !keepsSpace(e.target) && (state.row.length > 0 || engine.isPlaying());
    if (!spaceTaken) return;
    e.preventDefault();
    togglePlay();
  });
  // A focused button is pressed when Space comes up again
  document.addEventListener('keyup', function (e) {
    if (e.key !== ' ' || !spaceTaken) return;
    spaceTaken = false;
    e.preventDefault();
  });

  // On a phone the deck is two screens below the row: a strip at the bottom of the screen holds the same
  // footswitch while the row has chords on screen and the deck's own is not
  var syncDock = function () {};
  (function () {
    var rowSeen = false, deckSeen = false, narrow = window.matchMedia('(max-width: 640px)');
    function showDock() {
      var on = narrow.matches && rowSeen && !deckSeen && (state.row.length > 0 || engine.isPlaying());
      dock.hidden = !on;
      document.body.classList.toggle('has-dock', on);
    }
    syncDock = showDock;
    if (!('IntersectionObserver' in window)) return;
    var io = new IntersectionObserver(function (entries) {
      entries.forEach(function (e) {
        if (e.target === rowEl) rowSeen = e.isIntersecting; else deckSeen = e.isIntersecting;
      });
      showDock();
    });
    io.observe(rowEl);
    io.observe(playBtn);
    if (narrow.addEventListener) narrow.addEventListener('change', showDock);
  })();
  var replanTimer = 0;
  function playbackChanged() {
    if (!engine.isPlaying()) return;
    if (!state.row.length) { engine.stop(); setPlaying(false); return; }
    if (sig() === playingSig) return;
    playingSig = sig();
    clearTimeout(replanTimer);
    replanTimer = setTimeout(function () { engine.replan(); }, 120);
  }

  // ---------- the files ----------
  var fileSig = '';
  var fileNote = document.getElementById('fileNote'), wavBtn = document.getElementById('wav'), midBtn = document.getElementById('mid');
  function download(name, bytes, type) {
    var url = URL.createObjectURL(new Blob([bytes], { type: type }));
    var a = el('a');
    a.href = url;
    a.download = name;
    document.body.appendChild(a);
    a.click();
    a.remove();
    setTimeout(function () { URL.revokeObjectURL(url); }, 4000);
  }
  function fname(ext) { return ProgAudio.fileName(Theory.KEYS[state.keyPc].token, state.modeId, state.tempo, ext); }
  midBtn.addEventListener('click', function () {
    if (!state.row.length) return;
    download(fname('mid'), ProgAudio.midiFile(currentPlan()), 'audio/midi');
    fileNote.textContent = 'MIDI saved (' + state.tempo + ' BPM, ' + state.row.length * state.perChord + ' bars)';
  });
  wavBtn.addEventListener('click', function () {
    if (!state.row.length) return;
    fileNote.textContent = 'Rendering the WAV';
    wavBtn.disabled = true;
    var name = fname('wav');
    ProgAudio.renderWav(currentPlan()).then(function (bytes) {
      download(name, bytes, 'audio/wav');
      fileNote.textContent = 'WAV saved (' + state.row.length * state.perChord + ' bars + tail)';
    }, function () {
      fileNote.textContent = 'WAV rendering is not supported in this browser. Use MIDI export instead.';
    }).then(function () { wavBtn.disabled = !state.row.length; });
  });

  // ---------- the share link ----------
  var copyBtn = document.getElementById('copy'), copyNote = document.getElementById('copyNote');
  function fragment() { return Theory.encodeShare(state); }
  copyBtn.addEventListener('click', function () {
    var url = location.href;
    function done(ok) { copyNote.textContent = ok ? 'Link copied' : 'Copy the address from the bar above'; }
    if (navigator.clipboard && navigator.clipboard.writeText) navigator.clipboard.writeText(url).then(function () { done(true); }, function () { done(false); });
    else done(false);
  });

  // ---------- one redraw ----------
  function update() {
    var cs = chords();
    // a row longer than the limit at this bars-per-chord cannot happen: those tabs are off
    keyBtns.forEach(function (b, i) {
      b.lastChild.textContent = Theory.keyName(i, state.modeId);
      setOn(b, i === state.keyPc);
    });
    modeBtns.forEach(function (b, i) { setOn(b, Theory.MODES[i].id === state.modeId); });
    moodBtns.forEach(function (b, i) { setOn(b, Theory.MOODS[i].id === state.mood); });
    drawMoodNote();
    drawStarts();
    perBtns.forEach(function (b, i) {
      b.disabled = !Theory.fitsRow(Math.max(1, state.row.length), i + 1);
      setOn(b, state.perChord === i + 1);
    });
    var easyEl = document.getElementById('easyKeys');
    easyEl.hidden = !state.row.length;
    if (state.row.length) {
      var ek = easyKeys();
      easyEl.textContent = ek.length ? 'Easiest keys for this progression: ' + ek.join(', ') : 'Every key needs a barre or a high shape for this progression';
    } else easyEl.textContent = '';
    document.getElementById('keyname').textContent = Theory.keyName(state.keyPc, state.modeId) + ' ' + modeName().toLowerCase();
    var list = drawNext(), lit = list.map(function (n) { return n.degree; });
    palBtns.forEach(function (b, i) {
      var c = cs[i];
      b.children[0].textContent = c.name;
      b.children[1].textContent = c.numeral;
      b.children[2].textContent = Theory.ROLES[c.fn];
      b.children[3].textContent = c.fn;
      b.children[4].className = 'led' + (lit.indexOf(i + 1) !== -1 ? ' on' : '');
      b.classList.toggle('sug', lit.indexOf(i + 1) !== -1);
      b.setAttribute('aria-label', 'Add ' + c.name + ', ' + c.numeral + ', ' + Theory.ROLES[c.fn] + ', ' + c.fn + (lit.indexOf(i + 1) !== -1 ? ', usually next' : ''));
      b.setAttribute('aria-disabled', String(!canAdd()));
    });
    var full = !canAdd();
    document.getElementById('full').hidden = !full;
    drawRow();
    if (engine.isPlaying()) { var ps = engine.position(); markNow(ps ? ps.chord : -1); }
    drawPreview();
    var pct = (state.tempo - Theory.MIN_TEMPO) / (Theory.MAX_TEMPO - Theory.MIN_TEMPO) * 100;
    thumb.style.left = pct + '%';
    slider.style.setProperty('--pos', pct + '%');
    slider.setAttribute('aria-valuenow', state.tempo);
    slider.setAttribute('aria-valuetext', state.tempo + ' beats per minute');
    var has = state.row.length > 0;
    playBtn.disabled = !has && !engine.isPlaying();
    dockBtn.disabled = playBtn.disabled;
    syncDock();
    wavBtn.disabled = !has;
    midBtn.disabled = !has;
    setOn(clickTab, clickOn);
    setOn(loopTab, loopOn);
    if (!has) playNote.textContent = 'Add a chord to the progression, then press Play.';
    else if (playNote.textContent === 'Add a chord to the progression, then press Play.') playNote.textContent = '';
    if (sig() !== fileSig) { fileNote.textContent = ''; fileSig = sig(); }
    playbackChanged();
    tempoOut.textContent = state.tempo + ' BPM';
    document.getElementById('perOut').textContent = state.perChord + (state.perChord === 1 ? ' bar' : ' bars') + ' per chord';
    try { history.replaceState(null, '', '#' + fragment()); } catch (e) { /* file:// in some browsers */ }
    copyNote.textContent = '';
    if (focusSel) {
      var f = document.querySelector(focusSel);
      if (f && !f.disabled) f.focus();
      else { f = document.querySelector('#palette .pk'); if (f) f.focus(); }
      focusSel = null;
    }
  }
  // The palette keys use aria-disabled (so they stay in the tab order and say why); a click on a
  // full row does nothing, add() checks it.
  window.addEventListener('hashchange', function () {
    if (location.hash === '#' + fragment()) return;
    var s = Theory.decodeShare(location.hash);
    for (var k in s) state[k] = s[k];
    update();
  });
  update();
})();
