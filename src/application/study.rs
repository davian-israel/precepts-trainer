//! Study use-cases: what to do next, reviewing an answer, grading it,
//! learning a new precept, and summarising progress against the 4-week plan.

use crate::domain::assessment::{assess_phrase, assess_recall, assess_reference, Assessment};
use crate::domain::card::{cards_for, question, CardId, CardKind, Grade, Question, Schedule};
use crate::domain::plan::{Phase, StudyPlan, DAILY_MINUTES, PLAN_DAYS};
use crate::domain::precept::Corpus;
use crate::infrastructure::sqlite::{PreceptProgress, Repo};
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
    pub refs_total: usize,
    pub cards_mastered: u32,
    pub cards_total: u32,
    pub learned: usize,
}

pub struct StudyService {
    pub corpus: &'static Corpus,
    repo: Mutex<Repo>,
}

type Res<T> = Result<T, String>;
fn e(err: rusqlite::Error) -> String {
    err.to_string()
}

impl StudyService {
    pub fn new(corpus: &'static Corpus, repo: Repo) -> Res<StudyService> {
        repo.seed_cards(&cards_for(corpus)).map_err(e)?;
        Ok(StudyService { corpus, repo: Mutex::new(repo) })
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

    pub fn plan(&self) -> Res<StudyPlan> {
        let repo = self.repo();
        let start = match repo.plan_start().map_err(e)? {
            Some(d) => d,
            None => {
                let d = Self::today();
                repo.set_setting("plan_start", &d.format("%Y-%m-%d").to_string()).map_err(e)?;
                d
            }
        };
        Ok(StudyPlan { start })
    }

    /// Unlock the precepts the plan says should be open by today.
    pub fn sync_unlocks(&self) -> Res<()> {
        let plan = self.plan()?;
        let sizes: Vec<usize> = self.corpus.precepts.iter().map(|p| p.references.len()).collect();
        let n = plan.precepts_due(Self::today(), &sizes);
        let repo = self.repo();
        for i in 0..n {
            repo.unlock(i, Self::now()).map_err(e)?;
        }
        Ok(())
    }

    pub fn unlock_next_early(&self) -> Res<Option<usize>> {
        let repo = self.repo();
        let open: Vec<usize> = repo.unlocked().map_err(e)?.into_iter().map(|u| u.0).collect();
        let next = (0..self.corpus.precepts.len()).find(|i| !open.contains(i));
        if let Some(i) = next {
            repo.unlock(i, Self::now()).map_err(e)?;
        }
        Ok(next)
    }

    fn to_learn(&self) -> Res<Vec<usize>> {
        Ok(self.repo().unlocked().map_err(e)?.into_iter().filter(|u| !u.1).map(|u| u.0).collect())
    }

    pub fn next(&self, mode: Mode, exclude: Option<&str>) -> Res<NextStep> {
        self.sync_unlocks()?;
        match mode {
            Mode::Review => {
                if let Some((id, _)) = self.repo().next_due(Self::now(), exclude).map_err(e)? {
                    return Ok(NextStep::Ask(id));
                }
                if let Some(p) = self.to_learn()?.first() {
                    return Ok(NextStep::Learn(*p));
                }
                let open = self.repo().unlocked().map_err(e)?.len();
                Ok(NextStep::Done { more_to_unlock: open < self.corpus.precepts.len() })
            }
            Mode::Practice | Mode::Exam => {
                let cands = self.repo().practice_candidates(mode == Mode::Exam, 8).map_err(e)?;
                let pick = cands.iter().find(|c| Some(c.encode().as_str()) != exclude).or(cands.first());
                Ok(match pick {
                    Some(c) => NextStep::Ask(*c),
                    None => NextStep::Done { more_to_unlock: true },
                })
            }
        }
    }

    pub fn question(&self, id: CardId) -> Option<Question<'static>> {
        question(self.corpus, id)
    }

    pub fn assess(&self, id: CardId, transcript: &str) -> Option<Assessment> {
        let q = self.question(id)?;
        Some(match id.kind {
            CardKind::PhraseToReference => assess_reference(q.reference?, transcript),
            CardKind::ReferenceToPhrase => assess_phrase(q.reference?.key_phrase.as_deref()?, transcript),
            CardKind::PreceptRecall => assess_recall(&q.precept.references, transcript),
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

    pub fn learn_done(&self, precept: usize, elapsed_ms: i64) -> Res<()> {
        let repo = self.repo();
        repo.mark_learned(precept, Self::now()).map_err(e)?;
        repo.add_time(&Self::day_key(), elapsed_ms).map_err(e)?;
        Ok(())
    }

    pub fn minutes_today(&self) -> Res<i64> {
        Ok(self.repo().time_on(&Self::day_key()).map_err(e)? / 60_000)
    }

    pub fn due_now(&self) -> Res<i64> {
        self.repo().count_due(Self::now()).map_err(e)
    }

    pub fn reset(&self) -> Res<()> {
        self.repo().reset().map_err(e)
    }

    pub fn progress(&self) -> Res<Vec<PreceptProgress>> {
        self.repo().progress().map_err(e)
    }

    pub fn dashboard(&self) -> Res<Dashboard> {
        self.sync_unlocks()?;
        let plan = self.plan()?;
        let today = Self::today();
        let repo = self.repo();
        let day_key = Self::day_key();
        let progress = repo.progress().map_err(e)?;
        let (reviews_today, avg_today) = repo.reviews_on(&day_key).map_err(e)?;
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
        let to_learn = repo.unlocked().map_err(e)?.into_iter().filter(|u| !u.1).map(|u| u.0).collect();
        Ok(Dashboard {
            plan,
            today,
            day: (plan.day_index(today) + 1).min(PLAN_DAYS),
            week: plan.week(today),
            phase: plan.phase(today),
            minutes_today: repo.time_on(&day_key).map_err(e)? / 60_000,
            due_now: repo.count_due(Self::now()).map_err(e)?,
            to_learn,
            progress,
            reviews_today,
            avg_today,
            streak,
            refs_total: self.corpus.total_references(),
            cards_mastered,
            cards_total,
            learned,
        })
    }
}

pub const TARGET_MINUTES: i64 = DAILY_MINUTES;
