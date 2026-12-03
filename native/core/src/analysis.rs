use std::collections::{BTreeMap, btree_map::Entry};

use regex::{Match, Regex, RegexBuilder};

use crate::{
    Configuration, Observation, RuleId,
    markdown::{Markdown, Prose},
};

pub struct Analyzer<'a> {
    config: &'a Configuration,
    markdown: Markdown,
    terms: BTreeMap<&'a str, Regex>,
    boundary: Regex,
    words: Regex,
    sentences: Regex,
    abbreviations: Regex,
    passive: Regex,
}

impl<'a> Analyzer<'a> {
    pub fn new(config: &'a Configuration) -> Result<Self, regex::Error> {
        let mut terms = BTreeMap::new();
        let vocab = &config.vocabulary;
        for item in vocab
            .banned_terms
            .iter()
            .chain(vocab.imperative_verbs.iter())
            .chain(vocab.deprecated_terms.iter().map(|entry| &entry.term))
            .chain(
                vocab
                    .terminology
                    .iter()
                    .flat_map(|entry| &entry.inconsistent),
            )
            .chain(config.policy.rules.markers())
            .chain(config.policy.rules.modals())
        {
            if let Entry::Vacant(entry) = terms.entry(item.as_str()) {
                entry.insert(
                    RegexBuilder::new(&regex::escape(item))
                        .case_insensitive(true)
                        .build()?,
                );
            }
        }
        Ok(Self {
            config,
            markdown: Markdown::new()?,
            terms,
            boundary: Regex::new(r"^[\p{L}\p{N}_]$")?,
            words: Regex::new(r"[\p{L}\p{N}]+(?:['’-][\p{L}\p{N}]+)*")?,
            sentences: Regex::new(r"[^.!?]+(?:[.!?]+|$)")?,
            abbreviations: Regex::new(r"[A-Z][A-Z0-9-]{1,}")?,
            passive: Regex::new(
                r"(?i)\b(?:am|is|are|was|were|be|been|being)\s+[A-Za-z]+(?:ed|en)\b",
            )?,
        })
    }

    pub fn observe(&self, path: &str, markdown: &str) -> Result<Vec<Observation>, String> {
        let document = self
            .markdown
            .parse(markdown)
            .map_err(|message| format!("{path}: {message}"))?;
        let mut observed = Vec::new();
        for heading in document
            .headings
            .into_iter()
            .filter(|heading| !heading.visible)
        {
            observed.push(Observation {
                rule_id: RuleId::EmptyHeading,
                severity: RuleId::EmptyHeading.severity(),
                position: crate::Position {
                    heading_text: Some(""),
                    ..heading.position
                },
                span: heading.span,
                path: path.into(),
                message: "Heading has no visible text.".into(),
                replacement: None,
            });
        }
        for block in document.prose {
            self.sentence_observations(path, &block, &mut observed);
            self.term_observations(path, &block, &mut observed);
        }
        observed.sort_by_key(|finding| (finding.position, finding.rule_id));
        Ok(observed)
    }

    fn sentence_observations(
        &self,
        path: &str,
        prose: &Prose<'_>,
        observed: &mut Vec<Observation>,
    ) {
        let policy = &self.config.policy.rules;
        for sentence in self.sentences.find_iter(&prose.text) {
            let raw = sentence.as_str();
            let text = raw.trim();
            if text.is_empty() {
                continue;
            }
            let start = sentence.start() + raw.len() - raw.trim_start().len();
            let (position, span) = prose.locate(start, start + text.len());
            let mut finding = |rule_id: RuleId, message: String| {
                observed.push(Observation {
                    rule_id,
                    severity: rule_id.severity(),
                    position,
                    span,
                    path: path.into(),
                    message,
                    replacement: None,
                });
            };
            let words = self.words.find_iter(text).count();
            let limit = policy.max_words();
            if words > limit {
                finding(
                    RuleId::SentenceLength,
                    format!("Sentence has {words} word tokens; the configured limit is {limit}."),
                );
            }
            if self.passive.is_match(text) {
                finding(
                    RuleId::PassiveVoice,
                    "Sentence matches the advisory passive-voice pattern.".into(),
                );
            }
            let actions: usize = self
                .config
                .vocabulary
                .imperative_verbs
                .iter()
                .map(|verb| self.occurrences(text, verb).count())
                .sum();
            if actions > 1 {
                finding(
                    RuleId::MultipleActions,
                    format!("Sentence has {actions} configured imperative-action tokens."),
                );
            }
            if policy
                .markers()
                .iter()
                .any(|marker| self.occurrences(text, marker).next().is_some())
                && !policy
                    .modals()
                    .iter()
                    .any(|modal| self.occurrences(text, modal).next().is_some())
            {
                finding(
                    RuleId::RequirementModal,
                    "Configured requirement marker occurs without configured modal language."
                        .into(),
                );
            }
        }
    }

