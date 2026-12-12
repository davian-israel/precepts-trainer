// Precepts Trainer — speech layer and voice controller.
//
// Pages are swapped in by htmx (hx-boost) without reloading, so once voice
// control is switched on with a single tap, the microphone and speech stay
// available and the whole app can be driven by voice: choosing a study set,
// moving between pages, learning, answering and grading.
(() => {
  "use strict";

  // ---------- preferences ----------
  const store = {
    get(k, d) { try { const v = localStorage.getItem("pt:" + k); return v === null ? d : JSON.parse(v); } catch { return d; } },
    set(k, v) { try { localStorage.setItem("pt:" + k, JSON.stringify(v)); } catch { /* storage unavailable */ } },
  };
  const prefs = { voice: store.get("voice", true), rate: store.get("rate", 0.95) };

  const SR = window.SpeechRecognition || window.webkitSpeechRecognition;
  const canSpeak = "speechSynthesis" in window;
  const $ = (s, r = document) => r.querySelector(s);

  // ---------- text to speech ----------
  let voice = null, speaking = false;
  function pickVoice() {
    if (!canSpeak) return;
    const vs = speechSynthesis.getVoices();
    voice = vs.find(v => /en-GB/i.test(v.lang) && /natural|neural|google|daniel|serena/i.test(v.name))
      || vs.find(v => /en-GB/i.test(v.lang)) || vs.find(v => /^en/i.test(v.lang)) || null;
  }
  if (canSpeak) { pickVoice(); speechSynthesis.onvoiceschanged = pickVoice; }

  let speakToken = 0;
  function speak(text, done, force) {
    const token = ++speakToken;
    if ((!prefs.voice && !force) || !canSpeak || !text) { speaking = false; done && done(); return; }
    stopRec();
    speechSynthesis.cancel();
    const u = new SpeechSynthesisUtterance(text);
    if (voice) u.voice = voice;
    u.lang = voice ? voice.lang : "en-GB";
    u.rate = prefs.rate;
    speaking = true;
    let finished = false;
    const finish = () => {
      if (finished) return; finished = true;
      if (token !== speakToken) return; // superseded by newer speech
      speaking = false;
      done && done();
    };
    u.onend = finish; u.onerror = finish;
    setTimeout(finish, 2000 + text.length * 85 / prefs.rate); // some phones never fire onend
    speechSynthesis.speak(u);
  }
  function hush() { speakToken++; speaking = false; if (canSpeak) speechSynthesis.cancel(); }

  // ---------- speech recognition (one session at a time) ----------
  let rec = null, silenceTimer = null;
  function stopRec() {
    clearTimeout(silenceTimer);
    const old = rec; rec = null;
    if (old) { try { old.abort(); } catch { /* ignore */ } }
    setMic(false);
  }

  // opts: { continuous, onText(final, interim), onFinal(segment) → true if consumed,
  //         onSilence(final), silenceMs, startMs, onEnd(final) }
  function startRec(opts) {
    if (!SR) return false;
    stopRec();
    const r = new SR();
    rec = r;
    r.lang = "en-GB";
    r.continuous = opts.continuous !== false;
    r.interimResults = true;
    r.maxAlternatives = 1;
    let finalText = "";
    const arm = (ms) => {
      clearTimeout(silenceTimer);
      if (ms) silenceTimer = setTimeout(() => { if (rec === r) { stopRec(); opts.onSilence && opts.onSilence(finalText); } }, ms);
    };
    arm(opts.startMs);
    r.onresult = (ev) => {
      if (rec !== r) return;
      let interim = "";
      for (let i = ev.resultIndex; i < ev.results.length; i++) {
        const res = ev.results[i];
        if (res.isFinal) {
          const seg = res[0].transcript.trim();
          if (opts.onFinal && opts.onFinal(seg) === true) return; // consumed as a command
          finalText += seg + " ";
        } else interim += res[0].transcript;
      }
      opts.onText && opts.onText(finalText, interim);
      arm(opts.silenceMs);
    };
    r.onerror = (ev) => {
      if (rec !== r) return;
      if (ev.error === "not-allowed" || ev.error === "service-not-allowed") {
        note("Microphone permission was refused — allow it for this site in your browser settings.");
        Voice.off(true);
      }
    };
    r.onend = () => {
      if (rec !== r) return;
      rec = null; setMic(false);
      opts.onEnd && opts.onEnd(finalText);
    };
    try { r.start(); setMic(true); } catch { rec = null; return false; }
    return true;
  }

  function setMic(on) {
    const m = $("#mic");
    if (m) {
      m.classList.toggle("on", on);
      const l = $(".lbl", m);
      if (l) l.textContent = on ? "Listening…" : "Tap to speak";
    }
    if (document.body) document.body.classList.toggle("listening", on);
  }
  function note(msg) { const n = $("#speech-support"); if (n) n.textContent = msg; }
  function heard(text) { const h = $("#voice-heard"); if (h) h.textContent = text ? "Heard: “" + text + "”" : ""; }

  // ---------- navigation helpers (stay inside the boosted document) ----------
  function go(url) {
    const a = document.createElement("a");
    a.href = url; a.hidden = true;
    document.body.appendChild(a);
    if (window.htmx) htmx.process(a);
    a.click();
    setTimeout(() => a.remove(), 0);
  }
  function post(url) {
    const f = document.createElement("form");
    f.method = "post"; f.action = url; f.hidden = true;
    document.body.appendChild(f);
    if (window.htmx) htmx.process(f);
    f.requestSubmit();
    setTimeout(() => f.remove(), 0);
  }
  function clickVoice(key) {
    const el = document.querySelector(`[data-voice="${key}"]`);
    if (!el) return false;
    if (el.type === "submit" && el.form) el.form.requestSubmit(el); else el.click();
    return true;
  }

  // ---------- clocks ----------
  const clocks = new Map();
  function startClocks(root) { root.querySelectorAll("[data-clock]").forEach(el => { if (!clocks.has(el)) clocks.set(el, performance.now()); }); }
  document.addEventListener("submit", (e) => {
    e.target.querySelectorAll("[data-clock]").forEach(el => {
      const t0 = clocks.get(el);
      if (t0 !== undefined) el.value = Math.round(performance.now() - t0);
    });
  }, true);

  // ---------- voice commands ----------
  let decks = [];
  fetch("/voice/decks", { credentials: "same-origin" }).then(r => r.ok ? r.json() : []).then(d => { decks = d; }).catch(() => {});

  const norm = (s) => s.toLowerCase().replace(/[’']/g, "").replace(/-/g, " ").replace(/[^a-z0-9 ]+/g, " ").replace(/\s+/g, " ").trim();
  const WORDNUM = { one: 1, won: 1, two: 2, to: 2, too: 2, three: 3, four: 4, for: 4, five: 5, six: 6, seven: 7, eight: 8, nine: 9, ten: 10, eleven: 11, twelve: 12, thirteen: 13, fourteen: 14, fifteen: 15, sixteen: 16, seventeen: 17, eighteen: 18, nineteen: 19, twenty: 20, thirty: 30, forty: 40, fifty: 50, sixty: 60 };
  function parseNumber(s) {
    if (/^\d+$/.test(s)) return parseInt(s, 10);
    let n = 0;
    for (const p of s.split(" ")) { if (!(p in WORDNUM)) return null; n += WORDNUM[p]; }
    return n || null;
  }
  function deckFor(phrase) {
    const strip = (x) => x.replace(/^(study|switch to|switch|open|choose|go to|use|change to|select|do)\s+/, "").replace(/^the\s+/, "").replace(/\s+(set|deck|precepts?|questions)$/, "").trim();
    const p = strip(phrase);
    if (!p) return null;
    for (const d of decks) for (const a of d.spoken) if (p === strip(norm(a))) return d;
    return null;
  }

  const HELP = {
    home: "Say start, practice, exam, study sets, list, status, or settings.",
    decks: "Say basic camp, or 68 precepts, to choose a study set. Or say continue.",
    session: "Say start to begin.",
    "learn-prompt": "Say learn it now.",
    "session-done": "Say next precept, practice, exam, or home.",
    question: "Answer out loud. Say repeat, hint, or skip.",
    feedback: "Say good, again, hard, or easy.",
    learn: "Say listen to hear the scriptures, stop to stop, and quiz me when you're ready.",
    list: "Say number, then a number, to study that one. Or say home.",
    settings: "Say faster or slower to change the reading speed. Or say home.",
  };
  const ALWAYS = " Anywhere, say home, study sets, status, pause, or voice off.";

  // Commands that work everywhere. `strict` limits it to navigation that is
  // safe to take from inside an answer.
  function globalCommand(c, strict) {
    // inside an answer, only an explicit "switch to …" changes the study set
    const d = (!strict || /^(study|switch to|switch|open|go to|change to|select)\s/.test(c)) ? deckFor(c) : null;
    if (d) { say(`${d.name}.`, () => post(`/decks/${d.id}`)); return true; }
    if (/^(go )?(home|today|dashboard|main menu|main page|go back home)$/.test(c)) { go("/"); return true; }
    if (/^(study sets?|sets|change (the )?(set|deck)|switch (set|deck)|choose (a )?(set|deck)|menu|decks?|the menu)$/.test(c)) { go("/decks"); return true; }
    if (/^(list|the list|show (the )?list|all precepts|show precepts|browse|show all)$/.test(c)) { go("/precepts"); return true; }
    if (/^(settings|options)$/.test(c)) { go("/settings"); return true; }
    if (/^(help|what can i say|commands|voice commands)$/.test(c)) { say((HELP[context()] || HELP.home) + ALWAYS); return true; }
    if (/^(pause|stop listening|be quiet|quiet|hold on|wait)$/.test(c)) { Voice.pause(); return true; }
    if (/^(voice off|turn off voice|stop voice|voice control off|turn voice off)$/.test(c)) { Voice.off(); return true; }
    if (/^(faster|speak faster|speed up)$/.test(c)) { setRate(prefs.rate + 0.1); say("Faster."); return true; }
    if (/^(slower|speak slower|slow down)$/.test(c)) { setRate(prefs.rate - 0.1); say("Slower."); return true; }
    if (/^(status|progress|how am i doing|where am i|whats my progress)$/.test(c)) { say(statusText()); return true; }
    if (strict) return false;
    if (/^(start|begin|start (the )?session|start (todays|my) session|lets go|lets start|study now|review|start reviewing|go)$/.test(c)) { go("/session"); return true; }
    if (/^(practice|practise|weak spots|practice weak spots|practise weak spots)$/.test(c)) { go("/session?mode=practice"); return true; }
    if (/^(exam|exam drill|drill|test me|mock exam)$/.test(c)) { go("/session?mode=exam"); return true; }
    if (/^(next precept|next question|learn (the )?next( one| precept)?|unlock next|new precept|learn more)$/.test(c)) {
      if (!clickVoice("next-precept")) post("/unlock-next");
      return true;
    }
    return false;
  }

  function pageCommand(c) {
    const ctx = context();
    if (ctx === "learn") {
      if (/^(listen|listen and repeat|read it|read them|read|play|go)$/.test(c)) { clickVoice("listen"); return true; }
      if (/^(stop|stop reading|enough)$/.test(c)) { clickVoice("stop"); return true; }
      if (/^(quiz me|done|im done|ready|im ready|test me now|start quiz|quiz|studied|ive studied this|i have studied this)$/.test(c) && clickVoice("quiz")) return true;
    }
    if (ctx === "decks" && /^(continue|keep going|same|same one)$/.test(c)) { go("/"); return true; }
    if (/^(learn|learn it|learn it now|learn now|yes|ok|okay|go ahead)$/.test(c) && clickVoice("learn")) return true;
    if (ctx === "list" || ctx === "home") {
      const m = c.match(/^(?:number|study|open|item|precept|question)\s+(.+)$/);
      if (m) {
        const n = parseNumber(m[1]);
        if (n && clickVoice(`item:${n}`)) return true;
        if (n && ctx === "home") { go("/precepts"); setTimeout(() => clickVoice(`item:${n}`), 900); return true; }
      }
    }
    if (/^(repeat|say again|say that again|again|pardon|what)$/.test(c)) { Voice.enter(true); return true; }
    return false;
  }

  function statusText() {
    const s = $("[data-summary]");
    if (s && s.dataset.summary) return s.dataset.summary;
    const m = $("#today-min");
    const deck = $("#page") ? $("#page").dataset.deckName : "";
    return `${deck}. ${m ? m.textContent : ""}`.trim();
  }

  function setRate(r) {
    prefs.rate = Math.max(0.6, Math.min(1.5, Math.round(r * 100) / 100));
    store.set("rate", prefs.rate);
    const el = $("#opt-rate"); if (el) el.value = prefs.rate;
  }

  // ---------- context ----------
  function card() { return $("#stage [data-phase]"); }
  function context() {
    const c = card();
    if (c) {
      if (c.dataset.phase === "question") return "question";
      if (c.dataset.phase === "feedback") return "feedback";
      if (c.dataset.phase === "learn") return "learn-prompt";
      return "session-done";
    }
    const p = $("#page");
    return p ? p.dataset.voicePage : "home";
  }

  function say(text, then) { speak(text, () => { then ? then() : Voice.listenCommands(); }, true); }

  // ---------- the controller ----------
  const GRADES = [
    ["again", /^(again|wrong|missed it|no|i got it wrong|fail|try again)$/],
    ["hard", /^(hard|difficult|tough)$/],
    ["easy", /^(easy|too easy|simple)$/],
    ["good", /^(good|correct|right|yes|ok|okay|next|fine|got it|continue|accept)$/],
  ];

  const Voice = {
    on: false,
    paused: false,
    quietRounds: 0,
    enterTimer: null,

    toggle() { this.on ? this.off() : this.start(); },

    start() {
      if (!SR) { note("This browser can't listen. Voice control needs Chrome, Edge or Safari."); speak("Sorry, this browser can't listen. Try Chrome.", null, true); return; }
      this.on = true; this.paused = false; store.set("control", true);
      this.render();
      speak("Voice control on. Say help at any time.", () => this.enter(), true);
    },

    off(silent) {
      this.on = false; this.paused = false; store.set("control", false);
      stopRec(); hush(); this.render();
      if (!silent) speak("Voice control off.", null, true);
    },

    pause() {
      this.paused = true; stopRec(); hush(); this.render();
      speak("Paused. Say resume when you're ready.", () => this.listenCommands(), true);
    },

    resume() {
      this.paused = false; this.render(); stopRec();
      speak("Resuming.", () => this.enter(), true);
    },

    render() {
      const b = $("#voice-btn");
      if (!b) return;
      b.classList.toggle("on", this.on && !this.paused);
      b.classList.toggle("paused", this.on && this.paused);
      b.setAttribute("aria-pressed", this.on ? "true" : "false");
      $(".vlbl", b).textContent = !this.on
        ? (store.get("control", false) ? "Tap once to resume voice control" : "Voice control off — tap to turn on")
        : this.paused ? "Paused — say “resume”" : "Voice control on — say “help”";
    },

    // Called after every swap: speak what's on screen, then listen.
    schedule() {
      clearTimeout(this.enterTimer);
      this.enterTimer = setTimeout(() => this.enter(), 150);
    },

    enter(repeat) {
      if (!this.on || this.paused) return;
      clearTimeout(this.enterTimer);
      this.quietRounds = 0;
      const ctx = context();
      const c = card();
      if (ctx === "question") {
        speak(c.dataset.speak, () => this.listenAnswer(), true);
      } else if (ctx === "feedback") {
        speak(c.dataset.speak + (repeat ? "" : " Say good, again, hard, or easy."), () => this.listenGrade(), true);
      } else if (c) {
        speak(c.dataset.speak, () => this.listenCommands(), true);
      } else {
        const s = $("[data-summary]");
        speak(s ? s.dataset.summary : "", () => this.listenCommands(), true);
      }
    },

    // Answer capture: the spoken answer goes into the box; short command
    // utterances are acted on instead; silence submits.
    listenAnswer(resumed) {
      const t = $("#transcript");
      if (!t || !this.on || this.paused) return;
      const kind = card().dataset.kind;
      const silenceMs = kind === "rec" ? 4000 : 2400;
      let base = t.value ? t.value.trim() + " " : "";
      startRec({
        continuous: true,
        // if the phone cut the session mid-answer, keep the short silence timer
        startMs: resumed && base ? silenceMs : 12000,
        silenceMs,
        onFinal: (seg) => {
          const c = norm(seg);
          heard(seg);
          if (/^(repeat|say again|say that again|repeat the question|pardon|what was the question)$/.test(c)) { stopRec(); this.enter(true); return true; }
          if (/^(hint|give me a hint|clue|help me)$/.test(c)) { stopRec(); speak(card().dataset.hint, () => this.listenAnswer(true), true); return true; }
          if (/^(skip|i dont know|i do not know|dont know|show me|pass|reveal|tell me|no idea|next)$/.test(c)) { stopRec(); clickById("skip-btn"); return true; }
          if (/^(clear|start again|scratch that)$/.test(c)) { t.value = ""; base = ""; return true; }
          if (/^(done|thats it|finished|submit|check|check it)$/.test(c)) { stopRec(); submitAnswer(); return true; }
          if (c.split(" ").length <= 4 && globalCommand(c, true)) { stopRec(); return true; }
          return false;
        },
        onText: (fin, interim) => { t.value = (base + fin + interim).replace(/\s+/g, " ").trimStart(); },
        onSilence: () => {
          if (t.value.trim()) { submitAnswer(); return; }
          this.quietRounds++;
          if (this.quietRounds >= 3) { this.pause(); return; }
          speak("I didn't hear an answer. Say it now, or say hint, repeat, or skip.", () => this.listenAnswer(), true);
        },
        onEnd: () => {
          // the phone ended the session early: carry on listening
          setTimeout(() => { if (this.on && !this.paused && !rec && !speaking && context() === "question") this.listenAnswer(true); }, 200);
        },
      });
    },

    listenGrade() {
      const c = card();
      if (!c || !this.on || this.paused) return;
      const suggested = c.dataset.suggested;
      startRec({
        continuous: true,
        startMs: 8000,
        onFinal: (seg) => {
          const s = norm(seg);
          heard(seg);
          if (/^(repeat|say again|say that again|what)$/.test(s)) { stopRec(); this.enter(true); return true; }
          for (const [g, re] of GRADES) if (re.test(s)) { stopRec(); gradeBy(g === "good" && /next|ok|yes|continue|fine|accept/.test(s) ? suggested : g); return true; }
          if (globalCommand(s, true)) { stopRec(); return true; }
          return true; // ignore anything else while waiting for a grade
        },
        onSilence: () => gradeBy(suggested),
        onEnd: () => { setTimeout(() => { if (this.on && !this.paused && !rec && !speaking && context() === "feedback") this.listenGrade(); }, 250); },
      });
    },

    // Everything else: listen for commands until one arrives.
    listenCommands() {
      if (!this.on) return;
      startRec({
        continuous: true,
        onFinal: (seg) => {
          const c = norm(seg);
          if (!c) return true;
          heard(seg);
          if (this.paused) {
            if (/^(resume|continue|carry on|go on|im back|unpause|wake up|start again)$/.test(c)) { stopRec(); this.resume(); }
            else if (/^(voice off|turn off voice|stop voice)$/.test(c)) { stopRec(); this.off(); }
            return true;
          }
          if (globalCommand(c, false) || pageCommand(c)) { stopRec(); return true; }
          stopRec();
          speak("Sorry, I didn't catch that. Say help for commands.", () => this.listenCommands(), true);
          return true;
        },
        onEnd: () => { setTimeout(() => { if (this.on && !rec && !speaking) this.listenCommands(); }, 300); },
      });
    },
  };

  function clickById(id) { const b = document.getElementById(id); if (b && b.form) b.form.requestSubmit(b); else if (b) b.click(); }
  function submitAnswer() { const f = $("#answer-form"); if (f) f.requestSubmit(); }
  function gradeBy(code) {
    const f = $("#grade-form");
    const b = f && f.querySelector(`button[data-grade="${code}"]`);
    if (b) f.requestSubmit(b);
  }

  // ---------- page wiring (first load and after every swap) ----------
  function wireCard() {
    const c = card();
    if (!c || c.dataset.wired) return;
    c.dataset.wired = "1";
    const mic = $("#mic");
    if (mic) {
      if (!SR) { mic.disabled = true; $(".lbl", mic).textContent = "Voice input not supported here — type instead"; }
      mic.addEventListener("click", () => {
        if (rec) { stopRec(); return; }
        hush();
        if (Voice.on && !Voice.paused) { Voice.listenAnswer(); return; }
        const t = $("#transcript");
        const base = t.value ? t.value.trim() + " " : "";
        startRec({ continuous: true, startMs: 10000, silenceMs: c.dataset.kind === "rec" ? 4000 : 2500,
          onText: (f, i) => { t.value = (base + f + i).replace(/\s+/g, " ").trimStart(); } });
      });
    }
    // without voice control, still read questions and feedback aloud
    if (!Voice.on && c.dataset.speak && (c.dataset.phase === "question" || c.dataset.phase === "feedback")) speak(c.dataset.speak);
  }

  let learnStop = false;
  function wireLearn() {
    const btn = $("#listen");
    if (!btn || btn.dataset.wired) return;
    btn.dataset.wired = "1";
    const items = [...document.querySelectorAll("#reflist li")];
    btn.addEventListener("click", () => {
      learnStop = false;
      stopRec();
      let i = 0;
      const step = () => {
        items.forEach(li => li.classList.remove("now"));
        if (learnStop) return;
        if (i >= items.length) {
          speak("Now say them back from memory. Say listen to hear them again, or quiz me.", () => { if (Voice.on) Voice.listenCommands(); }, true);
          return;
        }
        const li = items[i++];
        li.classList.add("now");
        li.scrollIntoView({ block: "center", behavior: "smooth" });
        speak(li.dataset.say, () => setTimeout(step, 2500 + li.dataset.say.length * 40), true);
      };
      step();
    });
    const stop = $("#listen-stop");
    if (stop) stop.addEventListener("click", () => {
      learnStop = true; hush();
      items.forEach(li => li.classList.remove("now"));
      if (Voice.on) Voice.listenCommands();
    });
  }

  function wireToggles() {
    const v = $("#opt-voice"), r = $("#opt-rate");
    if (v && !v.dataset.wired) { v.dataset.wired = "1"; v.checked = prefs.voice; v.addEventListener("change", () => { prefs.voice = v.checked; store.set("voice", v.checked); if (!v.checked) hush(); }); }
    if (r && !r.dataset.wired) { r.dataset.wired = "1"; r.value = prefs.rate; r.addEventListener("change", () => { setRate(parseFloat(r.value)); speak("This is the reading speed.", null, true); }); }
    const vb = $("#voice-btn");
    if (vb && !vb.dataset.wired) {
      vb.dataset.wired = "1";
      vb.addEventListener("click", () => {
        if (!Voice.on) Voice.start();
        else if (Voice.paused) Voice.resume();
        else Voice.off();
      });
    }
    if (!SR && $("#stage")) note("This browser can't listen — answers can be typed. Chrome, Edge or Safari support voice.");
  }

  function wire(fromSwap) {
    wireToggles();
    wireLearn();
    wireCard();
    startClocks(document);
    Voice.render();
    if (fromSwap && Voice.on) Voice.schedule();
  }

  document.addEventListener("htmx:after:swap", () => { learnStop = true; wire(true); });
  document.addEventListener("htmx:before:request", () => { stopRec(); hush(); });

  // ---------- keyboard shortcuts (desktop) ----------
  document.addEventListener("keydown", (e) => {
    if (e.target.matches("textarea, input")) {
      if (e.key === "Enter" && !e.shiftKey && e.target.id === "transcript") { e.preventDefault(); submitAnswer(); }
      return;
    }
    if (e.key === "v") { Voice.toggle(); return; }
    if (e.key === "m" || e.key === " ") { const m = $("#mic"); if (m) { e.preventDefault(); m.click(); } }
    const map = { "1": "again", "2": "hard", "3": "good", "4": "easy" };
    if (map[e.key]) gradeBy(map[e.key]);
    if (e.key === "Enter") { const fb = $("[data-phase=feedback]"); if (fb) { e.preventDefault(); gradeBy(fb.dataset.suggested); } }
  });

  document.addEventListener("DOMContentLoaded", () => {
    wire(false);
    if ("serviceWorker" in navigator) navigator.serviceWorker.register("/sw.js").catch(() => {});
  });

  window.__voice = Voice; // for debugging and tests
})();
