//! SQLite persistence for schedules, unlocks, reviews and study time.
//! Every row belongs to a deck; study time is shared across decks.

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

pub struct DeckSummary {
    pub learned: u32,
    pub cards_mastered: u32,
    pub cards_total: u32,
}

type R<T> = rusqlite::Result<T>;

const SCHEMA_VERSION: i64 = 2;

impl Repo {
    pub fn open(path: &str) -> R<Repo> {
        let conn = Connection::open(path)?;
        conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;")?;
        let repo = Repo { conn };
        repo.migrate()?;
        Ok(repo)
    }

    fn migrate(&self) -> R<()> {
        let version: i64 = self.conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        let has_cards: bool = self
            .conn
            .query_row("SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='cards'", [], |r| r.get::<_, i64>(0))?
            > 0;
        if has_cards && version < 2 {
            // v1 → v2: everything so far belongs to the Basic Camp deck.
            self.conn.execute_batch(
                "BEGIN;
                 ALTER TABLE cards ADD COLUMN deck TEXT NOT NULL DEFAULT 'basic-camp';
                 UPDATE cards SET id = 'basic-camp/' || id WHERE id NOT LIKE '%/%';
                 UPDATE reviews SET card_id = 'basic-camp/' || card_id WHERE card_id NOT LIKE '%/%';
                 CREATE TABLE precept_state2 (deck TEXT NOT NULL, precept INTEGER NOT NULL,
                    unlocked_at INTEGER NOT NULL, learned_at INTEGER, PRIMARY KEY (deck, precept));
                 INSERT INTO precept_state2 SELECT 'basic-camp', precept, unlocked_at, learned_at FROM precept_state;
                 DROP TABLE precept_state;
                 ALTER TABLE precept_state2 RENAME TO precept_state;
                 UPDATE settings SET key = 'plan_start:basic-camp' WHERE key = 'plan_start';
                 COMMIT;",
            )?;
        }
        self.conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS cards (
                id TEXT PRIMARY KEY, precept INTEGER NOT NULL, kind TEXT NOT NULL,
                ease REAL NOT NULL DEFAULT 2.5, interval REAL NOT NULL DEFAULT 0,
                reps INTEGER NOT NULL DEFAULT 0, lapses INTEGER NOT NULL DEFAULT 0,
                due_at INTEGER NOT NULL DEFAULT 0, last_score REAL, seen INTEGER NOT NULL DEFAULT 0,
                deck TEXT NOT NULL DEFAULT 'basic-camp');
             CREATE INDEX IF NOT EXISTS cards_due ON cards(deck, due_at);
             CREATE TABLE IF NOT EXISTS precept_state (deck TEXT NOT NULL, precept INTEGER NOT NULL,
                unlocked_at INTEGER NOT NULL, learned_at INTEGER, PRIMARY KEY (deck, precept));
             CREATE TABLE IF NOT EXISTS reviews (
                id INTEGER PRIMARY KEY, card_id TEXT NOT NULL, at INTEGER NOT NULL, day TEXT NOT NULL,
                score REAL NOT NULL, grade TEXT NOT NULL, transcript TEXT, elapsed_ms INTEGER NOT NULL,
                practice INTEGER NOT NULL DEFAULT 0);
             CREATE TABLE IF NOT EXISTS study_time (day TEXT PRIMARY KEY, ms INTEGER NOT NULL);",
        )?;
        self.conn.execute_batch(&format!("PRAGMA user_version = {SCHEMA_VERSION};"))?;
        Ok(())
    }

    pub fn seed_cards(&self, cards: &[CardId]) -> R<()> {
        let mut st = self.conn.prepare("INSERT OR IGNORE INTO cards(id, precept, kind, deck) VALUES (?1, ?2, ?3, ?4)")?;
        for c in cards {
            st.execute(params![c.encode(), c.precept as i64, c.kind.code(), c.deck])?;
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

    pub fn plan_start(&self, deck: &str) -> R<Option<NaiveDate>> {
        Ok(self
            .setting(&format!("plan_start:{deck}"))?
            .and_then(|s| NaiveDate::parse_from_str(&s, "%Y-%m-%d").ok()))
    }

    pub fn unlocked(&self, deck: &str) -> R<Vec<(usize, bool)>> {
        let mut st = self
            .conn
            .prepare("SELECT precept, learned_at IS NOT NULL FROM precept_state WHERE deck=?1 ORDER BY precept")?;
        let rows = st.query_map([deck], |r| Ok((r.get::<_, i64>(0)? as usize, r.get(1)?)))?;
        rows.collect()
    }

    pub fn unlock(&self, deck: &str, precept: usize, now: i64) -> R<()> {
        self.conn.execute(
            "INSERT OR IGNORE INTO precept_state(deck, precept, unlocked_at) VALUES (?1, ?2, ?3)",
            params![deck, precept as i64, now],
        )?;
        Ok(())
    }

    pub fn mark_learned(&self, deck: &str, precept: usize, now: i64) -> R<()> {
        self.unlock(deck, precept, now)?;
        self.conn.execute(
            "UPDATE precept_state SET learned_at=COALESCE(learned_at, ?3) WHERE deck=?1 AND precept=?2",
            params![deck, precept as i64, now],
        )?;
        // new cards become due at once, in a teaching order
        let ids: Vec<String> = {
            let mut st = self.conn.prepare("SELECT id FROM cards WHERE deck=?1 AND precept=?2 AND seen=0")?;
            let rows = st.query_map(params![deck, precept as i64], |r| r.get(0))?;
            rows.collect::<R<_>>()?
        };
        for id in ids {
            if let Some(c) = CardId::decode(&id) {
                let order = match c.kind.code() {
                    "p2r" => 0,
                    "r2p" => 100,
                    "rec" => 200,
                    _ => 300,
                } + c.reference as i64;
                self.conn.execute("UPDATE cards SET due_at=?2 WHERE id=?1", params![id, now - 1000 + order])?;
            }
        }
        Ok(())
    }

    const LEARNED: &'static str =
        "precept IN (SELECT precept FROM precept_state WHERE precept_state.deck = cards.deck AND learned_at IS NOT NULL)";

    pub fn next_due(&self, deck: &str, now: i64, exclude: Option<&str>) -> R<Option<(CardId, Schedule)>> {
        let sql = format!(
            "SELECT id, ease, interval, reps, lapses, due_at FROM cards
             WHERE deck=?3 AND {} AND due_at <= ?1 AND id != ?2 ORDER BY due_at, id LIMIT 1",
            Self::LEARNED
        );
        let row = self
            .conn
            .query_row(&sql, params![now, exclude.unwrap_or(""), deck], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    Schedule { ease: r.get(1)?, interval_days: r.get(2)?, reps: r.get(3)?, lapses: r.get(4)?, due_at: r.get(5)? },
                ))
            })
            .optional()?;
        let row = match (row, exclude) {
            (None, Some(_)) => return self.next_due(deck, now, None),
            (r, _) => r,
        };
        Ok(row.and_then(|(id, s)| CardId::decode(&id).map(|c| (c, s))))
    }

    pub fn count_due(&self, deck: &str, now: i64) -> R<i64> {
        let sql = format!("SELECT COUNT(*) FROM cards WHERE deck=?2 AND {} AND due_at <= ?1", Self::LEARNED);
        self.conn.query_row(&sql, params![now, deck], |r| r.get(0))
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

    pub fn reviews_on(&self, deck: &str, day: &str) -> R<(i64, f64)> {
        self.conn.query_row(
            "SELECT COUNT(*), COALESCE(AVG(score),0) FROM reviews WHERE day=?1 AND card_id LIKE ?2 || '/%'",
            [day, deck],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
    }

    /// Weakest learned cards first, with a little randomness.
    pub fn practice_candidates(&self, deck: &str, recall_only: bool, limit: i64) -> R<Vec<CardId>> {
        let sql = format!(
            "SELECT id FROM cards WHERE deck=?2 AND {} {} ORDER BY COALESCE(last_score, 0) + ease/10.0 + (ABS(RANDOM()) % 100)/400.0 LIMIT ?1",
            Self::LEARNED,
            if recall_only { "AND kind='rec'" } else { "" }
        );
        let mut st = self.conn.prepare(&sql)?;
        let rows = st.query_map(params![limit, deck], |r| r.get::<_, String>(0))?;
        Ok(rows.filter_map(|r| r.ok()).filter_map(|s| CardId::decode(&s)).collect())
    }

    pub fn progress(&self, deck: &str) -> R<Vec<PreceptProgress>> {
        let mut st = self.conn.prepare(
            "SELECT c.precept,
                    ps.precept IS NOT NULL, ps.learned_at IS NOT NULL,
                    COUNT(*), SUM(c.seen), SUM(CASE WHEN c.reps >= 3 THEN 1 ELSE 0 END),
                    COALESCE(AVG(c.last_score), 0)
             FROM cards c LEFT JOIN precept_state ps ON ps.deck = c.deck AND ps.precept = c.precept
             WHERE c.deck = ?1
             GROUP BY c.precept ORDER BY c.precept",
        )?;
        let rows = st.query_map([deck], |r| {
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

    pub fn summary(&self, deck: &str) -> R<DeckSummary> {
        self.conn.query_row(
            "SELECT (SELECT COUNT(*) FROM precept_state WHERE deck=?1 AND learned_at IS NOT NULL),
                    (SELECT COUNT(*) FROM cards WHERE deck=?1 AND reps >= 3),
                    (SELECT COUNT(*) FROM cards WHERE deck=?1)",
            [deck],
            |r| Ok(DeckSummary { learned: r.get(0)?, cards_mastered: r.get(1)?, cards_total: r.get(2)? }),
        )
    }

    pub fn reset(&self, deck: &str) -> R<()> {
        self.conn.execute("DELETE FROM reviews WHERE card_id LIKE ?1 || '/%'", [deck])?;
        self.conn.execute("DELETE FROM precept_state WHERE deck=?1", [deck])?;
        self.conn.execute("DELETE FROM settings WHERE key=?1", [format!("plan_start:{deck}")])?;
        self.conn.execute(
            "UPDATE cards SET ease=2.5, interval=0, reps=0, lapses=0, due_at=0, last_score=NULL, seen=0 WHERE deck=?1",
            [deck],
        )?;
        Ok(())
    }
}
