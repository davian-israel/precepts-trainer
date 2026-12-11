//! SQLite persistence for schedules, unlocks, reviews and study time.

use crate::domain::card::{CardId, Schedule};
use chrono::NaiveDate;
use rusqlite::{params, Connection, OptionalExtension};

pub struct Repo {
    conn: Connection,
}

#[allow(dead_code)]
pub struct PreceptProgress {
    pub precept: usize,
    pub unlocked: bool,
    pub learned: bool,
    pub cards: u32,
    pub seen: u32,
    pub mastered: u32,
    pub avg_score: f64,
}

type R<T> = rusqlite::Result<T>;

impl Repo {
    pub fn open(path: &str) -> R<Repo> {
        let conn = Connection::open(path)?;
        conn.execute_batch(
            "PRAGMA journal_mode=WAL;
             PRAGMA foreign_keys=ON;
             CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS cards (
                id TEXT PRIMARY KEY, precept INTEGER NOT NULL, kind TEXT NOT NULL,
                ease REAL NOT NULL DEFAULT 2.5, interval REAL NOT NULL DEFAULT 0,
                reps INTEGER NOT NULL DEFAULT 0, lapses INTEGER NOT NULL DEFAULT 0,
                due_at INTEGER NOT NULL DEFAULT 0, last_score REAL, seen INTEGER NOT NULL DEFAULT 0);
             CREATE INDEX IF NOT EXISTS cards_due ON cards(due_at);
             CREATE TABLE IF NOT EXISTS precept_state (
                precept INTEGER PRIMARY KEY, unlocked_at INTEGER NOT NULL, learned_at INTEGER);
             CREATE TABLE IF NOT EXISTS reviews (
                id INTEGER PRIMARY KEY, card_id TEXT NOT NULL, at INTEGER NOT NULL, day TEXT NOT NULL,
                score REAL NOT NULL, grade TEXT NOT NULL, transcript TEXT, elapsed_ms INTEGER NOT NULL,
                practice INTEGER NOT NULL DEFAULT 0);
             CREATE TABLE IF NOT EXISTS study_time (day TEXT PRIMARY KEY, ms INTEGER NOT NULL);",
        )?;
        Ok(Repo { conn })
    }

    pub fn seed_cards(&self, cards: &[CardId]) -> R<()> {
        let mut st = self.conn.prepare("INSERT OR IGNORE INTO cards(id, precept, kind) VALUES (?1, ?2, ?3)")?;
        for c in cards {
            st.execute(params![c.encode(), c.precept as i64, c.kind.code()])?;
        }
        Ok(())
    }

    pub fn setting(&self, key: &str) -> R<Option<String>> {
        self.conn.query_row("SELECT value FROM settings WHERE key=?1", [key], |r| r.get(0)).optional()
    }
    pub fn set_setting(&self, key: &str, value: &str) -> R<()> {
        self.conn.execute(
            "INSERT INTO settings(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            [key, value],
        )?;
        Ok(())
    }

    pub fn plan_start(&self) -> R<Option<NaiveDate>> {
        Ok(self.setting("plan_start")?.and_then(|s| NaiveDate::parse_from_str(&s, "%Y-%m-%d").ok()))
    }

    pub fn unlocked(&self) -> R<Vec<(usize, bool)>> {
        let mut st = self.conn.prepare("SELECT precept, learned_at IS NOT NULL FROM precept_state ORDER BY precept")?;
        let rows = st.query_map([], |r| Ok((r.get::<_, i64>(0)? as usize, r.get(1)?)))?;
        rows.collect()
    }

    pub fn unlock(&self, precept: usize, now: i64) -> R<()> {
        self.conn.execute(
            "INSERT OR IGNORE INTO precept_state(precept, unlocked_at) VALUES (?1, ?2)",
            params![precept as i64, now],
        )?;
        Ok(())
    }

    pub fn mark_learned(&self, precept: usize, now: i64) -> R<()> {
        self.unlock(precept, now)?;
        self.conn.execute(
            "UPDATE precept_state SET learned_at=COALESCE(learned_at, ?2) WHERE precept=?1",
            params![precept as i64, now],
        )?;
        // new cards become due at once, ordered: every "phrase → reference",
        // then every "reference → phrase", then the whole-precept recall
        let ids: Vec<String> = {
            let mut st = self.conn.prepare("SELECT id FROM cards WHERE precept=?1 AND seen=0")?;
            let rows = st.query_map([precept as i64], |r| r.get(0))?;
            rows.collect::<R<_>>()?
        };
        for id in ids {
            if let Some(c) = CardId::decode(&id) {
                let order = match c.kind.code() {
                    "p2r" => 0,
                    "r2p" => 100,
                    _ => 200,
                } + c.reference as i64;
                self.conn.execute("UPDATE cards SET due_at=?2 WHERE id=?1", params![id, now - 1000 + order])?;
            }
        }
        Ok(())
    }

