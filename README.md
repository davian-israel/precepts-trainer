# Precepts Trainer

Voice-driven spaced repetition with three study sets, each learned in 4 weeks at 30 minutes a day:

| Study set | Content | Questions asked |
|---|---|---|
| **Basic Camp Precepts v2.0** | 49 topics, 298 scriptures with key phrases | phrase → reference, reference → phrase, recite the whole topic |
| **68 Precepts** | 67 questions (the source skips #66), 128 scriptures | question → all its scriptures, scriptures → which question |
| **200 Milk Questions** (IUIC San Diego v4) | 200 questions, 341 scriptures, 13 “no scripture needed” facts | question → all its scriptures, scriptures → which question, question → fact (“70 AD”) |

Choose a set under **Study sets** (or say "basic camp", "68 precepts" or "milk questions"). Each set keeps its own progress and its own 28-day plan; the 30-minute daily target counts across both. Works on phone and computer in the browser, and can be installed to the home screen.

Built with **Rust** (axum, maud, SQLite) and **htmx 4.0.2** (self-hosted in `static/`).

## How a day works

1. Open the app and tap **Start today's session**.
2. Reviews that are due come first. When they run out, the app gives you the day's **new precept**: tap **Listen & repeat**, and it reads each scripture aloud and pauses so you can say it back. Then tap **quiz me**.
3. Each question is read aloud. Tap the mic (or turn on **Hands-free**) and answer by voice. The app scores what you said and suggests a grade (Again / Hard / Good / Easy). You can tap a different grade to override it.
4. The badge at the top counts up to 30 minutes. When nothing is due, you can **learn the next precept early**, **practise weak spots** or do an **exam drill**.

### Question types

| Card | The app asks | You say |
|---|---|---|
| Phrase → reference | "Which scripture says *wash you, make you clean*?" | "Isaiah 1:16" |
| Reference → phrase | "What does Isaiah 1:16 say?" | "wash you, make you clean" |
| Precept recall | "Recite all 7 scriptures for Baptism." | every reference |

### How voice answers are marked

- **References:** the app accepts spoken forms like "First Peter chapter three verse twenty-one", "1st Peter 321" and "Psalm one hundred forty seven nineteen". It also catches common mishearings of book names ("Isiah", "as dress" for Esdras, "Ecclesiasticus" = Sirach). The book plus chapter plus first verse gets full marks, the right chapter gets 75%, and the right book only gets 40%.
- **Key phrases:** word coverage, with KJV ↔ modern wording treated as equal (hateth/hates, thee/you, unto/to, sheweth/shows). Small words count for less.
- **Recall:** the share of the precept's scriptures you named.

### The 4-week plan

- **Days 1–21:** precepts are unlocked in order. The pace is set by the number of scriptures (about 14 a day), so the heavy precepts get more room.
- **Days 22–28:** no new material, just reviews, weak-spot practice and exam drills.
- **Scheduling:** SM-2, with intervals capped at 7 days so every card comes back at least once a week until the end of the plan. A miss brings the card back after 8 minutes.

## Hands-free voice control

Tap **Voice control** once when you open the app. Browsers require one tap before a page may speak or use the microphone. After that, everything works by voice: the app reads each screen and listens. Pages change in place without reloading, so the microphone stays on.

| Where | Say |
|---|---|
| Anywhere | “home” · “study sets” · “basic camp” · “68 precepts” · “milk questions” · “list” · “settings” · “start” · “practice” · “exam” · “status” · “help” · “pause” / “resume” · “faster” / “slower” · “voice off” |
| Answering | the answer itself (it's checked when you stop talking) · “repeat” · “hint” · “skip” / “I don't know” · “done” |
| After an answer | “good” / “next” (accept the suggested grade) · “again” · “hard” · “easy” · “repeat” (silence accepts the suggestion) |
| Learning | “learn it now” · “listen” · “stop” · “quiz me” · “next precept” |
| List page | “number 12” |

If nothing is said for three prompts in a row, it pauses itself. Say "resume" to carry on. Shortcut on a computer: `V` turns voice control on or off.

## Run locally

```bash
cargo run --release            # http://localhost:8080
```

On a computer, `localhost` is enough for the microphone. **A phone needs https**, so deploy it (below) or use a tunnel.

## Deploy (Railway or any Docker host)

```bash
docker build -t precepts-trainer .
docker run -p 8080:8080 -v precepts:/data -e APP_PASSCODE=choose-one precepts-trainer
```

On Railway: create a service from this repo (it picks up the Dockerfile), add a **volume mounted at `/data`**, and set `APP_PASSCODE`. Then open the generated https URL on your phone and choose **Add to Home Screen**.

| Env var | Default | Purpose |
|---|---|---|
| `PORT` | 8080 | listen port |
| `DATABASE_PATH` | `precepts.db` (`/data/precepts.db` in Docker) | progress database |
| `APP_PASSCODE` | unset | if set, a passcode is needed to sign in |
| `TZ` | `Europe/London` in Docker | decides when "today" starts |

## Browser support for speech

| | Read aloud | Voice answers |
|---|---|---|
| Chrome / Edge (desktop, Android) | ✓ | ✓ |
| Safari (iPhone, Mac) | ✓ | ✓ (Siri / dictation must be on) |
| Firefox | ✓ | ✗ (type your answers instead) |

Speech recognition is done by the browser (on Chrome it goes through Google's service), so it needs an internet connection.

**Shortcuts on desktop:** `M` or `Space` for the mic, `Enter` to check or accept the suggested grade, `1`–`4` to choose a grade.

## Code layout (domain-driven)

```
data/precepts.json      Basic Camp Precepts, parsed from the PDF
data/precepts68.json    68 Precepts, parsed from the PDF (abbreviations expanded)
data/milk200.json       200 Milk Questions v4, parsed from the PDF
data/ontology.ttl       domain ontology (Canon, Book, Precept, ScriptureReference, Card, Schedule, Review, StudyPlan)
src/domain/             pure logic: deck.rs (study sets), ontology.rs (books and spoken aliases), precept.rs, card.rs (SM-2),
                        plan.rs (28-day plan), assessment.rs (marks spoken answers)
src/application/        study.rs: next card, assess, grade, learn, dashboard
src/infrastructure/     sqlite.rs: schedules, unlocks, reviews, study time
src/web/                axum routes + maud views (htmx 4 fragments)
static/app.js           speech synthesis + recognition, hands-free loop, timers
```

`cargo test` covers the voice marking, the scheduler and the plan.

## Notes on the 68 Precepts PDF

- There is no #66 in the source, so the set has 67 entries.
- #46 ("I can eat pork! …") lists only the objector's verses and no answer scriptures. It appears in the list but isn't quizzed.
- "Estais 32:24" (#35) is read as **Ecclesiasticus 32:24** (about believing the Lord). "Es 43:1" (#51) is read as **Isaiah 43:1**. Both are noted on their entries.

## Notes on the 200 Milk Questions PDF

- The 13 questions marked "no scripture needed" (for example #113, 70 AD) are quizzed as fact answers. Spoken numbers such as "seventy A D" are accepted.
- #106 (the twelve tribes) is quizzed as a fact answer: you say the list, and it's scored on how much of the list you got.
- "1 Peters 1:1" (#17) is read as 1 Peter 1:1.

## Notes on the Basic Camp PDF

- The document holds **49 precepts with 298 scriptures**.
- STUDY is headed (6) but lists 7 scriptures. OUR NAMES CHANGED has a note line ("Our ancestors the Israelites"), which is shown as a note.
- 11 scriptures have no key phrase in the PDF (for example 1 Esdras 4:26-27 and Psalms 68:17). They are tested in precept recall only.
