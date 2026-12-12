//! Reviewing a spoken answer. Speech recognisers write numbers and book names
//! in many ways ("first Peter three twenty one", "1st Peter 3:21",
//! "1 Peter 321"), and drop or modernise words of a key phrase. This module
//! turns a transcript into a score between 0 and 1 with an explanation.

use super::ontology::{alias_index, Book, BOOKS};
use super::precept::ScriptureReference;
use strsim::jaro_winkler;

/// A reference heard in a transcript.
#[derive(Debug, Clone)]
pub struct HeardReference {
    pub book: &'static Book,
    pub numbers: Vec<u32>,
}

#[derive(Debug, Clone)]
pub struct Assessment {
    /// 0.0 ..= 1.0
    pub score: f64,
    /// Short human explanation, e.g. "Right book, wrong verse".
    pub verdict: String,
    /// For phrase answers: each target word and whether it was heard.
    pub words: Vec<(String, bool)>,
    /// For topic recall: each reference and how well it was recalled.
    pub hits: Vec<(String, f64)>,
}

// ---------- normalisation ----------

fn unit(w: &str) -> Option<u32> {
    Some(match w {
        "zero" | "oh" => 0,
        "one" | "won" => 1,
        "two" | "too" => 2,
        "three" => 3,
        "four" | "for" => 4,
        "five" => 5,
        "six" => 6,
        "seven" => 7,
        "eight" | "ate" => 8,
        "nine" => 9,
        _ => return None,
    })
}
fn teen(w: &str) -> Option<u32> {
    Some(match w {
        "ten" => 10,
        "eleven" => 11,
        "twelve" => 12,
        "thirteen" => 13,
        "fourteen" => 14,
        "fifteen" => 15,
        "sixteen" => 16,
        "seventeen" => 17,
        "eighteen" => 18,
        "nineteen" => 19,
        _ => return None,
    })
}
fn tens(w: &str) -> Option<u32> {
    Some(match w {
        "twenty" => 20,
        "thirty" => 30,
        "forty" | "fourty" => 40,
        "fifty" => 50,
        "sixty" => 60,
        "seventy" => 70,
        "eighty" => 80,
        "ninety" => 90,
        _ => return None,
    })
}
fn ordinal(w: &str) -> Option<u32> {
    Some(match w {
        "first" | "1st" | "i" => 1,
        "second" | "2nd" | "ii" => 2,
        "third" | "3rd" | "iii" => 3,
        _ => return None,
    })
}

/// Lower-case, split digits from punctuation, and turn number words into
/// digits. "First Peter chapter three verse twenty one" →
/// ["1","peter","chapter","3","verse","21"].
pub fn tokens_for_references(text: &str) -> Vec<String> {
    let lowered = text.to_lowercase();
    let mut raw: Vec<String> = Vec::new();
    for t in lowered.split(|c: char| c.is_whitespace() || matches!(c, ':' | '-' | '–' | ',' | '.' | ';' | '?' | '!' | '"')) {
        let t = t.trim_matches(|c: char| !c.is_alphanumeric() && c != '\'');
        if t.is_empty() {
            continue;
        }
        // split "3rd" stays, "21st" → digits handled below
        raw.push(t.to_string());
    }
    let mut out: Vec<String> = Vec::new();
    let mut i = 0;
    while i < raw.len() {
        let w = raw[i].as_str();
        // an ordinal only counts as a book number when followed by a word
        if let Some(n) = ordinal(w) {
            let next_is_word = raw.get(i + 1).map(|n| n.chars().all(|c| c.is_alphabetic())).unwrap_or(false);
            if next_is_word && (w != "i" || raw.get(i + 1).map(|n| is_book_word(n)).unwrap_or(false)) {
                out.push(n.to_string());
                i += 1;
                continue;
            }
        }
        // "one hundred forty seven", "twenty one", "sixteen"
        let mut value: Option<u32> = None;
        let mut j = i;
        if let Some(u) = unit(raw[j].as_str()) {
            value = Some(u);
            j += 1;
            if raw.get(j).map(|s| s == "hundred").unwrap_or(false) {
                value = Some(u * 100);
                j += 1;
                if raw.get(j).map(|s| s == "and").unwrap_or(false) {
                    j += 1;
                }
                if let Some(t) = raw.get(j).and_then(|s| tens(s)) {
                    value = Some(u * 100 + t);
                    j += 1;
                    if let Some(u2) = raw.get(j).and_then(|s| unit(s)) {
                        value = Some(u * 100 + t + u2);
                        j += 1;
                    }
                } else if let Some(t) = raw.get(j).and_then(|s| teen(s).or_else(|| unit(s))) {
                    value = Some(u * 100 + t);
                    j += 1;
                }
            }
        } else if let Some(t) = teen(raw[j].as_str()) {
            value = Some(t);
            j += 1;
        } else if let Some(t) = tens(raw[j].as_str()) {
            value = Some(t);
            j += 1;
            if let Some(u) = raw.get(j).and_then(|s| unit(s)) {
                value = Some(t + u);
                j += 1;
            }
        }
        // a bare "for"/"too"/"won"/"ate" only becomes a number next to other numbers
        if let Some(v) = value {
            let homophone = matches!(raw[i].as_str(), "for" | "too" | "won" | "ate" | "oh") && j == i + 1;
            let prev_num = out.last().map(|p| p.chars().all(|c| c.is_ascii_digit())).unwrap_or(false);
            let next_num = raw.get(j).map(|n| is_numberish(n)).unwrap_or(false);
            if !homophone || prev_num || next_num {
                out.push(v.to_string());
                i = j;
                continue;
            }
        }
        // strip ordinal suffix on digits: "21st" → "21"
        let digits: String = w.chars().take_while(|c| c.is_ascii_digit()).collect();
        if !digits.is_empty() && digits.len() < w.len() && matches!(&w[digits.len()..], "st" | "nd" | "rd" | "th") {
            out.push(digits);
        } else {
            out.push(w.to_string());
        }
        i += 1;
    }
    out
}

