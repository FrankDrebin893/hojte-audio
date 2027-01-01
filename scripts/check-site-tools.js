#!/usr/bin/env node
// Opens the page's tools in a real browser, from file:// (how a saved copy and a share link are used), and fails when
// the page breaks: a console error, a page error, a failed request for a file of the page, a step that does not do what
// it says, or a var(--name) no stylesheet declares (issue 558). Pure logic is in check-progressions.js; this is the page.
//
//   node scripts/check-site-tools.js [--probe]
//
// --probe only finds playwright and starts the browser: exit 0 when the check can run, 3 when it cannot.
//
// Needs `playwright-core` (or `playwright`) from NODE_PATH or the global modules, and a Chromium: Playwright's own, else
// the machine's Google Chrome (channel 'chrome'). It cannot find either: exit code 3 and one line saying what is missing,
// so scripts/check.sh can tell "cannot run" from "found a bug" (exit 1).
//
// SITE_DIR (default site/resources) is the resources folder to open; the tests of the check point it at a copy in which
// one thing is broken. Its parent must hold hojt.css and the fonts, as site/ does.
//
// A later part of the tool adds its steps to a section here; a new page adds a `section(name, fn)`.
'use strict';

const fs = require('fs');
const path = require('path');
const { execSync } = require('child_process');
const { pathToFileURL } = require('url');

const siteDir = path.resolve(process.env.SITE_DIR || path.join(__dirname, '..', 'site', 'resources'));

function cannot(why) {
  console.error('check-site-tools: cannot run: ' + why);
  process.exit(3);
}

// ---------- finding playwright and a browser ----------
function loadPlaywright() {
  const roots = [];
  if (process.env.NODE_PATH) roots.push(...process.env.NODE_PATH.split(path.delimiter).filter(Boolean));
  try { roots.push(execSync('npm root -g', { stdio: ['ignore', 'pipe', 'ignore'] }).toString().trim()); } catch (e) { /* no npm */ }
  for (const name of ['playwright-core', 'playwright']) {
    try { return require(name); } catch (e) { /* not on the default path */ }
    for (const r of roots) {
      try { return require(path.join(r, name)); } catch (e) { /* next */ }
    }
  }
  return null;
}

async function launch(pw) {
  const args = ['--autoplay-policy=no-user-gesture-required'];
  const tries = [{ args }, { args, channel: 'chrome' }];
  let last = null;
  for (const t of tries) {
    try { return await pw.chromium.launch(t); } catch (e) { last = e; }
  }
  cannot('no Chromium or Google Chrome could be started (' + String(last && last.message).split('\n')[0] + ')');
}

