//! HTML views (maud). The body is boosted by htmx, so moving between pages
//! never reloads the document: the microphone and speech keep working, which
//! is what lets the app be driven entirely by voice.

use crate::application::study::{Dashboard, Mode, TARGET_MINUTES};
use crate::domain::assessment::Assessment;
use crate::domain::card::{CardKind, Grade, Question};
use crate::domain::deck::{Deck, PreceptForm};
use crate::domain::plan::Phase;
use crate::domain::precept::Precept;
use crate::infrastructure::sqlite::{DeckSummary, PreceptProgress};
use maud::{html, Markup, DOCTYPE};

/// `voice_page` tells the voice controller which commands apply here.
pub fn page(title: &str, deck: &Deck, voice_page: &str, body: Markup) -> Markup {
    html! {
        (DOCTYPE)
        html lang="en-GB" {
            head {
                meta charset="utf-8";
                meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover";
                meta name="theme-color" content="#14213d";
                meta name="apple-mobile-web-app-capable" content="yes";
                title { (title) " · Precepts Trainer" }
                link rel="manifest" href="/manifest.webmanifest";
                link rel="icon" href="/static/icon.svg" type="image/svg+xml";
                link rel="apple-touch-icon" href="/static/icon.svg";
                link rel="stylesheet" href="/static/style.css";
                script src="/static/htmx.min.js" {}
                script src="/static/app.js" defer {}
            }
            body hx-boost:inherited="true" {
                header.top {
                    a.brand href="/" { "Precepts" span { "Trainer" } }
                    nav {
                        a href="/" { "Today" }
                        a href="/decks" { "Study sets" }
                        a href="/precepts" { "List" }
                        a href="/settings" { "Settings" }
                    }
                }
                div.voicebar {
                    button #voice-btn .voice-btn type="button" aria-pressed="false" {
                        span.vdot {} span.vlbl { "Voice control off — tap to turn on" }
                    }
                    span #voice-heard .small.muted {}
                }
                main.wrap #page data-voice-page=(voice_page) data-deck=(deck.id) data-deck-name=(deck.name) {
                    (body)
                }
            }
        }
    }
}

fn pct(x: f64) -> i64 {
    (x * 100.0).round() as i64
}

pub fn minutes_badge(minutes: i64, oob: bool) -> Markup {
    let done = minutes >= TARGET_MINUTES;
    html! {
        span #today-min .pill.(if done { "ok" } else { "" }) hx-swap-oob=[oob.then_some("true")] {
            (minutes) " / " (TARGET_MINUTES) " min today"
        }
    }
}

fn deck_chip(deck: &Deck) -> Markup {
    html! {
        a.deckchip href="/decks" { span.small.muted { "Studying" } strong { (deck.name) } span.small { "Change ▾" } }
    }
}

pub fn dashboard(d: &Dashboard) -> Markup {
    let corpus = &d.deck.corpus;
    let minutes_ratio = (d.minutes_today as f64 / TARGET_MINUTES as f64).min(1.0);
    let phase = match d.phase {
        Phase::Learning => "Learning phase — new precepts every day",
        Phase::Consolidation => "Week 4 — consolidation and exam drills",
        Phase::Finished => "Plan complete — keep reviewing to stay sharp",
    };
    let mastery = if d.cards_total == 0 { 0.0 } else { d.cards_mastered as f64 / d.cards_total as f64 };
    let summary = format!(
        "{}. Day {} of 28. {} cards due. {}{} of {} minutes done today.",
        d.deck.name,
        d.day,
        d.due_now,
        if d.to_learn.is_empty() { String::new() } else { format!("{} new to learn. ", d.to_learn.len()) },
        d.minutes_today,
        TARGET_MINUTES
    );
    html! {
        div data-summary=(summary) {}
        (deck_chip(d.deck))
        section.hero {
            div.ring style=(format!("--p:{}", pct(minutes_ratio))) {
                div { strong { (d.minutes_today) } span { "of " (TARGET_MINUTES) " min" } }
            }
            div.hero-text {
                p.kicker { "Day " (d.day) " of 28 · Week " (d.week) }
                h1 { (phase) }
                p.muted {
                    (d.due_now) " cards due now"
                    @if !d.to_learn.is_empty() { " · " (d.to_learn.len()) " new to learn" }
                    @if d.streak > 0 { " · " (d.streak) "-day streak" }
                }
                a.btn.primary.big href="/session" data-voice="start" { "Start today's session" }
                div.row {
                    a.btn href="/session?mode=practice" data-voice="practice" { "Practise weak spots" }
                    a.btn href="/session?mode=exam" data-voice="exam" { "Exam drill" }
                }
            }
        }
        section.stats {
            div.stat { strong { (d.learned) "/" (d.quizzable) } span { "precepts learned" } }
            div.stat { strong { (pct(mastery)) "%" } span { "cards mastered" } }
            div.stat { strong { (d.reviews_today) } span { "answers today" } }
            div.stat { strong { (pct(d.avg_today)) "%" } span { "voice accuracy today" } }
        }
        @if !d.to_learn.is_empty() {
            section.card {
                h2 { "New today" }
                ul.plain {
                    @for i in &d.to_learn {
                        @let p = &corpus.precepts[*i];
                        li { a href=(format!("/learn/{i}")) { (p.title_case()) } span.muted { " · " (p.references.len()) " scriptures" } }
                    }
                }
            }
        }
        section.card {
            h2 { "All precepts" }
            div.grid {
                @for pr in &d.progress {
                    @let p = &corpus.precepts[pr.precept];
                    @let m = if pr.cards == 0 { 0.0 } else { pr.mastered as f64 / pr.cards as f64 };
                    a.tile.(if pr.learned { "learned" } else if pr.unlocked { "open" } else { "locked" }) href=(format!("/learn/{}", pr.precept)) {
                        span.t { (p.title_case()) }
                        span.bar { i style=(format!("width:{}%", pct(m))) {} }
                        span.m { (p.references.len()) " refs" @if pr.learned { " · " (pct(m)) "% mastered" } @else if !pr.unlocked { " · locked" } }
                    }
                }
            }
        }
    }
}

