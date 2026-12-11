//! The 4-week study plan: precepts are introduced over the first three weeks
//! (paced by number of scriptures, not number of precepts, so heavy precepts
//! like Immaculate Conception Lie count for more), and week four is pure
//! consolidation and exam drills.

use chrono::NaiveDate;

pub const PLAN_DAYS: i64 = 28;
pub const INTRO_DAYS: i64 = 21;
pub const DAILY_MINUTES: i64 = 30;

#[derive(Debug, Clone, Copy)]
pub struct StudyPlan {
    pub start: NaiveDate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Learning,
    Consolidation,
    Finished,
}

impl StudyPlan {
    /// 0-based day number.
    pub fn day_index(&self, today: NaiveDate) -> i64 {
        (today - self.start).num_days().max(0)
    }

    pub fn week(&self, today: NaiveDate) -> i64 {
        (self.day_index(today) / 7 + 1).min(4)
    }

    pub fn phase(&self, today: NaiveDate) -> Phase {
        let d = self.day_index(today);
        if d < INTRO_DAYS {
            Phase::Learning
        } else if d < PLAN_DAYS {
            Phase::Consolidation
        } else {
            Phase::Finished
        }
    }

    /// How many scriptures should have been introduced by the end of today.
    pub fn target_references(&self, today: NaiveDate, total: usize) -> usize {
        let d = (self.day_index(today) + 1).min(INTRO_DAYS) as f64;
        ((total as f64) * d / INTRO_DAYS as f64).ceil() as usize
    }

    /// Precepts (in syllabus order) that should be unlocked by today, given
    /// each precept's reference count.
    pub fn precepts_due(&self, today: NaiveDate, sizes: &[usize]) -> usize {
        let total: usize = sizes.iter().sum();
        let target = self.target_references(today, total);
        let mut acc = 0;
        let mut n = 0;
        for s in sizes {
            if acc >= target {
                break;
            }
            acc += s;
            n += 1;
        }
        n
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn everything_unlocked_by_day_21() {
        let start = NaiveDate::from_ymd_opt(2026, 12, 12).unwrap();
        let p = StudyPlan { start };
        let sizes = vec![7, 3, 5, 4, 6, 2, 9, 8];
        assert!(p.precepts_due(start, &sizes) >= 1);
        let day21 = start + chrono::Duration::days(20);
        assert_eq!(p.precepts_due(day21, &sizes), sizes.len());
        assert_eq!(p.phase(day21 + chrono::Duration::days(1)), Phase::Consolidation);
    }
}
