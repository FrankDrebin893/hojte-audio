# Changelog

Each release has a `## <version>` section here. The release workflow uses it as the text of the
GitHub release.

## Unreleased

### Pitch Shifter

- A shifted note sounds more like the same note played at the other fret. Where you pick a string and where the pickup sits take out some of its overtones, and those gaps stay put whatever fret you play. The shifter used to move them along with the note: going down it got boomy and dull, going up thin. Now it reads the guitar's tone overtone by overtone and keeps it where it was. Checked against recorded notes of an electric guitar at frets 0 to 12, single low notes, power chords and barre chords shifted down 2, 4 and 7 semitones and up 2 and 4, each against the same strings really played there, at the default latency: the balance was 5.3 to 7.0 dB off and is now 4.8 to 6.3, where two real notes one fret apart are already about 4.5 dB apart
- Less boom going down and more body going up. Once the pick is over, up to half a second, a note or chord shifted down 4 semitones had 2.2 to 3 dB too much bass against its middle, and now has 0.4 to 1.3 dB. Down 2 it was 1.3 to 1.7 and is 0.5 to 0.8. Up 4 it had 1.4 to 3.6 dB too little, and is now within 1 dB. Ringing on longer, what goes down is still bassier than the real one, by 0.9 to 2.7 dB where it was 1.9 to 5.6; a full chord up 4 now has 1.8 dB too much where it had 2.2 too little. The pick itself is up to 1.1 dB leaner down 4
- The tone of a shifted note now changes as it rings, the way a real one's does. A string fretted higher up starts brighter and loses its overtones sooner, and the shifter used to carry that along: shifted down, a note started too bright and then got too dull, shifted up the other way round. Averaged over recorded single notes, power chords and barre chords at 6, 15 and 50 ms of Max Latency: down 4, the tone was 1.2 dB off in the first 30 ms and 1.6 to 1.7 once it has rung for half a second, and is now 0.6 to 0.7 and 1.1 to 1.3. Up 4 it was 0.7 to 0.8 and 2.5 to 2.7, and is 0.5 to 0.8 and 1.5 to 1.8 (all of this without what is more than about 40 dB under the note). At 2 semitones there was half as much to put right, and 10 to 20 % of it is gone (but at 6 ms the first 30 ms of a note down 2 are 0.1 dB further off). In between, 0.2 to 0.45 seconds after the pick, down 4 is as it was. That is what all the notes had in common; a single note still differs from the real one by about as much as before, as two real ones do
- The pick stays sharp. A real note is at full strength 1 to 3 ms after the pick, and a shifted one took 3 to 5 ms at the default Max Latency and 6 to 8 ms at the longest, so every note started a little soft. Now it takes 2 to 4 ms at every setting, and the waves of a low string are as sharp as those of the real note. Heard most with a clean amp
- The low end of a held chord wavers less. The shifter's level correction followed the slow beating between the strings, and took the whole chord up and down with it. In chords of recorded notes, shifted 2 and 4 semitones up and down at the default latency, the bass moved 5 to 9 dB more than in the same chords really played, and now 3 to 6 dB more
- The low E string shifted down comes out cleaner: 2 to 6 dB less of what does not belong to the note, measured on a made-up string from 2 to 12 semitones down at the default latency
- A note you cut short leaves less of itself in the gap after it: 4 to 5 dB less over fast riffs put together from recorded notes and shifted 2 and 4 semitones, which matters most in front of a distorted amp. A note you mute slowly ends as before
- What it costs: about a tenth more processor time; at the default latency the faintest highs of a note shifted up 4, more than about 40 dB under it, were 3 dB too dark once it has rung for a second and are now 4 to 5; full chords are a little rougher between 800 and 1600 Hz than they were, the level of a note picked right after another can be 2 to 3 dB off for a moment, and a string that rings on dips for a moment when another one is picked: usually by less than 1 dB, in a few cases in a hundred by 3 dB or more
- The latency and every knob are as they were; a saved project that shifts sounds a little different, on purpose. The Pitch pedal in the Guitar Amp gets all of this too

### Guitar Amp

- The settings plate says which build you have, at its top right: the release, or for a build made from the source the commit it was made from (and whether there were changes on top). Click it to open that release or commit on GitHub
- A new amp, **Bloom** (BL-50): a modern lead for one note at a time, long and round. At Gain 5, against Song and Edge: the octave in a held note is louder than the harsher third harmonic up to D4 and about level with it from there to A5 (as it leaves the head), where in both of them the third is on top all the way from A2. From A3 up a ringing note holds on longer than through Song (an E4 has fallen 6 dB after two and a half seconds, Song's 13). Two notes a third, a fourth or a fifth apart blur less than through Edge, from G2 to A4. Picked softer it cleans up about as far as Edge, not as far as Song. Its voice sits at 1 to 2.5 kHz and its response above 6 kHz is lower than either's. It has a cabinet of its own, two 12" speakers in a closed box. Head and cabinet are deep purple, with a purple cloth that has a rose gold thread in it, and rose gold metal for the panel, the nameplate, the piping and the corners; a rose light comes up behind the cloth as you play
- Two presets for it, at the end of the list: **Svæv** (floating: the compressor and a nearly clean Drive pushing the amp, a long delay and a big hall) and **Silke** (silk: the same voice up close, drier, for fast runs)
- Another new amp, **Folk** (FK-20), eighteen in all: it makes an electric guitar sound like a small acoustic one. Wood, the other amp for that, is open and even, and is still the one for strumming. Folk is for fingerpicking: its cabinet is not a speaker but the body of a small steel-string guitar, which has notes of its own, a deep one round the third fret of the low E string and one just under an octave above it, and they ring on for a moment after you pick. The low mids between the wood and the string are held back: up to Gain 7.5, 600 Hz is at least 8 dB under 1.6 to 6 kHz. No note howls for it: at Gain 5, from the open low E to the twelfth fret of the high E, the fundamental of each note comes out within 3 dB of the next one's. At a normal playing level it is clean up to Gain 7.5 and breaks up from 8. Its head and its cabinet look the part: a spruce top bound in ivory, a ring of inlaid flowers round the sound hole, the dials on a rosewood bridge
- Two presets for it, at the end of the list: **Vise** (a folk song: close and dry, a light compressor and a small room) and **Skov** (forest: the same guitar with a soft echo and a big hall)
- Two new pedals that distort, in the effects bank beside the Drive and the Fuzz. **Distortion** is hard and thick, with none of the dry guitar in it: Dist goes from a ringing note it leaves clean to a wall of sustain and gets thicker, not fizzier, on the way; Tone and Level. **Buzzsaw** is chainsaw metal: it grinds while you play and, with Dist up to 5, falls silent between the notes (hum up to -80 dBFS is gone; with Dist further up it gets louder with everything else, and the Gate is for that). Its Dist is how long it holds a note (heavy from 0 on), Low and High push the growl at the bottom and the bite in the upper mids a long way, and Level. Both have a More side (the three dots) with **Tight** (Off, 0.1 to 10), which keeps the low end out of the distortion, for palm mutes; every other dial goes from 0.0 to 10.0. At Level 5 each pedal is as loud as switched off within 1 LU, for a test guitar with its other dials at 0, 5 and 10 (with Tight at 10 up to 3 LU quieter). They stand on either side of the amp, as often as twice, and in front of it they push it as the Drive does. They are not in the chain until you add one, and saved projects and presets sound exactly as before. A DAW lists their knobs as those of the slot they stand on (Slot 13 Knob 1 and so on), as with a second Delay
- A new pedal, **Swell**, in the effects bank: it fades every note in without its pick, so the guitar sings like a bow on a string. **Rise** is how long a note takes to come up, from 40 ms to 2 s (0.3 s at 5), **Sens** how softly you can pick and still start a new note, and **Level** goes from 12 dB down to 12 dB up. It follows your playing as it comes in from the guitar, not the sound that reaches it, so it also works behind a fuzz or a high gain amp. Behind such an amp is where to put it, in front of the delay and the reverb: in front of the amp the fade is over almost at once, because the amp makes a quiet guitar loud. Each note it hears you pick starts from nothing, and when the strings go quiet it shuts. Vibrato, a bend and two strings a little out of tune with each other do not start a note with Sens up to 9. While it is on it holds the sound back 3 ms, to be shut before the pick comes. It is not in the chain until you add one, and saved projects and presets sound exactly as before. A DAW lists its knobs as those of the slot it stands on
- A new pedal, **Freeze**, in the effects bank: step on it and the chord that rings goes on for as long as you like, as a pad to play a solo over. Step on it in silence and it holds the next chord you strike, about 0.4 s after you struck it; step up to 80 ms too early and it takes the chord you meant, not the one before. What you play over it is not held and goes through untouched. Step twice for the next chord: the new one comes as the old one fades. **Fade** is how long a chord takes to come and to go, from 0.02 to 6 s (0.7 s at 5), **Tone** makes it darker or brighter, **Motion** lets it drift, and wander between left and right behind the cabinet, so it does not stand still like an organ, and **Level** is how loud it is (at 5, behind the cabinet, 3 to 6 dB under the chord you played). A chord that has rung down is brought up again by up to 12 dB: caught two seconds after you struck it, it is held about 3 dB quieter than one you catch at once, where the strings themselves have lost 11. Nothing is looped, so there is no seam to hear. Behind the cabinet is where to put it, in front of the reverb: in front of a high gain amp the chord and the solo distort together. It is not in the chain until you add one, and saved projects and presets sound exactly as before. A DAW lists its knobs as those of the slot it stands on
- The drawers of amps and cabinets now tell you what each one sounds like before you try it. The amps stand in four groups, **Acoustic** (Wood and the new Folk), **Clean**, **Crunch** and **High gain**, each amp with a few words; the cabinets by size. Point at one and a panel reads about it: a sentence, for an amp how much dirt, low end and brightness it has (low end and brightness measured with its own cabinet, dials at 5; dirt set by hand), the tone of its cabinet as a curve and three other cabinets to try, which for the amp you are playing are one click away; for a cabinet its curve against the one you are playing. Pointing changes nothing you hear, and a click picks as before. Your own cabinet files have a column of their own. All eighteen amps are in view
- Those drawers and the effects bank have a new look: they pull out of the walnut console, in the same dark metal with a brass edge. Every amp and cabinet on a card stands in the rig's own room, now also your files and the amp's own cabinet, and the small pictures are sharp. What an amp is like is read off one dark glass, with lit meters and a smooth tone curve marked low, mid and high; comparing cabinets, a dashed line is the one you are playing. What plays has a small lamp, and a chosen cabinet file that is gone is shown as missing while the amp's own cabinet, which plays for it, is the one lit
- The Comp pedal has a More side (the three dots) with one knob, **Blend** (Off, 0.1 to 10): how much of your untouched playing is mixed back in with the compressed sound, for parallel compression. Turned up, soft and hard playing stay further apart and a note dies away more as it does unplugged, at the cost of some sustain; it does not sharpen the pick. At Sustain 5, playing 18 dB apart comes out 8.9 dB apart with Blend Off, 13.1 dB at 5 and 18 dB at 10, where only the untouched signal is left. With Level at 5 the pedal stays within 0.4 LU of switched off (measured at Sustain and Blend 0, 2.5, 5, 7.5 and 10 on two test recordings). Off, the default, sounds exactly as before, and so do saved projects and presets
- The Reverb has a voicing, **Reverb Voicing** in the DAW's list of parameters: **Room** (the reverb as it was, and the default), **Plate** (bright and dense, its highs last longer) or **Spring** (the short bounce of a guitar amp's spring, with a drip on each pick). Plate and Spring are within 1.2 dB of Room at the same Decay and Mix, in front of the amp and behind the cabinet (measured at 44.1 and 48 kHz, Mix 20 %, on three recordings, Decay 0.3 to 6 s), and Decay, Mix and the More side work on each. A second Reverb has its own, as its slot's More 4. Changing it lets the tail go in 10 ms and the new one builds from your next notes. It is not on the pedal yet. Saved projects and presets open on Room and sound exactly as before
- Less grit from nine of the built-in cabinets: 1X12 OPEN, 2X12 OPEN, 4X10 CRISP, 4X12 TIGHT, 2X12 PUNCH, 1X12 CLEAR, 1X10 SNAP, 2X12 CHIME and 1X12 SEAL. They let more of an amp's fizz through than a guitar speaker should; now they stop at about 5 kHz, 7 to 20 dB quieter at 8 kHz, and are still the brighter ones. Below 3 kHz they sound as before, and at 4 kHz they are up to 2 dB softer, so each keeps its own voice. It is heard most with gain, but clean sounds lose some air too, most through 1X12 OPEN, 2X12 CHIME, 2X12 PUNCH, 4X10 CRISP and 1X12 CLEAR. FULL RANGE, the cabinet that hides nothing, is as open as it was. The amps' own cabinets and the other seven have not changed. A saved project that plays through one of the nine sounds a little darker, on purpose
- A pedal added as a second of its kind no longer picks up More side settings left behind by the pedal that stood there before: with none of its own remembered, its More side starts Off