fn is_numberish(w: &str) -> bool {
    w.chars().all(|c| c.is_ascii_digit()) || unit(w).is_some() || teen(w).is_some() || tens(w).is_some()
}

fn is_book_word(w: &str) -> bool {
    BOOKS.iter().any(|b| b.aliases.iter().any(|a| a.split_whitespace().any(|p| p == w)))
}

fn is_separator(w: &str) -> bool {
    matches!(w, "chapter" | "chapters" | "verse" | "verses" | "versus" | "through" | "thru" | "to" | "and" | "colon" | "v" | "vs" | "ch")
}

/// Every reference spoken in a transcript, in order.
pub fn extract_references(text: &str) -> Vec<HeardReference> {
    let toks = tokens_for_references(text);
    let idx = alias_index();
    let mut found = Vec::new();
    let mut i = 0;
    while i < toks.len() {
        let mut matched: Option<(&'static Book, usize)> = None;
        // exact alias, longest window first
        for len in (1..=4).rev() {
            if i + len > toks.len() {
                continue;
            }
            let window = toks[i..i + len].join(" ");
            if let Some(b) = idx.get(window.as_str()) {
                matched = Some((b, len));
                break;
            }
        }
        // fuzzy alias, only when a number follows (keeps phrases from matching)
        if matched.is_none() {
            let mut best: Option<(&'static Book, usize, f64)> = None;
            for len in 1..=3 {
                if i + len >= toks.len() || !toks[i + len].chars().all(|c| c.is_ascii_digit()) {
                    continue;
                }
                let window = toks[i..i + len].join(" ");
                if window.len() < 4 {
                    continue;
                }
                for (alias, book) in idx.iter() {
                    if alias.len() < 4 {
                        continue;
                    }
                    let s = jaro_winkler(&window, alias);
                    if s >= 0.9 && best.map(|b| s > b.2).unwrap_or(true) {
                        best = Some((book, len, s));
                    }
                }
            }
            matched = best.map(|(b, l, _)| (b, l));
        }
        match matched {
            Some((book, len)) => {
                let mut j = i + len;
                let mut numbers = Vec::new();
                while j < toks.len() {
                    let t = &toks[j];
                    // "… 4 4 and 1 Thessalonians": a number that starts the next book
                    let starts_book = (2..=4).any(|len| j + len <= toks.len() && idx.contains_key(toks[j..j + len].join(" ").as_str()));
                    if starts_book {
                        break;
                    }
                    if t.chars().all(|c| c.is_ascii_digit()) {
                        if let Ok(n) = t.parse() {
                            numbers.push(n);
                        }
                    } else if !is_separator(t) {
                        break;
                    }
                    j += 1;
                }
                found.push(HeardReference { book, numbers });
                i = j.max(i + 1);
            }
            None => i += 1,
        }
    }
    found
}

/// How well one heard reference matches a target (0, 0.4 book only,
/// 0.75 right chapter, 1.0 right chapter and first verse).
pub fn reference_match(target: &ScriptureReference, heard: &HeardReference) -> f64 {
    if target.book.id != heard.book.id {
        return 0.0;
    }
    let c = target.locator.chapter;
    let v = target.locator.verse;
    let nums = &heard.numbers;
    if nums.is_empty() {
        return 0.4;
    }
    match v {
        None => {
            if nums[0] == c {
                1.0
            } else {
                0.4
            }
        }
        Some(v) => {
            if nums.len() >= 2 && nums[0] == c && nums[1] == v {
                return 1.0;
            }
            // "1 Peter 321" → "321" begins with "3"+"21"
            let joined: String = nums.iter().map(|n| n.to_string()).collect();
            if joined.starts_with(&format!("{c}{v}")) {
                return 1.0;
            }
            if nums[0] == c {
                0.75
            } else {
                0.4
            }
        }
    }
}

pub fn assess_reference(target: &ScriptureReference, transcript: &str) -> Assessment {
    let heard = extract_references(transcript);
    let best = heard.iter().map(|h| reference_match(target, h)).fold(0.0, f64::max);
    let verdict = if heard.is_empty() {
        "I didn't hear a book of the Bible".to_string()
    } else if best >= 1.0 {
        "Correct reference".to_string()
    } else if best >= 0.75 {
        "Right book and chapter, verse not quite".to_string()
    } else if best >= 0.4 {
        "Right book, wrong chapter".to_string()
    } else {
        format!("Heard {} — not this one", heard.iter().map(|h| h.book.name).collect::<Vec<_>>().join(", "))
    };
    Assessment { score: best, verdict, words: vec![], hits: vec![] }
}

// ---------- phrases ----------

const STOP: &[&str] = &["the", "a", "an", "and", "of", "to", "in", "is", "it", "that", "be", "as", "by", "but", "on", "with"];

fn canon_word(w: &str) -> String {
    let w = w.to_lowercase();
    let w = w.trim_matches(|c: char| !c.is_alphanumeric()).replace(['\'', '’'], "");
    if let Some(m) = archaic(&w) {
        return m;
    }
    // crude stemming so "hateth"/"hates"/"hated" meet
    for suf in ["eth", "est", "ing", "ed", "es", "s"] {
        if w.len() > suf.len() + 3 && w.ends_with(suf) {
            let stem = &w[..w.len() - suf.len()];
            return archaic(stem).unwrap_or_else(|| stem.to_string());
        }
    }
    w
}

fn archaic(w: &str) -> Option<String> {
    let mapped = match w {
        "thee" | "thou" | "ye" | "you" | "thy" | "thine" | "your" | "yours" => "you",
        "hath" | "has" | "have" => "have",
        "doth" | "does" | "do" => "do",
        "unto" => "to",
        "art" | "are" => "are",
        "shew" | "show" | "sho" => "show",
        "colour" | "color" => "color",
        "neighbour" | "neighbor" => "neighbor",
        "behaviour" | "behavior" => "behavior",
        "honour" | "honourable" | "honorable" => "honor",
        _ => "",
    };
    (!mapped.is_empty()).then(|| mapped.to_string())
}

fn words(text: &str) -> Vec<String> {
    // drop parenthetical asides such as "(in the future)"
    let mut clean = String::new();
    let mut depth = 0;
    for ch in text.chars() {
        match ch {
            '(' => depth += 1,
            ')' => depth = (depth - 1).max(0),
            _ if depth == 0 => clean.push(ch),
            _ => {}
        }
    }
    clean
        .split(|c: char| c.is_whitespace() || c == '/' || c == '-' || c == ';' || c == ',')
        .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric() && c != '\'').to_string())
        .filter(|w| !w.is_empty())
        .collect()
}

