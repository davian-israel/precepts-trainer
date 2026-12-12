//! Study use-cases: choosing a study set, what to do next, reviewing an
//! answer, grading it, learning a new precept, and summarising progress
//! against each deck's 4-week plan.

use crate::domain::assessment::{assess_fact, assess_phrase, assess_recall, assess_reference, Assessment};
use crate::domain::card::{cards_for, question, CardId, CardKind, Grade, Question, Schedule};
use crate::domain::deck::{Catalog, Deck};
use crate::domain::plan::{Phase, StudyPlan, DAILY_MINUTES, PLAN_DAYS};
use crate::infrastructure::sqlite::{DeckSummary, PreceptProgress, Repo};
use chrono::{Local, NaiveDate};
use std::sync::Mutex;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Scheduled reviews, then new precepts.
    Review,
    /// Weakest cards, any kind; schedule only changes on a miss.
    Practice,
    /// Whole-precept recall drills (week 4).
    Exam,
}

impl Mode {
    pub fn parse(s: &str) -> Mode {
        match s {
            "practice" => Mode::Practice,
            "exam" => Mode::Exam,
            _ => Mode::Review,
        }
    }
    pub fn code(self) -> &'static str {
        match self {
            Mode::Review => "review",
            Mode::Practice => "practice",
            Mode::Exam => "exam",
        }
    }
}

pub enum NextStep {
    Ask(CardId),
    Learn(usize),
    Done { more_to_unlock: bool },
}

#[allow(dead_code)]
pub struct Dashboard {
    pub deck: &'static Deck,
    pub plan: StudyPlan,
    pub today: NaiveDate,
    pub day: i64,
    pub week: i64,
    pub phase: Phase,
    pub minutes_today: i64,
    pub due_now: i64,
    pub to_learn: Vec<usize>,
    pub progress: Vec<PreceptProgress>,
    pub reviews_today: i64,
    pub avg_today: f64,
    pub streak: i64,
    pub cards_mastered: u32,
    pub cards_total: u32,
    pub learned: usize,
    pub quizzable: usize,
}

pub struct StudyService {
    pub catalog: &'static Catalog,
    repo: Mutex<Repo>,
}

type Res<T> = Result<T, String>;
fn e(err: rusqlite::Error) -> String {
    err.to_string()
}

impl StudyService {
    pub fn new(catalog: &'static Catalog, repo: Repo) -> Res<StudyService> {
        for d in &catalog.decks {
            repo.seed_cards(&cards_for(d)).map_err(e)?;
        }
        Ok(StudyService { catalog, repo: Mutex::new(repo) })
    }

    fn repo(&self) -> std::sync::MutexGuard<'_, Repo> {
        self.repo.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub fn now() -> i64 {
        Local::now().timestamp()
    }
    pub fn today() -> NaiveDate {
        Local::now().date_naive()
    }
    fn day_key() -> String {
        Self::today().format("%Y-%m-%d").to_string()
    }

    // ---------- study sets ----------

