/* Shared Practice Bench state bridge (site/resources/bench.js)
   Keeps the 4-tool Practice Bench switcher in sync with the active musical key, quality,
   and tempo across Guitar Chord Atlas, Piano Chord Atlas, Chord Progressions, and Strumming Trainer,
   and powers the 12-key quick-launcher on site/resources/index.html. */
(function () {
  "use strict";

  var TOKENS = ["C", "Cs", "D", "Ds", "E", "F", "Fs", "G", "Gs", "A", "As", "B"];
  var LABELS = ["C", "D♭", "D", "E♭", "E", "F", "F♯", "G", "A♭", "A", "B♭", "B"];
  var STRUM_TYPES = ["maj", "min", "7", "m7", "maj7", "sus2", "sus4"];

  function clamp(n, lo, hi) {
    return Math.min(hi, Math.max(lo, n));
  }

  function safeStrumType(qual) {
    if (STRUM_TYPES.indexOf(qual) >= 0) return qual;
    if (/^m/.test(qual || "") || qual === "dim") return "min";
    if (/7|9|11|13/.test(qual || "")) return "7";
    return "maj";
  }

  function readActiveContext() {
    var pc = 0;
    var qual = "maj";
    var bpm = 90;

    // 1. Guitar Chord Atlas
    var gRoot = document.querySelector("#rootPicker button[aria-pressed='true']");
    if (gRoot && gRoot.dataset.pc !== undefined) {
      pc = +gRoot.dataset.pc || 0;
      var gFam = document.querySelector("#famChips button[aria-pressed='true']");
      if (gFam && gFam.dataset.fam === "sevenths") qual = "7";
      return { pc: pc, qual: qual, bpm: bpm };
    }

    // 2. Piano Chord Atlas
    var pRoot = document.querySelector("#roots button[aria-pressed='true']");
    if (pRoot && pRoot.dataset.root !== undefined) {
      pc = +pRoot.dataset.root || 0;
      var pFam = document.querySelector("#fams button[aria-pressed='true']");
      if (pFam && pFam.dataset.fam === "sevenths") qual = "7";
      return { pc: pc, qual: qual, bpm: bpm };
    }

    // 3. Chord Progressions
    if (typeof Theory !== "undefined" && document.getElementById("keys")) {
      var s = Theory.decodeShare(location.hash);
      var kIdx = -1;
      document.querySelectorAll("#keys button").forEach(function (b, i) {
        if (b.getAttribute("aria-pressed") === "true") kIdx = i;
      });
      pc = kIdx >= 0 ? kIdx : s.keyPc;
      var minBtn = Array.prototype.filter.call(document.querySelectorAll("#modes button"), function (b) {
        return b.getAttribute("aria-pressed") === "true" && /Minor|Dorian/i.test(b.textContent);
      })[0];
      qual = minBtn || s.modeId === "min" || s.modeId === "dor" ? "min" : "maj";
      var tMatch = /(\d+)/.exec((document.getElementById("tempoOut") || {}).textContent || "");
      bpm = tMatch ? +tMatch[1] : s.tempo || 90;
      return { pc: pc, qual: qual, bpm: bpm };
    }

    // 4. Strumming Trainer
    if (typeof StrumPlan !== "undefined" && document.getElementById("st-grid")) {
      var st = StrumPlan.decodeShare(location.hash);
      var rSel = document.getElementById("st-root");
      var tSel = document.getElementById("st-type");
      var tInp = document.getElementById("st-tempo-n");
      pc = st.chord ? st.chord.root : (rSel ? +rSel.value || 0 : 0);
      qual = st.chord ? st.chord.type : (tSel && tSel.value ? tSel.value : "maj");
      bpm = tInp && +tInp.value ? +tInp.value : st.tempo || 88;
      return { pc: pc, qual: qual, bpm: bpm };
    }

    return { pc: 0, qual: "maj", bpm: 90 };
  }

  function urlsFor(ctx, prefix) {
    var pc = ctx.pc >= 0 && ctx.pc < 12 ? ctx.pc : 0;
    var qual = ctx.qual || "maj";
    var mode = qual === "min" ? "min" : "maj";
    var prog = mode === "min" ? "i,VI,III,VII" : "I,V,vi,IV";
    var strumBpm = clamp(ctx.bpm || 90, 40, 160);
    var progBpm = clamp(ctx.bpm || 90, 40, 200);
    var stQual = safeStrumType(qual);
    return {
      guitar: prefix + "guitar-chords/#c=" + pc + "." + stQual,
      piano: prefix + "piano-chords/#c=" + pc + "." + stQual,
      progressions: prefix + "chord-progressions/#k=" + TOKENS[pc] + "&m=" + mode + "&t=" + progBpm + "&b=1&p=" + prog,
      strumming: prefix + "strumming-trainer/#p=D-DU-UDU&m=4&t=" + strumBpm + "&s=0&c=" + pc + "." + stQual
    };
  }

  /* A. Sync the persistent 4-tool switcher inside any tool page */
  var switcherLinks = document.querySelectorAll(".bench-switcher a[data-bench-tool]");
  function syncSwitcher() {
    if (!switcherLinks.length) return;
    var ctx = readActiveContext();
    var map = urlsFor(ctx, "../");
    switcherLinks.forEach(function (a) {
      if (a.getAttribute("aria-current") === "page") return;
      var tool = a.getAttribute("data-bench-tool");
      if (map[tool]) a.setAttribute("href", map[tool]);
    });

    // Also update Strumming Trainer live handoff links when present
    var stG = document.getElementById("st-to-guitar");
    var stP = document.getElementById("st-to-prog");
    if (stG) {
      stG.href = map.guitar;
      stG.textContent = LABELS[ctx.pc] + (ctx.qual === "min" ? "m" : ctx.qual === "7" ? "7" : "") + " in Guitar Atlas →";
    }
    if (stP) {
      stP.href = map.progressions;
      stP.textContent = "Progression in " + LABELS[ctx.pc] + (ctx.qual === "min" ? "m" : "") + " →";
    }
  }

  if (switcherLinks.length) {
    document.addEventListener("click", function () { setTimeout(syncSwitcher, 0); });
    document.addEventListener("change", function () { setTimeout(syncSwitcher, 0); });
    window.addEventListener("hashchange", function () { setTimeout(syncSwitcher, 0); });
    window.addEventListener("DOMContentLoaded", function () { setTimeout(syncSwitcher, 20); });
    setTimeout(syncSwitcher, 30);
  }

  /* B. Resources landing hub 12-key quick-launcher (site/resources/index.html) */
  var hubKeysEl = document.getElementById("hub-keys");
  var hubQualsEl = document.getElementById("hub-quals");
  if (hubKeysEl) {
    var hubState = { pc: 0, qual: "maj", bpm: 92 };
    var renderHub = function () {
      var map = urlsFor(hubState, "");
      var keyLabel = LABELS[hubState.pc] + (hubState.qual === "min" ? " minor" : " major");
      hubKeysEl.querySelectorAll("button").forEach(function (b) {
        b.setAttribute("aria-pressed", String(+b.dataset.pc === hubState.pc));
      });
      if (hubQualsEl) {
        hubQualsEl.querySelectorAll("button").forEach(function (b) {
          b.setAttribute("aria-pressed", String(b.dataset.qual === hubState.qual));
        });
      }
      var statusEl = document.getElementById("hub-key-status");
      if (statusEl) statusEl.textContent = "Opening tools in " + keyLabel;
      document.querySelectorAll("[data-hub-tool]").forEach(function (a) {
        var t = a.getAttribute("data-hub-tool");
        if (map[t]) a.setAttribute("href", map[t]);
      });
    };

    LABELS.forEach(function (lbl, idx) {
      var b = document.createElement("button");
      b.type = "button";
      b.dataset.pc = String(idx);
      b.textContent = lbl;
      b.setAttribute("aria-pressed", idx === 0 ? "true" : "false");
      b.addEventListener("click", function () {
        hubState.pc = idx;
        renderHub();
      });
      hubKeysEl.appendChild(b);
    });

    if (hubQualsEl) {
      hubQualsEl.querySelectorAll("button").forEach(function (b) {
        b.addEventListener("click", function () {
          hubState.qual = b.dataset.qual;
          renderHub();
        });
      });
    }
    renderHub();
  }
})();