    fn learned_clause() -> &'static str {
        "precept IN (SELECT precept FROM precept_state WHERE learned_at IS NOT NULL)"
    }

    pub fn next_due(&self, now: i64, exclude: Option<&str>) -> R<Option<(CardId, Schedule)>> {
        let sql = format!(
            "SELECT id, ease, interval, reps, lapses, due_at FROM cards
             WHERE {} AND due_at <= ?1 AND id != ?2 ORDER BY due_at, id LIMIT 1",
            Self::learned_clause()
        );
        let row = self
            .conn
            .query_row(&sql, params![now, exclude.unwrap_or("")], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    Schedule { ease: r.get(1)?, interval_days: r.get(2)?, reps: r.get(3)?, lapses: r.get(4)?, due_at: r.get(5)? },
                ))
            })
            .optional()?;
        // if the only due card is the excluded one, allow it
        let row = match (row, exclude) {
            (None, Some(_)) => return self.next_due(now, None),
            (r, _) => r,
        };
        Ok(row.and_then(|(id, s)| CardId::decode(&id).map(|c| (c, s))))
    }

    pub fn count_due(&self, now: i64) -> R<i64> {
        let sql = format!("SELECT COUNT(*) FROM cards WHERE {} AND due_at <= ?1", Self::learned_clause());
        self.conn.query_row(&sql, [now], |r| r.get(0))
    }

    pub fn schedule(&self, id: &CardId) -> R<Schedule> {
        self.conn.query_row(
            "SELECT ease, interval, reps, lapses, due_at FROM cards WHERE id=?1",
            [id.encode()],
            |r| Ok(Schedule { ease: r.get(0)?, interval_days: r.get(1)?, reps: r.get(2)?, lapses: r.get(3)?, due_at: r.get(4)? }),
        )
    }

    pub fn save_schedule(&self, id: &CardId, s: &Schedule, score: f64) -> R<()> {
        self.conn.execute(
            "UPDATE cards SET ease=?2, interval=?3, reps=?4, lapses=?5, due_at=?6, last_score=?7, seen=1 WHERE id=?1",
            params![id.encode(), s.ease, s.interval_days, s.reps, s.lapses, s.due_at, score],
        )?;
        Ok(())
    }

    pub fn note_score(&self, id: &CardId, score: f64) -> R<()> {
        self.conn.execute("UPDATE cards SET last_score=?2 WHERE id=?1", params![id.encode(), score])?;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn log_review(&self, id: &CardId, now: i64, day: &str, score: f64, grade: &str, transcript: &str, elapsed_ms: i64, practice: bool) -> R<()> {
        self.conn.execute(
            "INSERT INTO reviews(card_id, at, day, score, grade, transcript, elapsed_ms, practice) VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
            params![id.encode(), now, day, score, grade, transcript, elapsed_ms, practice as i64],
        )?;
        Ok(())
    }

    pub fn add_time(&self, day: &str, ms: i64) -> R<()> {
        let ms = ms.clamp(0, 15 * 60 * 1000);
        self.conn.execute(
            "INSERT INTO study_time(day, ms) VALUES (?1, ?2) ON CONFLICT(day) DO UPDATE SET ms = ms + excluded.ms",
            params![day, ms],
        )?;
        Ok(())
    }

    pub fn time_on(&self, day: &str) -> R<i64> {
        Ok(self.conn.query_row("SELECT ms FROM study_time WHERE day=?1", [day], |r| r.get(0)).optional()?.unwrap_or(0))
    }

    pub fn study_days(&self) -> R<Vec<(String, i64)>> {
        let mut st = self.conn.prepare("SELECT day, ms FROM study_time ORDER BY day")?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        rows.collect()
    }

    pub fn reviews_on(&self, day: &str) -> R<(i64, f64)> {
        self.conn.query_row(
            "SELECT COUNT(*), COALESCE(AVG(score),0) FROM reviews WHERE day=?1",
            [day],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
    }

    /// Weakest learned cards first, with a little randomness.
    pub fn practice_candidates(&self, recall_only: bool, limit: i64) -> R<Vec<CardId>> {
        let sql = format!(
            "SELECT id FROM cards WHERE {} {} ORDER BY COALESCE(last_score, 0) + ease/10.0 + (ABS(RANDOM()) % 100)/400.0 LIMIT ?1",
            Self::learned_clause(),
            if recall_only { "AND kind='rec'" } else { "" }
        );
        let mut st = self.conn.prepare(&sql)?;
        let rows = st.query_map([limit], |r| r.get::<_, String>(0))?;
        Ok(rows.filter_map(|r| r.ok()).filter_map(|s| CardId::decode(&s)).collect())
    }

    pub fn progress(&self) -> R<Vec<PreceptProgress>> {
        let mut st = self.conn.prepare(
            "SELECT c.precept,
                    ps.precept IS NOT NULL, ps.learned_at IS NOT NULL,
                    COUNT(*), SUM(c.seen), SUM(CASE WHEN c.reps >= 3 THEN 1 ELSE 0 END),
                    COALESCE(AVG(c.last_score), 0)
             FROM cards c LEFT JOIN precept_state ps ON ps.precept = c.precept
             GROUP BY c.precept ORDER BY c.precept",
        )?;
        let rows = st.query_map([], |r| {
            Ok(PreceptProgress {
                precept: r.get::<_, i64>(0)? as usize,
                unlocked: r.get(1)?,
                learned: r.get(2)?,
                cards: r.get(3)?,
                seen: r.get(4)?,
                mastered: r.get(5)?,
                avg_score: r.get(6)?,
            })
        })?;
        rows.collect()
    }

    pub fn reset(&self) -> R<()> {
        self.conn.execute_batch(
            "DELETE FROM reviews; DELETE FROM study_time; DELETE FROM precept_state; DELETE FROM settings WHERE key='plan_start';
             UPDATE cards SET ease=2.5, interval=0, reps=0, lapses=0, due_at=0, last_score=NULL, seen=0;",
        )
    }
}