### Højte Piano

- Settings says which build you have, at the bottom: the release, or the commit it was built from. Click it to open it on GitHub

### Resources

- Chord Progressions says what each chord does in everyday words: home, away or tension, with the music term (tonic, subdominant, dominant) small below it on the cards and the chord keys. Two lines under the chord keys say what the three words and the Roman numerals mean, and a line under the moods says how the pressed one sounds before you play it: Bright is cheerful and open, Sad starts on a minor chord
- On Chord Progressions the space bar plays and stops the loop from anywhere on the page, also right after you click a key, a mood, a chord or the tempo, so you can set up, pick up the guitar and press Space. A button you reach with Tab still takes Space for itself, and with no chords yet Space scrolls the page as before. A line by the footswitch says so on a computer
- Under the player, Chord Progressions now starts with what anybody can do: press Play and strum along with the lit chord, no plugin needed. Then it says what Guitar Amp is, what it needs (a guitar with a cable and an audio interface) and where to get it, with the three looper steps below for those who have it
- Chord Progressions has a **Start from** line with six buttons that put a whole progression on the row, in your key and at a fitting tempo: Pop four chords, Oldies four chords, Twelve-bar blues, and three old songs to sing over the chords, Mary Had a Little Lamb, He's Got the Whole World and When the Saints. A line under the buttons says what the chosen one is or where to start singing

## 1.0.0

The first 1.0 of Højte DSP: six free plugins and standalones for Windows, macOS and Linux.

### Guitar Amp

- Naming a preset or a bank works like any text field: the caret and the selection you see are the ones the keys act on, so Delete, Backspace, the arrows, Home and End, Shift and Ctrl selection, Ctrl+A and copy, cut and paste all land where they show. A click puts the caret in the name, a drag selects, a double click selects it all, and the Space button types at the caret. Enter keeps the name and Escape drops it; Save keeps it too, and a click on the name while it is typed no longer keeps it
- A new backdrop for the whole rig. The flat grey wall, the wooden slats, the thin shelf and the row of boxes under it are gone: the amps now stand on a long walnut console against a bright cream wall that lets the red strip stand out, the mixer's controls (Amps, Blend, Mic, Res, Mic Type, Cabs) are on the panel in its front, and the pedals lie on dark charcoal. Amps, cabinets and pedals throw real shadows, and the cables run behind and under the console instead of across the wall. Every control does what it did. The mixer's `Out` jack is gone, as nothing was plugged into it any more, and the cable into Glow, Song and Thunder now goes into the hole of their input jack
- Rebuilt all 50 amp head and speaker cabinet pictures without chewed cutout edges, missing rubber-foot pixels, floating background speckles or trapped black boxes inside the carry handles: every handle loop is open to the wall behind it, Thunder's head and cabinet stand on matching rubber feet, and the bare control panels carry continuous brushed metal or wood grain behind the dials
- The EQ's Match a tone, which had no control yet, is removed: its curve and amount are gone, and a project saved with 0.10.0 still opens, with the EQ on its three bands and cuts as before

## 0.10.0

### Pitch Shifter

- Less boomy down, less thin up. A guitar's fundamental gets weaker as the notes get lower, and the shifter did not follow that: a note moved down kept the strong fundamental of the higher note, and a note moved up kept the weak one of the lower note. Now it takes on the low end of the note it lands on. On a modelled low E string, moved from the open E up 4 and 6 semitones and from 4 and 6 semitones above down to it, the fundamental was 2 to 4.5 dB off the string played at the fret the note is moved to, and is now 0.5 to 2 dB off (at 44.1 and 48 kHz). The level, the latency and every knob are as they were; a saved project that shifts sounds a little different, on purpose. The Pitch pedal in the Guitar Amp is the same

### Shimmer Pad and Glass Bells

- Both follow the pitch-bend wheel (and pitch bend drawn in the DAW). The wheel bends every sounding note up or down, a note struck with the wheel off centre starts at the bent pitch, and the notes come back to pitch when the wheel springs back (the bend is followed over about 5 ms, so the coarse steps of a wheel do not step the pitch). A new **Bend** knob sets how far the wheel goes at its end, 1 to 12 semitones, 2 by default, as on the Bass; a project from before opens at 2 and, with the wheel at centre, sounds exactly as it did.
- On the Pad the three saws bend together (Detune stays the same number of cents), held, pedal-held and releasing voices alike; the filter stays where the note was played, and the chorus, hall and shimmer tail are not bent. On the Bells a ringing bell bends with the wheel, its glass keeping its shape; an echo of a bell struck before the bend keeps its old pitch.
- The Pad's Bend knob is the fourth of its Voice frame (Detune, Breath and Motion are spaced closer to make room); the Bells' is the sixth in the top row (the five others stand a little closer).

### Højte Piano

- When an ASIO driver won't open ("Cannot open Focusrite USB ASIO. (Error code: 0x54f)"), the app now says to check that the audio interface is plugged in and powered on and that no other program (a DAW, a standalone plugin or a second copy of the app) is using it, or to switch to a WASAPI output, instead of showing the raw driver text. Other start-up errors keep their own text

### Guitar Amp