// ---------- reading the page's own files ----------
function pageFiles(htmlPath) {
  const html = fs.readFileSync(htmlPath, 'utf8');
  const dir = path.dirname(htmlPath);
  const local = (u) => u && !/^([a-z]+:)?\/\//i.test(u) && !u.startsWith('data:');
  const css = [], js = [];
  for (const m of html.matchAll(/<link\b[^>]*>/gi)) {
    if (!/rel=["']stylesheet["']/i.test(m[0])) continue;
    const h = /href=["']([^"']+)["']/i.exec(m[0]);
    if (h && local(h[1])) css.push(path.resolve(dir, h[1]));
  }
  for (const m of html.matchAll(/<script\b[^>]*\bsrc=["']([^"']+)["']/gi)) if (local(m[1])) js.push(path.resolve(dir, m[1]));
  return { html, css, js };
}

// Every var(--name) with no fallback must name a property something declares: in a stylesheet the page links, in an
// inline style, or in a setProperty of its scripts. Reads the files: document.styleSheets is blocked on file://.
function undefinedVars(htmlPath) {
  const { html, css, js } = pageFiles(htmlPath);
  const sources = [html];
  for (const f of css.concat(js)) {
    if (!fs.existsSync(f)) throw new Error(path.relative(siteDir, f) + ' is linked by the page and is not there');
    sources.push(fs.readFileSync(f, 'utf8'));
  }
  const declared = new Set();
  for (const s of sources) {
    for (const m of s.matchAll(/(--[A-Za-z0-9_-]+)\s*:/g)) declared.add(m[1]);
    for (const m of s.matchAll(/['"](--[A-Za-z0-9_-]+)['"]/g)) declared.add(m[1]);
  }
  const bad = new Set();
  for (const s of sources) {
    for (const m of s.matchAll(/var\(\s*(--[A-Za-z0-9_-]+)\s*([,)])/g)) if (m[2] === ')' && !declared.has(m[1])) bad.add(m[1]);
  }
  return [...bad].sort();
}

// ---------- the little framework ----------
const results = [];
let browser = null;
let current = null; // what the step in progress has collected

async function newPage(url, options) {
  const page = await browser.newPage({ acceptDownloads: true, viewport: { width: 1280, height: 900 }, ...options });
  page.on('console', (m) => { if (m.type() === 'error') current.problems.push('console.error: ' + m.text()); });
  page.on('pageerror', (e) => current.problems.push('pageerror: ' + e.message));
  page.on('requestfailed', (r) => {
    if (r.url().startsWith('file:')) current.problems.push('failed request: ' + r.url() + ' (' + (r.failure() || {}).errorText + ')');
  });
  current.pages.push(page);
  if (url) await page.goto(url);
  return page;
}

function check(cond, msg) { if (!cond) throw new Error(msg); }
function eq(got, want, what) {
  if (JSON.stringify(got) !== JSON.stringify(want)) throw new Error(what + ': expected ' + JSON.stringify(want) + ', got ' + JSON.stringify(got));
}

async function step(pageName, name, fn) {
  current = { pages: [], problems: [] };
  let err = null;
  try { await fn(); } catch (e) { err = e; }
  for (const p of current.pages) await p.close().catch(() => {});
  if (!err && current.problems.length) err = new Error(current.problems.join('; '));
  results.push({ pageName, name, err });
  console.log((err ? 'FAIL ' : 'ok   ') + pageName + ': ' + name + (err ? ': ' + err.message.split('\n')[0] : ''));
}

// ---------- the Chord Progressions page ----------
const progDir = path.join(siteDir, 'chord-progressions');
const progUrl = pathToFileURL(path.join(progDir, 'index.html')).href;
const TXT = (page, sel) => page.locator(sel).evaluateAll((els) => els.map((e) => e.textContent));
const names = (page) => TXT(page, '#row .step .nm');
const count = async (page) => (await page.locator('#row .step:not(.empty)').count());

async function chordsProgressions() {
  const P = 'chord progressions';
  const fresh = (hash) => newPage(progUrl + (hash || ''));

  await step(P, 'load: key, mode and mood tabs, seven chord keys, an empty row', async () => {
    const page = await fresh();
    eq(await page.locator('#keys button').count(), 12, 'key tabs');
    check((await page.locator('#modes button').count()) >= 2, 'mode tabs are missing');
    check((await page.locator('#moods button').count()) >= 2, 'mood tabs are missing');
    eq(await page.locator('#palette .pk').count(), 7, 'chord keys');
    eq(await count(page), 0, 'chords in the row at load');
    check(/Your progression is empty/.test(await page.locator('#row .empty').textContent()), 'the empty row says nothing');
    eq(await page.locator('#count').textContent(), '0 of 16 bars', 'the bar count');
  });

  await step(P, 'mood: each mood fills the row with chords of the key, within 16 bars', async () => {
    const page = await fresh('#k=C&m=maj');
    const moods = await TXT(page, '#moods button');
    for (let i = 0; i < moods.length; i++) {
      await page.locator('#moods button').nth(i).click();
      check((await page.locator('#moods button').nth(i).getAttribute('aria-pressed')) === 'true', 'mood ' + moods[i] + ' is not pressed');
      const n = await count(page), pal = await TXT(page, '#palette .pk .n');
      check(n >= 1 && n <= 16, 'mood ' + moods[i] + ' puts ' + n + ' chords on the row');
      for (const c of await names(page)) check(pal.includes(c), 'mood ' + moods[i] + ' put ' + c + ', which is not a chord of the key');
    }
    eq(await page.locator('#palette .pk .n').first().textContent(), 'C', 'first chord of C major');
  });

  await step(P, 'moods: the pressed mood says how it sounds, none pressed says what a mood does', async () => {
    const page = await fresh('#k=C&m=maj');
    const none = 'Pick a mood to load four chords. A mood changes the chords, not the tempo or the strumming.';
    const lines = [
      'Bright: cheerful and open.',
      'Sad: wistful, it starts on a minor chord.',
      'Tense: uneasy, as if something is about to happen.',
      'Dreamy: soft and floating, in no hurry.',
      'Driving: keeps moving and comes round again, good for steady strumming.'
    ];
    const note = page.locator('#moodNote'), moods = page.locator('#moods button');
    eq(await note.textContent(), none, 'the line with no mood pressed');
    check(await note.isVisible(), 'the mood line is not shown');
    eq(await moods.count(), lines.length, 'moods');
    for (let i = 0; i < lines.length; i++) {
      await moods.nth(i).click();
      eq(await note.textContent(), lines[i], 'the line of mood ' + (i + 1));
      await moods.nth(i).click();
      eq(await note.textContent(), none, 'the line after mood ' + (i + 1) + ' is pressed again');
    }
  });

  const START_NONE = 'Loads a progression in your key, in Major, one bar a chord. The page plays the chords; the tune is yours to sing.';
  const lit = (page, group) => TXT(page, group + ' button[aria-pressed="true"]');
  const start = (page, name) => page.locator('#starts').getByRole('button', { name, exact: true });

  await step(P, 'starts: each puts its chords on the row and says what it is', async () => {
    const page = await fresh('#k=C&m=maj');
    const want = [
      ['Pop four chords', 4, '90 BPM', 'The four chords of many pop songs.'],
      ['Oldies four chords', 4, '90 BPM', 'The same four in another order, heard in many songs of the 1950s.'],
      ['Twelve-bar blues', 12, '100 BPM', 'Twelve bars, then round again. Played here with plain chords, not sevenths.'],
      ['Mary Had a Little Lamb', 8, '100 BPM', 'Start singing with the first strum.'],
      ["He's Got the Whole World", 8, '100 BPM', 'One chord for each line, except the last, which changes half way.'],
      ['When the Saints', 16, '120 BPM', 'Sing "Oh when the" first: the first strum of the song lands on "saints".']
    ];
    eq(await TXT(page, '#starts button'), want.map((w) => w[0]), 'the starting points');
    eq(await page.locator('#startNote').textContent(), START_NONE, 'the line with none pressed');
    check(await page.locator('#startNote').isVisible(), 'the line is not shown');
    eq(await page.locator('#row .empty').textContent(), 'Your progression is empty. Click a highlighted chord below, pick a mood, or start from a loop or a song above.', 'the empty row');
    for (const [name, bars, tempo, note] of want) {
      await start(page, name).click();
      eq(await count(page), bars, 'chords of ' + name);
      eq(await page.locator('#tempoOut').textContent(), tempo, 'the tempo of ' + name);
      eq(await lit(page, '#starts'), [name], 'the lit button');
      eq(await page.locator('#startNote').textContent(), note, 'the line of ' + name);
    }
    await start(page, 'Mary Had a Little Lamb').click();
    eq(await names(page), ['C', 'C', 'G', 'C', 'C', 'C', 'G', 'C'], 'Mary in C');
  });

  await step(P, 'starts: When the Saints from G minor, with a mood and a saved tempo', async () => {
    const page = await fresh('#k=C&m=maj');
    await page.locator('#keys button').nth(7).click();
    await page.locator('#modes button').nth(1).click();
    await page.locator('#per button').nth(1).click();
    await page.locator('#tempo').focus();
    await page.keyboard.press('ArrowRight');
    await page.locator('#moods button').first().click();
    eq(await lit(page, '#moods'), ['Bright'], 'the mood before');
    const saved = () => page.evaluate(() => ['cp-key', 'cp-mode', 'cp-tempo'].map((k) => localStorage.getItem(k)));
    eq(await saved(), ['7', 'min', '91'], 'what is saved before');
    const saints = start(page, 'When the Saints');
    await saints.click();
    eq([await lit(page, '#keys'), await lit(page, '#modes'), await lit(page, '#moods')], [['G'], ['Major'], []], 'key, mode and mood');
    eq(await page.locator('#count').textContent(), '16 of 16 bars', 'the bar count');
    eq(await page.locator('#perOut').textContent(), '1 bar per chord', 'bars per chord');
    eq(await page.locator('#tempoOut').textContent(), '120 BPM', 'the tempo');
    eq(await names(page), 'G G G G G G D D G G C C G D G G'.split(' '), 'the chords');
    eq(await lit(page, '#starts'), ['When the Saints'], 'the lit button');
    eq(await saved(), ['7', 'min', '91'], 'what is saved after');
    const b = await fresh(await page.evaluate(() => location.hash));
    eq(await lit(b, '#starts'), ['When the Saints'], 'the lit button on the page opened from the link');
    await page.locator('#row .step').last().locator('[data-act="del"]').click();
    eq(await lit(page, '#starts'), [], 'lit buttons after a chord is removed');
    eq(await page.locator('#startNote').textContent(), START_NONE, 'the line after a chord is removed');
    await saints.click();
    await page.locator('#modes button').nth(1).click();
    eq(await lit(page, '#starts'), [], 'lit buttons after the mode is changed');
    await start(page, 'Pop four chords').click();
    await page.locator('#keys button').nth(2).click();
    eq(await lit(page, '#starts'), ['Pop four chords'], 'the lit button after the key is changed');
    await page.locator('#per button').nth(1).click();
    eq(await lit(page, '#starts'), [], 'lit buttons at 2 bars per chord');
  });

  await step(P, 'starts: Space after a click plays and stops, and presses nothing', async () => {
    const page = await fresh('#k=C&m=maj');
    const mary = start(page, 'Mary Had a Little Lamb');
    await mary.click();
    const play = page.locator('#play'), row = await names(page);
    for (const want of ['true', 'false']) {
      await page.keyboard.press('Space');
      eq(await play.getAttribute('aria-pressed'), want, 'the footswitch after Space');
      eq(await names(page), row, 'the row after Space');
      eq(await lit(page, '#starts'), ['Mary Had a Little Lamb'], 'the lit button after Space');
    }
    // One reached with Tab keeps Space
    await page.keyboard.press('Shift+Tab');
    await page.keyboard.press('Space');
    eq(await lit(page, '#starts'), ['Twelve-bar blues'], 'the lit button after Space on one reached with Tab');
    eq(await play.getAttribute('aria-pressed'), 'false', 'the footswitch after Space on one reached with Tab');
  });

  await step(P, 'starts: the page does not scroll sideways with 16 bars loaded', async () => {
    const page = await fresh('#k=C&m=maj');
    await start(page, 'When the Saints').click();
    for (const width of [1440, 860, 390, 360]) {
      await page.setViewportSize({ width, height: 844 });
      check(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth), 'the page scrolls sideways at ' + width);
    }
  });

  await step(P, 'roles: home, away and tension come first, the music term with them', async () => {
    const page = await fresh('#k=C&m=maj&t=90&b=1&p=I,IV,V,vi');
    const plain = ['home', 'away', 'tension', 'home'], term = ['tonic', 'subdominant', 'dominant', 'tonic'];
    eq(await TXT(page, '#row .step .fn'), plain, 'the words on the cards');
    eq(await TXT(page, '#row .step .term'), term, 'the terms on the cards');
    eq(await TXT(page, '#palette .pk .f'), ['home', 'away', 'home', 'away', 'tension', 'home', 'tension'], 'the words on the chord keys');
    eq(await TXT(page, '#palette .pk .term'), ['tonic', 'subdominant', 'tonic', 'subdominant', 'dominant', 'tonic', 'dominant'], 'the terms on the chord keys');
    for (const sel of ['#row .step', '#palette .pk']) {
      const under = await page.locator(sel).evaluateAll((els) => els.every((e) =>
        e.querySelector('.term').getBoundingClientRect().top >= e.querySelector('.fn, .f').getBoundingClientRect().bottom - 1));
      check(under, sel + ': a term is not below its plain word');
    }
    check(/^Add F, IV, away, subdominant/.test(await page.locator('#palette .pk').nth(3).getAttribute('aria-label')), 'the label of the F key');
    await page.locator('#palette .pk').nth(3).hover();
    eq(await page.locator('#preview .nt').first().textContent(), 'IV · away (subdominant)', 'the preview of F');
    for (const c of await TXT(page, '#next small')) check(/^\S+ (home|away|tension)$/.test(c), 'a chip says ' + c);
    const key = page.locator('#roleKey');
    check(/^Home \(tonic\).*Away \(subdominant\).*Tension \(dominant\)/.test((await key.textContent()).trim()), 'the role key says ' + await key.textContent());
    const under = await page.evaluate(() => document.getElementById('roleKey').getBoundingClientRect().top >= document.getElementById('palette').getBoundingClientRect().bottom);
    check(under, 'the role key is not under the chord keys');
  });

  await step(P, 'preview: the notes and links stay where they are when the chord changes', async () => {
    const page = await fresh('#k=Fs&m=maj&t=90&b=1&p=I,IV,V,vi');
    for (const width of [1440, 1001, 870, 390]) {
      await page.setViewportSize({ width, height: 844 });
      const tops = new Set();
      for (let i = 0; i < 7; i++) {
        await page.locator('#palette .pk').nth(i).focus();
        tops.add(await page.evaluate(() => {
          const top = document.getElementById('preview').getBoundingClientRect().top;
          return [...document.querySelectorAll('#preview .nt, #preview a')].map((e) => Math.round(e.getBoundingClientRect().top - top)).join();
        }));
      }
      eq(tops.size, 1, 'different places of the notes and links at ' + width + ' (' + [...tops].join(' | ') + ')');
    }
  });

  await step(P, 'roles: no word is wider than its card or key, the page does not scroll sideways', async () => {
    const page = await fresh('#k=Fs&m=maj&t=90&b=1&p=I,ii,V,viio');
    eq(await count(page), 4, 'chords in the row');
    for (const width of [1440, 1001, 1000, 861, 860, 641, 640, 390, 360]) {
      await page.setViewportSize({ width, height: 844 });
      // the words' own width (a Range), not the width of the box they may spill out of
      const wide = await page.evaluate(() => {
        const out = [];
        document.querySelectorAll('#row .step .fn, #row .step .term, #palette .pk .f, #palette .pk .term').forEach((e) => {
          const r = document.createRange();
          r.selectNodeContents(e);
          const w = r.getBoundingClientRect(), b = e.closest('.step, .pk').getBoundingClientRect();
          if (w.left < b.left + 2 || w.right > b.right - 2) out.push(e.textContent + ' in ' + e.closest('.step, .pk').className);
        });
        return out;
      });
      eq(wide, [], 'words wider than their box at ' + width);
      if (width <= 390) check(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth), 'the page scrolls sideways at ' + width);
    }
  });

  await step(P, 'add: from the palette and from the list; full at 16 bars refuses', async () => {
    const page = await fresh('#k=C&m=maj');
    await page.locator('#palette .pk').nth(0).click();
    eq(await names(page), ['C'], 'row after the first chord');
    await page.locator('#next button').first().click();
    eq(await count(page), 2, 'chords after one from the list');
    while ((await count(page)) < 16) await page.locator('#palette .pk').nth(3).click();
    eq(await page.locator('#count').textContent(), '16 of 16 bars', 'the bar count');
    check(await page.locator('#full').isVisible(), '#full is not shown at 16 bars');
    // Playwright treats aria-disabled as disabled and would wait for ever, so the click is forced
    await page.locator('#palette .pk').nth(4).click({ force: true });
    eq(await count(page), 16,'chords after a click on a full row');
    eq(await page.locator('#palette .pk').first().getAttribute('aria-disabled'), 'true', 'palette key on a full row');
    const off = await page.locator('#next button').evaluateAll((bs) => bs.every((b) => b.disabled));
    check(off, 'the list still offers chords on a full row');
  });

  await step(P, 'repeat and bars per chord: the LCD follows, a full row turns the long tabs off', async () => {
    const page = await fresh('#k=C&m=maj');
    for (const i of [0, 3, 4]) await page.locator('#palette .pk').nth(i).click();
    await page.locator('#row .step').first().locator('[data-act="dup"]').click();
    eq(await names(page), ['C', 'C', 'F', 'G'], 'row after Repeat');
    await page.locator('#per button').nth(1).click();
    eq(await page.locator('#perOut').textContent(), '2 bars per chord', 'the LCD at 2');
    eq(await page.locator('#count').textContent(), '8 of 16 bars', 'the bar count at 2 per chord');
    check(/Bars 1 to 2/.test(await page.locator('#row .step .no').first().textContent()), 'the first bar label at 2 per chord');
    await page.locator('#per button').nth(0).click();
    eq(await page.locator('#perOut').textContent(), '1 bar per chord', 'the LCD at 1');
    for (let i = 0; i < 6; i++) await page.locator('#palette .pk').nth(0).click();
    eq(await count(page), 10, 'chords before the long tabs are checked');
    check(await page.locator('#per button').nth(1).isDisabled(), '2 bars per chord is allowed with 10 chords');
    check(await page.locator('#per button').nth(3).isDisabled(), '4 bars per chord is allowed with 10 chords');
  });

  await step(P, 'key and mode: the chord names follow', async () => {
    const page = await fresh('#k=C&m=maj');
    for (const i of [0, 3, 4]) await page.locator('#palette .pk').nth(i).click();
    eq(await names(page), ['C', 'F', 'G'], 'C major');
    await page.locator('#keys button').nth(2).click();
    eq(await names(page), ['D', 'G', 'A'], 'D major');
    const modes = await TXT(page, '#modes button');
    const minor = modes.indexOf('Minor');
    check(minor >= 0, 'no Minor mode tab');
    await page.locator('#modes button').nth(minor).click();
    const n = await names(page);
    check(n.length === 3 && n[0] === 'Dm' && n[1] === 'Gm' && n[2] === 'Am', 'D minor chords are ' + n.join(' '));
    eq(await page.locator('#keys button').nth(2).getAttribute('aria-pressed'), 'true', 'the pressed key');
  });

  await step(P, 'beginner shapes: Sad in C draws F as x x 3 2 1 1, the key line follows the row', async () => {
    const page = await fresh('#k=C&m=maj&t=90&b=1&p=vi,IV,I,V');
    eq(await names(page), ['Am', 'F', 'C', 'G'], 'Sad in C major');
    eq(await page.locator('#row .step').nth(1).locator('svg').getAttribute('aria-label'), '4th-string root: muted muted 3 2 1 1', 'the F diagram');
    check(await page.locator('#easyKeys').isVisible(), '#easyKeys is not shown with a row');
    eq(await page.locator('#easyKeys').textContent(), 'Easiest keys for this progression: C, D, F, G, A', 'the key line');
    check(/A mood keeps your key/.test(await page.locator('#moods + .hint').textContent()), 'the mood hint does not say a mood keeps the key');
    const empty = await fresh('#k=C&m=maj');
    check(await empty.locator('#easyKeys').isHidden(), '#easyKeys is shown on an empty row');
    eq(await empty.locator('#preview svg').getAttribute('aria-label'), 'Open: muted 3 2 0 1 0', 'the preview of C on an empty row');
  });

  await step(P, 'share link: the row, key, mode, tempo and bars round trip', async () => {
    const a = await fresh('#k=C&m=maj');
    await a.locator('#keys button').nth(7).click();
    await a.locator('#modes button').nth(1).click();
    for (const i of [0, 3, 4, 0]) await a.locator('#palette .pk').nth(i).click();
    await a.locator('#per button').nth(1).click();
    await a.locator('#tempo').focus();
    for (let i = 0; i < 7; i++) await a.keyboard.press('ArrowRight');
    const hash = await a.evaluate(() => location.hash);
    check(/^#k=.+&m=.+&t=\d+&b=2&p=.+/.test(hash), 'the address is ' + hash);
    await a.locator('#copy').click();
    await a.waitForFunction(() => document.getElementById('copyNote').textContent.length > 0);
    const state = async (page) => ({
      names: await names(page),
      key: await TXT(page, '#keys button[aria-pressed="true"]'),
      mode: await TXT(page, '#modes button[aria-pressed="true"]'),
      tempo: await page.locator('#tempoOut').textContent(),
      per: await page.locator('#perOut').textContent(),
      count: await page.locator('#count').textContent()
    });
    const want = await state(a);
    check(want.names.length === 4 && want.per === '2 bars per chord', 'the row to share is not what the steps built');
    const b = await fresh(hash);
    eq(await state(b), want, 'the page opened from the link');
    eq(await b.evaluate(() => location.hash), hash, 'the address after opening the link');
  });

  await step(P, 'corrupt link: an empty row and the defaults, no error', async () => {
    for (const bad of ['#k=zzz&r=!!', '#k=C&m=maj&t=120&b=2&p=I,IV,V', '#k=G&m=maj&t=1', '#k=%E0%A4%A&p=%', '#p=I,IV,V,I,IV,V,I,IV,V,I,IV,V,I,IV,V,I,IV,V,I,IV']) {
      const page = await fresh(bad);
      const n = await names(page), pressed = await TXT(page, '#keys button[aria-pressed="true"]');
      check(pressed.length === 1, bad + ': ' + pressed.length + ' keys are pressed');
      check(n.length <= 16, bad + ': ' + n.length + ' chords on the row');
    }
    for (const bad of ['#k=zzz&r=!!', '#k=C&m=maj&t=120&b=2&p=I,IV,V,XX', '#k=%E0%A4%A&p=%']) {
      const page = await fresh(bad);
      eq(await names(page), [], bad + ': the row');
      eq(await TXT(page, '#keys button[aria-pressed="true"]'), ['C'], bad + ': the key');
      eq(await TXT(page, '#modes button[aria-pressed="true"]'), ['Major'], bad + ': the mode');
    }
  });

  await step(P, 'play and stop: the pedal and the footswitch light follow', async () => {
    const page = await fresh('#k=C&m=maj&t=120&b=1&p=I,IV,V,I');
    const play = page.locator('#play');
    eq(await play.getAttribute('aria-pressed'), 'false', 'the pedal before Play');
    await play.click();
    eq(await play.getAttribute('aria-pressed'), 'true', 'the pedal after Play');
    await page.waitForFunction(() => /^Bar \d+ of 4, beat \d/.test(document.getElementById('where').textContent));
    await page.waitForSelector('#row .step.now');
    check(!/No sound\?/.test(await page.locator('#playNote').textContent()), 'the page says "No sound?"');
    await play.click();
    eq(await play.getAttribute('aria-pressed'), 'false', 'the pedal after Stop');
    await page.waitForFunction(() => document.getElementById('where').textContent.trim() === '');
    eq(await page.locator('#row .step.now').count(), 0, 'chords still marked after Stop');
  });

  // Real key presses throughout: what a focused button does with Space is the browser's own doing
  const ROW = '#k=C&m=maj&t=120&b=1&p=I,IV,V,I';
  const playing = async (page) => (await page.locator('#play').getAttribute('aria-pressed')) === 'true';
  const scrolled = (page) => page.evaluate(() => scrollY);

  await step(P, 'Space: plays and stops from the page itself, without scrolling it', async () => {
    const page = await fresh(ROW);
    await page.keyboard.press('Space');
    check(await playing(page), 'Space does not play');
    await page.waitForFunction(() => /^Bar \d+ of 4, beat \d/.test(document.getElementById('where').textContent));
    await page.keyboard.press('Space');
    check(!(await playing(page)), 'a second Space does not stop');
    // A scroll is animated, so it would show within this
    await page.waitForTimeout(300);
    eq(await scrolled(page), 0, 'the scroll position after Space');
    for (const mod of ['Shift', 'Control', 'Alt', 'Meta']) {
      await page.keyboard.press(mod + '+Space');
      check(!(await playing(page)), mod + '+Space plays');
    }
  });

  await step(P, 'Space: plays after a click on a mood, a chord, the tempo or a link, and presses none of them', async () => {
    const page = await fresh('#k=C&m=maj');
    const mood = page.locator('#moods button').first();
    await mood.click();
    const moodRow = await names(page);
    eq(moodRow.length, 4, 'chords of the mood');
    const toggles = async (what, row) => {
      for (const want of [true, false]) {
        await page.keyboard.press('Space');
        eq(await playing(page), want, 'playing, Space after ' + what);
        eq(await names(page), row, 'the row, Space after ' + what);
        eq(await mood.getAttribute('aria-pressed'), 'true', 'the mood, Space after ' + what);
      }
    };
    await toggles('a click on a mood', moodRow);
    await page.locator('#tempo').click();
    eq(await page.evaluate(() => document.activeElement.id), 'tempo', 'the focus after a click on the tempo');
    await toggles('a click on the tempo', moodRow);
    // The slider and a link have no use for Space, so they give it up when they were reached with Tab too
    await page.keyboard.press('Shift+Tab');
    await page.keyboard.press('Tab');
    eq(await page.evaluate(() => document.activeElement.id), 'tempo', 'the focus after Tab back to the tempo');
    await toggles('Tab to the tempo', moodRow);
    await page.locator('#palette .pk').nth(3).click();
    const longer = await names(page);
    eq(longer, moodRow.concat('F'), 'the row after the click on F');
    await toggles('a click on a chord', longer);
    await page.locator('#row .step a').first().focus();
    await toggles('a link is focused', longer);
  });

  await step(P, 'Space: after a click on the footswitch it stops once, held down it toggles once', async () => {
    const page = await fresh(ROW);
    // Chromium does not press a button whose keydown was taken, Firefox needs the keyup taken too: so that is read here
    await page.evaluate(() => addEventListener('keyup', (e) => { window.__upTaken = e.defaultPrevented; }));
    await page.locator('#play').click();
    check(await playing(page), 'the click does not play');
    await page.keyboard.press('Space');
    eq(await page.evaluate(() => window.__upTaken), true, 'the keyup of a Space the page took is taken');
    check(!(await playing(page)), 'Space after a click on the footswitch does not stop');
    // A second down with no up between is a repeat, as a held key sends
    for (let i = 0; i < 4; i++) {
      await page.keyboard.down('Space');
      check(await playing(page), 'Space held down toggles again (press ' + (i + 1) + ')');
    }
    await page.keyboard.up('Space');
    check(await playing(page), 'letting go of Space stops');
  });

  await step(P, 'Space: a button reached with Tab keeps it', async () => {
    const page = await fresh(ROW);
    // A click first, so that the Tab is what gives the button its Space back
    await page.locator('#modes button').first().click();
    await page.keyboard.press('Tab');
    const second = page.locator('#modes button').nth(1);
    check(await second.evaluate((b) => b === document.activeElement), 'Tab does not reach the second mode');
    await page.keyboard.press('Space');
    eq(await second.getAttribute('aria-pressed'), 'true', 'the mode after Space');
    check(!(await playing(page)), 'Space on a button reached with Tab plays');
  });

  await step(P, 'Space: on an empty row it scrolls the page and plays nothing', async () => {
    const page = await fresh('#k=C&m=maj');
    await page.keyboard.press('Space');
    await page.waitForFunction(() => scrollY > 100);
    check(!(await playing(page)), 'Space plays an empty row');
  });

  await step(P, 'Space: the line by the footswitch is there with a mouse, not on a touch screen', async () => {
    const desk = await fresh(ROW);
    check(await desk.locator('#spaceHint').isVisible(), 'the line is not shown on a computer');
    eq(await desk.locator('#spaceHint').textContent(), 'Space: play / stop', 'the line');
    const touch = await newPage(progUrl + ROW, { viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
    check(await touch.locator('#spaceHint').isHidden(), 'the line is shown on a touch screen');
  });

  await step(P, 'play along: says what anybody can do first, then what Guitar Amp is and the looper steps', async () => {
    const page = await fresh('#k=C&m=maj');
    const sec = page.locator('section.amp');
    eq(await sec.locator('h2').textContent(), 'Play along', 'the heading');
    const above = sec.locator('p:has(~ ol.steps)');
    eq(await above.count(), 2, 'paragraphs above the list');
    check(/^No plugin needed: press Play above and strum along/.test(await above.nth(0).textContent()), 'the first line is not the one for somebody without the plugin');
    check(/^Guitar Amp is our free guitar amp plugin\./.test(await above.nth(1).textContent()), 'the second paragraph does not say what Guitar Amp is');
    eq(await above.locator('a').evaluateAll((l) => l.map((a) => a.getAttribute('href'))), ['../../dsp/#guitar-amp'], 'the link above the list');
    const steps = sec.locator('ol.steps > li');
    eq(await steps.count(), 3, 'looper steps');
    for (let i = 0; i < 3; i++) check(await steps.nth(i).isVisible(), 'step ' + (i + 1) + ' is hidden');
  });

  await step(P, 'phone dock: Play and Stop are in reach of the row, and agree with the deck', async () => {
    const page = await fresh('#k=G&m=maj&t=90&b=1&p=vi,IV,I,V');
    await page.setViewportSize({ width: 390, height: 844 });
    await page.evaluate(() => document.getElementById('row-h').scrollIntoView());
    await page.waitForFunction(() => !document.getElementById('dock').hidden && Math.abs(document.getElementById('row-h').getBoundingClientRect().top) < 2);
    const dock = page.locator('#dockPlay');
    const inView = async (sel) => page.evaluate((s) => {
      const r = document.querySelector(s).getBoundingClientRect();
      return r.top >= 0 && r.bottom <= innerHeight && r.left >= 0 && r.right <= innerWidth;
    }, sel);
    check(await inView('#dockPlay'), 'the dock button is not inside the screen');
    check(await inView('#row .step'), 'the first bar is not inside the screen with the dock');
    check((await dock.boundingBox()).height >= 44, 'the dock button is under 44 px');
    const both = async (want, what) => {
      eq(await dock.getAttribute('aria-pressed'), want, 'the dock ' + what);
      eq(await page.locator('#play').getAttribute('aria-pressed'), want, 'the deck ' + what);
    };
    await both('false', 'before Play');
    await dock.click();
    await both('true', 'after Play from the dock');
    await page.waitForFunction(() => /^Bar \d+ of 4, beat \d/.test(document.getElementById('dockWhere').textContent));
    await page.waitForSelector('#row .step.now');
    await dock.click();
    await both('false', 'after Stop from the dock');
    eq(await page.locator('#row .step.now').count(), 0, 'chords still marked after Stop');
    await page.evaluate(() => document.getElementById('play').click());
    await both('true', 'after Play from the deck');
    await dock.click();
    await both('false', 'after Stop from the dock, started on the deck');
    await page.evaluate(() => document.getElementById('dockPlay').click());
    await page.evaluate(() => document.getElementById('play').click());
    await both('false', 'after Stop from the deck, started on the dock');
    const empty = await fresh('#k=C&m=maj');
    check(await empty.locator('#dockPlay').isDisabled(), 'the dock button is on for an empty row');
    const wide = await fresh('#k=G&m=maj&t=90&b=1&p=vi,IV,I,V');
    await wide.evaluate(() => document.getElementById('row-h').scrollIntoView());
    await wide.waitForTimeout(200);
    check(await wide.locator('#dock').isHidden(), 'the dock is shown on a wide screen');
  });

  await step(P, 'downloads: WAV and MIDI have the right name and header', async () => {
    const page = await fresh('#k=A&m=min&t=96&b=1&p=i,iv,v,i');
    const get = async (sel) => {
      const [d] = await Promise.all([page.waitForEvent('download'), page.locator(sel).click()]);
      const bytes = fs.readFileSync(await d.path());
      return { name: d.suggestedFilename(), bytes };
    };
    const mid = await get('#mid');
    eq(mid.name, 'chord-progression-A-min-96bpm.mid', 'the MIDI file name');
    check(mid.bytes.length > 14 && mid.bytes.slice(0, 4).toString('latin1') === 'MThd', 'the MIDI file does not start with MThd');
    const wav = await get('#wav');
    eq(wav.name, 'chord-progression-A-min-96bpm.wav', 'the WAV file name');
    check(wav.bytes.length > 44 && wav.bytes.slice(0, 4).toString('latin1') === 'RIFF' && wav.bytes.slice(8, 12).toString('latin1') === 'WAVE',
      'the WAV file is not RIFF....WAVE');
    check(/saved/.test(await page.locator('#fileNote').textContent()), '#fileNote says nothing about the files');
  });

  await step(P, 'empty row: Play and the files are off and say "Add a chord", nothing downloads', async () => {
    const page = await fresh('#k=C&m=maj');
    let downloaded = false;
    page.on('download', () => { downloaded = true; });
    check(/Add a chord/.test(await page.locator('#playNote').textContent()), 'the note does not say "Add a chord"');
    for (const sel of ['#play', '#wav', '#mid']) check(await page.locator(sel).isDisabled(), sel + ' is enabled on an empty row');
    await page.evaluate(() => { for (const id of ['play', 'wav', 'mid']) document.getElementById(id).click(); });
    // A negative result needs a moment: the WAV is rendered asynchronously, so a download would arrive within it.
    await page.waitForTimeout(400);
    check(!downloaded, 'a file was downloaded from an empty row');
    eq(await page.locator('#play').getAttribute('aria-pressed'), 'false', 'the pedal on an empty row');
  });
}

// ---------- the pages that run script and are only loaded ----------
async function loadedOnly(label, dir) {
  const file = path.join(siteDir, dir, 'index.html');
  await step(label, 'loads with no console error', async () => {
    const page = await newPage(pathToFileURL(file).href);
    check((await page.locator('body *').count()) > 20, 'the page is nearly empty');
  });
}

// ---------- the Guitar Chord Atlas ----------
async function guitarChordAtlas() {
  const G = 'guitar chord atlas';
  await loadedOnly(G, 'guitar-chords');
  const url = pathToFileURL(path.join(siteDir, 'guitar-chords', 'index.html')).href;
  const caps = (page) => page.locator('#chord-maj figure.dg figcaption').evaluateAll((els) => els.map((e) => e.innerText.replace(/\s+/g, ' ').trim()));

  await step(G, 'C major in All voicings: the open shape first, captioned Open and Start here, once', async () => {
    const page = await newPage(url + '#c=0.maj');
    await page.evaluate(() => { localStorage.setItem('gca-voicings', 'all'); });
    await page.reload();
    eq(await page.locator('#voicingTog button[aria-pressed="true"]').textContent(), 'All voicings', 'the voicing set');
    const c = await caps(page);
    eq(c[0], 'Open Start here', 'the first caption on C major');
    eq(await page.locator('#chord-maj .start-here').count(), 1, '"Start here" on C major');
    eq(await page.locator('#chord-maj figure.dg').first().locator('svg text.tab').textContent(), 'x 3 2 0 1 0', 'the first diagram of C major');
  });

  await step(G, 'F major has no open shape and no "Start here"', async () => {
    const page = await newPage(url + '#c=5.maj');
    eq(await page.locator('#chord-maj .start-here').count(), 0, '"Start here" on F major');
    check((await page.locator('#chord-maj figure.dg').count()) > 0, 'F major has no diagrams');
  });

  await step(G, 'Chord Progressions: C major is still drawn as x 3 2 0 1 0', async () => {
    const page = await newPage(progUrl + '#k=C&m=maj&t=120&b=1&p=I');
    eq(await count(page), 1, 'chords in the row');
    eq(await page.locator('#row .step figure.dg svg text.tab').first().textContent(), 'x 3 2 0 1 0', 'the diagram of C major');
  });
}

// A stand-in for Web Audio that counts what a page makes: contexts, oscillators and when each starts.
const AUDIO_STUB = `
  window.__audio = { contexts: 0, oscillators: [], gains: 0 };
  const param = () => ({ value: 0, setValueAtTime() {}, linearRampToValueAtTime() {}, exponentialRampToValueAtTime() {}, setTargetAtTime() {}, cancelScheduledValues() {} });
  const node = () => ({ connect() {}, disconnect() {} });
  window.AudioContext = function () {
    window.__audio.contexts++;
    this.currentTime = 10; this.state = 'running'; this.destination = node();
    this.resume = () => Promise.resolve();
    this.createGain = () => { window.__audio.gains++; return Object.assign(node(), { gain: param() }); };
    this.createBiquadFilter = () => Object.assign(node(), { frequency: param(), Q: param() });
    this.createOscillator = () => { const o = Object.assign(node(), { frequency: param(), start(t) { o.at = t; }, stop() {} }); window.__audio.oscillators.push(o); return o; };
  };
`;

async function guitarChordAtlasSound() {
  const G = 'guitar chord atlas';
  const url = pathToFileURL(path.join(siteDir, 'guitar-chords', 'index.html')).href;
  const stubbed = async (hash) => {
    const page = await newPage();
    await page.addInitScript(AUDIO_STUB);
    await page.goto(url + hash);
    return page;
  };
  const oscs = (page) => page.evaluate(() => window.__audio.oscillators.map((o) => o.at));
  const tab = (page, i) => page.locator('#chord-maj figure.dg').nth(i).locator('svg text.tab').textContent();

  await step(G, 'no AudioContext before a tap; one tap makes one context and 5 notes for open C, never the muted string', async () => {
    const page = await stubbed('#c=0.maj');
    eq(await page.evaluate(() => window.__audio.contexts), 0, 'contexts before a tap');
    eq(await tab(page, 0), 'x 3 2 0 1 0', 'the first diagram of C major');
    await page.locator('#chord-maj figure.dg').first().click();
    eq(await page.evaluate(() => window.__audio.contexts), 1, 'contexts after a tap');
    eq((await oscs(page)).length, 5, 'oscillators for open C');
    check(await page.locator('#chord-maj figure.dg').first().evaluate((f) => f.classList.contains('playing')), 'the diagram does not show it is playing');
    await page.locator('#chord-maj figure.dg').first().click();
    eq(await page.evaluate(() => window.__audio.contexts), 1, 'contexts after a second tap');
  });

  await step(G, 'open G sounds all six strings, low to high, one strum gap apart', async () => {
    const page = await stubbed('#c=7.maj');
    eq(await tab(page, 0), '3 2 0 0 0 3', 'the first diagram of G major');
    await page.locator('#chord-maj figure.dg').first().click();
    const t = await oscs(page);
    eq(t.length, 6, 'oscillators for open G');
    check(t.every((x, k) => k === 0 || Math.abs(x - t[k - 1] - 0.025) < 1e-6), 'the strings are not 0.025 s apart, low to high: ' + t.join());
  });

  await step(G, 'Enter and Space on a focused diagram play it; the figure is a button with a name', async () => {
    const page = await stubbed('#c=0.maj');
    const fig = page.locator('#chord-maj figure.dg').first();
    eq(await fig.getAttribute('role'), 'button', 'role');
    check(/^Play C/.test(await fig.getAttribute('aria-label')), 'aria-label does not say Play C');
    await fig.focus();
    await page.keyboard.press('Enter');
    eq((await oscs(page)).length, 5, 'oscillators after Enter');
    await page.keyboard.press(' ');
    eq((await oscs(page)).length, 10, 'oscillators after Space');
  });

  await step(G, 'Slow spreads the strings 0.35 s apart, lights the string being sounded, and the choice survives a reload', async () => {
    const page = await stubbed('#c=7.maj');
    await page.locator('#strumTog button[data-strum="slow"]').click();
    eq(await page.evaluate(() => localStorage.getItem('gca-strum')), 'slow', 'saved choice');
    await page.locator('#chord-maj figure.dg').first().click();
    const t = await oscs(page);
    eq(t.length, 6, 'oscillators in Slow');
    check(t.every((x, k) => k === 0 || Math.abs(x - t[k - 1] - 0.35) < 1e-6), 'the strings are not 0.35 s apart: ' + t.join());
    await page.waitForTimeout(150);
    eq(await page.locator('#chord-maj figure.dg').first().locator('svg .str.lit').count(), 1, 'lit strings at the first note');
    await page.reload();
    eq(await page.locator('#strumTog button[aria-pressed="true"]').textContent(), 'Slow', 'the strum after a reload');
  });

  await step(G, 'a stored strum that is not normal or slow reads as Normal', async () => {
    const page = await newPage(url);
    await page.evaluate(() => localStorage.setItem('gca-strum', 'sideways'));
    await page.reload();
    eq(await page.locator('#strumTog button[aria-pressed="true"]').textContent(), 'Normal', 'the strum');
  });

  await step(G, 'Chord Progressions: its diagrams are not buttons', async () => {
    const page = await newPage(progUrl + '#k=C&m=maj&t=120&b=1&p=I');
    eq(await page.locator('#row .step figure.dg[role="button"]').count(), 0, 'diagram buttons on the progressions page');
  });
}

// ---------- the Strumming Trainer ----------
async function strummingTrainer() {
  const T = 'strumming trainer';
  const url = pathToFileURL(path.join(siteDir, 'strumming-trainer', 'index.html')).href;
  const strokes = (page) => page.locator('#st-grid .st-slot').evaluateAll((els) => els.map((e) => e.dataset.stroke).join(''));
  const stubbed = async (hash) => {
    const page = await newPage();
    await page.addInitScript(AUDIO_STUB);
    await page.goto(url + (hash || ''));
    return page;
  };

  await step(T, 'load: Island in the grid, 60 BPM, no AudioContext before a tap', async () => {
    const page = await stubbed();
    eq(await strokes(page), 'D-DU-UDU', 'the grid at load');
    eq(await page.locator('#st-tempo-n').inputValue(), '60', 'the tempo');
    eq(await page.evaluate(() => window.__audio.contexts), 0, 'contexts before a tap');
    check((await page.locator('#st-grid .st-slot').first().boundingBox()).width >= 44, 'a slot is under 44 px wide');
  });

  await step(T, 'a preset fills the grid, Waltz makes it 3/4, and the address follows', async () => {
    const page = await stubbed();
    await page.locator('#st-presets button', { hasText: 'Down-up' }).click();
    eq(await strokes(page), 'DUDUDUDU', 'Down-up');
    await page.locator('#st-presets button', { hasText: 'Waltz' }).click();
    eq(await strokes(page), 'D-DUDU', 'Waltz');
    eq(await page.locator('#st-grid .st-beat').count(), 3, 'beats in 3/4');
    eq(await page.evaluate(() => location.hash), '#p=D-DUDU&m=3&t=60&s=0', 'the address after Waltz');
    await page.locator('#st-presets button', { hasText: 'Shuffle' }).click();
    eq(await page.locator('#st-swing').getAttribute('aria-pressed'), 'true', 'swing after Shuffle');
  });

  await step(T, 'a tap on a slot cycles miss, down, up and changes the address', async () => {
    const page = await stubbed('#p=--------&m=4&t=60&s=0');
    const slot = page.locator('#st-grid .st-slot').first();
    await slot.click();
    eq(await strokes(page), 'D-------', 'after one tap');
    check(/^#p=D-------&/.test(await page.evaluate(() => location.hash)), 'the address after one tap');
    await slot.click();
    eq(await strokes(page), 'U-------', 'after two taps');
    await slot.click();
    eq(await strokes(page), '--------', 'after three taps');
  });

  await step(T, 'play and stop: one context, strokes at the beat, the arrow lights, Stop ends it', async () => {
    const page = await stubbed('#p=D-DU-UDU&m=4&t=120&s=0&c=4.min');
    const play = page.locator('#st-play');
    await play.click();
    eq(await play.getAttribute('aria-pressed'), 'true', 'Play pressed');
    eq(await page.evaluate(() => window.__audio.contexts), 1, 'contexts after Play');
    await page.waitForFunction(() => window.__audio.oscillators.length > 0, null, { timeout: 3000 }).catch(() => {});
    check(await page.evaluate(() => window.__audio.oscillators.length) > 0, 'nothing was scheduled');
    await play.click();
    eq(await play.getAttribute('aria-pressed'), 'false', 'Play pressed after Stop');
    eq(await page.locator('#st-grid .st-slot.now').count(), 0, 'a slot is still lit after Stop');
  });

  await step(T, 'the lit slot and the big arrow follow the clock (a real AudioContext)', async () => {
    const page = await newPage(url + '#p=D-DU-UDU&m=4&t=160&s=0');
    await page.locator('#st-play').click();
    await page.waitForSelector('#st-grid .st-slot.now');
    check((await page.locator('#st-arrow').textContent()).trim().length > 0, 'the big arrow is empty while playing');
    await page.locator('#st-play').click();
    eq(await page.locator('#st-grid .st-slot.now').count(), 0, 'a slot is still lit after Stop');
  });

  await step(T, 'share link: pattern, bar, tempo, swing and chord round trip; a broken link is Island', async () => {
    const hash = '#p=D-DUDU&m=3&t=88&s=1&c=9.min';
    const a = await stubbed(hash);
    eq(await strokes(a), 'D-DUDU', 'the pattern from the link');
    eq(await a.locator('#st-tempo-n').inputValue(), '88', 'the tempo from the link');
    eq(await a.locator('#st-swing').getAttribute('aria-pressed'), 'true', 'swing from the link');
    eq(await a.locator('#st-chordon').getAttribute('aria-pressed'), 'true', 'the chord from the link');
    eq(await a.evaluate(() => location.hash), hash, 'the address after opening the link');
    const b = await stubbed('#p=XXXX&m=9');
    eq(await strokes(b), 'D-DU-UDU', 'a broken link');
  });
}

const sections = [
  ['chord progressions', chordsProgressions, 'chord-progressions'],
  ['guitar chord atlas', async () => { await guitarChordAtlas(); await guitarChordAtlasSound(); }, 'guitar-chords'],
  ['piano chord atlas', () => loadedOnly('piano chord atlas', 'piano-chords'), 'piano-chords'],
  ['strumming trainer', strummingTrainer, 'strumming-trainer']
];

(async () => {
  const pw = loadPlaywright();
  if (!pw) cannot('playwright-core is not installed (npm i -g playwright-core, or set NODE_PATH)');
  browser = await launch(pw);
  if (process.argv.includes('--probe')) { // scripts/check.sh asks whether the check can run at all
    await browser.close();
    process.exit(0);
  }
  try {
    for (const [label, fn, dir] of sections) {
      const html = path.join(siteDir, dir, 'index.html');
      await step(label, 'no var(--name) without a declaration', async () => {
        const bad = undefinedVars(html);
        check(bad.length === 0, 'undefined custom properties: ' + bad.join(', '));
      });
      await fn();
    }
  } finally {
    await browser.close();
  }
  const failed = results.filter((r) => r.err);
  console.log(failed.length ? failed.length + ' of ' + results.length + ' steps failed' : 'all ' + results.length + ' steps pass');
  process.exit(failed.length ? 1 : 0);
})().catch((e) => { console.error(e); process.exit(1); });