/// Facts such as "70 AD", "King Saul" or "Wasted Away Is He": number words
/// become digits and "A.D." / "B.C." are joined up before comparing.
pub fn assess_fact(target: &str, transcript: &str) -> Assessment {
    let fix = |s: &str| {
        let l = s.to_lowercase().replace("a.d.", "ad").replace("b.c.", "bc").replace("anno domini", "ad").replace("before christ", "bc");
        let l = l.replace(" a d", " ad").replace(" b c", " bc");
        tokens_for_references(&l).join(" ")
    };
    // the twelve tribes list: compare word coverage over the whole list
    let mut a = assess_phrase(&fix(target), &fix(transcript));
    a.words = words(target).into_iter().zip(a.words.iter().map(|w| w.1)).collect();
    a
}

pub fn assess_phrase(target: &str, transcript: &str) -> Assessment {
    let target_words = words(target);
    let heard: Vec<String> = words(transcript).iter().map(|w| canon_word(w)).collect();
    let mut total = 0.0;
    let mut got = 0.0;
    let mut marks = Vec::new();
    for tw in &target_words {
        let c = canon_word(tw);
        let weight = if STOP.contains(&tw.to_lowercase().as_str()) { 0.3 } else { 1.0 };
        let hit = heard.iter().any(|h| *h == c || (c.len() > 3 && jaro_winkler(h, &c) >= 0.88));
        total += weight;
        if hit {
            got += weight;
        }
        marks.push((tw.clone(), hit));
    }
    let score = if total == 0.0 { 0.0 } else { got / total };
    let verdict = if score >= 0.9 {
        "Word perfect".to_string()
    } else if score >= 0.6 {
        "Close — a few words missing".to_string()
    } else if score > 0.0 {
        "Only part of the phrase".to_string()
    } else {
        "That's not the phrase".to_string()
    };
    Assessment { score, verdict, words: marks, hits: vec![] }
}