- The A/B switch beside the preset display, with its Copy button, is removed again. A project saved with 0.9.0 still opens, on the sound that was selected, and nothing else about it changes
- A pedal's title handle (the part you drag to move a pedal) ends one point higher, so it no longer shares a strip of one point with the top of the upper knob's click square. Nothing drawn moves.
- The rig moves from cold slate to a brushed scarlet top rack, a warm mid-grey studio wall framed by honey-oak acoustic slats, a thicker oiled-walnut amp shelf, a warm matte charcoal pedalboard deck with oiled-walnut trim, brushed champagne-sand mixer hardware, and braided charcoal studio cables with machined plugs and saddle clamps. The Højte badge and ♥ SUPPORT sit closer to the right edge of the strip and vertically centred, every cabinet nameplate stays on its cabinet above the shelf, and 51 amp, cabinet and pedal sprites have their cutouts and dark edge fringes cleaned up.
- The preset display on the strip is about 40% longer (37 characters), the preset plate is wider, and the name you type when saving a preset has more room. A name with spaces now works in REAPER, which keeps the space bar for play and stop: while a name is being typed, the foot of the plate has a **Space** button that types one. On Windows the name is also typed into a hidden native text field, which REAPER leaves alone, so the space bar itself types a space there and does not start or stop playback while you name a preset or a bank.
- The Gate shuts on the noise between phrases, with no dial to set. It now hears the difference between a note that fades and strings you have stopped with your hand: open strings that hum on after a stop no longer hold it open, while a note left to ring fades out down to the threshold as before. It also knows mains hum (50 or 60 Hz, in about half a second) and steady hiss (in two seconds) for what they are, and stays shut over them even with Threshold set below them. On real single-coil takes through Thunder at Gain 7 the time the noise was heard in the pauses halved, from 33.6 to 16.3 of 60 seconds, and the peak of the pick attack is unchanged. Every saved sound with the Gate on gets this
- Less hum after a stopped note, most of all with the Pitch pedal on. The Pitch pedal plays a little later than the guitar, and used to sound on after the Gate had shut; now it goes quiet with it. And when you stop the strings and the level has fallen 40 dB under your playing, the Gate starts to close after 10 ms instead of 40. On a real take of muted riffing at 4 semitones down through Thunder (Tracking 15 ms), the noise after each stop is heard for 53 ms instead of 71, at Tracking 50 ms for 63 instead of 105, and with the pedal off for 46 instead of 56. Fast palm mutes are held together and a note left to ring fades out as before, the pick attack is unchanged, and there is no new dial. Every saved sound with the Gate on gets this
- The Gate shuts on a pickup squeal. When the pickup squeals through a loud speaker, the gate used to take the squeal for playing and stay open on it, and raising the Threshold over it shut out quiet playing. Now a high, steady, pure tone over about 1.4 kHz (and over -66 dBFS) shuts the gate within 80 ms (it closes in 5 ms, whatever Release says), and it stays shut until something about as loud as the squeal is played (or the squeal stops and anything over its level is played). Notes and chords sound as they did, to the bit, and there is no new dial: a player who wants the squeal switches the Gate off. A squeal under 1.4 kHz, and a string that feeds back on a held note, are not caught. In a modelled loop (Thunder, Gain 7, Threshold -63 dBFS, the speaker's sound back into the pickup through a 2.7 kHz resonance) the amp played on at -18 dB through the rests between notes; with this it is silent in them
- The Gate's Hum (More side) learns only from hum. It could learn strings left ringing in a pause and add them to your playing as noise; now it waits until nothing but the hum is heard, takes it out for the first seconds after a pause, and lets go of it under long playing, before the mains has drifted away from what it learned
- The Delay gets a Tap button, right of its footswitch. Tap it in time with the music: two or more taps set the Time knob to the beat you tapped (five taps are averaged, a pause of two seconds starts over, as the metronome's Tap does). With Sync on and no tempo from the host (always in the standalone) it sets the Time to the chosen note at the tapped tempo (1/8 at 120 bpm: 250 ms); a beat slower than the knob's 1000 ms is halved until it fits (40 bpm: 750 ms). It works on a duplicated Delay too. Nothing else changes: a Delay nobody taps, and every saved sound, plays as before
- The preset plate and the looper plate are larger. The preset plate's letters go from 13 to 18 pt and its rows from 22 to 30 pt high, the Bank and Preset columns widen (16 and 24 capital letters of a name fit, 12 and 17 before) and the plate shows 10 rows before it scrolls (7 before); the foot with the name, Folder and Save grows with it. The looper's recording-preset list is the same panel and grows too. The looper plate is 1.25 times larger (625 by 390 points): ring, Stop, Clear, Level, tabs, rows and their text, while its buttons, steppers and lamps keep their size. The metronome and settings plates stay as they were
- The strip's right end is tidier: the "MODEL GA-3" print is gone, and the logo with ♥ SUPPORT under it is raised as one block, centred on the strip's line like the capsules beside it (it hung low before). The output group (Width, Output, meter, Clip) moves right into the room the model number left, which also gives the icons and the update line more room
- The Drive pedal reaches heavy distortion. From Drive 6 to 10 the lows are let into the clipping and are no longer cut, and the clean low end is no longer added back to the clipped sound, so the pedal flat out is a thick, full-range distortion instead of an overdrive with a thin low end. In front of Clear at Gain 3 (Level 5, Soft, a held 220 Hz note) the distortion goes from -12.8 dB to -4.7 dB under the note and the 62 to 250 Hz bands from 7.6 dB under the pedal off to 1.3 dB over it (Hard: -14.2 to -3.2 dB, 9.4 dB under to 0.9 dB over; Asymmetric: -8.0 to -6.4 dB, 2.5 dB under to 2.7 dB over). Drive 6 and under is the pedal as it was, to the bit, with Tone at 5, and Level 5 stays as loud as the pedal off, within 1 LU of Drive 6 all the way up
- Drive and Tone are heard in front of the high gain amps. Drive 0 to 10 moves an octave band of Thunder at Gain 7 by 4.4 dB (it was 0.5), Sharp by 9.2 dB (0.6) and Edge by 8.3 dB (1.0), the level taken out. Tone now also tilts what goes into the clipping, flat at 5, so Tone 2 to 8 at Drive 8 moves a band of Thunder by 2.5 dB (it was 0.3), Sharp by 6.2 dB (1.0) and Edge by 4.7 dB (0.6), mostly in the lows: the 2 to 8 kHz bands move by 1.1, 1.2 and 1.9 dB, what the clipping of the amp behind makes of the top is its own. A saved project with Drive above 6, or with Tone away from 5 on the pedal, sounds different, on purpose; the factory presets have Drive at 5.5 or under, and those with Tone at 5.5 to 6.5 get a little of the tilt

- The looper gets Undo / Redo and Reverse, on the looper plate for the selected track. Undo takes back the last overdub of a track and the same button, now reading Redo, puts it back (one step; a new overdub drops the Redo; Clear drops it; the first recording of a track is not an overdub). Reverse plays a track's loop backwards, in time with the others, and an overdub over a reversed loop plays backwards once Reverse is off again. Both swap in a 5 ms crossfade. The kept copy for Undo is address space until a track is overdubbed: 138 MB for all six buffers at 48 kHz (276 MB at 96 kHz)

### Resources

- New tool: the Strumming Trainer. Pick a pattern (All downs, Down-up, Island, Shuffle, Waltz) or tap your own on an eighth-note grid (each slot down, up or miss, 4/4 or 3/4), press Play and follow big down and up arrows and the count (1 & 2 & ...) to a click at 40 to 160 BPM, starting at 60. Swing turns the off-beat eighths into a shuffle. Turn on a chord and each stroke sounds it, a down from the low string to the high, an up from the high string down, a little lighter; with no chord a stroke is a short muted thud. The pattern, bar, tempo, swing and chord are in the address, so a link shares them; nothing else is stored, and no audio is set up before the first tap
- Guitar Chord Atlas: tap a diagram, or press Enter or Space on it, to hear that shape strummed from the low string to the high one, open strings sounding and muted strings silent. The diagram lights up while it rings, and a second tap cuts the first short. A new Strum switch, Normal or Slow, saved in your browser: Slow sounds one string every 0.35 seconds and lights the string being sounded, so a beginner can hear which string is wrong. The sound is the same plucked voice as Chord Progressions. Nothing plays, and no audio is set up, until the first tap
- Chord Progressions, on a phone: a slim strip at the bottom of the screen holds Play and Stop and the "Bar n of m, beat b" readout while the progression is on screen and the deck's own footswitch is not. Both footswitches start and stop the same loop. On a wide screen nothing changes

## 0.9.0

### Every plugin

- A small ♥ SUPPORT is printed by the Højte logo on every pedal (and under it on the Guitar Amp's strip). A click opens the
  Højte Ko-fi page in the browser, the same page as the Donate key on the site. Nothing else happens: no pop-up, no reminder
- The update line ("IS OUT", DOWNLOAD, OFF) prints a little brighter on its tape, so it reads at 4.5:1 or better, and the hovered part is still the brightest. Its close cross takes a click across 24 points instead of 16, growing towards the end of the tape; what is drawn does not move.

### Højte Piano

- The View menu ends with *Support Højte on Ko-fi…*, which opens the Højte Ko-fi page in the browser
- The AI Music Assistant is removed, along with its Gemini key box in Settings, its View menu entry and Shift+F2. Nothing in the piano viz talks to the internet for music questions any more. A saved Gemini key in `settings.json` is ignored
- Choosing WASAPI after ASIO now plays through the output picked in the Audio panel (it used to fall back to the default output, so Bluetooth headphones stayed silent). An output that cannot be found shows the "Couldn't start" message. WASAPI asks for a 20 ms buffer instead of 50 ms, and a new **Exclusive** box (off by default) asks for 10 ms and takes the device for the piano viz alone

### Guitar Amp

- The strip across the top now runs to the edges of the window, as the board at the bottom does, instead of sitting inset with rack ears on the wall.
- The pedals stand straight on the window's floor: the box inside the box (the inner deck with its side cheeks) is gone.
- The Wah's Bite and Sens dials, with their scales, now sit inside the pedal; their scales ran past its left edge.
- A new Width dial (Off, then 0.1 to 10) on the strip, left of Output, spreads the finished sound into a wide stereo image, as if two takes were panned left and right. The low end stays in the middle: the spread starts around 250 Hz and fades in above it. The level stays put (at Width 10 the pair is at most about 0.5 dB louder; through the Clear and Roar amps it measured 0.4 and 0.3 dB), and folded to mono the sound is the one it was, 1 dB quieter at most, with no hollow notches. Off, where every saved sound and factory preset stands, it changes nothing. The metronome, looper, tuner and settings icons stand a little closer together to make room.
- The Cabs footswitch on the mixer strip sits right under its CABS label, with its lamp well clear to the left, instead of crowding it off to one side.
- An A/B switch beside the preset display compares two sounds without saving a preset for each try. A and B each hold the whole sound: every dial, the chain with its pedals and their More sides, both amps and both cabinets. The first click on B changes nothing you hear, since B starts as a copy of A. After that, edits go to the side you are on, and clicking the other side plays it as you left it. Copy puts the side you are on over the other one. Both sides are saved with the project, and no preset file is ever written unless you press Save. A switch is one undo step in hosts that group edits. The switch hides while the tuner is on, and does nothing while the looper's recording preset is playing. In this build A, B and Copy are three plain buttons; their final look comes in a later build.

### Resources

- The Guitar Chord Atlas shows each shape once per card. Where a movable shape lands at the nut it is the open chord, so E, Em,
  A, Am and the other chords on an open root no longer show the same frets twice (once as a 6th- or 5th-string root, once as
  Open); the one left is labelled Open. `scripts/check-guitar-chords.js` now fails a card that lists the same frets twice
- The Guitar Chord Atlas puts the open shape first on every card that has one (C, D, E, G and A), captioned Open and
  **Start here**, ahead of the barre and other movable shapes: C major now opens with `x 3 2 0 1 0`, G with `3 2 0 0 0 3`.
  Cards with no open shape do not change. A line under the legend says what Open and "6th-string root" and the other
  captions mean.
- Chord Progressions draws and plays each chord in the easiest shape the Guitar Chord Atlas has: an open chord, or a shape inside
  the first five frets with no barre over more than three strings. Sad in C major now gives F as `x x 3 2 1 1` instead of the
  six-string barre, Bdim is `x 2 3 4 3 x`, Bm in D, G and A is `x 2 4 4 3 x`, and Gm is the open `3 1 0 0 x x`. A line under the
  key tabs names the keys where every chord of the row has such a shape (Sad in Major: C, D, F, G, A), and the mood hint says that
  a mood keeps your key and mode
- The Piano Chord Atlas writes the name of a black key just under it, on a small tag in the key's colour and at the same
  size as the names on the white keys, so E♭ on C minor or G♯ on C aug reads clearly on a desktop and a phone instead of
  being squeezed into the bottom of the narrow key

## 0.8.0

### Guitar Amp

- Presence, Bass and Treble change the sound more. Presence 2 to 8 now moves the top end (2 to 8 kHz) by about 3 to 9 dB on every amp
  except Solid, where it is about 2 dB (it was 0.1 to 2 dB): the dial's range is wider and its shelf comes down into where a guitar has
  its top end as the dial goes up. Bass and Treble reach further in the last quarter of each dial (from 7.5 up and from 2.5 down), so a
  2 to 8 sweep moves its band 5 to 6 dB on most amps (Velvet's Bass about 8.5 dB), and about 3.5 dB on Solid. The middle half of Bass and Treble and every dial at 5 sound exactly as before; a
  saved sound with Presence away from 5, or Bass or Treble toward an end, sounds different on purpose (Presence up is louder), and
  the factory preset Kniv has its Master turned down a little to stay as loud as the rest
- Gain changes the sound more on the amps that hardly changed it. Flat, Velvet and Wood, which stayed clean up the whole dial, now
  start to bend from about Gain 8 (a held note goes from no distortion to about -30 to -45 dB, a mild break-up) and are harder at 10
  (about -10 to -15 dB), and Glow and Solid get a little more at the top (a held note at Gain 10 goes from about -22 to -17 dB on Glow and from -25 to -23 dB on Solid). Loudness is kept within about 3 dB across the dial. Gain 5 and
  everything under it sound exactly as before; Clear and Snap are clean up the whole dial on purpose and are not changed. Wood, Flat
  and Velvet stay clean up to Gain 7.5 as before
- The Tremolo can follow the song's tempo. A Sync button, like the Delay's, sits on the lower right of the Tremolo pedal (and of a
  duplicated one): with it on, the Rate knob picks a note (1/4, 1/8 dotted, 1/8, 1/8 triplet, 1/16) and the wobble makes one dip and
  return per note at the host's tempo, so it stays in time as the tempo changes (a note may go faster than the knob's 12 Hz, up to
  24 Hz, to stay on the beat at fast tempos). A host that gives no tempo leaves the Rate knob in charge. Sync starts Off, so every
  saved sound plays as before. The wobble's place in the bar is not locked: it runs at the note's speed from where it is. Fix: a
  duplicated Delay with Sync on now follows the tempo too (it was told no tempo unless the pedal's own Delay had Sync on)
- The cabinet's Mic and Resonance dials are heard more at their ends: from 7.5 up and from 2.5 down the Mic's shelf reaches
  lower into the guitar's range (measured on seven cabinets, the ends are 0 to 1.1 dB further apart at 4 kHz), and the
  Resonance bell gets wider (the 60 to 400 Hz band moves 0.3 to 0.5 dB more at the ends). The effect is small. The middle
  of both dials, and 5.0, sound as before; a saved sound with a dial at an end changes a little, on purpose
- The Reverb has a More side (the three dots beside its footswitch) with Pre-delay, Low cut and High cut, all Off (0.0) so every
  saved sound plays as before. Pre-delay holds the tail back by 1 to 100 ms (on top of the reverb's own 15 ms) so the pick and the
  note stay clear before the room opens; the dry sound is never delayed, and turning it while playing glides (a little pitch bend of
  what enters the tail, never a click). Low cut takes the lows out of the tail (the corner sweeps from 120 Hz up to 800 Hz) and High
  cut darkens it (from 10 kHz down to 1.5 kHz); neither touches the dry sound. A duplicated Reverb has the same three controls.
  The open plate covers the Reverb's Decay and Mix knobs until the dots are clicked again
- The Delay has a More side (the three dots beside its footswitch) with Low cut, High cut and a Ducker, all Off (0.0) so every saved
  sound plays as before. Low cut thins the repeats (the corner of their high-pass sweeps from 170 Hz up to 800 Hz) and High cut
  darkens them (the corner of their low-pass sweeps from 4 kHz down to 1 kHz); neither touches the dry sound. The Ducker turns the
  repeats down while you play, from about -3 dB to -24 dB, and lets them swell back after you stop (5 ms in, 350 ms out); the repeats
  keep running underneath, so a long tail comes back after a phrase. A quiet noodle ducks less than a hard strum. A duplicated Delay has
  the same three controls. The open plate covers the Delay's Sync button and Mix knob until the dots are clicked again
- The Drive's Hard and Asymmetric voicings now sound clearly different from Soft and from each other, through the amps (Hard is the subtlest on Thunder)
  (before, the three were so close that switching changed almost nothing). Hard is tighter and more forward: more of the
  low end stays out of the clipping. Asymmetric is looser and bigger-bodied, with much more second harmonic and a rounder,
  slightly woolly edge. Each is still as loud as Soft at Level 5 on the pedal itself, and Soft is unchanged. A saved sound
  that uses Hard or Asymmetric changes, on purpose; presets and projects load as before
- Fixed dials that looked drawn off position on some amps (Clear, Roar, Glow, Song, Spark, Rumble and Sharp): the head pictures
  still carried ghosts of their old knobs, a smear, a shadow or a pointer, which poked out beside the real dial like a second
  one underneath. The ghosts are gone and the dials sit on a clean panel
- The looper can record with its own tone. A new Rec preset row at the bottom of the looper's plate (Same as rig, or any
  factory or saved preset, picked from a list of banks and presets) is the tone the rig plays while a loop is recorded. Press
  Record and the rig switches to it at once, so the count-in or the wait for the downbeat is played with it; when the loop
  starts to play, or the recording is taken back, the rig goes back to exactly the sound it had, unsaved knob changes
  included, so a rhythm loop can be recorded in one tone and played over in another. Overdub and the other two tracks keep
  your own tone. A preset you pick by hand while recording is left as you picked it. Same as rig, the default, changes
  nothing. A saved preset that has gone from its folder shows a ? before its name and leaves the sound alone. The plate is
  taller (312 instead of 264 points). The choice is saved with the project
- The Gate has a More side (the dots left of its footswitch) with three dials for single-coil hum. All three start Off, so no
  saved sound changes. Hum learns the hum itself, the mains and every harmonic of it however high they go, from what the amp hears when you are not playing, and takes
  it out of both the sound and what the gate listens to, so the gate closes over it and the buzz is gone from the amp's output
  (it needs about half a second of the hum to learn, and follows a mains that is a little off). Set it to the mains where you live: 50 Hz or 60 Hz. Listen takes the low end out of what the gate listens to
  (100 Hz to 1 kHz, 12 dB an octave), so hum no longer holds the gate open after a note while a pick attack still opens it.
  Floor stops the gate closing all the way: Full by default, then -60 dB up to -6 dB. They work on a second Gate block too, and
  are saved with presets and projects (`gate_hum`, `gate_listen`, `gate_floor` for a host to automate). Hum learns only while
  you are not playing over it, so a note is left as it was.

## 0.7.0

### Resources

- Chord Progressions, a third tool on the Resources shelf: pick a key and a mode (Major, Minor, Dorian or Mixolydian), tap
  chords into a row of up to 16 bars and move, repeat or remove each one, hold a chord for one to four bars, and see which
  chords usually come next, tagged tonic, subdominant or dominant. Five moods (Bright, Sad, Tense, Dreamy, Driving) put a
  stock progression on the row and reorder that list; they are presets, not analysis. Every bar and the chord under the
  pointer show their guitar shape from the Guitar Chord Atlas, with a link to its card there. Tempo, bars per chord and the
  row are in the address, so a copied link opens the same row. It runs in the browser and sends nothing anywhere; it only
  remembers your last key, mode and tempo, and whether the click and the loop are on, in that browser.
- Chord Progressions plays: a footswitch Play button loops the row at the chosen tempo, each chord a strum of its atlas shape,
  with a click you can switch off and a Loop switch. The bar that sounds is lit. Changing the row or the tempo while it plays
  restarts it from the first bar. It starts only when you press it, and says what to check if the browser keeps the sound
  muted. Two downloads, WAV (one pass of the loop with a short tail, 44.1 kHz, 16 bit, mono) and MIDI (the same notes, with the
  tempo and the exact length of the row), both made in the browser and both without the click. A short note says how to
  play along through the amp's looper (the amp has no audio import)

### Guitar Amp

- A new look for the amp's window: the amp, its pedals and the mixer sit on a slate-grey rack, the mixer is split into two pods
  and the strip along the top is trimmed to match. Every control is where it was
- The glow inside each amp head is smooth and sits where it should: the pilot lamp's halo is on the lamp on the control panel
  and not inside the grille, and the tube glow follows the sound without hard rings
- Four more amps, sixteen in all, at the end of the amps' drawer (each head and its own cabinet have a picture like the
  other twelve: Flat a light grey steel case with a slotted silver grille and a green lamp, Velvet deep teal with a dark
  chocolate cloth, a brass nameplate and a rosewood panel, Pocket sage green with ivory corners and an oatmeal cloth,
  Solid graphite with a black perforated grille and orange print; the drawer holds sixteen amps in two rows of eight and
  scrolls beyond that):
  - **Pocket**: a small amp turned up. It breaks up from about Gain 3, the way hard playing pushes it down is stronger than
    in any other amp so a chord squashes and blooms, the lows are loose, the mids hump at 900 Hz and the top is gone by
    5 kHz: fuzzy rather than high-gain at Gain 10. Its own cabinet is one 8" in a small box, set high
  - **Solid**: a transistor-style amp. Nothing sags and it clips symmetrically (odd harmonics only), with an abrupt knee:
    clean until the signal reaches it and then hard. Bright and edgy with a tight low end and the top held to about
    5 kHz. Its own cabinet is two 10" in a closed box (the first with a two-speaker 10" picture)
  - Four more factory presets: `Stue` and `Kælder` (Pocket), `Stål` and `Kant` (Solid)
  - **Flat**: the neutral amp, to put pedals in front of. With the dials at 5 it is within 1.5 dB of flat from 80 Hz
    to 8 kHz, with no bright boost and no sag, and its ceilings are so high that a guitar at the level it is recorded at is
    not bent anywhere up to Gain 7.5. Its own cabinet is one 12" in an open back with a speaker's top. It pairs with
    `FULL RANGE`
  - **Velvet**: a dark, warm, round clean for jazz and soul. A warm bump near 200 Hz, a top rolled off from about
    4.5 kHz, a Bass dial that reaches further than any other amp's, and a breakup that comes only at the top of the Gain
    dial and then softly. Its own cabinet is one 15" in a closed box
  - Four factory presets at the end of the list, two each: `Bund` and `Studie` (Flat), `Blød` and `Natklub` (Velvet)
- Three more built-in cabinets, seventeen in all, in the cabinets' drawer after `FULL RANGE` (each with a picture like
  the others: black with grey-mauve corners, oxblood with a wheat cloth and a wood strip, charcoal felt with a dark foam
  grille):
  - `1X12 SEAL`: one 12" in a sealed box, a tight thump at 95 Hz, a forward honk at 1.5 kHz, bite at 3 kHz and the top gone
    by 6 kHz. The focused single 12" where the others are open and loose
  - `2X12 VINT`: two 12"s in a closed box, old and soft: a loose low end, a thick 250 Hz, a clear honk at 1 kHz, a
    wool-like top from 4.5 kHz and a lot of cone breakup
  - `1X12 HUSH`: one 12" with no honk and a steep, smooth top from about 4 kHz and hardly any cone breakup, to tame
    the fizz of a high-gain amp
- The Fuzz pedal has a voicing on its More side (the dots left of the footswitch), three buttons: Smooth (the pedal as it
  was, and the default, so no saved sound changes), Gated (the note cuts off sharply as it dies and the last of it spits)
  and Wide open (more of an octave-like top and a looser low end). Each is as loud as Smooth. It works on either side of
  the amp and on a copy of the pedal, is saved with presets and projects, and is `fuzz_voicing` in the host's parameter list
- The EQ pedal has a Low cut and a High cut on its More side (the dots left of the footswitch). Each is a dial that is
  Off at 0 and cuts more as it is turned up: the Low cut sweeps its corner from 30 Hz to 400 Hz, the High cut from
  16 kHz down to 2 kHz, 12 dB an octave. Off leaves the signal untouched, so no saved sound changes. They work on either
  side of the amp, on a copy of the pedal, and are saved with presets and projects (`eq_low_cut`, `eq_high_cut` for a host to automate)

## 0.6.0

### All plugins

- The page and the source moved to https://hojte.net/hojte-audio/ and https://github.com/FrankDrebin893/hojte-audio. The old
  addresses forward to the new ones, and the update check looks for releases at the new address
- Renamed from HØJT to Højte Audio: the plugins are Højte DSP in the installer, its Start menu folder and
  shortcuts, the release notes, the README and the page. The name a DAW lists the plugins under (Hojt Audio), their
  names inside it and the `.vst3` and `.clap` file names are unchanged, so saved projects open as before and an
  update replaces the old install in place.
- The badge spells Højte now: H Ø J T E in one row on the black plate, the Ø still a knob with its orange pointer. It is
  printed in every plugin window, on the page's top bar and favicon, the social image and the programs' icons.

### Guitar Amp

- The effects bank shows each pedal as a small copy of the pedal itself, in its own paint, art, title,
  LED, knobs and footswitch, in one row of twelve, with how many of it are in the chain under it
  (dimmed when it is not in the chain). The pedal you drag out of the bank is the same small copy.
  Clicking, dragging, the counts and Undo work as before.
- Glow, Song, Crack and Spark have a small retune: a touch more top end and air, most on Crack and Song, and slightly
  leaner low mids on Song, Crack and Spark. The Gain
  dial clips as before, and each is as loud as before, within 1 LU
- The built-in cabinets are a little tighter: less box between 200 and 450 Hz, and less boom under 150 Hz, on most of them. 1X15 DEEP and FULL RANGE are as they were. Each is as loud as before, within 1 LU. The amps' own
  cabinets are unchanged
- Rumble, Sharp and Edge are tighter under the preamp (a steeper low cut in front of the clipping) and have a small
  retune with a touch more top end. Rumble has a little less under 100 Hz
  and Edge a little more. Each is as loud as before, within 1 LU
- Wood and Snap keep the notes of a chord further apart. For two held notes at the level a guitar is recorded at,
  their preamps add next to nothing between them: Wood stays that way at every Gain, Snap up to Gain 5, above which
  its power stage starts to round off, still much less than before. Wood's tone controls now sit in front of its
  preamp, as Clear's do. Their tone moved a little: Snap is a touch brighter with less around 200 Hz, Wood's low
  mids are slightly leaner. Both are as loud as before, within half a LU
- The Drive pedal has a voicing, a host parameter "Drive Voicing" with three positions: Soft (the pedal as it was, and
  the default, so no preset or project sounds different), Hard (a sharper knee and a firmer ceiling) and Asymmetric (the
  two halves of the wave clip at different levels, for even harmonics). Each is as loud as Soft. The Drive pedal has a
  More side now: a small icon of three dots at the foot of its face raises a plate with the voicing on it, three
  buttons labelled Soft, Hard and Asym. A Drive dragged onto a slot of its own has the same plate and plays as the
  original does. The voicing is also in the host's parameter list for automation; a preset keeps it, and a project
  saved before opens on Soft. The other pedals show no icon and look as they did.
- One amp or two is a choice on the amp's window now. An Amps icon at the top of the black plate (two small amp
  heads, one or two lit) switches the second amp on and off. With one amp, which is what most presets are, the window shows
  only that amp and its cabinet, centred, and no Blend; adding the second amp moves the first up to make room and
  brings Blend back. The amp's own On switch on the second head is gone, since the icon is it. Nothing about the
  sound changes, presets and projects open in the mode they were saved in, and the second amp's dials, cabinet and
  Blend are as you left them when you switch it back on.
