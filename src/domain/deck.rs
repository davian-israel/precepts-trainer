//! Study sets ("decks"): independent syllabuses, each with its own cards,
//! unlocks and 4-week plan.

use super::precept::Corpus;

/// How a deck's precepts are phrased, which decides how questions are asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreceptForm {
    /// A topic heading with scriptures and key phrases (BAPTISM, CHOSEN …).
    Topic,
    /// A question answered by scriptures ("What is the will of God?").
    Question,
}

#[derive(Debug)]
pub struct Deck {
    /// Stable id used in URLs and card ids.
    pub id: &'static str,
    pub name: &'static str,
    /// Spoken names the voice controller accepts for this deck.
    pub spoken: &'static [&'static str],
    pub description: &'static str,
    pub form: PreceptForm,
    pub corpus: Corpus,
}

pub struct Catalog {
    pub decks: Vec<Deck>,
}

impl Catalog {
    pub fn load() -> Result<Catalog, String> {
        Ok(Catalog {
            decks: vec![
                Deck {
                    id: "basic-camp",
                    name: "Basic Camp Precepts",
                    spoken: &["basic camp", "basic camp precepts", "basic", "camp", "base camp", "basic cam"],
                    description: "49 topics with scriptures and key phrases",
                    form: PreceptForm::Topic,
                    corpus: Corpus::from_json(include_str!("../../data/precepts.json"))?,
                },
                Deck {
                    id: "milk200",
                    name: "200 Milk Questions",
                    spoken: &["milk", "milk questions", "200 milk questions", "200 milk", "two hundred milk questions", "two hundred milk", "the milk questions"],
                    description: "IUIC San Diego milk questions (v4)",
                    form: PreceptForm::Question,
                    corpus: Corpus::from_json(include_str!("../../data/milk200.json"))?,
                },
                Deck {
                    id: "q68",
                    name: "68 Precepts",
                    spoken: &["68", "68 precepts", "sixty eight", "sixty-eight", "68 questions", "questions"],
                    description: "Questions answered by scripture",
                    form: PreceptForm::Question,
                    corpus: Corpus::from_json(include_str!("../../data/precepts68.json"))?,
                },
            ],
        })
    }

    pub fn get(&self, id: &str) -> Option<&Deck> {
        self.decks.iter().find(|d| d.id == id)
    }

    pub fn default_deck(&self) -> &Deck {
        &self.decks[0]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn both_decks_load() {
        let c = Catalog::load().unwrap();
        let q = c.get("q68").unwrap();
        assert_eq!(q.corpus.precepts.len(), 67);
        assert_eq!(q.corpus.precepts[0].number, Some(1));
        assert_eq!(c.get("basic-camp").unwrap().corpus.precepts.len(), 49);
        let m = c.get("milk200").unwrap();
        assert_eq!(m.corpus.precepts.len(), 200);
        assert!(m.corpus.precepts.iter().all(|p| p.is_quizzable()));
        assert_eq!(m.corpus.precepts[112].answer.as_deref(), Some("70 AD"));
    }
}
