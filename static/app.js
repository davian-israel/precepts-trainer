// Precepts Trainer — speech layer. Reads questions aloud (speechSynthesis),
// listens to answers (SpeechRecognition), and drives hands-free mode.
(() => {
  "use strict";

  // ---------- preferences (best effort; storage can be unavailable) ----------
  const store = {
    get(k, d) { try { const v = localStorage.getItem("pt:" + k); return v === null ? d : JSON.parse(v); } catch { return d; } },
    set(k, v) { try { localStorage.setItem("pt:" + k, JSON.stringify(v)); } catch { /* ignore */ } },
  };
  const prefs = { voice: store.get("voice", true), hands: store.get("hands", false), rate: store.get("rate", 0.95) };

  const SR = window.SpeechRecognition || window.webkitSpeechRecognition;
  const canSpeak = "speechSynthesis" in window;
  const $ = (s, r = document) => r.querySelector(s);

  // ---------- text to speech ----------
  let voice = null;
  function pickVoice() {
    if (!canSpeak) return;
    const vs = speechSynthesis.getVoices();
    voice = vs.find(v => /en-GB/i.test(v.lang) && /natural|neural|google|daniel|serena/i.test(v.name))
      || vs.find(v => /en-GB/i.test(v.lang)) || vs.find(v => /^en/i.test(v.lang)) || null;
  }
  if (canSpeak) { pickVoice(); speechSynthesis.onvoiceschanged = pickVoice; }

  function speak(text, done) {
    if (!prefs.voice || !canSpeak || !text) { done && done(); return; }
    speechSynthesis.cancel();
    const u = new SpeechSynthesisUtterance(text);
    if (voice) u.voice = voice;
    u.lang = voice ? voice.lang : "en-GB";
    u.rate = prefs.rate;
    let finished = false;
    const finish = () => { if (!finished) { finished = true; done && done(); } };
    u.onend = finish; u.onerror = finish;
    // some mobile browsers never fire onend — fall back on a generous timer
    setTimeout(finish, 1500 + text.length * 90 / prefs.rate);
    speechSynthesis.speak(u);
  }

  // ---------- speech recognition ----------
  let rec = null, listening = false, silenceTimer = null, onStop = null;

  function stopListening(reason) {
    clearTimeout(silenceTimer);
    const old = rec;
    rec = null;
    if (old && listening) { try { old.stop(); } catch { /* ignore */ } }
    listening = false;
    setMic(false);
    const cb = onStop; onStop = null;
    cb && cb(reason);
  }

  // Listen and write into `target`. opts: {silenceMs, startMs, onStop, command}
  function listen(target, opts = {}) {
    if (!SR) return false;
    if (listening) stopListening("restart");
    const r = new SR();
    rec = r;
    r.lang = "en-GB";
    r.continuous = !opts.command;
    r.interimResults = true;
    r.maxAlternatives = 1;
    const base = target && target.value ? target.value.trim() + " " : "";
    let finalText = "";
    let heardSomething = false;
    onStop = opts.onStop || null;
    const arm = (ms) => { clearTimeout(silenceTimer); silenceTimer = setTimeout(() => stopListening("silence"), ms); };
    arm(opts.startMs || 8000);
    r.onresult = (ev) => {
      if (rec !== r) return; // a late event from an earlier session
      let interim = "";
      for (let i = ev.resultIndex; i < ev.results.length; i++) {
        const r = ev.results[i];
        if (r.isFinal) finalText += r[0].transcript + " "; else interim += r[0].transcript;
      }
      heardSomething = true;
      if (target) target.value = (base + finalText + interim).replace(/\s+/g, " ").trimStart();
      if (opts.command && opts.command(finalText + interim)) { stopListening("command"); return; }
      arm(opts.silenceMs || 2500);
    };
    r.onerror = (ev) => {
      if (rec !== r) return;
      if (ev.error === "not-allowed" || ev.error === "service-not-allowed") {
        note("Microphone permission was refused — allow it in your browser settings, or type your answer.");
      }
    };
    r.onend = () => {
      if (rec !== r) return;
      // Android Chrome ends continuous sessions on its own; treat as a stop.
      if (listening) stopListening(heardSomething ? "ended" : "nothing");
    };
    try { r.start(); listening = true; setMic(true); } catch { listening = false; return false; }
    return true;
  }

  function setMic(on) {
    const m = $("#mic");
    if (!m) return;
    m.classList.toggle("on", on);
    const l = $(".lbl", m);
    if (l) l.textContent = on ? "Listening… tap to stop" : "Tap to speak";
  }

  function note(msg) { const n = $("#speech-support"); if (n) n.textContent = msg; }

  // ---------- clocks: how long each question / feedback / page took ----------
  const clocks = new Map();
  function startClocks(root) {
    root.querySelectorAll("[data-clock]").forEach(el => clocks.set(el, performance.now()));
  }
  // capture phase runs before htmx serialises the form
  document.addEventListener("submit", (e) => {
    e.target.querySelectorAll("[data-clock]").forEach(el => {
      const t0 = clocks.get(el);
      if (t0 !== undefined) el.value = Math.round(performance.now() - t0);
    });
    if (listening) stopListening("submit");
  }, true);

  // ---------- wiring for each swapped-in card ----------
  function submitAnswer() {
    const f = $("#answer-form");
    if (f) f.requestSubmit();
  }

  const GRADE_WORDS = { again: /\b(again|wrong|repeat|no)\b/, hard: /\bhard\b/, good: /\b(good|next|correct|yes|ok|okay)\b/, easy: /\beasy\b/ };

  function gradeBy(code) {
    const f = $("#grade-form");
    const b = f && f.querySelector(`button[data-grade="${code}"]`);
    if (b) f.requestSubmit(b);
  }

  function initCard() {
    const stage = $("#stage");
    if (!stage) return;
    startClocks(stage);
    const card = $("[data-phase]", stage);
    if (!card) return;
    const phase = card.dataset.phase;
    const text = card.dataset.speak;

    if (phase === "question") {
      const t = $("#transcript");
      const kind = card.dataset.kind;
      const silence = kind === "rec" ? 4500 : 2500;
      const mic = $("#mic");
      if (!SR) {
        mic && (mic.disabled = true, $(".lbl", mic).textContent = "Voice input not supported here — type instead");
      }
      mic && mic.addEventListener("click", () => {
        if (listening) { stopListening("manual"); return; }
        speechSynthesis && speechSynthesis.cancel();
        listen(t, { silenceMs: silence, startMs: 10000, onStop: (why) => { if (prefs.hands && (why === "silence" || why === "ended") && t.value.trim()) submitAnswer(); } });
      });
      speak(text, () => {
        if (prefs.hands && SR) {
          listen(t, { silenceMs: silence, startMs: 10000, onStop: (why) => { if (why !== "submit" && why !== "manual" && why !== "restart") submitAnswer(); } });
        }
      });
    } else if (phase === "feedback") {
      const suggested = card.dataset.suggested;
      speak(text, () => {
        if (!prefs.hands) return;
        if (!SR) { setTimeout(() => gradeBy(suggested), 2500); return; }
        let chosen = null;
        listen(null, {
          command: (said) => {
            const s = said.toLowerCase();
            for (const [g, re] of Object.entries(GRADE_WORDS)) if (re.test(s)) { chosen = g === "good" && /next|ok|yes/.test(s) ? suggested : g; return true; }
            return false;
          },
          startMs: 6000,
          onStop: () => gradeBy(chosen || suggested),
        });
      });
    } else {
      speak(text);
    }
  }

  // htmx 4 event name, plus the htmx 2 name for safety
  document.addEventListener("htmx:after:swap", initCard);
  document.addEventListener("htmx:afterSwap", initCard);

  // ---------- keyboard shortcuts (desktop) ----------
  document.addEventListener("keydown", (e) => {
    if (e.target.matches("textarea, input")) {
      if (e.key === "Enter" && !e.shiftKey && e.target.id === "transcript") { e.preventDefault(); submitAnswer(); }
      return;
    }
    if (e.key === "m" || e.key === " ") { const m = $("#mic"); if (m) { e.preventDefault(); m.click(); } }
    const map = { "1": "again", "2": "hard", "3": "good", "4": "easy" };
    if (map[e.key]) gradeBy(map[e.key]);
    if (e.key === "Enter") { const f = $("#grade-form"); if (f) { e.preventDefault(); gradeBy($("[data-phase=feedback]").dataset.suggested); } }
  });

  // ---------- learn page: listen & repeat ----------
  function initLearn() {
    const btn = $("#listen");
    if (!btn) return;
    let stop = false;
    const items = [...document.querySelectorAll("#reflist li")];
    btn.addEventListener("click", () => {
      stop = false;
      let i = 0;
      const step = () => {
        items.forEach(li => li.classList.remove("now"));
        if (stop || i >= items.length) { if (!stop) speak("Now say them all back from memory, then start the quiz."); return; }
        const li = items[i++];
        li.classList.add("now");
        li.scrollIntoView({ block: "center", behavior: "smooth" });
        const wasVoice = prefs.voice; prefs.voice = true;
        speak(li.dataset.say, () => { prefs.voice = wasVoice; setTimeout(step, 2500 + li.dataset.say.length * 40); });
      };
      step();
    });
    $("#listen-stop") && $("#listen-stop").addEventListener("click", () => { stop = true; canSpeak && speechSynthesis.cancel(); });
  }

  // ---------- toggles ----------
  function initToggles() {
    const v = $("#opt-voice"), h = $("#opt-hands"), r = $("#opt-rate");
    if (v) { v.checked = prefs.voice; v.addEventListener("change", () => { prefs.voice = v.checked; store.set("voice", v.checked); if (!v.checked && canSpeak) speechSynthesis.cancel(); }); }
    if (h) { h.checked = prefs.hands; h.addEventListener("change", () => { prefs.hands = h.checked; store.set("hands", h.checked); }); }
    if (r) { r.value = prefs.rate; r.addEventListener("change", () => { prefs.rate = parseFloat(r.value); store.set("rate", prefs.rate); speak("This is the reading speed."); }); }
    if (!SR && $("#stage")) note("This browser can't listen — answers can be typed. Chrome, Edge or Safari support voice answers.");
  }

  document.addEventListener("DOMContentLoaded", () => {
    initToggles();
    initLearn();
    startClocks(document);
    if ("serviceWorker" in navigator) navigator.serviceWorker.register("/sw.js").catch(() => {});
  });
})();