- A MIDI footcontroller changes presets in the standalone amp. Pick the MIDI input in the Settings plate (the new
  MIDI input row, and MIDI channel, Omni to start with; also `--midi-input`), press Apply and the amp starts again
  listening to it. A program change `n` then loads preset `n` (counted from 0) of the bank showing, in the order the
  preset plate lists it, as a click on it does (one undo step in a host); a number past the end of the bank is
  ignored. The choices are kept with the other standalone settings. The Settings plate's rows stand a little closer to
  make room for the two new ones.
- A MIDI footcontroller's pedals turn the amp's knobs and its footswitches switch pedals on and off, in the standalone.
  Press MIDI learn on the Settings plate (the plate closes), click a knob (or a pedal's footswitch), then move the
  pedal or press the switch: that controller is bound to it, and a knob follows it from one end to the other as one
  undo step per move. A footswitch toggles its pedal on a press. Right-click a bound knob to forget it; Escape or
  MIDI learn again ends learning. The bindings are kept with the other standalone settings and come back after a
  restart; nothing is assumed of the controller's numbers, so any pedal and any switch can be learned.
- MIDI learn works in a DAW too. The Settings plate of the plugin has a MIDI learn button of its own under the cabinet
  row (it grows a little to hold it); learn there as in the standalone, and the amp's knobs follow the pedals the host
  sends it, in CLAP and in the VST3 hosts that route MIDI to an effect (the amp opens a MIDI port for it). The
  bindings are kept in the same settings file as the standalone's, so a controller learned in one works in the other.
  Limits: the window must be open for a pedal to move a knob (the window paints only when asked), a program change
  needs a host that sends one (VST3 has none; CLAP rarely does), and the MIDI channel is always Omni in a DAW. A DAW
  can also map any CC to a knob without this, with its own parameter mapping.
- Learning or forgetting a MIDI binding no longer costs the standalone settings. A settings file that cannot be read
  (cut off, edited by hand) is left as it is and the bindings last until the window closes; saving the settings now
  goes through a temporary file and a rename, so a write that is cut off cannot leave half a file.
- The twelve amps have English names, so no name needs a Danish letter. Nothing else about them changed:
  a project, a preset or a saved setting from before opens with the same amp, and the sound is the same.

  | Before | Now |
  |--------|-----|
  | Klar | Clear |
  | Brøl | Roar |
  | Torden | Thunder |
  | Glød | Glow |
  | Sang | Song |
  | Drøn | Rumble |
  | Knald | Crack |
  | Gnist | Spark |
  | Skarp | Sharp |
  | Hvas | Edge |
  | Træ | Wood |
  | Smæld | Snap |

  The factory presets that carried an amp's name carry the new one, too: Glød and Gnist are Glow and Spark, and
  Tung og Klar is Heavy & Clear.
- Two metal presets at the end of the list: Hamre, a tight, thick chug (Thunder with the Drive pedal and the
  compressor on, the gate shut as the note ends), and Fløjl, a big singing lead (Song the same way, for the
  ribbon microphone, which a preset does not store: pick it on the cabinet). No amp, pedal or cabinet changed.
- The tuner no longer throws the metronome and the looper out of step: it hushed the click by switching it off, so
  the click began again on beat one afterwards while the loop had gone on. Its clock now runs on, silent.
- The drawers and the effects bank are drawn whole in a window smaller than full size: their lower rows were cut
  off at the window's foot, with the miniatures standing outside their cards.
- Pick an amp from a drawer. A double-click on an amp's head (clear of its dials) raises a drawer from the
  bottom of the window with a miniature head of each of the twelve amps, its name beside it and an `On Amp 1`
  or `On Amp 2` mark on each one that plays; the amp that plays on that lane is outlined in brass. A click
  on a card picks the amp for that lane, as stepping did, and the drawer stays open so amps can be tried one
  after another. It closes on Close, Escape, a click outside or a second double-click on the head. The
  nameplate's two arrows are gone: it keeps the amp's name and has one chrome button at its right that opens
  the drawer with a single click.
- Pick a cabinet from a drawer. A double-click on a cabinet, or the chrome button on its nameplate, raises the
  same drawer with a miniature of the amp's own cabinet, each of the fourteen built-in ones and each file in the
  cabinets folder, then a card that opens the folder; a click picks it as stepping did and the one that plays is
  outlined in brass. The second amp's drawer has its own and the built-in cabinets only. A cabinet that is
  chosen but missing shows first with a `?`. With more than two rows of cards the mouse wheel scrolls it.
  The nameplate's step buttons are gone, and the folder now opens from the drawer's card, not by a double-click on the cabinet.
- Fuller cabinets: each lane's cabinet is 210 points wide, up from 120, and its choice (the amp's own,
  a built-in cabinet or a file) sits on a nameplate at its foot, with one chrome button at its right that opens the cabinets drawer above.
  The `Cabinet` caption and stepper are gone from the head's lower line. The window's line is 90 points
  wider (3501), so a window of the same size shows the rig about 2.6 % smaller. What plays does not change.
- The looper can record a set number of bars. A new Bars setting on its plate (Free, 1, 2, 4 or 8) fixes the
  loop's length against the click: press Record, the ring fills to a full circle exactly when the loop is
  complete, and recording closes by itself and the loop plays from its first sample, with no second press.
  Free works as before. The plate now carries the click's switch and tempo too, and a Click setting: Always
  (as before) or Rec only, which silences the click while the loop plays and brings it back on the beat after Clear.
