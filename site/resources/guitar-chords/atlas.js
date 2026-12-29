(function () {
  'use strict';
  var LETTERS = 'CDEFGAB';
  var LETTER_PC = [0, 2, 4, 5, 7, 9, 11];
  // Root options: [letterIndex, accidental]
  var ROOTS = [
    { pc: 0, opts: [[0, 0]] },
    { pc: 1, opts: [[1, -1], [0, 1]] },
    { pc: 2, opts: [[1, 0]] },
    { pc: 3, opts: [[2, -1]] },
    { pc: 4, opts: [[2, 0]] },
    { pc: 5, opts: [[3, 0]] },
    { pc: 6, opts: [[3, 1], [4, -1]] },
    { pc: 7, opts: [[4, 0]] },
    { pc: 8, opts: [[5, -1]] },
    { pc: 9, opts: [[5, 0]] },
    { pc: 10, opts: [[6, -1]] },
    { pc: 11, opts: [[6, 0]] }
  ];
  function accStr(a) {
    if (a === 0) return '';
    if (a > 0) return a === 1 ? '♯' : a === 2 ? '𝄪' : '♯'.repeat(a);
    return '♭'.repeat(-a);
  }
  function noteName(letterIdx, acc) { return LETTERS[letterIdx] + accStr(acc); }
  function spellChord(rootOpt, rootPc, degs) {
    var total = 0;
    var names = degs.map(function (d) {
      var li = (rootOpt[0] + d.step) % 7;
      var pc = (rootPc + d.semis) % 12;
      var acc = ((pc - LETTER_PC[li]) % 12 + 18) % 12 - 6;
      total += Math.abs(acc);
      return noteName(li, acc);
    });
    return { names: names, rootName: noteName(rootOpt[0], rootOpt[1]), cost: total };
  }
  function bestSpelling(root, degs) {
    // One spelling per page so every card shares the same root name (sharp side for C♯/D♭ and F♯/G♭).
    return spellChord(root.opts[0], root.pc, degs);
  }
  function degRole(d) {
    if (d.semis === 0) return 'root';
    if (d.n === 6 || d.n === 9 || d.n === 11 || d.n === 13) return 'color';
    if (d.n === 5 && d.acc !== 0) return 'color';
    return 'tone';
  }

  // ---------- storage ----------
  function load(k, def) { try { var v = localStorage.getItem(k); return v === null ? def : v; } catch (e) { return def; } }
  function save(k, v) { try { localStorage.setItem(k, v); } catch (e) { /* ignore */ } }

  var state = {
    root: parseInt(load('gca-root', '0'), 10),
    fam: load('gca-fam', 'all'),
    show: load('gca-show', 'fingers'),
    voicings: load('gca-voicings', 'all'),
    strum: load('gca-strum', 'normal')
  };
  if (!(state.root >= 0 && state.root < 12)) state.root = 0;
  if (state.fam !== 'all' && !FAMILIES.some(function (f) { return f.id === state.fam; })) state.fam = 'all';
  if (['fingers', 'intervals', 'notes'].indexOf(state.show) === -1) state.show = 'fingers';
  if (state.voicings !== 'essential') state.voicings = 'all';
  if (state.strum !== 'slow') state.strum = 'normal';
  // A link from the Chord Progressions page, #c=<root pitch class>.<chord type>: that chord's
  // card, for this visit only (nothing is saved)
  var want = chordFromHash(location.hash);
  if (want) { state.root = want.root; state.fam = want.fam; }

  // ---------- controls ----------
  var ROOT_LABELS = ['C', 'D♭', 'D', 'E♭', 'E', 'F', 'F♯', 'G', 'A♭', 'A', 'B♭', 'B'];
  var picker = document.getElementById('rootPicker');
  ROOT_LABELS.forEach(function (l, pc) {
    var b = document.createElement('button');
    b.type = 'button';
    b.dataset.pc = pc;
    if (Array.isArray(l)) {
      b.innerHTML = l[0] + '<span class="alt">' + l[1] + '</span>';
      b.setAttribute('aria-label', l[0] + ' or ' + l[1]);
    } else b.textContent = l;
    b.addEventListener('click', function () { state.root = pc; save('gca-root', String(pc)); syncControls(); render(); });
    picker.appendChild(b);
  });
  var chips = document.getElementById('famChips');
  [{ id: 'all', name: 'All' }].concat(FAMILIES).forEach(function (f) {
    var b = document.createElement('button');
    b.type = 'button'; b.className = 'chip'; b.dataset.fam = f.id; b.textContent = f.name;
    b.addEventListener('click', function () { state.fam = f.id; save('gca-fam', f.id); syncControls(); applyFilter(); });
    chips.appendChild(b);
  });
  var tog = document.getElementById('labelTog');
  [['fingers', 'Fingers'], ['intervals', 'Intervals'], ['notes', 'Notes']].forEach(function (o) {
    var b = document.createElement('button');
    b.type = 'button'; b.dataset.show = o[0]; b.textContent = o[1];
    b.addEventListener('click', function () { state.show = o[0]; save('gca-show', o[0]); syncControls(); render(); });
    tog.appendChild(b);
  });
  var vtog = document.getElementById('voicingTog');
  [['essential', 'Essential'], ['all', 'All voicings']].forEach(function (o) {
    var b = document.createElement('button');
    b.type = 'button'; b.dataset.voicings = o[0]; b.textContent = o[1];
    b.addEventListener('click', function () { state.voicings = o[0]; save('gca-voicings', o[0]); syncControls(); render(); });
    vtog.appendChild(b);
  });
  var stog = document.getElementById('strumTog');
  [['normal', 'Normal'], ['slow', 'Slow']].forEach(function (o) {
    var b = document.createElement('button');
    b.type = 'button'; b.dataset.strum = o[0]; b.textContent = o[1];
    b.addEventListener('click', function () { state.strum = o[0]; save('gca-strum', o[0]); syncControls(); });
    stog.appendChild(b);
  });
  function syncControls() {
    stog.querySelectorAll('button').forEach(function (b) { b.setAttribute('aria-pressed', String(b.dataset.strum === state.strum)); });
    vtog.querySelectorAll('button').forEach(function (b) { b.setAttribute('aria-pressed', String(b.dataset.voicings === state.voicings)); });
    picker.querySelectorAll('button').forEach(function (b) { b.setAttribute('aria-pressed', String(+b.dataset.pc === state.root)); });
    chips.querySelectorAll('button').forEach(function (b) { b.setAttribute('aria-pressed', String(b.dataset.fam === state.fam)); });
    tog.querySelectorAll('button').forEach(function (b) { b.setAttribute('aria-pressed', String(b.dataset.show === state.show)); });
  }

  // ---------- page ----------
  var atlas = document.getElementById('atlas');
  var shapeList = []; // the shapes on the page, by the index a diagram carries in data-shape
  function render() {
    shapeList = [];
    stopSound();
    var root = ROOTS[state.root];
    var frag = document.createDocumentFragment();
    FAMILIES.forEach(function (fam) {
      var sec = document.createElement('section');
      sec.className = 'fam'; sec.dataset.fam = fam.id;
      var types = TYPES.filter(function (t) { return t.fam === fam.id; });
      var h = document.createElement('h2');
      h.id = 'fam-' + fam.id;
      h.innerHTML = fam.name + ' <span>' + types.length + ' chords</span>';
      sec.setAttribute('aria-labelledby', h.id);
      sec.appendChild(h);
      var grid = document.createElement('div');
      grid.className = 'grid';
      types.forEach(function (t) {
        var degs = degreesOf(t);
        var sp = bestSpelling(root, degs);
        var pcInfo = {};
        degs.forEach(function (d, i) {
          var pc = (root.pc + d.semis) % 12;
          pcInfo[pc] = { role: degRole(d), deg: d.label, note: sp.names[i] };
        });
        var card = document.createElement('article');
        card.className = 'card';
        card.id = 'chord-' + t.id;
        var h3 = document.createElement('h3');
        h3.textContent = sp.rootName + (t.sym ? ' ' + t.sym : '');
        card.appendChild(h3);
        var tn = document.createElement('div'); tn.className = 'tname'; tn.textContent = t.name;
        card.appendChild(tn);
        var dl = document.createElement('dl'); dl.className = 'meta';
        var fHtml = degs.map(function (d) {
          var p = prettyDeg(d.label);
          var r = degRole(d);
          var txt = d.optional ? '(' + p + ')' : p;
          return r === 'color' ? '<b>' + txt + '</b>' : r === 'root' ? '<span class="r">' + txt + '</span>' : txt;
        }).join(' ');
        var nHtml = degs.map(function (d, i) {
          var r = degRole(d), n = d.optional ? '(' + sp.names[i] + ')' : sp.names[i];
          return r === 'color' ? '<b>' + n + '</b>' : r === 'root' ? '<span class="r">' + n + '</span>' : n;
        }).join(' ');
        dl.innerHTML = '<dt>Formula</dt><dd>' + fHtml + '</dd><dt>Notes</dt><dd>' + nHtml + '</dd>';
        card.appendChild(dl);
        var use = document.createElement('p'); use.className = 'use'; use.textContent = t.use;
        card.appendChild(use);
        var dg = document.createElement('div'); dg.className = 'diagrams';
        var marked = false;
        shapesFor(t.id, root.pc, state.voicings === 'all').forEach(function (s) {
          var fig = diagram(s, pcInfo, state.show, true);
          fig.dataset.shape = String(shapeList.push(s) - 1);
          fig.setAttribute('aria-label', 'Play ' + sp.rootName + (t.sym ? ' ' + t.sym : '') + ', ' + s.label);
          // The first open shape is where a beginner starts: a second caption line says so
          if (s.open && !marked) {
            marked = true;
            var sh = document.createElement('span'); sh.className = 'start-here'; sh.textContent = 'Start here';
            fig.querySelector('figcaption').appendChild(sh);
          }
          dg.appendChild(fig);
        });
        card.appendChild(dg);
        var links = document.createElement('div');
        links.className = 'card-handoffs';
        var pLink = document.createElement('a');
        pLink.href = '../piano-chords/#c=' + root.pc + '.' + t.id;
        pLink.textContent = 'Piano voicing →';
        links.appendChild(pLink);
        var stType = ['maj', 'min', '7', 'm7', 'maj7', 'sus2', 'sus4'].indexOf(t.id) >= 0
          ? t.id : (/^m/.test(t.id) || t.id === 'dim' ? 'min' : /7|9|11|13/.test(t.id) ? '7' : 'maj');
        var sLink = document.createElement('a');
        sLink.href = '../strumming-trainer/#p=D-DU-UDU&m=4&t=88&s=0&c=' + root.pc + '.' + stType;
        sLink.textContent = 'Strum →';
        links.appendChild(sLink);
        card.appendChild(links);
        grid.appendChild(card);
      });
      sec.appendChild(grid);
      frag.appendChild(sec);
    });
    atlas.replaceChildren(frag);
    applyFilter();
  }
  function applyFilter() {
    atlas.querySelectorAll('section.fam').forEach(function (s) {
      s.hidden = !(state.fam === 'all' || s.dataset.fam === state.fam);
    });
  }

  // ---------- sound ----------
  // One context, made in the first tap and never before. A tap cuts the strum before it short.
  var ctx = null, master = null, timers = [], figOn = null, soundNote = document.getElementById('soundNote');
  var NORMAL_RING_S = 2.5, SLOW_TAIL_S = 0.5, LIT_S = 0.3, PLAYING_TAIL_S = 0.6;
  function clearLook() {
    timers.forEach(clearTimeout);
    timers = [];
    if (figOn) {
      figOn.classList.remove('playing');
      figOn.querySelectorAll('.str.lit').forEach(function (l) { l.classList.remove('lit'); });
      figOn = null;
    }
  }
  function stopSound() {
    clearLook();
    if (!master) return;
    var m = master;
    master = null;
    try {
      m.gain.cancelScheduledValues(ctx.currentTime);
      m.gain.setTargetAtTime(0, ctx.currentTime, 0.015);
      setTimeout(function () { try { m.disconnect(); } catch (e) { /* gone */ } }, 300);
    } catch (e) { /* ignore */ }
  }
  function play(shape, fig) {
    if (!ctx) {
      var C = typeof AudioContext !== 'undefined' ? AudioContext : (typeof webkitAudioContext !== 'undefined' ? webkitAudioContext : null);
      if (!C) { soundNote.hidden = false; return; }
      ctx = new C();
    }
    var r = ctx.resume && ctx.resume();
    if (r && r.catch) r.catch(function () { /* the check below tells the player */ });
    stopSound();
    var slow = state.strum === 'slow';
    var gap = slow ? ProgAudio.SLOW_STRUM_S : ProgAudio.STRUM_S;
    var notes = ProgAudio.strumPlan(shape, gap);
    if (!notes.length) return;
    var base = ctx.currentTime + 0.05;
    var last = notes[notes.length - 1].t;
    var end = base + (slow ? last + SLOW_TAIL_S : NORMAL_RING_S);
    master = ctx.createGain();
    master.connect(ctx.destination);
    notes.forEach(function (n) { ProgAudio.pluck(ctx, master, base + n.t, end, n.midi); });
    figOn = fig;
    fig.classList.add('playing');
    var lines = fig.querySelectorAll('svg .str');
    notes.forEach(function (n) {
      var line = lines[n.string];
      timers.push(setTimeout(function () { line.classList.add('lit'); }, 50 + n.t * 1000));
      timers.push(setTimeout(function () { line.classList.remove('lit'); }, 50 + (n.t + Math.max(gap, LIT_S)) * 1000));
    });
    timers.push(setTimeout(clearLook, 50 + (last + PLAYING_TAIL_S) * 1000));
    soundNote.hidden = true;
    setTimeout(function () { if (ctx.state !== 'running') soundNote.hidden = false; }, 700);
  }
  function figureOf(e) { return e.target.closest ? e.target.closest('figure.dg[data-shape]') : null; }
  atlas.addEventListener('click', function (e) {
    var fig = figureOf(e);
    if (fig) play(shapeList[+fig.dataset.shape], fig);
  });
  atlas.addEventListener('keydown', function (e) {
    if (e.key !== 'Enter' && e.key !== ' ') return;
    var fig = figureOf(e);
    if (!fig || e.target !== fig) return;
    e.preventDefault();
    play(shapeList[+fig.dataset.shape], fig);
  });

  syncControls();
  render();
  if (want) {
    var target = document.getElementById('chord-' + want.type);
    if (target) target.scrollIntoView();
  }
  window.addEventListener('hashchange', function () {
    var next = chordFromHash(location.hash);
    if (!next) return;
    state.root = next.root;
    state.fam = next.fam;
    syncControls();
    render();
    var el = document.getElementById('chord-' + next.type);
    if (el) el.scrollIntoView();
  });
})();
