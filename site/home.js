/* Overdrive: Live A/B Studio Stage interactions (site/index.html) */
(function () {
  "use strict";

  var reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  var hero = document.getElementById("hero-stage");
  var scope = document.getElementById("stage-scope");
  var ctx2d = scope ? scope.getContext("2d") : null;

  var state = {
    channel: "dsp",
    scopeVisible: true,
    audioCtx: null,
    analyser: null,
    dataArray: null,
    phase: 0,
    targetX: 50,
    targetY: 32,
    curX: 50,
    curY: 32
  };

  /* 1. Hardware A/B Channel Switcher */
  var tabs = document.querySelectorAll("[data-switch]");
  var panelDsp = document.getElementById("panel-dsp");
  var panelPiano = document.getElementById("panel-piano");

  function setChannel(next) {
    if (next !== "dsp" && next !== "piano") return;
    if (state.channel === next) return;
    var apply = function () {
      state.channel = next;
      document.body.setAttribute("data-channel", next);
      tabs.forEach(function (btn) {
        var active = btn.getAttribute("data-switch") === next;
        btn.classList.toggle("is-active", active);
        btn.setAttribute("aria-selected", active ? "true" : "false");
      });
      if (panelDsp) {
        panelDsp.hidden = next !== "dsp";
        panelDsp.classList.toggle("is-active", next === "dsp");
      }
      if (panelPiano) {
        panelPiano.hidden = next !== "piano";
        panelPiano.classList.toggle("is-active", next === "piano");
      }
    };
    if (!reducedMotion && document.startViewTransition) {
      document.startViewTransition(apply);
    } else {
      apply();
    }
  }

  tabs.forEach(function (btn) {
    btn.addEventListener("click", function () {
      setChannel(btn.getAttribute("data-switch"));
    });
  });

  document.addEventListener("keydown", function (e) {
    if (e.target && (e.target.tagName === "INPUT" || e.target.tagName === "TEXTAREA")) return;
    if (e.key === "1") setChannel("dsp");
    if (e.key === "2") setChannel("piano");
  });

  /* 2. Cursor-tracked studio spotlight + subtle 3D tilt */
  if (hero && !reducedMotion) {
    hero.addEventListener("pointermove", function (e) {
      var r = hero.getBoundingClientRect();
      state.targetX = ((e.clientX - r.left) / r.width) * 100;
      state.targetY = ((e.clientY - r.top) / r.height) * 100;
    });
  }

  document.querySelectorAll(".tilt-surface").forEach(function (card) {
    if (reducedMotion) return;
    card.addEventListener("pointermove", function (e) {
      var r = card.getBoundingClientRect();
      var px = ((e.clientX - r.left) / r.width) * 100;
      var py = ((e.clientY - r.top) / r.height) * 100;
      var nx = px / 100 - 0.5;
      var ny = py / 100 - 0.5;
      card.style.setProperty("--sx", px.toFixed(1) + "%");
      card.style.setProperty("--sy", py.toFixed(1) + "%");
      card.style.transform =
        "perspective(1100px) rotateX(" + (-ny * 2.6).toFixed(2) + "deg) rotateY(" + (nx * 2.6).toFixed(2) + "deg)";
    });
    card.addEventListener("pointerleave", function () {
      card.style.transform = "";
    });
  });

  /* 3. Web Audio context (strictly opt-in on user gesture) */
  function ensureAudio() {
    if (!state.audioCtx) {
      var AC = window.AudioContext || window.webkitAudioContext;
      if (!AC) return null;
      state.audioCtx = new AC();
      state.analyser = state.audioCtx.createAnalyser();
      state.analyser.fftSize = 256;
      state.dataArray = new Uint8Array(state.analyser.fftSize);
      state.analyser.connect(state.audioCtx.destination);
    }
    if (state.audioCtx.state === "suspended") {
      state.audioCtx.resume();
    }
    return state.audioCtx;
  }

  /* 4. Channel B: Playable Mini-Keyboard & Live OLED Chord Readout */
  var keysEl = document.getElementById("mini-keys");
  var oledChord = document.getElementById("piano-oled-chord");
  var oledNumeral = document.getElementById("piano-oled-numeral");
  var oledNotes = document.getElementById("piano-oled-notes");

  var NOTES = [
    { name: "C4", midi: 60, black: false },
    { name: "C#4", midi: 61, black: true, left: 6.2 },
    { name: "D4", midi: 62, black: false },
    { name: "D#4", midi: 63, black: true, left: 15.3 },
    { name: "E4", midi: 64, black: false },
    { name: "F4", midi: 65, black: false },
    { name: "F#4", midi: 66, black: true, left: 33.4 },
    { name: "G4", midi: 67, black: false },
    { name: "G#4", midi: 68, black: true, left: 42.5 },
    { name: "A4", midi: 69, black: false },
    { name: "A#4", midi: 70, black: true, left: 51.6 },
    { name: "B4", midi: 71, black: false },
    { name: "C5", midi: 72, black: false },
    { name: "C#5", midi: 73, black: true, left: 69.8 },
    { name: "D5", midi: 74, black: false },
    { name: "D#5", midi: 75, black: true, left: 78.9 },
    { name: "E5", midi: 76, black: false },
    { name: "F5", midi: 77, black: false }
  ];

  var CHORDS = {
    "G7/B": { numeral: "V65 · C major", notesText: "B4 · D5 · F5 · G4", midis: [67, 71, 74, 77] },
    "Cmaj7": { numeral: "Imaj7 · C major", notesText: "C4 · E4 · G4 · B4", midis: [60, 64, 67, 71] },
    "Dm9": { numeral: "ii9 · C major", notesText: "D4 · F4 · A4 · C5 · E5", midis: [62, 65, 69, 72, 76] }
  };

  function midiToFreq(m) {
    return 440 * Math.pow(2, (m - 69) / 12);
  }

  function playTone(midi, duration) {
    var ac = ensureAudio();
    if (!ac) return;
    var now = ac.currentTime;
    var osc1 = ac.createOscillator();
    var osc2 = ac.createOscillator();
    var gain = ac.createGain();
    var freq = midiToFreq(midi);
    osc1.type = "triangle";
    osc2.type = "sine";
    osc1.frequency.setValueAtTime(freq, now);
    osc2.frequency.setValueAtTime(freq * 2, now);

    gain.gain.setValueAtTime(0.001, now);
    gain.gain.exponentialRampToValueAtTime(0.14, now + 0.015);
    gain.gain.exponentialRampToValueAtTime(0.0008, now + (duration || 1.2));

    osc1.connect(gain);
    osc2.connect(gain);
    gain.connect(state.analyser);
    osc1.start(now);
    osc2.start(now);
    osc1.stop(now + (duration || 1.25));
    osc2.stop(now + (duration || 1.25));
  }

  var oledAnim = null;
  function flashOled() {
    if (reducedMotion || !oledChord || !oledChord.animate) return;
    if (oledAnim) oledAnim.cancel();
    oledAnim = oledChord.animate(
      [
        { opacity: 0.45, transform: "translateY(3px)" },
        { opacity: 1, transform: "translateY(0)" }
      ],
      { duration: 190, easing: "cubic-bezier(0.16, 1, 0.3, 1)" }
    );
  }

  function lightMidis(midis) {
    if (!keysEl) return;
    keysEl.querySelectorAll("[data-midi]").forEach(function (k) {
      var m = Number(k.getAttribute("data-midi"));
      k.classList.toggle("is-lit", midis.indexOf(m) >= 0);
    });
  }

  if (keysEl) {
    NOTES.forEach(function (n) {
      var btn = document.createElement("button");
      btn.type = "button";
      btn.setAttribute("data-midi", String(n.midi));
      btn.setAttribute("aria-label", n.name);
      if (n.black) {
        btn.className = "key-black";
        btn.style.left = n.left + "%";
      } else {
        btn.className = "key-white";
        btn.textContent = n.name.replace(/\d/, "");
      }
      btn.addEventListener("click", function () {
        lightMidis([n.midi]);
        playTone(n.midi, 0.9);
        if (oledChord) oledChord.textContent = n.name;
        if (oledNumeral) oledNumeral.textContent = "Single note";
        if (oledNotes) oledNotes.textContent = n.name;
        flashOled();
      });
      keysEl.appendChild(btn);
    });
    lightMidis(CHORDS["G7/B"].midis);
  }

  document.querySelectorAll("[data-chord]").forEach(function (btn) {
    btn.addEventListener("click", function () {
      var name = btn.getAttribute("data-chord");
      var c = CHORDS[name];
      if (!c) return;
      document.querySelectorAll("[data-chord]").forEach(function (b) {
        b.classList.toggle("is-active", b === btn);
      });
      lightMidis(c.midis);
      c.midis.forEach(function (m, idx) {
        setTimeout(function () { playTone(m, 1.4); }, idx * 24);
      });
      if (oledChord) oledChord.textContent = name;
      if (oledNumeral) oledNumeral.textContent = c.numeral;
      if (oledNotes) oledNotes.textContent = c.notesText;
      flashOled();
    });
  });

  /* 5. Background 60fps Dual-Trace Canvas Oscilloscope (paused off-screen) */
  if (hero && "IntersectionObserver" in window) {
    new IntersectionObserver(function (entries) {
      state.scopeVisible = entries[0].isIntersecting;
    }, { threshold: 0.05 }).observe(hero);
  }

  function resizeScope() {
    if (!scope) return;
    var dpr = Math.min(window.devicePixelRatio || 1, 2);
    scope.width = Math.floor(scope.clientWidth * dpr);
    scope.height = Math.floor(scope.clientHeight * dpr);
  }
  window.addEventListener("resize", resizeScope);
  resizeScope();

  function tick() {
    if (hero && !reducedMotion) {
      state.curX += (state.targetX - state.curX) * 0.08;
      state.curY += (state.targetY - state.curY) * 0.08;
      hero.style.setProperty("--mx", state.curX.toFixed(2) + "%");
      hero.style.setProperty("--my", state.curY.toFixed(2) + "%");
    }

    if (ctx2d && scope && state.scopeVisible) {
      var w = scope.width;
      var h = scope.height;
      var mid = h * 0.52;
      ctx2d.clearRect(0, 0, w, h);

      /* Subtle studio graticule line */
      ctx2d.beginPath();
      ctx2d.lineWidth = 1;
      ctx2d.strokeStyle = "rgba(244, 238, 228, 0.045)";
      ctx2d.moveTo(0, mid);
      ctx2d.lineTo(w, mid);
      ctx2d.stroke();

      var isPiano = state.channel === "piano";
      var primary = isPiano ? "rgba(220, 48, 56, 0.42)" : "rgba(226, 88, 30, 0.38)";
      var shadow = isPiano ? "rgba(220, 48, 56, 0.14)" : "rgba(226, 88, 30, 0.13)";

      if (state.analyser && state.audioCtx && state.audioCtx.state === "running") {
        state.analyser.getByteTimeDomainData(state.dataArray);
        var slice = w / state.dataArray.length;

        /* Secondary trailing trace */
        ctx2d.beginPath();
        ctx2d.lineWidth = 1.2;
        ctx2d.strokeStyle = shadow;
        for (var j = 0; j < state.dataArray.length; j++) {
          var v2 = (state.dataArray[j] - 128) / 128;
          var y2 = mid + v2 * (h * 0.34) + 5;
          if (j === 0) ctx2d.moveTo(0, y2);
          else ctx2d.lineTo(j * slice, y2);
        }
        ctx2d.stroke();

        /* Primary live trace */
        ctx2d.beginPath();
        ctx2d.lineWidth = 1.8;
        ctx2d.strokeStyle = primary;
        for (var i = 0; i < state.dataArray.length; i++) {
          var v = (state.dataArray[i] - 128) / 128;
          var y = mid + v * (h * 0.34);
          if (i === 0) ctx2d.moveTo(0, y);
          else ctx2d.lineTo(i * slice, y);
        }
        ctx2d.stroke();
      } else {
        state.phase += 0.018;
        ctx2d.beginPath();
        ctx2d.lineWidth = 1.5;
        ctx2d.strokeStyle = primary;
        for (var x = 0; x <= w; x += 12) {
          var wave = Math.sin(x * 0.008 + state.phase) * 8 + Math.sin(x * 0.019 - state.phase * 0.7) * 4;
          var py = mid + wave;
          if (x === 0) ctx2d.moveTo(x, py);
          else ctx2d.lineTo(x, py);
        }
        ctx2d.stroke();
      }
    }
    if (!reducedMotion) requestAnimationFrame(tick);
  }
  tick();
})();