pub fn decks_page(decks: &[(&Deck, DeckSummary, Option<String>)], current: &Deck) -> Markup {
    let spoken = format!(
        "Choose a study set: {}.",
        decks.iter().map(|(d, _, _)| d.name).collect::<Vec<_>>().join(", or ")
    );
    html! {
        div data-summary=(spoken) {}
        section.card {
            h1 { "Study sets" }
            p.muted { "Each set has its own progress and its own 4-week plan. Your 30 minutes a day count across all sets." }
        }
        @for (d, s, started) in decks {
            @let quizzable = d.corpus.precepts.iter().filter(|p| p.is_quizzable()).count();
            @let m = if s.cards_total == 0 { 0.0 } else { s.cards_mastered as f64 / s.cards_total as f64 };
            form.card.deck.(if d.id == current.id { "current" } else { "" }) method="post" action=(format!("/decks/{}", d.id)) {
                h2 { (d.name) @if d.id == current.id { " " span.pill.ok { "Current" } } }
                p.muted { (d.description) " · " (quizzable) " precepts · " (d.corpus.total_references()) " scriptures" }
                span.bar { i style=(format!("width:{}%", pct(m))) {} }
                p.small.muted {
                    (s.learned) "/" (quizzable) " learned · " (pct(m)) "% of cards mastered"
                    @if let Some(st) = started { " · plan started " (st) } @else { " · not started yet" }
                }
                button.btn.primary type="submit" data-voice=(format!("deck:{}", d.id)) {
                    @if d.id == current.id { "Continue " (d.name) } @else { "Study " (d.name) }
                }
            }
        }
    }
}

pub fn session_shell(deck: &Deck, mode: Mode, minutes: i64) -> Markup {
    let title = match mode {
        Mode::Review => "Today's session",
        Mode::Practice => "Weak-spot practice",
        Mode::Exam => "Exam drill",
    };
    html! {
        div.sessionbar {
            strong { (title) }
            span.pill { (deck.name) }
            (minutes_badge(minutes, false))
        }
        div #stage hx-get=(format!("/session/next?mode={}", mode.code())) hx-trigger="load" {
            p.muted { "Loading…" }
        }
        p.small.muted.center #speech-support {}
    }
}

fn kind_label(kind: CardKind) -> &'static str {
    match kind {
        CardKind::PhraseToReference => "Say the reference",
        CardKind::ReferenceToPhrase => "Say the key phrase",
        CardKind::PreceptRecall => "Recite every scripture",
        CardKind::PreceptFromReferences => "Say the precept",
        CardKind::FactAnswer => "Say the answer",
    }
}

