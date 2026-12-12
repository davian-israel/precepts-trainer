//! The body of knowledge being memorised: precepts (topics), each proven by a
//! list of scripture references with a short key phrase.

use super::ontology::{book_by_written_name, Book};
use serde::Deserialize;

/// Chapter and (optional) first verse of a reference, plus the exact text as
/// written ("25:21-25, 30").
#[derive(Debug, Clone)]
pub struct Locator {
    pub chapter: u32,
    pub verse: Option<u32>,
    pub raw: String,
}

impl Locator {
    pub fn parse(raw: &str) -> Option<Locator> {
        let raw = raw.trim();
        let mut parts = raw.splitn(2, ':');
        let chapter = parts.next()?.trim().parse().ok()?;
        let verse = parts.next().and_then(|v| {
            let digits: String = v.trim().chars().take_while(|c| c.is_ascii_digit()).collect();
            digits.parse().ok()
        });
        Some(Locator { chapter, verse, raw: raw.to_string() })
    }

    /// How a reader would say it: "chapter 147, verses 19 to 20".
    pub fn spoken(&self) -> String {
        if self.verse.is_none() {
            return format!("chapter {}", self.chapter);
        }
        let rest = self.raw.splitn(2, ':').nth(1).unwrap_or("");
        let rest = rest.replace('-', " to ").replace(',', ", and ");
        format!("{} verse {}", self.chapter, rest.trim())
    }
}

#[derive(Debug, Clone)]
pub struct ScriptureReference {
    pub book: &'static Book,
    /// Book name exactly as the document writes it (e.g. "Ecclesiasticus").
    pub written_book: String,
    pub locator: Locator,
    pub key_phrase: Option<String>,
}

impl ScriptureReference {
    pub fn label(&self) -> String {
        format!("{} {}", self.written_book, self.locator.raw)
    }
    pub fn spoken(&self) -> String {
        format!("{} {}", self.written_book, self.locator.spoken())
    }
}

/// A precept: a doctrinal point and the scriptures that prove it.
#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct Precept {
    pub idx: usize,
    /// Number as printed in the source (68 Precepts skips #66).
    pub number: Option<u32>,
    pub title: String,
    pub expected_count: usize,
    pub note: Option<String>,
    pub references: Vec<ScriptureReference>,
    /// A factual answer, for questions that need no scripture ("70 AD").
    pub answer: Option<String>,
}

impl Precept {
    /// Something to quiz: scriptures, or a factual answer.
    pub fn is_quizzable(&self) -> bool {
        !self.references.is_empty() || self.answer.is_some()
    }

    /// Weight in the study plan (a fact counts like one scripture).
    pub fn weight(&self) -> usize {
        self.references.len().max(usize::from(self.answer.is_some()))
    }

    /// The precept as it should be spoken (no list number).
    pub fn spoken_title(&self) -> String {
        if self.title.chars().any(|c| c.is_lowercase()) {
            self.title.clone()
        } else {
            self.title_case()
        }
    }

    pub fn title_case(&self) -> String {
        if self.title.chars().any(|c| c.is_lowercase()) {
            return match self.number {
                Some(n) => format!("{n}. {}", self.title),
                None => self.title.clone(),
            };
        }
        self.title
            .split_whitespace()
            .map(|w| {
                let lw = w.to_lowercase();
                if ["of", "the", "in", "is", "for", "to", "not"].contains(&lw.as_str()) {
                    lw
                } else {
                    let mut c = lw.chars();
                    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
                }
            })
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// The whole syllabus.
#[derive(Debug)]
pub struct Corpus {
    pub precepts: Vec<Precept>,
}

#[derive(Deserialize)]
struct RawRef {
    book: String,
    cv: String,
    phrase: Option<String>,
}
#[derive(Deserialize)]
struct RawPrecept {
    title: String,
    count: usize,
    refs: Vec<RawRef>,
    note: Option<String>,
    number: Option<u32>,
    #[serde(default)]
    answer: Option<String>,
}

impl Corpus {
    pub fn from_json(json: &str) -> Result<Corpus, String> {
        let raw: Vec<RawPrecept> = serde_json::from_str(json).map_err(|e| e.to_string())?;
        let mut precepts = Vec::new();
        for (idx, p) in raw.into_iter().enumerate() {
            let mut references = Vec::new();
            for r in p.refs {
                let book = book_by_written_name(&r.book).ok_or_else(|| format!("unknown book {}", r.book))?;
                let locator = Locator::parse(&r.cv).ok_or_else(|| format!("bad locator {} {}", r.book, r.cv))?;
                references.push(ScriptureReference { book, written_book: r.book, locator, key_phrase: r.phrase });
            }
            precepts.push(Precept { idx, number: p.number, answer: p.answer, title: p.title, expected_count: p.count, note: p.note, references });
        }
        Ok(Corpus { precepts })
    }

    pub fn total_references(&self) -> usize {
        self.precepts.iter().map(|p| p.references.len()).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn corpus_loads() {
        let c = Corpus::from_json(include_str!("../../data/precepts.json")).unwrap();
        assert_eq!(c.precepts.len(), 49);
        assert!(c.total_references() > 290);
        let l = Locator::parse("147:19-20").unwrap();
        assert_eq!((l.chapter, l.verse), (147, Some(19)));
        assert_eq!(Locator::parse("12").unwrap().verse, None);
    }
}