- The looper has a count-in. A new Count-in setting on its plate (Off, 1 or 2 bars) plays that many bars of the
  click when you press Record, the ring lights the beats and the plate counts "Count 1" to "Count 4", and
  recording starts on the downbeat that follows. With the click running by itself it restarts at the press, so the
  press is beat one; synced to the host it begins on the host's next downbeat. A second press or Clear takes it
  back. Bars now stands under the Level knob, so the two settings sit either side of the ring.
- The looper has three tracks that play together. Three round tabs (1, 2, 3) at the top of its plate, each with a lamp
  in its state's colour, choose the track that the big switch, Mute, Clear and Level work on. Track 1 is recorded as
  before and sets the length for all. Pressing Record on track 2 or 3 waits for the loop to come round, records one pass
  over what plays (the ring shows the wait and fills as it goes round) and plays by itself; a press during the pass
  ends it early. Each track overdubs, mutes and clears on its own, with a Level of its own (two new parameters, Looper
  Level 2 and 3); clearing track 1 clears all three. The looper now holds three buffers, about 69 MB at 48 kHz.

### Pitch Shifter

- A shifted note keeps the tone of your guitar. The shifter used to move the guitar's own sound (the
  pickup's treble, the body) along with the notes, so six semitones down sounded duller, boomier and
  weaker than the same notes played there: 4 to 6 dB less treble from 1 to 6 kHz and about 4 dB more
  bass under 200 Hz. Now the notes move and the tone stays: over 200 Hz it is measured within about
  1 dB of the same notes played on the guitar. The pitch pedal in the Guitar Amp is the same. Shifting up no
  longer turns thin and fizzy for the same reason.

### Piano viz

- The piano viz is now called Højte Piano (formerly Piano MIDI Visualization): in its window title and
  title bar, its README and its page. The downloads, the `piano-v` release names and the program's file name
  are unchanged.
- A **Stage grand** voicing. Settings has a new **Voicing** row: Natural plays your soundbank as it is, Stage
  grand shapes it like a stage piano's grand (less low-mid, more attack and air, a gentle compressor to even out
  your playing). It sits on top of whichever `.sf2` or `.sfz` piano you have loaded, so no sound is added to the
  app, and it is kept between launches. The metronome click is not voiced.

## 0.5.0

### Installer

- macOS: a package, `HojtDSP-macos.pkg`, puts the plugins in place for every user: you tick which plugins
  and VST3, CLAP or both, and VST3 goes to `/Library/Audio/Plug-Ins/VST3` and CLAP to
  `/Library/Audio/Plug-Ins/CLAP`. It is not signed, so macOS asks you to use Open Anyway in Privacy &
  Security first, and it is untested: nobody has installed it on a Mac yet. The zips of each plugin
  are still there.

### Fixed

- The standalone programs now play at the sample rate the output device runs at, so one started from the
  Start menu with no arguments makes sound on a device set to 44.1 kHz (a Focusrite at its default) and
  not only at 48 kHz. A rate given with `--sample-rate` (or saved in the Audio panel) is still used as it
  is, and a device that cannot take it fails and says which rate it runs at.
- A standalone that could not open any audio device and fell back to no audio at all now says so in its
  window: a red lamp with NO AUDIO under it (on the Guitar Amp right of the settings icon, on a pedal
  over its model number, or between its footswitches on the Glass Bells). Hover it for the reason, and
  in the Guitar Amp click it to open the Audio panel. It is not there when the audio runs, and never in a plugin in a DAW.
- Windows: the standalone programs the installer puts in the Start menu now offer ASIO as a driver beside
  WASAPI and JACK, so an audio interface with an ASIO driver can be chosen in the Audio panel. The
  installed programs had left it out, since it had only been built by hand. The ASIO SDK is built from
  its GPLv3 licence, the same as the plugins.

### Guitar Amp

- The looper snaps to whole bars when the metronome is on: the first press waits for the next downbeat
  and starts recording there, and the press that closes the loop rounds its length to the nearest whole
  bar (at least one, so 1.4 bars is one and 1.6 is two), at the host's tempo too when the click follows
  it. There is no count-in, and the loop keeps its own time and does not follow the host's transport.
  Pressed again before the downbeat, or on Clear, the waiting press is taken back.
- The standalone program's Audio panel now changes the buffer size and the sample rate too, without
  starting the program again when it plays through WASAPI. A new sample rate empties the looper's loop,
  as it does in a plugin. ASIO, and a new driver, still start the program again.
- A new amp, **Træ** (TR-15), on the head's nameplate: it makes an electric guitar sound like an
  acoustic one. Where the other amps have a speaker cabinet it has the body of a guitar, with the low
  mids of a magnetic pickup taken out and the strings' top let through, and nothing in it distorts. Two
  notes held together come out as those two notes, with nothing between them, at the level a guitar is
  usually recorded at and anywhere up to Gain 7.5; past that it starts to round off the hardest
  strums. It looks the part: honey-coloured spruce, a dark wood panel and gold knobs. Two factory
  presets come with it, Gran (strummed chords) and Lejr (fingerpicking with the compressor and a longer
  hall). It is the one amp that follows the guitar's level dB for dB, so a quieter guitar is quieter
  through it than through the others.
- Four more built-in cabinets, fourteen in all, for the clear and bright sounds the others did not have:
  - `1X12 CLEAR`: one 12" in an open back, a lean low end, the pick's edge forward and an open top, for a
    clean bridge pickup
  - `1X10 SNAP`: one 10" in a small, stiff box that snaps instead of honking, for funk and picked parts
  - `2X12 CHIME`: two 12"s in an open back, a full low end, scooped low mids and a chime high up
  - `FULL RANGE`: a woofer and a tweeter as in an amp for an acoustic guitar, 60 Hz to 12 kHz. It does not
    hide the fizz of a distorted amp, so it is for clean sounds
- A new amp at the end of the Amp stepper (and the second amp's): Smæld (SM-20), a clean amp with
  a snap. Bright, tight and quick, for single coils and chords where every string and the pick on
  it should be heard. It stays clean all the way up the Gain dial, which adds level more than
  grit, keeps the low end short so nothing booms under a chord, and its power stage leaves two
  notes played together apart, where the other amps blur them a little. Its own cabinet is one
  12" in an open back with the top let through. Its head is butterscotch with a silver cloth, a
  black panel and chrome knobs. Two factory presets: Knips (the clean snap with a small room) and
  Kvik (a compressor, a short slap and a room, for quick picking). The other amps sound exactly
  as they did, and projects keep their amp.

### Bass Synth

- Metal no longer turns low notes into a buzz. Its distortion used to work on the note itself,
  which made the same square, synthetic tone of every low note, most of all in fast lines on the
  lowest strings. Now the note stays clean and the distortion works on the string's harmonics and
  the pick over it, so a riff sounds like a string being played: clearer, with more of each note's
  attack. Drive and Tone have the ranges they had; a project that uses Metal sounds different.
- Low notes growl like a wound string, where their top used to buzz. A real bass string is stiff,
  so the upper part of its sound runs slightly ahead of the rest and never repeats exactly; ours
  did that only in the lower part, and the top came as one click every time the string went
  round, like a synth's pulse wave. Now the top is spread as on a string, most of all on the two
  lowest strings and in Metal. A note played up a string is also a little more wiry than the
  same string open, as it is on an instrument. Every note sounds slightly different from before.

## 0.4.0

### Update notice

- A quiet line of label tape in every plugin's window and standalone program says when a newer
  version is out: "0.4.0 IS OUT", a DOWNLOAD that opens the download page in your browser, an OFF
  that turns the check off for good, and a cross that closes the line until the next version.
  Nothing downloads by itself, nothing pops up, and the line is not there when you are up to date.

### Installer

- Windows: one installer, `HojtDSP-Setup.exe`, puts every plugin in place for the whole machine: VST3
  in the common VST3 folder and CLAP in the common CLAP folder. You tick which plugins and which
  formats you want, a newer installer goes over an older one and your projects keep their settings,
  it asks to close a running DAW, and Windows lists it under Apps with an uninstaller. It is not signed
  yet, so Windows may ask you to confirm. Every release now has a `SHA256SUMS.txt` to check a download
  against. The zips of single plugins stay.
- Windows: the installer also offers each plugin's standalone program (a window of its own, no DAW
  needed), with a Start menu entry in the folder HØJT DSP and the HØJT badge as its icon. They play
  through WASAPI; ASIO stays a build by hand for now.

- Linux: `HojtDSP-linux.zip` holds all six plugins, VST3 and CLAP, with an `install.sh` that copies
  them to `~/.vst3` and `~/.clap` (`--only <plugin>` for one, `--ask` to be asked before a file is
  replaced, `--uninstall` to remove them). The zips of single plugins stay. The Linux build is still
  untried in a DAW.

### Pitch Shifter

- The Pitch Shifter is new inside: chords come out as chords now, a long note rings on without
  turning robotic, and the level you put in is the level that comes out. Before, it cut the sound
  into pieces one note period long and joined them, which only works for a single clean note;
  now it moves every overtone of what you play on its own.
- The delay no longer depends on the note. It is the longest of 5, 11, 21 and 43 ms (at 48 kHz, a tenth more at 44.1 kHz) that fits
  under Max Latency: 11 ms at the default of 15 ms, and 5 ms for anything under 11. A longer one is
  a little cleaner on single notes; chords are fine at every setting, so there is no need to turn
  it up for them any more.
- Smoothness is now the length of the crossfade when the shift is switched on or off.
- It uses more of the computer than before: 3 to 4 % of one core while it shifts (twice that on
  a stereo track), and nothing at 0 semitones or in Bypass.