pub fn question(q: &Question, mode: Mode, due: i64) -> Markup {
    let kind = q.id.kind;
    html! {
        article.qcard data-kind=(kind.code()) data-speak=(q.spoken) data-hint=(q.hint) data-phase="question" {
            div.qmeta {
                span.tag { (q.precept.title_case()) }
                span.muted.small { (kind_label(kind)) @if mode == Mode::Review { " · " (due) " due" } }
            }
            h2.prompt { (q.prompt) }
            details.hint { summary { "Hint" } p { (q.hint) } }
            form #answer-form hx-post="/session/answer" hx-target="#stage" hx-swap="innerHTML" {
                input type="hidden" name="card" value=(q.id.encode());
                input type="hidden" name="mode" value=(mode.code());
                input type="hidden" name="elapsed_ms" value="0" data-clock="question";
                div.mic-row {
                    button #mic .mic type="button" aria-label="Speak your answer" { span.dot {} span.lbl { "Tap to speak" } }
                }
                textarea #transcript name="transcript" rows="3" placeholder="Your spoken answer appears here — or type it" {}
                div.row {
                    button.btn.primary type="submit" { "Check answer" }
                    button #skip-btn .btn.ghost type="submit" name="skip" value="1" { "Show me" }
                }
            }
        }
    }
}

fn spoken_feedback(a: &Assessment, q: &Question) -> String {
    let lead = if a.score >= 0.85 {
        "Correct."
    } else if a.score >= 0.6 {
        "Nearly."
    } else {
        "Not quite."
    };
    match q.id.kind {
        CardKind::PhraseToReference => format!("{lead} {}.", q.reference.map(|r| r.spoken()).unwrap_or_default()),
        CardKind::ReferenceToPhrase | CardKind::PreceptFromReferences => format!("{lead} {}", q.answer),
        CardKind::FactAnswer => format!("{lead} The answer is: {}", q.answer.replace('\n', ". ")),
        CardKind::PreceptRecall => {
            let missed: Vec<String> = a.hits.iter().filter(|h| h.1 < 0.75).map(|h| h.0.replace(':', " ")).collect();
            if missed.is_empty() {
                format!("{lead} {}", a.verdict)
            } else {
                format!("{lead} {}. You missed {}.", a.verdict, missed.join(", "))
            }
        }
    }
}

pub fn feedback(q: &Question, a: &Assessment, mode: Mode, transcript: &str, elapsed_ms: i64) -> Markup {
    let suggested = Grade::suggest(a.score, elapsed_ms, q.id.kind);
    let cls = if a.score >= 0.85 { "good" } else if a.score >= 0.6 { "mid" } else { "bad" };
    html! {
        article.qcard.feedback.(cls) data-speak=(spoken_feedback(a, q)) data-phase="feedback" data-suggested=(suggested.code()) {
            div.qmeta { span.tag { (q.precept.title_case()) } span.score { (pct(a.score)) "%" } }
            h2.verdict { (a.verdict) }
            p.small.muted { (q.prompt) }
            div.answer {
                span.lbl { "Answer" }
                @match q.id.kind {
                    CardKind::PhraseToReference => {
                        strong { (q.answer) }
                        @if let Some(p) = q.reference.and_then(|r| r.key_phrase.as_ref()) { p.muted { "“" (p) "”" } }
                    }
                    CardKind::FactAnswer => {
                        @for line in q.answer.lines() { strong.fact { (line) } }
                    }
                    CardKind::ReferenceToPhrase | CardKind::PreceptFromReferences => {
                        p.words {
                            @for (w, hit) in &a.words { span.(if *hit { "hit" } else { "miss" }) { (w) } " " }
                        }
                    }
                    CardKind::PreceptRecall => {
                        ul.hits {
                            @for (i, (label, s)) in a.hits.iter().enumerate() {
                                @let phrase = q.precept.references.get(i).and_then(|r| r.key_phrase.clone()).unwrap_or_default();
                                li.(if *s >= 1.0 { "hit" } else if *s >= 0.75 { "near" } else { "miss" }) {
                                    span.mark { @if *s >= 1.0 { "✓" } @else if *s >= 0.75 { "≈" } @else { "✗" } }
                                    strong { (label) } @if !phrase.is_empty() { span.muted { " — " (phrase) } }
                                }
                            }
                        }
                    }
                }
            }
            div.heard { span.lbl { "You said" } p { @if transcript.trim().is_empty() { em.muted { "(nothing)" } } @else { (transcript) } } }
            form #grade-form hx-post="/session/grade" hx-target="#stage" hx-swap="innerHTML" {
                input type="hidden" name="card" value=(q.id.encode());
                input type="hidden" name="mode" value=(mode.code());
                input type="hidden" name="score" value=(format!("{:.3}", a.score));
                input type="hidden" name="transcript" value=(transcript);
                input type="hidden" name="elapsed_ms" value=(elapsed_ms);
                input type="hidden" name="extra_ms" value="0" data-clock="feedback";
                p.small.muted { "How well did you know it? Suggested: " strong { (suggested.code()) } " — say or tap another to override." }
                div.grades {
                    @for g in [Grade::Again, Grade::Hard, Grade::Good, Grade::Easy] {
                        button.gbtn.(g.code()).(if g == suggested { "suggested" } else { "" }) type="submit" name="grade" value=(g.code()) data-grade=(g.code()) {
                            (match g { Grade::Again => "Again", Grade::Hard => "Hard", Grade::Good => "Good", Grade::Easy => "Easy" })
                        }
                    }
                }
            }
        }
    }
}