    fn term_observations(&self, path: &str, prose: &Prose<'_>, observed: &mut Vec<Observation>) {
        let mut finding =
            |rule_id: RuleId, word: Match<'_>, message: String, replacement: Option<String>| {
                let (position, span) = prose.locate(word.start(), word.end());
                observed.push(Observation {
                    rule_id,
                    severity: rule_id.severity(),
                    position,
                    span,
                    path: path.into(),
                    message,
                    replacement,
                });
            };
        for word in self.whole(&prose.text, &self.abbreviations) {
            let abbreviation = word.as_str();
            if !self.config.has_abbreviation(abbreviation) {
                finding(
                    RuleId::Abbreviation,
                    word,
                    format!("Abbreviation {abbreviation} is absent from the configured glossary."),
                    None,
                );
            }
        }
        let vocab = &self.config.vocabulary;
        for term in &vocab.banned_terms {
            for word in self.occurrences(&prose.text, term) {
                finding(
                    RuleId::BannedTerm,
                    word,
                    format!("Configured banned term occurs: {term}."),
                    None,
                );
            }
        }
        for term in &vocab.deprecated_terms {
            let replacement = term
                .replacement
                .as_ref()
                .map_or(String::new(), |value| format!(" Use {value} instead."));
            for word in self.occurrences(&prose.text, &term.term) {
                finding(
                    RuleId::DeprecatedTerm,
                    word,
                    format!(
                        "Configured deprecated term occurs: {}.{replacement}",
                        term.term
                    ),
                    term.replacement.clone(),
                );
            }
        }
        for entry in &vocab.terminology {
            for alternative in &entry.inconsistent {
                for word in self.occurrences(&prose.text, alternative) {
                    finding(
                        RuleId::Terminology,
                        word,
                        format!(
                            "Configured noncanonical term occurs: {alternative}. Prefer {}.",
                            entry.canonical
                        ),
                        Some(entry.canonical.clone()),
                    );
                }
            }
        }
    }

    fn occurrences<'b>(
        &'b self,
        subject: &'b str,
        term: &str,
    ) -> impl Iterator<Item = Match<'b>> + 'b {
        self.terms
            .get(term)
            .into_iter()
            .flat_map(|regex| self.whole(subject, regex))
    }

    fn whole<'b>(
        &'b self,
        subject: &'b str,
        regex: &'b Regex,
    ) -> impl Iterator<Item = Match<'b>> + 'b {
        let mut cursor = 0;
        std::iter::from_fn(move || {
            while cursor < subject.len() {
                let found = regex.find_at(subject, cursor)?;
                let before = subject.get(..found.start())?.chars().next_back();
                let after = subject.get(found.end()..)?.chars().next();
                if [before, after].iter().flatten().all(|ch| {
                    let mut bytes = [0; 4];
                    !self.boundary.is_match(ch.encode_utf8(&mut bytes))
                }) {
                    cursor = found.end();
                    return Some(found);
                }
                cursor = found.start() + found.as_str().chars().next()?.len_utf8();
            }
            None
        })
    }
}