    pub fn current_deck(&self) -> &'static Deck {
        let id = self.repo().setting("current_deck").ok().flatten();
        id.and_then(|i| self.catalog.get(&i)).unwrap_or_else(|| self.catalog.default_deck())
    }

    pub fn select_deck(&self, id: &str) -> Res<Option<&'static Deck>> {
        let Some(d) = self.catalog.get(id) else { return Ok(None) };
        self.repo().set_setting("current_deck", d.id).map_err(e)?;
        Ok(Some(d))
    }

    pub fn summary(&self, deck: &Deck) -> Res<DeckSummary> {
        self.repo().summary(deck.id).map_err(e)
    }

    /// The deck's plan; starts today the first time the deck is studied.
    pub fn plan(&self, deck: &Deck) -> Res<StudyPlan> {
        let repo = self.repo();
        let start = match repo.plan_start(deck.id).map_err(e)? {
            Some(d) => d,
            None => {
                let d = Self::today();
                repo.set_setting(&format!("plan_start:{}", deck.id), &d.format("%Y-%m-%d").to_string()).map_err(e)?;
                d
            }
        };
        Ok(StudyPlan { start })
    }

    pub fn plan_started(&self, deck: &Deck) -> Res<Option<NaiveDate>> {
        self.repo().plan_start(deck.id).map_err(e)
    }

    /// Unlock the precepts the plan says should be open by today.
    pub fn sync_unlocks(&self, deck: &Deck) -> Res<()> {
        let plan = self.plan(deck)?;
        let sizes: Vec<usize> = deck.corpus.precepts.iter().map(|p| p.weight()).collect();
        let n = plan.precepts_due(Self::today(), &sizes);
        let repo = self.repo();
        for (i, p) in deck.corpus.precepts.iter().enumerate().take(n) {
            if p.is_quizzable() {
                repo.unlock(deck.id, i, Self::now()).map_err(e)?;
            }
        }
        Ok(())
    }

    pub fn unlock_next_early(&self, deck: &Deck) -> Res<Option<usize>> {
        let repo = self.repo();
        let open: Vec<usize> = repo.unlocked(deck.id).map_err(e)?.into_iter().map(|u| u.0).collect();
        let next = deck.corpus.precepts.iter().position(|p| p.is_quizzable() && !open.contains(&p.idx));
        if let Some(i) = next {
            repo.unlock(deck.id, i, Self::now()).map_err(e)?;
        }
        Ok(next)
    }

    fn to_learn(&self, deck: &Deck) -> Res<Vec<usize>> {
        Ok(self.repo().unlocked(deck.id).map_err(e)?.into_iter().filter(|u| !u.1).map(|u| u.0).collect())
    }

    pub fn next(&self, deck: &Deck, mode: Mode, exclude: Option<&str>) -> Res<NextStep> {
        self.sync_unlocks(deck)?;
        match mode {
            Mode::Review => {
                if let Some((id, _)) = self.repo().next_due(deck.id, Self::now(), exclude).map_err(e)? {
                    return Ok(NextStep::Ask(id));
                }
                if let Some(p) = self.to_learn(deck)?.first() {
                    return Ok(NextStep::Learn(*p));
                }
                let open = self.repo().unlocked(deck.id).map_err(e)?.len();
                let quizzable = deck.corpus.precepts.iter().filter(|p| p.is_quizzable()).count();
                Ok(NextStep::Done { more_to_unlock: open < quizzable })
            }
            Mode::Practice | Mode::Exam => {
                let cands = self.repo().practice_candidates(deck.id, mode == Mode::Exam, 8).map_err(e)?;
                let pick = cands.iter().find(|c| Some(c.encode().as_str()) != exclude).or(cands.first());
                Ok(match pick {
                    Some(c) => NextStep::Ask(*c),
                    None => NextStep::Done { more_to_unlock: true },
                })
            }
        }
    }

    pub fn deck_of(&self, id: &CardId) -> Option<&'static Deck> {
        self.catalog.get(id.deck)
    }

    pub fn question(&self, id: CardId) -> Option<Question<'static>> {
        question(self.deck_of(&id)?, id)
    }

    pub fn assess(&self, id: CardId, transcript: &str) -> Option<Assessment> {
        let q = self.question(id)?;
        Some(match id.kind {
            CardKind::PhraseToReference => assess_reference(q.reference?, transcript),
            CardKind::ReferenceToPhrase => assess_phrase(q.reference?.key_phrase.as_deref()?, transcript),
            CardKind::PreceptRecall => assess_recall(&q.precept.references, transcript),
            CardKind::PreceptFromReferences => assess_phrase(&q.precept.title, transcript),
            CardKind::FactAnswer => assess_fact(&q.answer, transcript),
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn grade(&self, id: CardId, mode: Mode, grade: Grade, score: f64, transcript: &str, elapsed_ms: i64, extra_ms: i64) -> Res<Schedule> {
        let now = Self::now();
        let repo = self.repo();
        let current = repo.schedule(&id).map_err(e)?;
        let practice = mode != Mode::Review;
        let next = if practice && grade != Grade::Again { current } else { current.apply(grade, now) };
        if practice && grade != Grade::Again {
            repo.note_score(&id, score).map_err(e)?;
        } else {
            repo.save_schedule(&id, &next, score).map_err(e)?;
        }
        let day = Self::day_key();
        repo.log_review(&id, now, &day, score, grade.code(), transcript, elapsed_ms, practice).map_err(e)?;
        repo.add_time(&day, elapsed_ms.max(0) + extra_ms.max(0)).map_err(e)?;
        Ok(next)
    }

    pub fn learn_done(&self, deck: &Deck, precept: usize, elapsed_ms: i64) -> Res<()> {
        let repo = self.repo();
        repo.mark_learned(deck.id, precept, Self::now()).map_err(e)?;
        repo.add_time(&Self::day_key(), elapsed_ms).map_err(e)?;
        Ok(())
    }

    pub fn minutes_today(&self) -> Res<i64> {
        Ok(self.repo().time_on(&Self::day_key()).map_err(e)? / 60_000)
    }

    pub fn due_now(&self, deck: &Deck) -> Res<i64> {
        self.repo().count_due(deck.id, Self::now()).map_err(e)
    }

    pub fn reset(&self, deck: &Deck) -> Res<()> {
        self.repo().reset(deck.id).map_err(e)
    }

    pub fn progress(&self, deck: &Deck) -> Res<Vec<PreceptProgress>> {
        self.repo().progress(deck.id).map_err(e)
    }

    pub fn dashboard(&self, deck: &'static Deck) -> Res<Dashboard> {
        self.sync_unlocks(deck)?;
        let plan = self.plan(deck)?;
        let today = Self::today();
        let repo = self.repo();
        let day_key = Self::day_key();
        let progress = repo.progress(deck.id).map_err(e)?;
        let (reviews_today, avg_today) = repo.reviews_on(deck.id, &day_key).map_err(e)?;
        // streak: consecutive days (ending today or yesterday) with ≥ 5 minutes
        let days = repo.study_days().map_err(e)?;
        let mut streak = 0;
        let mut cursor = today;
        let has = |d: NaiveDate| days.iter().any(|(k, ms)| *k == d.format("%Y-%m-%d").to_string() && *ms >= 5 * 60_000);
        if !has(cursor) {
            cursor = cursor.pred_opt().unwrap_or(cursor);
        }
        while has(cursor) {
            streak += 1;
            cursor = match cursor.pred_opt() {
                Some(d) => d,
                None => break,
            };
        }
        let cards_total = progress.iter().map(|p| p.cards).sum();
        let cards_mastered = progress.iter().map(|p| p.mastered).sum();
        let learned = progress.iter().filter(|p| p.learned).count();
        let to_learn = repo.unlocked(deck.id).map_err(e)?.into_iter().filter(|u| !u.1).map(|u| u.0).collect();
        Ok(Dashboard {
            deck,
            plan,
            today,
            day: (plan.day_index(today) + 1).min(PLAN_DAYS),
            week: plan.week(today),
            phase: plan.phase(today),
            minutes_today: repo.time_on(&day_key).map_err(e)? / 60_000,
            due_now: repo.count_due(deck.id, Self::now()).map_err(e)?,
            to_learn,
            progress,
            reviews_today,
            avg_today,
            streak,
            cards_mastered,
            cards_total,
            learned,
            quizzable: deck.corpus.precepts.iter().filter(|p| p.is_quizzable()).count(),
        })
    }
}

pub const TARGET_MINUTES: i64 = DAILY_MINUTES;
