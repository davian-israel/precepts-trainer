//! HTML views (maud). Full pages wrap fragments that htmx swaps into #stage.

use crate::application::study::{Dashboard, Mode, TARGET_MINUTES};
use crate::domain::assessment::Assessment;
use crate::domain::card::{CardKind, Grade, Question};
use crate::domain::plan::Phase;
use crate::domain::precept::Precept;
use maud::{html, Markup, DOCTYPE};

pub fn page(title: &str, body: Markup) -> Markup {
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
            body {
                header.top {
                    a.brand href="/" { "Precepts" span { "Trainer" } }
                    nav {
                        a href="/" { "Today" }
                        a href="/precepts" { "Precepts" }
                        a href="/settings" { "Settings" }
                    }
                }
                main.wrap { (body) }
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

pub fn dashboard(d: &Dashboard, corpus: &crate::domain::precept::Corpus) -> Markup {
    let minutes_ratio = (d.minutes_today as f64 / TARGET_MINUTES as f64).min(1.0);
    let phase = match d.phase {
        Phase::Learning => "Learning phase — new precepts every day",
        Phase::Consolidation => "Week 4 — consolidation and exam drills",
        Phase::Finished => "Plan complete — keep reviewing to stay sharp",
    };
    let mastery = if d.cards_total == 0 { 0.0 } else { d.cards_mastered as f64 / d.cards_total as f64 };
    html! {
        section.hero {
            div.ring style=(format!("--p:{}", pct(minutes_ratio))) {
                div { strong { (d.minutes_today) } span { "of " (TARGET_MINUTES) " min" } }
            }
            div.hero-text {
                p.kicker { "Day " (d.day) " of 28 · Week " (d.week) }
                h1 { (phase) }
                p.muted {
                    (d.due_now) " cards due now"
                    @if !d.to_learn.is_empty() { " · " (d.to_learn.len()) " new precept" @if d.to_learn.len() > 1 { "s" } " to learn" }
                    @if d.streak > 0 { " · " (d.streak) "-day streak" }
                }
                a.btn.primary.big href="/session" { "Start today's session" }
                div.row {
                    a.btn href="/session?mode=practice" { "Practise weak spots" }
                    @if d.phase != Phase::Learning || d.learned >= corpus.precepts.len() {
                        a.btn href="/session?mode=exam" { "Exam drill" }
                    }
                }
            }
        }
        section.stats {
            div.stat { strong { (d.learned) "/" (corpus.precepts.len()) } span { "precepts learned" } }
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

pub fn session_shell(mode: Mode, minutes: i64) -> Markup {
    let title = match mode {
        Mode::Review => "Today's session",
        Mode::Practice => "Weak-spot practice",
        Mode::Exam => "Exam drill",
    };
    html! {
        div.sessionbar {
            strong { (title) }
            (minutes_badge(minutes, false))
            label.toggle { input #opt-voice type="checkbox" checked; span { "Read aloud" } }
            label.toggle { input #opt-hands type="checkbox"; span { "Hands-free" } }
        }
        div #stage hx-get=(format!("/session/next?mode={}", mode.code())) hx-trigger="load" {
            p.muted { "Loading…" }
        }
        p.small.muted.center #speech-support {}
    }
}

pub fn question(q: &Question, mode: Mode, due: i64) -> Markup {
    let kind = q.id.kind;
    html! {
        article.qcard data-kind=(kind.code()) data-speak=(q.spoken) data-phase="question" {
            div.qmeta {
                span.tag { (q.precept.title_case()) }
                span.muted.small {
                    @match kind {
                        CardKind::PhraseToReference => "Say the reference",
                        CardKind::ReferenceToPhrase => "Say the key phrase",
                        CardKind::PreceptRecall => "Recite every scripture",
                    }
                    @if mode == Mode::Review { " · " (due) " due" }
                }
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
                    button.btn.ghost type="submit" name="skip" value="1" { "Show me" }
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
        CardKind::ReferenceToPhrase => format!("{lead} {}", q.answer),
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
                    CardKind::ReferenceToPhrase => {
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
                p.small.muted { "How well did you know it? Suggested: " strong { (suggested.code()) } " — tap another to override." }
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

pub fn learn_prompt(p: &Precept) -> Markup {
    html! {
        article.qcard data-speak=(format!("New precept: {}. Let's learn its {} scriptures.", p.title_case(), p.references.len())) data-phase="learn" {
            p.kicker { "New precept" }
            h2 { (p.title_case()) }
            p.muted { (p.references.len()) " scriptures. Listen, repeat each one aloud, then start the quiz." }
            a.btn.primary.big href=(format!("/learn/{}", p.idx)) { "Learn it now" }
        }
    }
}

pub fn done(minutes: i64, more_to_unlock: bool, mode: Mode) -> Markup {
    let hit = minutes >= TARGET_MINUTES;
    html! {
        article.qcard data-speak=(if hit { "Well done. That's your thirty minutes for today." } else { "You're all caught up for now." }) data-phase="done" {
            h2 { @if hit { "30 minutes done 🎉" } @else { "All caught up" } }
            p.muted {
                "You've studied " (minutes) " of " (TARGET_MINUTES) " minutes today."
                @if mode == Mode::Review { " No more cards are due right now." }
            }
            div.row {
                @if more_to_unlock && !hit {
                    form method="post" action="/unlock-next" { button.btn.primary type="submit" { "Learn the next precept early" } }
                }
                a.btn href="/session?mode=practice" { "Practise weak spots" }
                a.btn href="/session?mode=exam" { "Exam drill" }
                a.btn.ghost href="/" { "Back to today" }
            }
        }
    }
}

pub fn learn_page(p: &Precept, total: usize) -> Markup {
    html! {
        section.card.learn data-phase="learn-page" {
            p.kicker { "Precept " (p.idx + 1) " of " (total) }
            h1 { (p.title_case()) }
            @if let Some(n) = &p.note { p.muted { (n) } }
            p.muted { "Press " strong { "Listen & repeat" } ": each scripture is read out, then there's a pause for you to say it back. Go through it twice, then start the quiz." }
            div.row {
                button #listen .btn.primary type="button" { "Listen & repeat" }
                button #listen-stop .btn.ghost type="button" { "Stop" }
            }
            ol.refs #reflist {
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
                button.btn.primary.big type="submit" { "I've studied this — quiz me" }
            }
        }
    }
}

pub fn precepts_page(corpus: &crate::domain::precept::Corpus, progress: &[crate::infrastructure::sqlite::PreceptProgress]) -> Markup {
    html! {
        section.card {
            h1 { "Basic Camp Precepts" }
            p.muted { (corpus.precepts.len()) " precepts · " (corpus.total_references()) " scriptures" }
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
                ol.refs {
                    @for r in &p.references {
                        li { strong { (r.label()) } @if let Some(ph) = &r.key_phrase { span { " — " (ph) } } }
                    }
                }
                a.btn href=(format!("/learn/{}", p.idx)) { "Study this precept" }
            }
        }
    }
}

pub fn settings_page(start: &str) -> Markup {
    html! {
        section.card {
            h1 { "Settings" }
            p { "Plan started on " strong { (start) } ". The plan introduces all 49 precepts over 21 days, then spends week 4 on consolidation." }
            h2 { "Voice" }
            p.muted { "Speech uses your browser: Chrome or Edge on desktop and Android, Safari on iPhone (with Siri / dictation enabled). The page must be opened over https (or localhost) for the microphone to work." }
            label.toggle { input #opt-rate type="range" min="0.7" max="1.3" step="0.05" value="0.95"; span { "Reading speed" } }
            h2 { "Start again" }
            form method="post" action="/reset" {
                label { input type="checkbox" name="confirm" value="yes" required; " Erase all progress and restart the 4-week plan from today" }
                div.row { button.btn.danger type="submit" { "Reset progress" } }
            }
        }
    }
}

pub fn login_page(error: bool) -> Markup {
    page("Sign in", html! {
        section.card.narrow {
            h1 { "Precepts Trainer" }
            @if error { p.err { "That passcode isn't right." } }
            form method="post" action="/login" {
                input type="password" name="passcode" placeholder="Passcode" autocomplete="current-password" required;
                button.btn.primary type="submit" { "Enter" }
            }
        }
    })
}