/// "What is love?" stays as it is; "Baptism" becomes "Baptism." (for speech).
fn sentence(s: &str) -> String {
    if s.ends_with(['?', '!', '.']) { s.to_string() } else { format!("{s}.") }
}

fn what(deck: &Deck) -> &'static str {
    match deck.form {
        PreceptForm::Topic => "precept",
        PreceptForm::Question => "question",
    }
}

fn size_words(p: &Precept) -> String {
    let n = p.references.len();
    match (n, p.answer.is_some()) {
        (0, true) => "No scripture needed".to_string(),
        (1, _) => "1 scripture".to_string(),
        (n, _) => format!("{n} scriptures"),
    }
}

pub fn learn_prompt(deck: &Deck, p: &Precept) -> Markup {
    html! {
        article.qcard data-speak=(format!("New {}: {} {}. Say learn it now.", what(deck), sentence(&p.spoken_title()), size_words(p))) data-phase="learn" {
            p.kicker { "New " (what(deck)) }
            h2 { (p.title_case()) }
            p.muted { (size_words(p)) ". Listen, repeat aloud, then start the quiz." }
            a.btn.primary.big href=(format!("/learn/{}", p.idx)) data-voice="learn" { "Learn it now" }
        }
    }
}

pub fn done(minutes: i64, more_to_unlock: bool, mode: Mode) -> Markup {
    let hit = minutes >= TARGET_MINUTES;
    html! {
        article.qcard data-speak=(if hit { "Well done. That's your thirty minutes for today. Say practice, exam, or home." } else { "You're all caught up. Say next precept, practice, exam, or home." }) data-phase="done" {
            h2 { @if hit { "30 minutes done 🎉" } @else { "All caught up" } }
            p.muted {
                "You've studied " (minutes) " of " (TARGET_MINUTES) " minutes today."
                @if mode == Mode::Review { " No more cards are due right now." }
            }
            div.row {
                @if more_to_unlock {
                    form method="post" action="/unlock-next" { button.btn.primary type="submit" data-voice="next-precept" { "Learn the next precept early" } }
                }
                a.btn href="/session?mode=practice" data-voice="practice" { "Practise weak spots" }
                a.btn href="/session?mode=exam" data-voice="exam" { "Exam drill" }
                a.btn.ghost href="/" data-voice="home" { "Back to today" }
            }
        }
    }
}

pub fn learn_page(deck: &Deck, p: &Precept) -> Markup {
    let total = deck.corpus.precepts.len();
    html! {
        section.card.learn {
            div data-summary=(format!("{} Say listen to hear the scriptures, then say quiz me.", sentence(&p.spoken_title()))) {}
            p.kicker { (deck.name) " · " (what(deck)) " " (p.idx + 1) " of " (total) }
            h1 { (p.title_case()) }
            @if let Some(n) = &p.note { p.note { (n) } }
            @if !p.is_quizzable() {
                p.muted { "This one has no answer scriptures in the source, so it isn't quizzed." }
            } @else {
                p.muted { "Say or tap " strong { "Listen & repeat" } ": each scripture is read out, then there's a pause for you to say it back. Go through it twice, then say " strong { "quiz me" } "." }
                div.row {
                    button #listen .btn.primary type="button" data-voice="listen" { "Listen & repeat" }
                    button #listen-stop .btn.ghost type="button" data-voice="stop" { "Stop" }
                }
                ol.refs #reflist {
                    @if let Some(ans) = &p.answer {
                        @for line in ans.lines() {
                            li.fact data-say=(line.replace(" - ", ": ")) { strong { (line) } }
                        }
                    }
                    @for r in &p.references {
                        li data-say=(match &r.key_phrase { Some(ph) => format!("{}. {}", r.spoken(), ph), None => r.spoken() }) {
                            strong { (r.label()) }
                            @if let Some(ph) = &r.key_phrase { span { " — " (ph) } }
                            span.canon { (r.book.canon.label()) }
                        }
                    }
                }
                form method="post" action=(format!("/learn/{}/done", p.idx)) {
                    input type="hidden" name="elapsed_ms" value="0" data-clock="page";
                    button.btn.primary.big type="submit" data-voice="quiz" { "I've studied this — quiz me" }
                }
            }
        }
    }
}

