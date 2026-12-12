//! Flashcards and their spaced-repetition schedule (SM-2, tuned for a
//! 28-day goal: intervals are capped so every card is seen at least weekly).

use super::deck::{Deck, PreceptForm};
use super::precept::{Precept, ScriptureReference};

pub const MAX_INTERVAL_DAYS: f64 = 7.0;
pub const RELEARN_SECS: i64 = 8 * 60;
const DAY: f64 = 86_400.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CardKind {
    /// Hear the key phrase, say the reference.
    PhraseToReference,
    /// Hear the reference, say the key phrase.
    ReferenceToPhrase,
    /// Hear the precept (or question), recite all of its scriptures.
    PreceptRecall,
    /// Hear the scriptures, say which precept / question they answer.
    PreceptFromReferences,
    /// Hear a question that needs no scripture, say the fact ("70 AD").
    FactAnswer,
}

impl CardKind {
    pub fn code(self) -> &'static str {
        match self {
            CardKind::PhraseToReference => "p2r",
            CardKind::ReferenceToPhrase => "r2p",
            CardKind::PreceptRecall => "rec",
            CardKind::PreceptFromReferences => "q4r",
            CardKind::FactAnswer => "fact",
        }
    }
    pub fn from_code(s: &str) -> Option<CardKind> {
        Some(match s {
            "p2r" => CardKind::PhraseToReference,
            "r2p" => CardKind::ReferenceToPhrase,
            "rec" => CardKind::PreceptRecall,
            "q4r" => CardKind::PreceptFromReferences,
            "fact" => CardKind::FactAnswer,
            _ => return None,
        })
    }
}

/// Deck ids known to the card codec (kept in step with `deck::Catalog`).
pub const DECK_IDS: &[&str] = &["basic-camp", "q68", "milk200"];

/// Identity of a card: deck + kind + precept + (reference index).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CardId {
    pub deck: &'static str,
    pub kind: CardKind,
    pub precept: usize,
    pub reference: usize,
}

impl CardId {
    pub fn encode(&self) -> String {
        format!("{}/{}:{}:{}", self.deck, self.kind.code(), self.precept, self.reference)
    }
    pub fn decode(s: &str) -> Option<CardId> {
        let (deck, rest) = s.split_once('/')?;
        let deck = *DECK_IDS.iter().find(|d| **d == deck)?;
        let mut it = rest.split(':');
        let kind = CardKind::from_code(it.next()?)?;
        let precept = it.next()?.parse().ok()?;
        let reference = it.next()?.parse().ok()?;
        Some(CardId { deck, kind, precept, reference })
    }
}

/// Every card a deck produces.
pub fn cards_for(deck: &Deck) -> Vec<CardId> {
    let mut out = Vec::new();
    let id = deck.id;
    for p in &deck.corpus.precepts {
        if p.answer.is_some() {
            out.push(CardId { deck: id, kind: CardKind::FactAnswer, precept: p.idx, reference: 0 });
        }
        if p.references.is_empty() {
            continue; // nothing (more) to quiz (e.g. 68 Precepts #46)
        }
        for (ri, r) in p.references.iter().enumerate() {
            if r.key_phrase.is_some() {
                out.push(CardId { deck: id, kind: CardKind::PhraseToReference, precept: p.idx, reference: ri });
                out.push(CardId { deck: id, kind: CardKind::ReferenceToPhrase, precept: p.idx, reference: ri });
            }
        }
        out.push(CardId { deck: id, kind: CardKind::PreceptRecall, precept: p.idx, reference: 0 });
        if deck.form == PreceptForm::Question {
            out.push(CardId { deck: id, kind: CardKind::PreceptFromReferences, precept: p.idx, reference: 0 });
        }
    }
    out
}

/// What a card asks, resolved against its deck.
pub struct Question<'a> {
    pub id: CardId,
    pub precept: &'a Precept,
    pub reference: Option<&'a ScriptureReference>,
    pub prompt: String,
    pub spoken: String,
    pub hint: String,
    pub answer: String,
}

fn plural(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}

