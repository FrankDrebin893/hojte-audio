// The guitar chord diagram, shared by the Guitar Chord Atlas and the Chord Progressions tool.
// A plain script like data.js (which it needs for OPEN_PC): it defines the globals
// `prettyDeg` and `diagram`. The classes it draws with (figure.dg, svg .str, .d-root ...)
// are styled in guitar-chords/atlas.css, which both pages load.
//
//   diagram(shape, pcInfo, show, playable) -> <figure class="dg">
//     shape   one entry of shapesFor(...)
//     pcInfo  { pitch class relative to the page's root: { role, deg, note } }
//     show    what a dot says: 'fingers', 'intervals' or 'notes'
//     playable  true on the atlas: the figure is a button (tab stop, role, "Play ..."); the
//             Chord Progressions page draws it without, it has its own play

function prettyDeg(lbl) { return lbl.replace(/^bb/, '♭♭').replace(/^b/, '♭').replace(/^#/, '♯'); }

var diagram = (function () {
  'use strict';
  var NS = 'http://www.w3.org/2000/svg';
  function el(name, attrs, text) {
    var e = document.createElementNS(NS, name);
    for (var k in attrs) e.setAttribute(k, attrs[k]);
    if (text != null) e.textContent = text;
    return e;
  }
  var X0 = 24, SX = 15, Y0 = 22, SY = 22, NF = 5, R = 7.2;
  return function diagram(shape, pcInfo, show, playable) {
    var fretted = shape.frets.filter(function (f) { return f !== null && f > 0; });
    var maxF = fretted.length ? Math.max.apply(null, fretted) : 0;
    var minF = fretted.length ? Math.min.apply(null, fretted) : 1;
    var start = maxF <= NF ? 1 : minF;
    var W = X0 + SX * 5 + 14, H = Y0 + SY * NF + 22;
    var svg = el('svg', { viewBox: '0 0 ' + W + ' ' + H, width: W, height: H, role: 'img' });
    var tabTxt = shape.frets.map(function (f) { return f === null ? 'x' : String(f); }).join(' ');
    svg.setAttribute('aria-label', shape.label + ': ' + tabTxt.replace(/x/g, 'muted'));
    // frets
    for (var i = 0; i <= NF; i++) {
      var y = Y0 + i * SY;
      svg.appendChild(el('line', { x1: X0, x2: X0 + SX * 5, y1: y, y2: y, 'class': (i === 0 && start === 1) ? 'nut' : 'fret', 'stroke-width': (i === 0 && start === 1) ? 4 : 1 }));
    }
    for (var s = 0; s < 6; s++) {
      var x = X0 + s * SX;
      svg.appendChild(el('line', { x1: x, x2: x, y1: Y0, y2: Y0 + SY * NF, 'class': 'str', 'stroke-width': 1 }));
    }
    if (start > 1) svg.appendChild(el('text', { x: X0 - 8, y: Y0 + SY / 2 + 3.5, 'text-anchor': 'end', 'class': 'lbl' }, start + 'fr'));
    // barre
    if (shape.barre && shape.barre.fret >= start) {
      var by = Y0 + (shape.barre.fret - start + 0.5) * SY;
      var bx1 = X0 + shape.barre.from * SX - R, bx2 = X0 + shape.barre.to * SX + R;
      svg.appendChild(el('rect', { x: bx1, y: by - R, width: bx2 - bx1, height: 2 * R, rx: R, 'class': 'bar' }));
    }
    // dots / markers
    shape.frets.forEach(function (f, s) {
      var x = X0 + s * SX;
      if (f === null) {
        var m = 3.6, cy = Y0 - 11;
        svg.appendChild(el('path', { d: 'M' + (x - m) + ' ' + (cy - m) + 'L' + (x + m) + ' ' + (cy + m) + 'M' + (x + m) + ' ' + (cy - m) + 'L' + (x - m) + ' ' + (cy + m), 'class': 'mute', 'stroke-width': 1.6, fill: 'none' }));
        return;
      }
      var pc = (OPEN_PC[s] + f) % 12;
      var info = pcInfo[pc] || { role: 'tone', deg: '?', note: '?' };
      if (f === 0) {
        svg.appendChild(el('circle', { cx: x, cy: Y0 - 11, r: 4.4, 'class': 'o-' + info.role, 'stroke-width': 1.8 }));
        return;
      }
      var cy2 = Y0 + (f - start + 0.5) * SY;
      svg.appendChild(el('circle', { cx: x, cy: cy2, r: R, 'class': 'd-' + info.role }));
      var t = show === 'fingers' ? (shape.fingers[s] ? String(shape.fingers[s]) : '')
        : show === 'intervals' ? (info.deg === '1' ? 'R' : prettyDeg(info.deg)) : info.note;
      if (t) {
        var fs = t.length <= 1 ? 10 : t.length === 2 ? 8.5 : 7;
        svg.appendChild(el('text', { x: x, y: cy2 + fs * 0.36, 'text-anchor': 'middle', 'class': 'dt', 'font-size': fs }, t));
      }
    });
    svg.appendChild(el('text', { x: X0 + SX * 2.5, y: H - 4, 'text-anchor': 'middle', 'class': 'tab' }, tabTxt));
    var fig = document.createElement('figure');
    fig.className = 'dg';
    if (playable) {
      fig.tabIndex = 0;
      fig.setAttribute('role', 'button');
      fig.setAttribute('aria-label', 'Play ' + shape.label);
    }
    fig.appendChild(svg);
    var cap = document.createElement('figcaption');
    cap.textContent = shape.label;
    fig.appendChild(cap);
    return fig;
  };
})();
