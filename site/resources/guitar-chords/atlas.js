(function () {
  'use strict';
  var LETTERS = 'CDEFGAB';
  var LETTER_PC = [0, 2, 4, 5, 7, 9, 11];
  // Root options: [letterIndex, accidental]
  var ROOTS = [
    { pc: 0, opts: [[0, 0]] },
    { pc: 1, opts: [[0, 1], [1, -1]] },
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
    voicings: load('gca-voicings', 'all')
  };
  if (!(state.root >= 0 && state.root < 12)) state.root = 0;
  if (state.fam !== 'all' && !FAMILIES.some(function (f) { return f.id === state.fam; })) state.fam = 'all';
  if (['fingers', 'intervals', 'notes'].indexOf(state.show) === -1) state.show = 'fingers';
  if (state.voicings !== 'essential') state.voicings = 'all';
  // A link from the Chord Progressions page, #c=<root pitch class>.<chord type>: that chord's
  // card, for this visit only (nothing is saved)
  var want = chordFromHash(location.hash);
  if (want) { state.root = want.root; state.fam = want.fam; }

  // ---------- controls ----------
  var ROOT_LABELS = ['C', ['C♯', 'D♭'], 'D', 'E♭', 'E', 'F', ['F♯', 'G♭'], 'G', 'A♭', 'A', 'B♭', 'B'];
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
  function syncControls() {
    vtog.querySelectorAll('button').forEach(function (b) { b.setAttribute('aria-pressed', String(b.dataset.voicings === state.voicings)); });
    picker.querySelectorAll('button').forEach(function (b) { b.setAttribute('aria-pressed', String(+b.dataset.pc === state.root)); });
    chips.querySelectorAll('button').forEach(function (b) { b.setAttribute('aria-pressed', String(b.dataset.fam === state.fam)); });
    tog.querySelectorAll('button').forEach(function (b) { b.setAttribute('aria-pressed', String(b.dataset.show === state.show)); });
  }

  // ---------- page ----------
  var atlas = document.getElementById('atlas');
  function render() {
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
          var fig = diagram(s, pcInfo, state.show);
          // The first open shape is where a beginner starts: a second caption line says so
          if (s.open && !marked) {
            marked = true;
            var sh = document.createElement('span'); sh.className = 'start-here'; sh.textContent = 'Start here';
            fig.querySelector('figcaption').appendChild(sh);
          }
          dg.appendChild(fig);
        });
        card.appendChild(dg);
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
  syncControls();
  render();
  if (want) {
    var target = document.getElementById('chord-' + want.type);
    if (target) target.scrollIntoView();
  }
})();