pub fn question<'a>(deck: &'a Deck, id: CardId) -> Option<Question<'a>> {
    let p = deck.corpus.precepts.get(id.precept)?;
    let topic = p.spoken_title();
    let n = p.references.len();
    Some(match id.kind {
        CardKind::PhraseToReference => {
            let r = p.references.get(id.reference)?;
            let phrase = r.key_phrase.clone()?;
            Question {
                id,
                precept: p,
                reference: Some(r),
                prompt: format!("Which scripture says “{phrase}”?"),
                spoken: format!("{topic}. Which scripture says: {phrase}?"),
                hint: format!("It's in {} ({})", r.written_book, r.book.canon.label()),
                answer: r.label(),
            }
        }
        CardKind::ReferenceToPhrase => {
            let r = p.references.get(id.reference)?;
            let phrase = r.key_phrase.clone()?;
            let first: String = phrase.split_whitespace().take(2).collect::<Vec<_>>().join(" ");
            Question {
                id,
                precept: p,
                reference: Some(r),
                prompt: format!("What does {} say?", r.label()),
                spoken: format!("{topic}. What does {} say?", r.spoken()),
                hint: format!("Starts with “{first} …”"),
                answer: phrase,
            }
        }
        CardKind::PreceptRecall => {
            let books: Vec<&str> = p.references.iter().map(|r| r.written_book.as_str()).collect();
            let (prompt, spoken) = match deck.form {
                PreceptForm::Topic => (
                    format!("Recite all {n} scripture{} for this precept.", plural(n)),
                    format!("Recite all {n} scripture{} for {topic}.", plural(n)),
                ),
                PreceptForm::Question => (
                    format!("{} — give the {n} scripture{}.", p.title, plural(n)),
                    format!("{topic} Give the {n} scripture{}.", plural(n)),
                ),
            };
            Question {
                id,
                precept: p,
                reference: None,
                prompt,
                spoken,
                hint: format!("Books: {}", books.join(", ")),
                answer: p.references.iter().map(|r| r.label()).collect::<Vec<_>>().join(" · "),
            }
        }
        CardKind::FactAnswer => {
            let answer = p.answer.clone()?;
            let first = answer.split_whitespace().next().unwrap_or("").chars().next().unwrap_or(' ');
            Question {
                id,
                precept: p,
                reference: None,
                prompt: p.title.clone(),
                spoken: topic.clone(),
                hint: format!("No scripture needed. Starts with “{first}…”"),
                answer,
            }
        }
        CardKind::PreceptFromReferences => {
            let labels: Vec<String> = p.references.iter().map(|r| r.label()).collect();
            let spoken_refs: Vec<String> = p.references.iter().map(|r| r.spoken()).collect();
            let first: String = p.title.split_whitespace().take(2).collect::<Vec<_>>().join(" ");
            let what = match deck.form {
                PreceptForm::Question => "question",
                PreceptForm::Topic => "precept",
            };
            Question {
                id,
                precept: p,
                reference: None,
                prompt: format!("Which {what} do {} answer?", labels.join(", ")),
                spoken: format!("Which {what} do these answer: {}?", spoken_refs.join("; ")),
                hint: format!("Starts with “{first} …”"),
                answer: p.title.clone(),
            }
        }
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grade {
    Again,
    Hard,
    Good,
    Easy,
}

impl Grade {
    pub fn from_code(s: &str) -> Option<Grade> {
        Some(match s {
            "again" => Grade::Again,
            "hard" => Grade::Hard,
            "good" => Grade::Good,
            "easy" => Grade::Easy,
            _ => return None,
        })
    }
    pub fn code(self) -> &'static str {
        match self {
            Grade::Again => "again",
            Grade::Hard => "hard",
            Grade::Good => "good",
            Grade::Easy => "easy",
        }
    }
    /// The grade the reviewer suggests from the voice score and answer time.
    pub fn suggest(score: f64, elapsed_ms: i64, kind: CardKind) -> Grade {
        let quick = match kind {
            CardKind::PreceptRecall => 45_000,
            CardKind::PreceptFromReferences => 15_000,
            CardKind::FactAnswer => 8_000,
            _ => 9_000,
        };
        if score >= 0.95 && elapsed_ms > 0 && elapsed_ms < quick {
            Grade::Easy
        } else if score >= 0.85 {
            Grade::Good
        } else if score >= 0.6 {
            Grade::Hard
        } else {
            Grade::Again
        }
    }
}

/// SM-2 schedule state of one card.
#[derive(Debug, Clone, Copy)]
pub struct Schedule {
    pub ease: f64,
    pub interval_days: f64,
    pub reps: u32,
    pub lapses: u32,
    pub due_at: i64,
}

impl Default for Schedule {
    fn default() -> Self {
        Schedule { ease: 2.5, interval_days: 0.0, reps: 0, lapses: 0, due_at: 0 }
    }
}

impl Schedule {
    pub fn apply(mut self, grade: Grade, now: i64) -> Schedule {
        match grade {
            Grade::Again => {
                self.reps = 0;
                self.lapses += 1;
                self.ease = (self.ease - 0.2).max(1.3);
                self.interval_days = 0.0;
                self.due_at = now + RELEARN_SECS;
                return self;
            }
            Grade::Hard => {
                self.ease = (self.ease - 0.15).max(1.3);
                self.interval_days = if self.reps == 0 { 1.0 } else { (self.interval_days * 1.2).max(1.0) };
            }
            Grade::Good => {
                self.interval_days = match self.reps {
                    0 => 1.0,
                    1 => 3.0,
                    _ => self.interval_days * self.ease,
                };
            }
            Grade::Easy => {
                self.ease += 0.1;
                self.interval_days = match self.reps {
                    0 => 3.0,
                    1 => 5.0,
                    _ => self.interval_days * self.ease * 1.3,
                };
            }
        }
        self.interval_days = self.interval_days.min(MAX_INTERVAL_DAYS);
        self.reps += 1;
        // due a little before the same time of day so it is ready next session
        self.due_at = now + (self.interval_days * DAY) as i64 - 3 * 3600;
        self
    }

    #[allow(dead_code)]
    pub fn mastered(&self) -> bool {
        self.reps >= 3
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn schedule_progression_is_capped() {
        let mut s = Schedule::default();
        for _ in 0..6 {
            s = s.apply(Grade::Good, 0);
        }
        assert!(s.interval_days <= MAX_INTERVAL_DAYS);
        let again = s.apply(Grade::Again, 100);
        assert_eq!(again.reps, 0);
        assert_eq!(again.due_at, 100 + RELEARN_SECS);
    }
    #[test]
    fn ids_round_trip() {
        let id = CardId { deck: "q68", kind: CardKind::ReferenceToPhrase, precept: 4, reference: 2 };
        assert_eq!(CardId::decode(&id.encode()), Some(id));
    }
}