- For the page at release: the row of Max Latency ("The longest the delay may get. Low E needs
  12 ms, chords are cleaner at 25 to 30 ms") becomes "The delay: 5, 11, 21 or 43 ms, the longest
  that fits. Longer is a little cleaner"; Smoothness becomes "Length of the crossfade when the
  shift is switched on or off"; the tip "Single notes are cleanest. For chords, turn Max Latency
  up to 25 or 30 ms" goes.

### Piano viz

- The piano viz tells you when a newer version is out: once a day, when it starts, it asks GitHub for the
  newest piano release, and if there is one it shows a small line in the title bar ("Version 1.2.0 is
  out") with a Download link. Nothing but that one request is sent, and a failure is silent. "Turn off"
  on the line, or View, Check for Updates, stops the check for good; the cross hides the line until the
  next launch.
- The page's download buttons for the piano viz now open this repository's piano releases, where they
  opened the old repository's version 1.0.0 zip until the page had read the newest release.

### Guitar Amp

- A looper on the strip, beside the metronome: record a phrase, close the loop and play over it,
  overdub more, mute it or clear it. Its plate is a footswitch standing in a ring of 32 lamps that is
  the loop (the ring fills red while it records, then a lamp goes round, green playing and amber
  overdubbing), with the state printed in the ring and what the next press does under it, Stop (Mute
  while the loop plays) and Clear on the left and a Level knob on the right. The icon on the strip has
  a lamp and a switch that is the same press. It records what you heard, after the amp, cabinet, delay
  and reverb and before the click; a loop is not saved with a project and Clear or reloading the plugin
  empties it. Closing the loop on a bar of the metronome and starting on its downbeat come next.
- The standalone program's Audio panel changes the input and output device and their channels without
  starting the program again when it plays through WASAPI: Apply and the sound blinks for a moment, while
  the window, the preset and everything open stay as they are. A device that will not open says so, and
  the old one plays on; one that gets no answer in 10 seconds says so too. ASIO, and a new driver, buffer
  size or sample rate, still start the program again.
- The Pitch pedal has the Pitch Shifter's new insides: chords, long notes and the level hold
  up through it. Tracking sets its delay the same way, 11 ms at the default whatever the note.
- The standalone program no longer stops with a buffer-size error when it plays through WASAPI.
- Windows: the standalone program comes back after a change of driver, buffer or sample rate in its
  Audio settings, instead of leaving an empty window that never closes.
- The standalone program's icon in the taskbar, the title bar and Explorer is sharp at every size: the
  HØJT badge is drawn afresh for each, and the smallest (16 and 24 px) show a dark plate, a cream frame
  and the H instead of four letters gone to mud.
- The strip across the top of the Guitar Amp is slim now, and shows only what you need all the time: the
  input meter with the Input gain beside it, the preset name, and the output knob with its meter and
  the Clip lamp, with the jacks, the model number and the logo at its ends. The Bank and Preset
  arrows, Save, the metronome's controls, the tuner and the On button are gone from it. The Input
  gain moved here from the Gate pedal, which has Thresh and Release now.
- A click on the preset name opens a plate under it with the banks, the presets, a new bank, and
  at its foot the name of the preset with Save and a Folder button. A preset name can hold spaces
  now, also in REAPER, where the space bar did not get through.
- The metronome, the tuner and the settings are icons in the middle of the strip. The metronome
  and the tuner have a lamp and a switch beside them; the metronome's tempo, sound and the rest
  open on a plate from its icon, and the tuner's display still takes the place of the preset name
  while it is on. The settings plate holds the cabinet files and, in the standalone program, the
  audio device (it was the Audio button). One plate is open at a time, and it closes on a click
  outside it, on Escape, or on its icon.
- The Guitar Amp's window is one line in signal order that follows its chain: a gate, the
  effects before the amps, the amps with their cabinets, the effects after, every one at full
  size. A project from before looks as it did. The window is dragged to any size now (no fixed
  proportions): the line is scaled to fit down to half size, and a longer line scrolls sideways
  with the wheel or the bar along the bottom, while the strip stays and stretches with the
  window. An effect can still be dragged by its name to another place, across the amps too.
- The window is lower, the pedals and amps keep their size. The On button is gone from the
  window; the host's own bypass still works.

- The Guitar Amp's effects are added and taken out on the line itself. Move the pointer into a gap
  between two effects and a plus appears (and one at the end of the line); click it and the effects
  bank rises from the bottom of the window with a card for every effect. Click a card to add that
  effect there, or drag a card into any gap and a place opens for it, with the others making room;
  let go over the bank and it goes back. The bank closes on a click outside it, on Escape or on its
  own handle. A cross on the corner of the effect under the pointer takes it out of the line, its
  settings kept: the bank rises with a note and an Undo, and putting the effect in again brings its
  settings back. An effect taken out is switched off. A line with no effects shows a dashed place on
  each side of the amps that says so, and with sixteen effects the plus says the line is full.
  Today the amp plays one of each effect, the one on its own place on the line; a second Delay (or
  any effect that is not on its own pedal's place) can be added, set and saved, but is silent until
  the amp plays every effect on the line.

- A Guitar Amp preset is the whole chain now. Save writes the effects on the line, their order,
  the amps and every knob of them into the preset file (a new `chain` line, and a line for each
  effect that is not on its own pedal's place), and loading a preset replaces the whole line with
  it. The settings of an effect the load takes out are kept, so putting that effect in again
  brings them back, and the amp the load leaves remembers its dials as before. The preset name
  shows its star once the line itself has changed. Every factory preset and every preset you saved
  before loads and sounds exactly as it did, as twelve pedals in its order.

- The Delay and the Reverb can be dragged in front of the amp too, like the Fuzz and the Comp:
  the amp plays the repeats and the tail, which is a different sound from the same effect behind
  the cabinet. In front they are one channel; behind the cabinet they are stereo and sound exactly
  as before. Their place is saved with the project.

- The Drive, the Pitch shifter and the Wah can be dragged behind the cabinet too, so every pedal
  stands on either side of the amp. Behind the cabinet they are stereo: the Drive clips at a raised
  sample rate like the Fuzz does there, and a Drive behind the cabinet no longer pushes the amp
  (it is a different sound from the same pedal in front). In front of the amp they sound exactly
  as before. Their place is saved with the project.

- The host's parameter list of the amp now ends with 96 generic ones, Slot 1 On, Slot 1 Knob 1 to
  Slot 16 Knob 5, for the effect chain that is coming to the window. They are what an effect
  plays from when it stands on a slot that is not its own pedal's: a second Delay, or a Reverb on
  the slot of the Wah. Each knob goes from 0 to 10 and means what the same knob of that effect's
  own pedal means (Knob 1 of a Delay is Time, Knob 2 Feedback, Knob 3 Mix, Knob 4 Sync, Knob 5
  Note), the Gate can be a block too (in front of the amp, Thresh and Release), and a chain
  holds up to two blocks of a kind. Nothing in the window puts such a block in the chain yet.
  A pedal that the chain does not hold is no longer played, whatever its own switch says.
  Nothing else changes: projects and presets from before open with the same pedals in the same
  order, and sound exactly as they did.

- Four new amps on the Amp stepper (and the second amp's), after Drøn, each with its own cabinet,
  head and two factory presets: Knald (KN-45), a thick, warm, slightly woolly mid-gain rock amp that
  breaks up from Gain 4, sags and goes fuzzy-warm past Gain 6; Gnist (GN-45), the bright, chimey
  mid-gain take with a bright lift that works at low Gain; Skarp (SK-100), a crisp, tight modern
  high gain with a firm low end, thick compressed saturation, a clear bite around 3 kHz and a
  steep top; and Hvas (HV-100), a dense, mid-heavy hot-rodded high gain with a looser low end and
  the pick attack left in. A project from before keeps its amp, and the new amps start at their
  default dials. The six old amps sound exactly as they did.

- The standalone program on ASIO (tried on a Focusrite): input now reaches the amp, the Audio
  panel opens without freezing the window, Apply starts the program again instead of hanging, a
  buffer size the driver does not offer is brought into its range, and the window and exe wear
  the HØJT badge instead of Windows' default icon.
  The program now opens only the interface's channels it uses, so other programs keep their sound.
- The standalone program's Audio panel has two more rows: Input channels and Output channels,
  which pick the pair of the interface's channels (1-2, 3-4...) the amp listens to and plays on
  (the other outputs stay silent), kept with the other choices and put back to 1-2 when the
  device changes. A Test tone row sounds a quiet 440 Hz tone on the chosen outputs at once, to
  find which of them you hear; it goes off when the panel closes.
- On Windows a build with ASIO offers it as a driver beside WASAPI and JACK, for the low latency
  of an audio interface's own driver. The downloads are not built with it yet.
- A wah pedal, the amp's thirteenth, on the board in brass paint with a waterfall printed on it: a
  resonant band-pass that sweeps from 350 Hz (heel, woofy) to 2.2 kHz (toe, thin and vocal). Its
  rocker is a tall slot with a ribbed chrome treadle, toe at the top and heel at the bottom: drag
  the treadle or the slot, Shift for fine, double-click for the middle; a controller or an
  expression pedal mapped to Wah Pedal in the host moves it too. Beside it Bite (`wah_q`, 0 to
  10, 5) narrows the peak and Sens (`wah_sens`, 0 to 10, 5) sets how far a loud note opens the
  pedal in Auto, the Auto button (`wah_mode`, Pedal or Auto) lets the playing sweep it instead
  of the hand (the rocker's label then says Rest, since the treadle is where it comes back to),
  and the footswitch (`wah_on`) switches it. Auto: a harder pick opens it further and it falls
  back in a fraction of a second. It stands in front of the amp, after the Pitch pedal and ahead
  of the Fuzz, and can be dragged anywhere in front of the amp (not behind the cabinet); a
  project from before opens with it off and in its place, and switched off it changes nothing
  in the sound. The window is one pedal wider (3411 px, size stored under `editor-state-rig11`),
  so a project saved with the older size opens at the new one.
  The page lists the wah and says how to map an expression pedal to the rocker in Reaper;
  its picture of the amp comes with the release.
- The standalone program reads a stereo input channel by channel; before, the two channels'
  samples could land in the wrong halves of the buffer.

### Shimmer Pad

- A sustain pedal. The Shimmer Pad answers MIDI CC 64 (any channel; 64 and up is down): while it is
  down, a key you let go keeps sounding at full, and when it comes up those keys fall with the
  Release time, as on a piano. Keys still held by a finger at that moment stay held. A new Hold
  footswitch on the pedal does the same without a MIDI pedal, and a Hold switch left on is not undone
  by a pedal that is lifted. All notes off lets go of everything. Nothing changes until the pedal or
  the switch is used, and the new `hold` parameter leaves every saved project as it was.

### Shimmer Pad and Glass Bells

- The mod wheel (MIDI CC 1) shapes the sound while you play. In the Shimmer Pad it opens the filter
  by up to two octaves and lifts the shimmer by up to 30 points (never past the Shimmer Level
  knob's own top, and with the Shimmer switch off it adds none). In the Glass Bells it raises
  Brightness: a full wheel gives the glass of the knob at the top, whatever the knob says, to
  each bell struck while it is up; a bell already ringing keeps its glass. A fast move makes no
  zipper noise, the knobs do not move, and with the wheel at 0, as in every project from before,
  the sound is exactly what it was. The page lists the wheel among what the two instruments
  respond to with the release.

## 0.3.0

### Guitar Amp

- The tuner display shows its unlit lamps brighter and stands a little taller

### Site

- A "Donate" key in the top bar and a donate band above the footer link to Ko-fi on every page.
- The plugins' page opens on the Guitar Amp across the page with the five stompboxes on a board
  under it, each a link to its section. The clips of each plugin play in one audition deck
  (a footswitch, a display with a scrub bar, tabs to pick the clip) instead of the browser's grey
  players, and the downloads are one table of six plugins by three systems at Install, said
  once, instead of a block in every section.

### Resources

- The Guitar Chord Atlas has eight more chord types (m6/9, maj7♯5, 9sus4, 13sus4, m9♭5, 9♯5, 9♭5
  and 7♭13, 42 in all) and, on every chord, more voicings: shapes rooted on the 3rd string and
  inversions with the 3rd, 5th or 7th in the bass, and more open shapes. A Voicings switch
  shows All voicings or the Essential shapes only. `scripts/check-guitar-chords.js` plays every
  fingering in all 12 keys against its chord and the hand

### Every plugin

- The plugins have a name of their own, HØJT DSP, on the page and on the releases. The DAW
  still lists them under Hojt Audio, and projects open as before. The page also links the
  Piano MIDI Visualization, a free app for practising piano, which now lives beside them
- The plugins' page moved to https://hojte.net/hojt-audio/dsp/. The old address is now a page
  for both HØJT DSP and the piano viz, in one look, and its old links to a plugin still land on it
- A window that sits still costs next to nothing: it is drawn again only when something in
  it changes (a knob moved, automation, a lamp, a meter, the tuner), not with every frame of
  the screen. An idle Guitar Amp took up to two thirds of a CPU core and now takes a few percent of
  one; the other windows went from about a sixth of a core to under two percent. Nothing in the
  sound or the look changed

### Drum Synth

- A Human knob (0 to 100 %, 0 % by default) so a part drawn on a grid sounds played. Turned up,
  every hit is a little louder or softer (up to 15 % at full) and a little late (up to 8 ms at
  full, most of them within a few ms), by a different amount each time, so a repeated hit is
  never a copy of the one before. A kick and a crash that arrive together stay together, and a
  hit is never early, so the plugin still adds no latency. The same part renders the same way
  every time. At 0 % the sound is exactly what it was, and the pedal's top row is now five
  knobs, Human at the right
- The Jazz kit's cymbals are dry and defined: every ride stroke is a clear ping over a quieter,
  even wash, and the hats and crashes keep their sizzle without the swirl of beating tones. They
  are a little darker, and the ride bell is rounder. A project on the Jazz kit sounds different;
  Rock, Metal and Groove are as they were

### Bass Synth

- A clearer, less synthetic bass (#167): the sine under the string sits under it instead of being
  half of the note (Sub 15 % by default, and the same Sub knob value is quieter than before), the
  pick and pickup sit at fixed distances from the bridge so the tone changes up the neck, a
  cabinet is built into both voices, and the string is stiff so its upper partials run sharp
  like a wound string's
- A note played by a hand: the string has a second plane, a little quieter and slightly sharp of
  the first, so a held note breathes slowly and its decay is not one smooth line. On Groove the
  finger lands with a knock and a touch of noise; on Metal the pick's click is now a scrape
  that swells and dies in a few milliseconds; and letting go of a note makes a faint tick of
  the fretting finger, about 40 dB under the note. A saved project sounds a little more alive,
  about 1 dB quieter than the milestone before it, and no knob or parameter changed

### Guitar Amp

- The Guitar Amp window now scales with the screen when it opens (up to the full 3204 x 650 px on
  a wide screen, 1762 x 358 px on a 1920 x 1080 screen, down to 1282 x 260 px on smaller laptops),
  and a handle in the bottom-right corner resizes it between 40 % and 100 % with the proportions
  locked. The size is saved with the project (`editor-state-rig10`), so the window reopens where
  it was left while staying inside the current screen.
- The red strip across the top of the Guitar Amp is redone. Its controls now stand on dark wine module plates, one for the input meter, the bank and preset, the metronome, the output, and the On switch, so every caption is cream on near-black and easy to read. The bank, preset and tempo displays and the tuner are now flat dark glass with a crisp white readout instead of amber dots, and they are smaller; the metronome's controls and the plates have room between them. The lightning and the dotted clouds are gone; the lacquer has a fine brushed grain and a thin pinstripe instead.
- A new pedal on the Guitar Amp's board, EQ, to shape the tone before or after the amp: Low and
  High (shelves at 100 Hz and 4 kHz) and Mid, a bell whose centre Freq sweeps from 200 Hz to
  5 kHz, each up or down by 12 dB (5 is flat). It starts off and flat, stands behind the
  cabinet in front of the Delay, and can be dragged in front of the amp like the Fuzz, Comp and
  modulation pedals. A player cuts mud before a high-gain amp or lifts presence after the
  cabinet. Off, or with every dial at 5, the sound is bit for bit what it was; the factory
  presets leave it off. New parameters `eq_on`, `eq_low`, `eq_mid`, `eq_freq` and `eq_high`, last in
  the list; a project saved before the pedal opens with it behind the cabinet, off. The window is
  one pedal wider (3204 px, size stored under `editor-state-rig8`), so a project saved with
  the old size opens at the new one
- The strip's displays look like modern LEDs: the bank, preset, tuner and tempo readouts are made
  of flat amber bars with sharp ends instead of a dot matrix with a glow, in black glass with a
  thin frame. The lightning of the print is calmer and thinner, one bolt at each end in the
  gaps, and nothing of it shows behind INPUT, OUTPUT, TUNER, STEREO OUT or MODEL any more.
  No sound or parameter changed
- The Guitar Amp's metronome click can have a signal of its own. A new Click out stepper in the
  metronome cluster picks Mixed (as before: the click is added to the amp's output, and
  existing projects sound the same) or Separate: the click then goes only to a second stereo
  output named "Metronome", which the DAW can route on its own, and the main output carries the
  amp alone. Presets never touch it. In the standalone program there is no such output, so the
  stepper is not shown and the click is always with the amp; a DAW that leaves the output off
  gets it mixed in too. New control:
  `metronome_out`, last in the parameter list. Also: a click still ringing stops when a synced
  DAW is stopped, and the plugin stays awake while Metro and Sync are on, so a DAW that sleeps
  idle plugins still hears it when the song starts. The strip's gaps are a little narrower; the
  window is the same size
- The Guitar Amp has a metronome for practice, in a cluster on the strip between Save and
  Output. The Metro switch starts it, a lamp flashes amber on each beat and cream on the first of
  the bar, and the click goes on top of the finished sound, so the amp never distorts it and the
  Output knob and On switch leave it alone (the tuner silences it). Tempo is 40 to 300 bpm: drag
  or scroll the display, press its buttons, double-click it for 120, or tap the Tap button.
  Meter picks 2/4, 3/4, 4/4 or 6/8 (six eighths), Sound picks Woodblock, Beep or Click, and the
  Volume knob goes from -60 to 0 dB (-12 to start). Sync follows the DAW's tempo and position
  and is quiet while the DAW is stopped. It runs on its own clock in the standalone program.
  New controls: `metronome_on`, `metronome_bpm`, `metronome_sync`, `metronome_time_sig`,
  `metronome_volume`, `metronome_sound`. Presets leave them alone. The strip's controls stand
  closer together to make room; the window is the same size
- The Guitar Amp standalone program has an Audio button on the strip, between the output meter
  and the Clip lamp. It opens a panel to pick the driver, the input and the output interface,
  the buffer (64 to 512 samples) and the sample rate (left unset, the host's own), and Apply
  starts the amp again on them once the window has closed. A saved choice that does not open
  is set aside (`.bad`) and the amp starts on the defaults.
  The choices are kept in `amp-standalone.json` in the `Hojt Audio` folder of the system's
  settings (`%APPDATA%` on Windows), so the next launch needs no command line, and the
  input is the machine's default input instead of none. Arguments given at launch still win.
  Only the drivers nih-plug's host has are offered (WASAPI on Windows, CoreAudio on macOS, ALSA
  on Linux, and JACK); ASIO is not among them yet. In a DAW nothing changes.

- A Pitch pedal, in front of the amp: shift the guitar up or down by whole semitones, an octave
  either way, for drop tunings (-2 drop D, -4 drop C, -5 and -7 baritone) or a harmony,
  without another plugin in front of the amp. Four controls on an orange stompbox with the
  midnight sun on it: Semitones (-12 to +12, 0 in the middle, a double-click returns to 0),
  Blend (0 to 100 %, the guitar as it comes in to the shifted guitar alone, 100 % to start),
  Tracking (2 to 50 ms, 15 ms to start: how far behind the shifted guitar may fall, which is
  the longest note period that splices cleanly, 12 ms on a low E) and the On switch. It is the
  Pitch Shifter plugin's algorithm and can be dragged anywhere in front of the amp, but
  not behind the cabinet; it starts first, just after the gate. Off it costs nothing and the
  sound is untouched to the bit. On it adds latency while it shifts, about one period of the
  note (4 ms at -12 and 7 ms at +12 on a low string at Tracking 15 ms) and about 0.4 to 4 %
  of a core. New parameters Pitch, Pitch Semitones, Pitch Blend and Pitch Tracking; projects
  and presets from before open with it off, and a preset switches it off. The window is
  wider by one pedal, so a saved window size is forgotten once
- A second amp can play beside the first, each through a cabinet of its own. The guitar goes
  through the pedals in front of the amp, then splits: each amp plays through its own head and
  its own cabinet, and Blend mixes the two, 0 the first amp alone and 10 the second alone.
  The pedals behind the cabinet work on the mix. The stack in the window is now two lanes,
  one per amp: a head with its cabinet beside it, the first above the second, meeting at a black
  plate with Blend as a crossfader between Amp 1 and Amp 2, then Mic, Res, Mic Type, the
  output and the Cab switch, which act on both. Amp 2 has its own nameplate, its own six dials
  and an On switch; each lane has its own Cabinet stepper: the first amp's goes through its own
  cabinet, the ten built-in ones and the player's files, the second's through its own and the
  built-in ones (a new `cabinet2` in the project, and in a preset file; a file of the player's
  stays the first amp's). Blend keeps the level even between a heavy amp and a clean one.
  With Amp 2 off nothing changes in the sound, the cost or any preset, and projects and
  presets from before open with it off. Both amps on cost 4 to 5 % of a core at 48 kHz. The
  window is 250 px wider, so a saved window size is forgotten once
  In the host's parameter list: Amp 2 (on or off), Amp 2 Model, Amp 2 Gain, Bass, Mid, Treble,
  Presence and Master (0 to 10, 5 to start) and Amp Blend (0 to 10, 5 to start). The page gets
  a line about the second amp and a new screenshot at the release
- A new factory preset, Tung og Klar: Torden under a clean Klar at Blend 4.0, the tight rhythm
  of Stram with a glassy body under it
- Louder, so the guitar sits with the drums and the bass: every amp and factory preset is now
  matched for a guitar recorded with room to spare (-30 dBFS RMS, peaks around -12 dBFS), where
  every preset is heard at about -13 LUFS, the leads a little over the rest. The same guitar
  comes out 4 to 6 dB louder through the clean presets (Glas, Varm, Tåge, Puls, Pejs,
  Kobber...), 1 to 4 dB through Rav, Glød and the ones that clip, and the leads Flamme, Lyn,
  Sus and Sværm stay about where they were. To keep their peaks in, the clean amp holds hard pick attacks a little
  harder than before. A guitar recorded very hot (-18 dBFS RMS and up) can now light the Clip
  lamp on a clean preset: turn Input down until it stays dark. Saved projects and presets keep
  their dials and are louder with them
- The Delay can follow the song's tempo. A small Sync button right of the Mix knob, with its
  LED above it, turns it on: the Time knob then picks a note, 1/4, 1/8 dotted, 1/8, 1/8
  triplet or 1/16 (`1/8 .`, `1/8 T` on its tape), and the repeats land on the beat in the DAW
  and follow when the tempo changes (between 20 and 1000 ms, so a 1/4 under 60 bpm stays at
  1000 ms). Off, Time is milliseconds as before and keeps its setting. New parameters Delay
  Sync (on / off, off) and Delay Note (default 1/8 dotted). A project or a preset from before
  opens with Sync off and sounds as it did; the factory presets keep it off. The standalone
  follows its own tempo (120 bpm, or what `--tempo` says)
- Typing a preset name after Save now works in REAPER (and in any host that takes the keys of a
  plug-in window for its own shortcuts): the letters never reached the amp before, while the
  same window worked on its own. It now tells the host that it wants every key while a name is
  being typed
- The window's look follows its new width. Every pedal in the row is now the same size, so the
  row fills the window with an even gap between pedals and the cables between them, and the
  narrow pedals (Comp, Chorus, Phaser, Flanger, Tremolo, Fuzz) are as wide as the rest, their
  knobs and pictures spread to fit. The strip across the top is used evenly: the meters, the
  Bank and Preset displays, Save, Output, Clip, On and Tuner stand in one row with the same gap
  between them, and no big empty space is left in the middle
- The Bank and Preset displays are now built-in LED displays: a dark recessed window with
  amber dot-matrix letters, and the unlit dots faintly showing. They hold more (up to 15
  letters of a preset's name), and the name you type after Save appears in the same display with
  its caret. The tuner is on the same kind of display, with its needle of lamps in amber
- Two more amps join the four at the end of the Amp stepper: Sang, a smooth, compressed
  singing lead (model SG-60) with the mids pushed forward and the top rounded off, and Drøn (DR-80), a big, loose and
  dark amp that lets the low end through and sags under hard playing. Each has a cabinet and a
  head of its own (Sang deep blue with brass, Drøn dark green with dark wood) and two factory
  presets (Sang: Solo, Kor; Drøn: Tung, Ørken). A project keeps the amp it had
- A preset is named every time it is saved: Save makes the Preset display take a name, which is
  typed on its tape (enter or a second press of Save keeps it, escape drops it). The name starts
  as the name of the preset you loaded, so enter writes over it and a new name makes a new
  preset. The name is the file's name, with a number added if it is taken, and it is what the
  Preset display shows when the preset is loaded. Leave it empty and the preset is named after
  the one it started from. In a DAW the letters now reach the tape: before, the window never
  held the keyboard for it and nothing could be typed
- Two more microphones join Dynamic, Ribbon and Condenser at the end of the Mic Type stepper:
  Close (CLO), dark and close, with the low end pushed up, the top shut and a bite left in the
  upper mids, and Air (AIR), bright and thin, with the top opened wide and the lows let go. A
  project keeps the microphone it had
- The window is about 30% wider (2535 x 650, from 1950 x 650). The strip across the top has the
  room: its left controls stay where they were, the right ones stay at the right edge, and the
  space opens between them. The pedals and the amp keep their size, with wider gaps between
  them. Nothing in the sound changed
- The big cream GUITAR AMP banner across the middle of the amp head is gone; the dials and the
  Amp and Mic row stand where they did, on the bare paint
- A Fuzz pedal joins the board, in ember red with a geyser on it: thick, saturated fuzz that
  sustains and breaks up as a note dies. Fuzz (0 to 10) sets how hard it clips, Tone (0 to 10)
  goes from dark and woolly through scooped mids to thin and biting. It has no Level knob: it
  is about as loud as switched off at any setting. It stands first on the board, in front of
  the amp, and can be dragged anywhere, also behind the cabinet. Two new presets play it: Mose
  (Brøl, doom) and Sværm (Glød, a fuzz lead with delay). Projects and presets from before open
  with it off
- A new layout: every piece stands on one line in the order the sound goes through it, the
  Gate, the pedals in front of the amp, the amp's head on its cabinet, the pedals behind it,
  with patch cables and couplers from one to the next. Drag a pedal across the amp and the
  cables follow it. The presets, tuner, meters, Output, On and Tuner are on a slim strip across
  the top; the amp's dials and the Amp display are on the head. The Cab pedal is gone: Speaker,
  Mic Type, Mic, Res and the cabinet's switch are on a plate on the cabinet. The window is
  1950 x 650. Nothing in the sound changed
- Each of the four amps has a head of its own: Klar in ivory with a chrome panel, Glød in
  tweed with a wooden panel and cream knobs, Brøl in black with a brass panel and gold knobs,
  Torden in black with steel mesh, red piping and a black panel. Pick the amp on the nameplate
  across the grille, with its buttons or a click on the name; the head changes at once and the
  dials come back as each amp had them. The jewel lamp on the panel is lit while the amp is
  On. Nothing in the sound changed
- The cabinet under the head looks as the cabinet that plays: each amp's own (Klar's ivory
  1x12, Glød's tweed 2x12, Brøl's black 4x12 with white piping and chrome corners, Torden's
  4x12 with steel mesh and steel corners), each of the ten built-in cabinets with its own
  covering, grille and speakers, and a plain grey studio cabinet for a file of your own. A file
  that is gone or cannot be used shows the amp's own cabinet, which is what plays. The cabinet
  keeps its size and its controls stay where they are. Nothing in the sound changed

- Loading a preset or switching the amp is one step of the host's undo: in REAPER one Ctrl+Z
  puts the whole sound back, every dial, switch and the amp, instead of one knob at a time

- Ten built-in cabinets to play any amp through, picked on the cabinet's Speaker display
  between the amp's own (`OWN`) and your own files, each with a sound of its own:
  - `1X10 SMALL`: one 10" speaker in a small box, hardly any low end and a boxy honk
  - `1X12 OPEN`: one 12" in an open back, soft lows and a glassy top
  - `2X12 OPEN`: two 12"s in an open back, warm and full, with a sweet chime
  - `4X10 CRISP`: four 10"s, tight lows, deeply scooped mids and a bright, hard top
  - `4X12 MID`: four 12"s in a closed box, old style, thumping lows and a thick honk
  - `4X12 TIGHT`: four 12"s in a closed box, modern, a tight thump and a sharp edge
  - `1X15 DEEP`: one 15", deep and round with a soft top
  - `1X8 TINY`: one 8" in a small open box, no low end and a nasal, radio-like honk
  - `2X12 PUNCH`: two 12"s in a closed box, a firm low end, a thick low-mid box and a bright sizzle
  - `4X12 HEAVY`: four 12"s in a big closed box, a huge deep low end, a thick honk and a dark top

  A cabinet you pick stays when you change amps, and the Mic and Resonance dials work on it
- Your own preset bank: the Save button beside the Preset display keeps the sound as it
  stands, with the pedal order, the microphone and the cabinet. After a factory preset it
  makes a new preset named after it (`GRUS 2`); after one of your own it saves over it. They
  are files in `Documents/Hojt Audio/Presets`, which a double-click on the Preset caption
  opens: rename, copy, delete or share them there
- Preset banks, and a list to pick from: a click on the Preset display drops a list open with
  the banks on the left and the presets of the bank you click on the right, and a click on a
  preset loads it. `FACTORY` holds the built-in presets and `MINE` the ones you have saved so
  far. A new Bank display left of the Preset display says which bank you are in, and its arrows
  go round them
- `+ NEW BANK` at the end of the banks makes one of your own: type a name on its tape, `JAZZ`
  for one, and press enter — or click it again and take `BANK 1`, and rename the folder later.
  A bank is a folder in `Documents/Hojt Audio/Presets`, so you can also make one there, and
  move a preset from one bank to another by moving its file
- The Preset arrows now step through the bank you are in and come round in it, instead of
  running on from the factory presets into your own. Save keeps the sound in the bank you are
  in — in `FACTORY` it goes to `MINE`, as before — and the Preset caption opens that bank's
  folder, where you can move a preset from one bank to another

### Bass Synth

- Both voices sound like a bass through a pickup, not a synth. The top of a note fades soon
  after the attack while its low end keeps ringing, on low notes as on high ones, so the low E
  no longer rings with a clang. A fingered note on Groove has the growl of a pickup near the
  bridge, and a picked note on Metal has a firm attack
- No two notes in a row are the same, as when a person plays: each is plucked a little nearer
  to or further from the bridge, a little softer or sharper at the edge, and a hard pluck starts
  a few cents sharp and settles to pitch within a fraction of a second. A note played again
  while the last one still rings lands on the moving string instead of cutting it off. Fast
  repeated notes sound played, not looped, at the same level as before
- Metal's distortion is hot on the attack and cleans up as the note rings, so the top of a held
  note dies with the string instead of ringing on through the drive as a metallic clang, and
  the drive no longer holds a note up longer than the string rings
- The sine under the string (Sub) starts in step with the string's own low end and dies with
  it, so a held note stays a string to the end instead of turning into an organ tone
- On Metal the clean lows and the distorted mids now meet without a hollow between them
- The sine under the string is less than half as loud as it was at the same Sub, and sits under the
  string instead of being half of the note, so the note is a string you hear clearly rather than
  a sine with a pluck on it. Saved projects get this too, at the Sub they were saved with
- The string is plucked and heard at fixed places from the bridge, as on a real bass: each note
  is played on the highest open string at or below it, so each fret has a colour of its own,
  rounder up the neck, instead of every note having the same hole in its tone
- A bass cabinet behind both voices gives the note body in the low mids, definition from a
  presence rise, and stops where a bass speaker stops. The voices are about a decibel quieter
  than before, with more attack
- The voices' own settings changed to suit the new sound: Metal is Drive 40 %, Brightness 60 %,
  Tone 2600 Hz, Sub 15 % and Sustain 3 s, Groove is Brightness 54 %, Sub 15 % and Tone 1400 Hz. The knobs and
  their ranges are the same, and a saved project keeps its knobs but plays the new sound
- The string is stiff, as a wound bass string is: its upper partials run a little sharp, the
  10th of the low E by about 13 cents and less and less up the neck, so a note has the ring of a
  real string instead of the even buzz of a plucked synth. The note itself stays in tune, from
  44.1 to 192 kHz. The stiff string rings a little darker, so the voices' Brightness is a little
  higher (Metal 60 %, Groove 54 %) to keep the same bite
- The bass follows the pitch-bend wheel, and pitch bend drawn in the DAW: the ringing note bends
  smoothly up or down and comes back to pitch with the wheel, and a note played with the wheel
  off centre starts bent. The sine under the string bends with it, and a slide and a bend add
  up. A new knob in the String frame, Bend (1 to 12 st, 2 by default), sets how far the wheel
  goes at its end, up and down; the voice footswitches leave it where it is. With the wheel at
  centre the sound is exactly as before

### Glass Bells

- The delay can follow the song's tempo. A third footswitch, Sync, with its LED, stands beside
  the Delay switch: on, the Time knob picks a note, 1/4, 1/8 dotted, 1/8, 1/8 triplet or 1/16
  (`1/8 .`, `1/8 T` on its tape), and the echoes land on the beat in the DAW and follow when
  the tempo changes (between 50 and 1500 ms, so a 1/4 under 40 bpm stays at 1500 ms). Off,
  Time is milliseconds as before and keeps its setting. New parameters Delay Sync (on / off,
  off) and Delay Note (default 1/8 dotted). A project from before opens with Sync off and
  sounds as it did. The standalone follows its own tempo (120 bpm, or what `--tempo` says)

### Pitch Shifter

- A Blend knob, 0 to 100 %, mixes the guitar as you play it with the shifted one. At 100 %, the
  default, you hear only the shifted guitar, as before, so a saved project sounds the same.
  Turn it down for an octave under your note, or a fifth or a fourth beside it for a two-note
  harmony; in the middle both are at the same level. The dry guitar is not audibly delayed, and
  Bypass still gives the plain guitar at any Blend. At a shift of one or two semitones the
  shifted guitar can be heard a moment behind the dry one, as a short doubling
- The pedal's window is taller (400 x 600, as tall as the other pedals) to make room for the
  fourth knob: Max Latency, Blend and Smoothness in a row over Semitones

## 0.2.1

### Guitar Amp

- The Amp and Mic captions under the name band sit above their displays instead of under
  them, where they were half hidden, and the Tuner switch is to the right of the On switch,
  clear of the Mic display

### Bass Synth

- The model number in the lower left corner is no longer printed over by the art

## 0.2.0

### Every plugin

- A new look: the enclosures, knobs, screws, footswitches, lights and label tape are lit,
  with powder-coat flake, bevels and brushed metal, and each pedal has a screen-printed scene
  of its own on its face, around the controls. Every mini pedal of the Guitar Amp has one too

### Bass Synth, Shimmer Pad, Glass Bells

Three new instruments, each a pedal of its own:

- Bass Synth: a plucked string bass with two voices. Metal is picked, with clean lows under a
  distorted band of mids; Groove is played with a finger, warm, and slides between notes
  that overlap
- Shimmer Pad: a slow ambient pad of detuned saws and breath, with a chorus and a large hall
  whose tail comes back an octave up
- Glass Bells: soft glassy bells with a ping-pong delay and a hall

### Drum Synth

- Six extra stereo outputs for a host that has multi-out: Kick, Snare, Hi-Hat, Toms, Cymbals and
  Room, each on a track of its own to mix, EQ and compress apart. The main output is the whole
  kit as before. On Metal and Groove the stems are taken before the kit's bus drive, so they are
  cleaner than the main mix
- The Metal kit is a new instrument: a clicking kick, a cracking snare, cymbals of square
  waves and noise, its own room and a saturated bus. It replaces the Metal kit there was;
  projects set to Metal play the new one
- A fourth kit, Groove: warm and soft, with a round kick, ghost notes that are darker and
  shorter than the backbeat, dark cymbals and a shaker (notes 69, 70 and 82)
- The hi-hat follows an electronic kit's pedal (MIDI CC4): a hit on 46 with the pedal half
  down is a half-open hat, and shutting the pedal chokes a hat that rings. On every kit; a
  part without the pedal sounds as before
- A Choke switch: with it on, a note-off on a cymbal that was held for a moment damps it at
  once, as a hand does. Off by default. The kit switches have moved to make room

- Cymbals and hi-hats are clear: the top is noise in six bands that die away one after the
  other, and the resonances only carry the body, so the bell-like ring and the chorus of
  beating tones are gone, and the low hum under the tail too. Rock and Jazz kits
- The snare has its crack: louder and brighter wires, a fuller stick attack, and as loud in the
  kit as the kick and the toms

### Guitar Amp

- A fourth amp, Glød: warm and chiming at the edge of breakup, between Klar's clean headroom
  and Brøl's crunch. It has its own cabinet, remembers its own dials and has three presets
  (Pejs, Gnist, Bål)
- The noise gate closes behind a note on a noisy guitar: hiss only has to sit 3 dB under the
  threshold, not 6. A note's tail is cut 3 dB sooner, and the four presets that had the
  gate at -54 dB are at -57 dB, so they sound as before
- The tuner no longer shows mains hum as a note. A note is shown from a pluck on, and let go
  when what rang does not fade like a string; a string that already rings when the tuner is
  switched on is read from its next pluck
- Level meters on the head: a column of lamps for the level the guitar comes in at, left of the
  dials, and one for the output level in front of the safety clip, by the clip lamp. They jump
  to a peak and fall over about a third of a second; the lowest lamp is lit from -45 dB and the
  top one at full scale. The window is only redrawn while the lamps move
- The clippers of the high-gain amp and the overdrive use less CPU. The sound is the same to the
  ear; only the last bits of the output move
- Delay and reverb at their maximum no longer push the output into its safety clip: what each
  gives out is rounded off under full scale, and left alone below 70 % of it. The delay's
  last 28 dB of tail (everything under -72 dBFS) is cut, so a 1000 ms delay at full feedback
  falls idle after about 37 seconds instead of 62, and a 350 ms one after 14 instead of 22
- The cabinet can be heard through three microphones, picked with a Mic stepper beside the amp
  selector: Dynamic (the cabinet as it was, and the default), Ribbon (warm, dark, a relaxed
  top) and Condenser (air on top, the lower mids scooped). The Mic dial still moves the
  microphone on the cone
- Own cabinets: a file that cannot be used shows as `!NAME` instead of BAD FILE, stepping where
  the cabinets folder has no files says NO FILES for a moment, and hovering the Speaker
  caption shows where the folder is (a double-click on it opens the folder)
- The tuner keeps reading low strings through loud mains hum: once it has heard steady hum
  (50 or 60 Hz and its harmonics, -70 dBFS or louder) before a pluck, it takes the hum out in
  front of the detector, so a note no longer drops out at -45 dBFS hum. A string a note away
  from the hum (G1 against 50 Hz, B1 against 60 Hz) is read up to about 5 cents off while
  the hum is there. Without hum nothing changes
- A project with a large cabinet file on a slow disk no longer holds up the amp opening: the
  file is read in the background, and the amp plays through its own cabinet until it has arrived
- With a cabinet of your own, Mic and Resonance no longer follow the amp you picked: they work
  on the same frequencies for every amp (Mic a shelf up high, Resonance a bell at 110 Hz), and
  at their centre they leave your file as it is
- Switching amp, or moving a pedal, dips the sound for about 9 ms instead of 10: the fade is
  4.5 ms down and 4.5 ms up. It still does not click
- Your own cabinets can be 8-bit or 64-bit float WAV files, which showed BAD FILE before
- The amp is picked with a stepper (a name on label tape with a button at each end) under the
  dials, instead of three switches. Each amp still keeps its own dials
- Torden's palm mutes are tighter: about 6 dB less below 100 Hz against the mids than Brøl, up
  from about 4, and a low E keeps a little more of its fundamental than before
- Torden's Gain dial does more above 5: it is no longer squeezed flat by the middle of the dial,
  so 5 stays tighter and more dynamic and 5 to 10 grows into thicker, singing sustain. The
  dial is a little hotter at the top

### Guitar Amp, Shimmer Pad, Glass Bells

- VST3 hosts that stop processing a silent plugin no longer cut the delay and reverb tails:
  the plugins tell the host from the start that their tails ring on

## 0.1.0

First public release. VST3 and CLAP for Windows, macOS and Linux. The macOS and Linux builds
come from the build server and have not been tried in a DAW yet.

### Pitch Shifter

- Shifts a guitar by -12 to +12 semitones for live playing
- Delay of about one pitch period of the note being played: 12 ms on the low E string, under
  3 ms high up the neck
- Bit-exact passthrough at 0 semitones; the footswitch bypasses without a click

### Drum Synth

- A full drum kit with no samples: every sound is made in the plugin
- Three kits: Rock, Jazz, Metal
- General MIDI drum map; velocity changes the sound, not only the level
- Room reverb, Tune, Damping and a level per group

### Guitar Amp

- Three amps, each with its own cabinet: Klar (clean), Brøl (crunch), Torden (high gain)
- Ten pedals: gate, compressor, overdrive, phaser, chorus, flanger, tremolo, cabinet, delay,
  reverb. Drag a pedal by its title to move it in the chain
- Your own cabinet impulse responses (WAV) from `Documents/Hojt Audio/Cabinets`
- Factory presets and a built-in tuner
- 0.1 to 0.3 ms of latency