pub fn precepts_page(deck: &Deck, progress: &[PreceptProgress]) -> Markup {
    let corpus = &deck.corpus;
    html! {
        div data-summary=(format!("{} list. Say number, then a number, to study one. Or say home.", deck.name)) {}
        (deck_chip(deck))
        section.card {
            h1 { (deck.name) }
            p.muted { (corpus.precepts.len()) " " (what(deck)) "s · " (corpus.total_references()) " scriptures" }
        }
        @for p in &corpus.precepts {
            @let pr = progress.iter().find(|x| x.precept == p.idx);
            details.card.precept {
                summary {
                    strong { (p.title_case()) } " "
                    span.muted.small { "(" (p.references.len()) ")"
                        @if let Some(pr) = pr { @if pr.learned { " · " (pr.mastered) "/" (pr.cards) " cards mastered" } }
                    }
                }
                @if let Some(n) = &p.note { p.note { (n) } }
                ol.refs {
                    @if let Some(ans) = &p.answer { @for line in ans.lines() { li.fact { strong { (line) } } } }
                    @for r in &p.references {
                        li { strong { (r.label()) } @if let Some(ph) = &r.key_phrase { span { " — " (ph) } } }
                    }
                }
                a.btn href=(format!("/learn/{}", p.idx)) data-voice=(format!("item:{}", p.number.unwrap_or(p.idx as u32 + 1))) { "Study this" }
            }
        }
    }
}

pub fn settings_page(deck: &Deck, start: &str) -> Markup {
    html! {
        div data-summary="Settings. Say faster or slower to change the reading speed, or say home." {}
        section.card {
            h1 { "Settings" }
            p { strong { (deck.name) } ": plan started " (start) ". New material unlocks over 21 days, then week 4 is consolidation." }
            h2 { "Voice" }
            p.muted { "Speech uses your browser: Chrome or Edge on desktop and Android, Safari on iPhone (with Siri / dictation enabled)." }
            label.toggle { input #opt-voice type="checkbox" checked; span { "Read questions aloud" } }
            label.toggle { input #opt-rate type="range" min="0.7" max="1.3" step="0.05" value="0.95"; span { "Reading speed" } }
            h2 { "Voice commands" }
            (voice_help())
            h2 { "Start this set again" }
            form method="post" action="/reset" {
                label { input type="checkbox" name="confirm" value="yes" required; " Erase all progress in " (deck.name) " and restart its 4-week plan from today" }
                div.row { button.btn.danger type="submit" { "Reset " (deck.name) } }
            }
        }
    }
}

pub fn voice_help() -> Markup {
    let rows: &[(&str, &str)] = &[
        ("Anywhere", "“home” · “study sets” · “basic camp” · “68 precepts” · “milk questions” · “list” · “settings” · “start” · “practice” · “exam” · “status” · “help” · “pause” / “resume” · “faster” / “slower” · “voice off”"),
        ("Answering", "just say the answer · “repeat” · “hint” · “skip” or “I don't know”"),
        ("After an answer", "“good” or “next” (accept the suggestion) · “again” · “hard” · “easy” · “repeat”"),
        ("Learning", "“learn it now” · “listen” · “stop” · “quiz me” · “next precept”"),
        ("List page", "“number 12” or “study 12”"),
    ];
    html! {
        table.help {
            @for (k, v) in rows { tr { th { (k) } td { (v) } } }
        }
    }
}

pub fn login_page(error: bool) -> Markup {
    html! {
        (DOCTYPE)
        html lang="en-GB" {
            head {
                meta charset="utf-8";
                meta name="viewport" content="width=device-width, initial-scale=1";
                title { "Sign in · Precepts Trainer" }
                link rel="stylesheet" href="/static/style.css";
            }
            body {
                main.wrap {
                    section.card.narrow {
                        h1 { "Precepts Trainer" }
                        @if error { p.err { "That passcode isn't right." } }
                        form method="post" action="/login" {
                            input type="password" name="passcode" placeholder="Passcode" autocomplete="current-password" required;
                            button.btn.primary type="submit" { "Enter" }
                        }
                    }
                }
            }
        }
    }
}