/// "Recite every scripture for this precept."
pub fn assess_recall(targets: &[ScriptureReference], transcript: &str) -> Assessment {
    let heard = extract_references(transcript);
    let mut hits = Vec::new();
    let mut sum = 0.0;
    for t in targets {
        let s = heard.iter().map(|h| reference_match(t, h)).fold(0.0, f64::max);
        // partial book-only credit is too generous for recall
        let s = if s < 0.75 { 0.0 } else { s };
        sum += s;
        hits.push((t.label(), s));
    }
    let score = if targets.is_empty() { 0.0 } else { sum / targets.len() as f64 };
    let found = hits.iter().filter(|h| h.1 >= 0.75).count();
    Assessment {
        score,
        verdict: format!("You recalled {found} of {}", targets.len()),
        words: vec![],
        hits,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::precept::Corpus;

    #[test]
    fn question_deck_books_resolve() {
        crate::domain::deck::Catalog::load().unwrap();
        let c = Corpus::from_json(include_str!("../../data/precepts68.json")).unwrap();
        let p = &c.precepts[36];
        let a = assess_recall(&p.references, "Romans 12 2, first John 2 15, James 4 4 and first Thessalonians 5 22");
        assert_eq!(a.score, 1.0);
    }

    #[test]
    fn facts_accept_spoken_numbers() {
        assert_eq!(assess_fact("70 AD", "seventy A.D.").score, 1.0);
        assert_eq!(assess_fact("538 BC", "five hundred thirty eight B C").score, 1.0);
        assert_eq!(assess_fact("80", "eighty years").score, 1.0);
        assert!(assess_fact("King Saul", "Saul").score >= 0.5);
        assert_eq!(assess_fact("Edom", "Egypt").score, 0.0);
    }

    fn corpus() -> Corpus {
        Corpus::from_json(include_str!("../../data/precepts.json")).unwrap()
    }
    fn find<'a>(c: &'a Corpus, label: &str) -> &'a ScriptureReference {
        c.precepts.iter().flat_map(|p| p.references.iter()).find(|r| r.label() == label).unwrap()
    }

    #[test]
    fn spoken_forms_of_references() {
        let c = corpus();
        let r = find(&c, "1 Peter 3:21");
        for said in [
            "1 Peter 3:21",
            "first Peter chapter three verse twenty one",
            "1st Peter 321",
            "it's 1 Peter 3 21",
            "First Peter three twenty-one",
        ] {
            assert_eq!(assess_reference(r, said).score, 1.0, "{said}");
        }
        assert_eq!(assess_reference(r, "2 Peter 3:21").score, 0.0);
        assert_eq!(assess_reference(r, "1 Peter 3:15").score, 0.75);
        let p = find(&c, "Psalms 147:19-20");
        assert_eq!(assess_reference(p, "Psalm one hundred forty seven verse nineteen").score, 1.0);
        assert_eq!(assess_reference(p, "psalm 147 19 through 20").score, 1.0);
        let s = find(&c, "Ecclesiasticus 2:15");
        assert_eq!(assess_reference(s, "Sirach 2:15").score, 1.0);
        let e = find(&c, "2 Esdras 6:59");
        assert_eq!(assess_reference(e, "second Esdras six fifty nine").score, 1.0);
        let i = find(&c, "Isaiah 1:16");
        assert_eq!(assess_reference(i, "Isiah 1 16").score, 1.0);
        assert_eq!(assess_reference(i, "Isaiah 116").score, 1.0);
    }

    #[test]
    fn phrases_tolerate_modern_wording() {
        let a = assess_phrase("hateth his brother, is in darkness", "he hates his brother is in darkness");
        assert!(a.score > 0.9, "{}", a.score);
        let b = assess_phrase("sheweth his word unto Jacob", "shows his word to Jacob");
        assert!(b.score > 0.9, "{}", b.score);
        let c = assess_phrase("above all people", "the sun is hot");
        assert!(c.score < 0.2);
    }

    #[test]
    fn recall_counts_each_scripture() {
        let c = corpus();
        let chosen = c.precepts.iter().find(|p| p.title == "CHOSEN").unwrap();
        let a = assess_recall(&chosen.references, "Deuteronomy 7 6, Isaiah 41 8, Isaiah forty three ten");
        assert!((a.score - 0.75).abs() < 1e-9, "{}", a.score);
    }
}
