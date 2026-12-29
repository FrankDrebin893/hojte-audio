/* Home interactions (site/index.html):
   1. 5-pedal Højte DSP shelf + real Pitch Shifter riff audition
   2. Single-panel playable Højte Piano harmony deck + App Window view toggle
   3. Calm Practice Bench preview with clickable chord strum, 92 BPM pattern loop, and key-carrying handoffs
   No AudioContext is ever created before an explicit user tap/click. */
(function () {
  "use strict";

  var PLUGINS = {
    "drum-synth": {
      code: "DS-2",
      name: "Drum Synth",
      spec: "4 kits · 6 stereo stems",
      desc: "Real-time synthesized Rock, Jazz, Metal, and Groove drum kits.",
      paint: "var(--paint-teal)",
      href: "dsp/#drum-synth",
      audio: null
    },
    "pitch-shifter": {
      code: "PS-10",
      name: "Pitch Shifter",
      spec: "±12 st · 5 to 43 ms",
      desc: "Drop tunings and capo shifts.",
      paint: "var(--paint-orange)",
      href: "dsp/#pitch-shifter",
      audio: "audio/pitch-riff1-down.mp3",
      audioLabel: "Hear shifted riff"
    },
    "bass-synth": {
      code: "BA-1",
      name: "Bass Synth",
      spec: "2 voices · ±24 st",
      desc: "Monophonic plucked string bass with picked grit and fingerstyle slides.",
      paint: "var(--paint-cobalt)",
      href: "dsp/#bass-synth",
      audio: null
    },
    "shimmer-pad": {
      code: "SP-1",
      name: "Shimmer Pad",
      spec: "±12 st bend · stereo out",
      desc: "Detuned saw pad swelling into stereo chorus and octave-shifted hall.",
      paint: "var(--paint-plum)",
      href: "dsp/#shimmer-pad",
      audio: null
    },
    "glass-bells": {
      code: "GB-1",
      name: "Glass Bells",
      spec: "±12 st bend · stereo out",
      desc: "Glassy bell synthesizer with stereo ping-pong delay and hall reverb.",
      paint: "var(--paint-pine)",
      href: "dsp/#glass-bells",
      audio: null
    }
  };

  var audioCtx = null;
  var riffAudio = null;
  var strumTimer = null;

  function ensureAudio() {
    if (!audioCtx) {
      var AC = window.AudioContext || window.webkitAudioContext;
      if (!AC) return null;
      audioCtx = new AC();
    }
    if (audioCtx.state === "suspended") audioCtx.resume();
    return audioCtx;
  }

  function stopRiff() {
    var audBtn = document.getElementById("dsp-audition-btn");
    if (riffAudio) {
      riffAudio.pause();
      riffAudio.currentTime = 0;
    }
    if (audBtn) audBtn.setAttribute("aria-pressed", "false");
  }

  function stopBenchLoop() {
    if (strumTimer) {
      clearInterval(strumTimer);
      strumTimer = null;
    }
    var playBtn = document.getElementById("bench-strum-play");
    if (playBtn) playBtn.setAttribute("aria-pressed", "false");
  }

  function midiToFreq(m) {
    return 440 * Math.pow(2, (m - 69) / 12);
  }

  function playNote(midi, delaySec, durationSec, wave) {
    var ac = ensureAudio();
    if (!ac) return;
    var t0 = ac.currentTime + (delaySec || 0);
    var dur = durationSec || 1.1;
    var osc1 = ac.createOscillator();
    var osc2 = ac.createOscillator();
    var filt = ac.createBiquadFilter();
    var gain = ac.createGain();
    var freq = midiToFreq(midi);

    osc1.type = wave || "triangle";
    osc2.type = "sine";
    osc1.frequency.setValueAtTime(freq, t0);
    osc2.frequency.setValueAtTime(freq * 2, t0);

    filt.type = "lowpass";
    filt.frequency.setValueAtTime(freq * 4.5, t0);
    filt.frequency.exponentialRampToValueAtTime(freq * 1.6, t0 + dur);

    gain.gain.setValueAtTime(0.0008, t0);
    gain.gain.exponentialRampToValueAtTime(0.11, t0 + 0.012);
    gain.gain.exponentialRampToValueAtTime(0.0008, t0 + dur);

    osc1.connect(filt);
    osc2.connect(filt);
    filt.connect(gain);
    gain.connect(ac.destination);
    osc1.start(t0);
    osc2.start(t0);
    osc1.stop(t0 + dur + 0.03);
    osc2.stop(t0 + dur + 0.03);
  }

  /* 1. Højte DSP 5-Pedal Shelf */
  var shelfBtns = document.querySelectorAll(".shelf-unit");
  var rDot = document.getElementById("dsp-readout-dot");
  var rCode = document.getElementById("dsp-readout-code");
  var rName = document.getElementById("dsp-readout-name");
  var rSpec = document.getElementById("dsp-readout-spec");
  var rDesc = document.getElementById("dsp-readout-desc");
  var rLink = document.getElementById("dsp-detail-link");
  var rAudBtn = document.getElementById("dsp-audition-btn");
  var rAudLabel = document.getElementById("dsp-audition-label");

  function selectPlugin(id) {
    var p = PLUGINS[id];
    if (!p) return;
    stopRiff();
    shelfBtns.forEach(function (b) {
      var on = b.getAttribute("data-plugin") === id;
      b.classList.toggle("is-active", on);
      b.setAttribute("aria-selected", on ? "true" : "false");
    });
    if (rDot) rDot.style.background = p.paint;
    if (rCode) rCode.textContent = p.code;
    if (rName) rName.textContent = p.name;
    if (rSpec) rSpec.textContent = p.spec;
    if (rDesc) rDesc.textContent = p.desc;
    if (rLink) rLink.setAttribute("href", p.href);
    if (rAudBtn) {
      if (p.audio) {
        rAudBtn.hidden = false;
        rAudBtn.setAttribute("data-src", p.audio);
        if (rAudLabel) rAudLabel.textContent = p.audioLabel || "Hear clip";
      } else {
        rAudBtn.hidden = true;
      }
    }
  }

  shelfBtns.forEach(function (btn, idx) {
    btn.addEventListener("click", function () {
      selectPlugin(btn.getAttribute("data-plugin"));
    });
    btn.addEventListener("keydown", function (e) {
      if (e.key !== "ArrowRight" && e.key !== "ArrowLeft") return;
      e.preventDefault();
      var next = (idx + (e.key === "ArrowRight" ? 1 : shelfBtns.length - 1)) % shelfBtns.length;
      shelfBtns[next].focus();
      selectPlugin(shelfBtns[next].getAttribute("data-plugin"));
    });
  });

  if (rAudBtn) {
    rAudBtn.addEventListener("click", function () {
      stopBenchLoop();
      var src = rAudBtn.getAttribute("data-src");
      if (!src) return;
      if (riffAudio && !riffAudio.paused) {
        stopRiff();
        return;
      }
      if (!riffAudio) {
        riffAudio = new Audio();
        riffAudio.addEventListener("ended", function () {
          rAudBtn.setAttribute("aria-pressed", "false");
        });
      }
      riffAudio.src = src;
      rAudBtn.setAttribute("aria-pressed", "true");
      riffAudio.play().catch(function () {
        rAudBtn.setAttribute("aria-pressed", "false");
      });
    });
  }

  /* 2. Højte Piano Fitted Scarlet Hardware Panel */
  var keysEl = document.getElementById("mini-keys");
  var oledChord = document.getElementById("piano-oled-chord");
  var oledNumeral = document.getElementById("piano-oled-numeral");
  var oledNotes = document.getElementById("piano-oled-notes");

  /* 3-octave playable keybed (C3..B5, 21 white keys) for crisp hardware proportions */
  var PIANO_NOTES = (function () {
    var whiteNames = ["C", "D", "E", "F", "G", "A", "B"];
    var whiteSemis = [0, 2, 4, 5, 7, 9, 11];
    var blackAfter = { 0: "C♯", 1: "E♭", 3: "F♯", 4: "A♭", 5: "B♭" };
    var blackSemis = { 0: 1, 1: 3, 3: 6, 4: 8, 5: 10 };
    var list = [];
    var wTotal = 21;
    var wIndex = 0;
    for (var oct = 3; oct <= 5; oct++) {
      var base = (oct + 1) * 12;
      for (var i = 0; i < 7; i++) {
        list.push({
          name: whiteNames[i] + oct,
          label: i === 0 ? "C" + oct : "",
          midi: base + whiteSemis[i],
          black: false
        });
        if (blackAfter[i]) {
          var leftPct = ((wIndex + 1) / wTotal) * 100 - 1.55;
          list.push({
            name: blackAfter[i] + oct,
            midi: base + blackSemis[i],
            black: true,
            left: +leftPct.toFixed(2)
          });
        }
        wIndex++;
      }
    }
    return list;
  })();

  var PIANO_CHORDS = {
    "G7/B": { numeral: "V65", notesText: "B3 · F4 · G4 · D5", midis: [59, 65, 67, 74] },
    "Cmaj7": { numeral: "Imaj7", notesText: "C4 · E4 · G4 · B4", midis: [60, 64, 67, 71] },
    "Dm9": { numeral: "ii9", notesText: "D4 · F4 · A4 · C5 · E5", midis: [62, 65, 69, 72, 76] }
  };

  function lightPiano(midis) {
    if (!keysEl) return;
    keysEl.querySelectorAll("[data-midi]").forEach(function (k) {
      var m = Number(k.getAttribute("data-midi"));
      k.classList.toggle("is-lit", midis.indexOf(m) >= 0);
    });
  }

  if (keysEl) {
    PIANO_NOTES.forEach(function (n) {
      var btn = document.createElement("button");
      btn.type = "button";
      btn.setAttribute("data-midi", String(n.midi));
      btn.setAttribute("aria-label", "Play " + n.name);
      if (n.black) {
        btn.className = "key-black";
        btn.style.left = n.left + "%";
      } else {
        btn.className = "key-white";
        btn.textContent = n.label;
      }
      btn.addEventListener("click", function () {
        stopRiff();
        stopBenchLoop();
        lightPiano([n.midi]);
        playNote(n.midi, 0, 0.9, "triangle");
        if (oledChord) oledChord.textContent = n.name;
        if (oledNumeral) oledNumeral.textContent = "Note";
        if (oledNotes) oledNotes.textContent = n.name;
      });
      keysEl.appendChild(btn);
    });
    lightPiano(PIANO_CHORDS["G7/B"].midis);
  }

  document.querySelectorAll(".preset-chip").forEach(function (btn) {
    btn.addEventListener("click", function () {
      stopRiff();
      stopBenchLoop();
      var name = btn.getAttribute("data-chord");
      var c = PIANO_CHORDS[name];
      if (!c) return;
      document.querySelectorAll(".preset-chip").forEach(function (b) {
        b.classList.toggle("is-active", b === btn);
      });
      lightPiano(c.midis);
      c.midis.forEach(function (m, idx) {
        playNote(m, idx * 0.024, 1.3, "triangle");
      });
      if (oledChord) oledChord.textContent = name;
      if (oledNumeral) oledNumeral.textContent = c.numeral;
      if (oledNotes) oledNotes.textContent = c.notesText;
    });
  });

  /* 3. Calm Practice Bench Preview */
  var TOKENS = ["C", "Cs", "D", "Ds", "E", "F", "Fs", "G", "Gs", "A", "As", "B"];
  var NOTE_NAMES = ["C", "D♭", "D", "E♭", "E", "F", "F♯", "G", "A♭", "A", "B♭", "B"];
  var STRING_MIDI = [40, 45, 50, 55, 59, 64];

  var SHAPES = {
    "0.maj": [-1, 3, 2, 0, 1, 0],
    "7.maj": [3, 2, 0, 0, 0, 3],
    "2.maj": [-1, -1, 0, 2, 3, 2],
    "5.maj": [-1, -1, 3, 2, 1, 1],
    "9.min": [-1, 0, 2, 2, 1, 0],
    "4.min": [0, 2, 2, 0, 0, 0]
  };

  var bench = { tool: "guitar", pc: 0, qual: "maj", bpm: 92, pattern: ["D", "-", "D", "U", "-", "U", "D", "U"] };
  var fretSvg = document.getElementById("bench-fret-svg");
  var chordTitleEl = document.getElementById("bench-chord-title");
  var chordTonesEl = document.getElementById("bench-chord-tones");

  function fretsFor(pc, qual) {
    return SHAPES[pc + "." + qual] || SHAPES["0.maj"];
  }

  function chordFormula(pc, qual) {
    var semis = qual === "min" ? [0, 3, 7] : [0, 4, 7];
    return semis.map(function (s) { return NOTE_NAMES[(pc + s) % 12]; });
  }

  function shortName(pc, qual) {
    return NOTE_NAMES[pc] + (qual === "min" ? "m" : "");
  }

  function drawFretSvg() {
    if (!fretSvg) return;
    var frets = fretsFor(bench.pc, bench.qual);
    var x0 = 28, x1 = 166, y0 = 12, y1 = 90;
    var dy = (y1 - y0) / 5;
    var dx = (x1 - x0) / 4;
    var svg = "";
    for (var f = 0; f <= 4; f++) {
      var x = x0 + f * dx;
      svg += '<line x1="' + x + '" y1="' + y0 + '" x2="' + x + '" y2="' + y1 + '" stroke="' + (f === 0 ? "#f4eee4" : "rgba(244,238,228,0.22)") + '" stroke-width="' + (f === 0 ? 3.5 : 1.1) + '"/>';
    }
    for (var s = 0; s < 6; s++) {
      var y = y1 - s * dy;
      svg += '<line x1="' + x0 + '" y1="' + y + '" x2="' + x1 + '" y2="' + y + '" stroke="rgba(244,238,228,0.4)" stroke-width="' + (1.7 - s * 0.14).toFixed(2) + '"/>';
      var fr = frets[s];
      if (fr < 0) {
        svg += '<text x="14" y="' + (y + 3.5) + '" fill="#beb5a7" font-family="IBM Plex Mono, monospace" font-size="10" text-anchor="middle">×</text>';
      } else if (fr === 0) {
        var r0 = (STRING_MIDI[s] % 12) === bench.pc;
        svg += '<circle cx="14" cy="' + y + '" r="3.8" fill="none" stroke="' + (r0 ? "#eb6228" : "#f4eee4") + '" stroke-width="1.6"/>';
      } else {
        var cx = x0 + (fr - 0.5) * dx;
        var isR = ((STRING_MIDI[s] + fr) % 12) === bench.pc;
        svg += '<circle cx="' + cx + '" cy="' + y + '" r="5.5" fill="' + (isR ? "#eb6228" : "#f4eee4") + '"/>';
      }
    }
    fretSvg.innerHTML = svg;
  }

  function renderBench() {
    var name = NOTE_NAMES[bench.pc] + (bench.qual === "min" ? " Minor" : " Major");
    var sn = shortName(bench.pc, bench.qual);
    if (chordTitleEl) chordTitleEl.textContent = name;
    if (chordTonesEl) chordTonesEl.textContent = chordFormula(bench.pc, bench.qual).join(" · ");
    drawFretSvg();

    var hPrimary = document.getElementById("handoff-primary");
    var hStrum = document.getElementById("handoff-strum");
    var mode = bench.qual === "min" ? "min" : "maj";
    var prog = mode === "min" ? "i,VI,III,VII" : "I,V,vi,IV";

    if (hPrimary) {
      if (bench.tool === "piano") {
        hPrimary.href = "resources/piano-chords/#c=" + bench.pc + "." + bench.qual;
        hPrimary.textContent = sn + " in Piano Atlas →";
      } else if (bench.tool === "progressions") {
        hPrimary.href = "resources/chord-progressions/#k=" + TOKENS[bench.pc] + "&m=" + mode + "&t=" + bench.bpm + "&b=1&p=" + prog;
        hPrimary.textContent = "Progression in " + sn + " →";
      } else {
        hPrimary.href = "resources/guitar-chords/#c=" + bench.pc + "." + bench.qual;
        hPrimary.textContent = "Voicings in Guitar Atlas →";
      }
    }
    if (hStrum) {
      hStrum.href = "resources/strumming-trainer/#p=D-DU-UDU&m=4&t=" + bench.bpm + "&s=0&c=" + bench.pc + "." + bench.qual;
      hStrum.textContent = "Strum " + sn + " at " + bench.bpm + " BPM →";
    }
  }

  function strumChordNow(direction) {
    var frets = fretsFor(bench.pc, bench.qual);
    var midis = [];
    frets.forEach(function (fr, s) { if (fr >= 0) midis.push(STRING_MIDI[s] + fr); });
    if (direction === "U") midis = midis.slice(Math.min(2, midis.length - 1)).reverse();
    midis.forEach(function (m, idx) { playNote(m, idx * 0.022, direction === "U" ? 0.55 : 0.85, "sawtooth"); });
  }

  document.querySelectorAll(".qkey").forEach(function (btn) {
    btn.addEventListener("click", function () {
      document.querySelectorAll(".qkey").forEach(function (b) { b.classList.toggle("is-active", b === btn); });
      bench.pc = Number(btn.getAttribute("data-pc"));
      bench.qual = btn.getAttribute("data-qual");
      renderBench();
    });
  });

  document.querySelectorAll("[data-tool]").forEach(function (btn) {
    btn.addEventListener("click", function () {
      document.querySelectorAll("[data-tool]").forEach(function (b) {
        var on = b === btn;
        b.classList.toggle("is-active", on);
        b.setAttribute("aria-selected", on ? "true" : "false");
      });
      bench.tool = btn.getAttribute("data-tool");
      renderBench();
    });
  });

  var playChordBtn = document.getElementById("bench-play-chord");
  if (playChordBtn) {
    playChordBtn.addEventListener("click", function () {
      stopRiff();
      stopBenchLoop();
      strumChordNow("D");
    });
  }

  var strumPlayBtn = document.getElementById("bench-strum-play");
  if (strumPlayBtn) {
    strumPlayBtn.addEventListener("click", function () {
      stopRiff();
      if (strumTimer) {
        stopBenchLoop();
        return;
      }
      ensureAudio();
      strumPlayBtn.setAttribute("aria-pressed", "true");
      var slotIdx = 0;
      var eighthMs = Math.round((60 / bench.bpm / 2) * 1000);
      var stepFn = function () {
        var d = bench.pattern[slotIdx];
        if (d === "D" || d === "U") strumChordNow(d);
        slotIdx = (slotIdx + 1) % bench.pattern.length;
      };
      stepFn();
      strumTimer = setInterval(stepFn, eighthMs);
    });
  }

  renderBench();
})();
