//! Ontology of the scripture domain: canons, books and the spoken names a
//! listener may use for them. This is the vocabulary every other part of the
//! domain speaks in.

use std::collections::HashMap;
use std::sync::OnceLock;

/// Which collection a book belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Canon {
    OldTestament,
    NewTestament,
    Apocrypha,
}

impl Canon {
    pub fn label(self) -> &'static str {
        match self {
            Canon::OldTestament => "Old Testament",
            Canon::NewTestament => "New Testament",
            Canon::Apocrypha => "Apocrypha",
        }
    }
}

/// A book of the Bible (including the Apocrypha used in the precepts).
#[derive(Debug)]
pub struct Book {
    /// Stable identifier, e.g. `1-peter`.
    pub id: &'static str,
    /// How it is written in the precepts document.
    pub name: &'static str,
    pub canon: Canon,
    /// Lower-case spoken/written forms (after ordinal normalisation, so
    /// "first peter" arrives here as "1 peter").
    pub aliases: &'static [&'static str],
}

use Canon::*;

pub static BOOKS: &[Book] = &[
    Book { id: "genesis", name: "Genesis", canon: OldTestament, aliases: &["genesis", "genesys"] },
    Book { id: "exodus", name: "Exodus", canon: OldTestament, aliases: &["exodus", "exodos"] },
    Book { id: "leviticus", name: "Leviticus", canon: OldTestament, aliases: &["leviticus", "levitikus"] },
    Book { id: "numbers", name: "Numbers", canon: OldTestament, aliases: &["numbers", "number"] },
    Book { id: "deuteronomy", name: "Deuteronomy", canon: OldTestament, aliases: &["deuteronomy", "deut", "deuteronomie"] },
    Book { id: "joshua", name: "Joshua", canon: OldTestament, aliases: &["joshua"] },
    Book { id: "judges", name: "Judges", canon: OldTestament, aliases: &["judges"] },
    Book { id: "1-samuel", name: "1 Samuel", canon: OldTestament, aliases: &["1 samuel"] },
    Book { id: "2-samuel", name: "2 Samuel", canon: OldTestament, aliases: &["2 samuel"] },
    Book { id: "1-kings", name: "1 Kings", canon: OldTestament, aliases: &["1 kings", "1 king"] },
    Book { id: "2-chronicles", name: "2 Chronicles", canon: OldTestament, aliases: &["2 chronicles", "2 chronicle"] },
    Book { id: "esther", name: "Esther", canon: OldTestament, aliases: &["esther", "ester"] },
    Book { id: "nehemiah", name: "Nehemiah", canon: OldTestament, aliases: &["nehemiah", "nehemia"] },
    Book { id: "job", name: "Job", canon: OldTestament, aliases: &["job", "jobe"] },
    Book { id: "psalms", name: "Psalms", canon: OldTestament, aliases: &["psalms", "psalm", "salms", "sams", "palms"] },
    Book { id: "proverbs", name: "Proverbs", canon: OldTestament, aliases: &["proverbs", "proverb"] },
    Book { id: "ecclesiastes", name: "Ecclesiastes", canon: OldTestament, aliases: &["ecclesiastes", "ecclesiastes's", "ecclesiastics"] },
    Book { id: "song-of-solomon", name: "Song of Solomon", canon: OldTestament, aliases: &["song of solomon", "songs of solomon", "song of songs", "song of solomons"] },
    Book { id: "isaiah", name: "Isaiah", canon: OldTestament, aliases: &["isaiah", "isaiah's", "isiah", "isaia"] },
    Book { id: "jeremiah", name: "Jeremiah", canon: OldTestament, aliases: &["jeremiah", "jeremiah's", "jeremia"] },
    Book { id: "lamentations", name: "Lamentations", canon: OldTestament, aliases: &["lamentations", "lamentation"] },
    Book { id: "ezekiel", name: "Ezekiel", canon: OldTestament, aliases: &["ezekiel", "ezekial", "ezequiel"] },
    Book { id: "daniel", name: "Daniel", canon: OldTestament, aliases: &["daniel"] },
    Book { id: "hosea", name: "Hosea", canon: OldTestament, aliases: &["hosea", "hosia", "hozea"] },
    Book { id: "joel", name: "Joel", canon: OldTestament, aliases: &["joel"] },
    Book { id: "amos", name: "Amos", canon: OldTestament, aliases: &["amos", "amos's"] },
    Book { id: "obadiah", name: "Obadiah", canon: OldTestament, aliases: &["obadiah", "obadia"] },
    Book { id: "jonah", name: "Jonah", canon: OldTestament, aliases: &["jonah", "jona"] },
    Book { id: "habakkuk", name: "Habakkuk", canon: OldTestament, aliases: &["habakkuk", "habakuk", "habbakuk", "habakkuk's"] },
    Book { id: "zephaniah", name: "Zephaniah", canon: OldTestament, aliases: &["zephaniah", "zephania", "zefania", "zephaniah's"] },
    Book { id: "zechariah", name: "Zechariah", canon: OldTestament, aliases: &["zechariah", "zachariah", "zacharia", "zechariah's"] },
    Book { id: "malachi", name: "Malachi", canon: OldTestament, aliases: &["malachi", "malachy", "malaki"] },
    Book { id: "1-esdras", name: "1 Esdras", canon: Apocrypha, aliases: &["1 esdras", "1 ezdras", "1 as dress", "1 esdrus"] },
    Book { id: "2-esdras", name: "2 Esdras", canon: Apocrypha, aliases: &["2 esdras", "2 ezdras", "2 as dress", "2 esdrus"] },
    Book { id: "tobit", name: "Tobit", canon: Apocrypha, aliases: &["tobit", "tobet", "tobe it", "toby"] },
    Book { id: "wisdom-of-solomon", name: "Wisdom of Solomon", canon: Apocrypha, aliases: &["wisdom of solomon", "wisdom"] },
    Book { id: "sirach", name: "Sirach", canon: Apocrypha, aliases: &["sirach", "ecclesiasticus", "sirac", "sirak", "syrac", "ben sira", "sira"] },
    Book { id: "baruch", name: "Baruch", canon: Apocrypha, aliases: &["baruch", "baruk", "barook"] },
    Book { id: "1-maccabees", name: "1 Maccabees", canon: Apocrypha, aliases: &["1 maccabees", "1 maccabee", "1 macabees"] },
    Book { id: "2-maccabees", name: "2 Maccabees", canon: Apocrypha, aliases: &["2 maccabees", "2 maccabee", "2 macabees"] },
    Book { id: "matthew", name: "Matthew", canon: NewTestament, aliases: &["matthew", "mathew", "matt"] },
    Book { id: "mark", name: "Mark", canon: NewTestament, aliases: &["mark"] },
    Book { id: "luke", name: "Luke", canon: NewTestament, aliases: &["luke"] },
    Book { id: "john", name: "John", canon: NewTestament, aliases: &["john"] },
    Book { id: "acts", name: "Acts", canon: NewTestament, aliases: &["acts", "act", "acts of the apostles"] },
    Book { id: "romans", name: "Romans", canon: NewTestament, aliases: &["romans", "roman"] },
    Book { id: "1-corinthians", name: "1 Corinthians", canon: NewTestament, aliases: &["1 corinthians", "1 corinthian"] },
    Book { id: "2-corinthians", name: "2 Corinthians", canon: NewTestament, aliases: &["2 corinthians", "2 corinthian"] },
    Book { id: "galatians", name: "Galatians", canon: NewTestament, aliases: &["galatians", "galatian"] },
    Book { id: "ephesians", name: "Ephesians", canon: NewTestament, aliases: &["ephesians", "ephesian"] },
    Book { id: "colossians", name: "Colossians", canon: NewTestament, aliases: &["colossians", "colossian"] },
    Book { id: "2-thessalonians", name: "2 Thessalonians", canon: NewTestament, aliases: &["2 thessalonians", "2 thessalonian"] },
    Book { id: "1-thessalonians", name: "1 Thessalonians", canon: NewTestament, aliases: &["1 thessalonians", "1 thessalonian"] },
    Book { id: "1-timothy", name: "1 Timothy", canon: NewTestament, aliases: &["1 timothy"] },
    Book { id: "2-timothy", name: "2 Timothy", canon: NewTestament, aliases: &["2 timothy"] },
    Book { id: "titus", name: "Titus", canon: NewTestament, aliases: &["titus", "tightest"] },
    Book { id: "hebrews", name: "Hebrews", canon: NewTestament, aliases: &["hebrews", "hebrew"] },
    Book { id: "james", name: "James", canon: NewTestament, aliases: &["james"] },
    Book { id: "1-peter", name: "1 Peter", canon: NewTestament, aliases: &["1 peter", "1 peters", "1 pete"] },
    Book { id: "2-peter", name: "2 Peter", canon: NewTestament, aliases: &["2 peter", "2 peters", "2 pete"] },
    Book { id: "1-john", name: "1 John", canon: NewTestament, aliases: &["1 john"] },
    Book { id: "2-john", name: "2 John", canon: NewTestament, aliases: &["2 john"] },
    Book { id: "jude", name: "Jude", canon: NewTestament, aliases: &["jude"] },
    Book { id: "revelation", name: "Revelation", canon: NewTestament, aliases: &["revelation", "revelations", "revolution"] },
];

/// Alias (lower case) → book.
pub fn alias_index() -> &'static HashMap<&'static str, &'static Book> {
    static IDX: OnceLock<HashMap<&'static str, &'static Book>> = OnceLock::new();
    IDX.get_or_init(|| {
        let mut m = HashMap::new();
        for b in BOOKS {
            for a in b.aliases {
                m.insert(*a, b);
            }
        }
        m
    })
}

/// Resolve a book as it is written in the precepts document.
pub fn book_by_written_name(name: &str) -> Option<&'static Book> {
    let n = name.trim().to_lowercase();
    BOOKS
        .iter()
        .find(|b| b.name.to_lowercase() == n)
        .or_else(|| alias_index().get(n.as_str()).copied())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn written_names_resolve() {
        assert_eq!(book_by_written_name("Ecclesiasticus").unwrap().id, "sirach");
        assert_eq!(book_by_written_name("1 Peter").unwrap().id, "1-peter");
        assert_eq!(book_by_written_name("Song of Solomon").unwrap().id, "song-of-solomon");
    }
}
