use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize};

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Profile {
    New,
    Converge,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Policy {
    pub version: u16,
    pub profile: Profile,
    pub include_globs: Vec<String>,
    #[serde(default, deserialize_with = "with_default")]
    pub excluded_globs: Vec<String>,
    pub glossary_path: String,
    pub vocabulary_path: String,
    #[serde(default, deserialize_with = "with_default")]
    pub required_commands: Vec<Vec<String>>,
    pub rules: Rules,
    #[serde(default)]
    pub baseline: Vec<BaselineEntry>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BaselineEntry {
    pub fingerprint: String,
    pub rationale: String,
    pub reviewed_by: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Rules {
    #[serde(rename = "STE-S01")]
    sentence: SentenceLimit,
    #[serde(rename = "STE-S09")]
    requirement: RequirementTerms,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct SentenceLimit {
    max_words: usize,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
struct RequirementTerms {
    markers: Vec<String>,
    modals: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Glossary {
    abbreviations: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Vocabulary {
    pub(crate) banned_terms: Vec<String>,
    pub(crate) deprecated_terms: Vec<Deprecated>,
    pub(crate) imperative_verbs: Vec<String>,
    pub(crate) terminology: Vec<Preference>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub(crate) struct Deprecated {
    pub(crate) term: String,
    #[serde(
        default,
        deserialize_with = "non_null_string",
        skip_serializing_if = "Option::is_none"
    )]
    pub(crate) replacement: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub(crate) struct Preference {
    pub(crate) canonical: String,
    pub(crate) inconsistent: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct Configuration {
    pub policy: Policy,
    pub glossary: Glossary,
    pub vocabulary: Vocabulary,
}

fn non_null_string<'de, D: Deserializer<'de>>(decoder: D) -> Result<Option<String>, D::Error> {
    String::deserialize(decoder).map(Some)
}

fn with_default<'de, T: Deserialize<'de> + Default, D: Deserializer<'de>>(
    decoder: D,
) -> Result<T, D::Error> {
    Option::<T>::deserialize(decoder).map(Option::unwrap_or_default)
}

fn decode<'a, T: Deserialize<'a>>(text: &'a str, label: &str) -> Result<T, String> {
    serde_json::from_str(text).map_err(|error| format!("{label} is invalid: {error}"))
}

fn check_strings(values: &[String], label: &str) -> Result<(), String> {
    if values.iter().all(|item| !item.trim().is_empty()) {
        Ok(())
    } else {
        Err(format!("{label} must contain non-empty strings."))
    }
}

impl Policy {
    pub fn parse(text: &str) -> Result<Self, String> {
        let value: serde_json::Value = decode(text, "Policy")?;
        if value.get("version").and_then(serde_json::Value::as_u64) != Some(2) {
            return Err(
                "Policy version 2 is required. Use literal command-and-argument arrays.".into(),
            );
        }
        let policy: Self =
            serde_json::from_value(value).map_err(|error| format!("Policy is invalid: {error}"))?;
        if policy.glossary_path.trim().is_empty() || policy.vocabulary_path.trim().is_empty() {
            return Err("Policy must name a glossary and vocabulary file.".into());
        }
        if policy.rules.sentence.max_words == 0 {
            return Err("STE-S01 requires a positive maxWords.".into());
        }
        check_strings(&policy.include_globs, "Include globs")?;
        check_strings(&policy.excluded_globs, "Exclude globs")?;
        check_strings(policy.rules.markers(), "Requirement markers")?;
        check_strings(policy.rules.modals(), "Requirement modals")?;
        for command in &policy.required_commands {
            if command.is_empty() {
                return Err("Required command vectors must have an executable.".into());
            }
            check_strings(command, "Required command vectors")?;
            if command.iter().any(|argument| argument.contains('\0')) {
                return Err("Required command vectors cannot contain a NUL character.".into());
            }
        }
        for entry in &policy.baseline {
            if [&entry.fingerprint, &entry.rationale, &entry.reviewed_by]
                .iter()
                .any(|item| item.trim().is_empty())
            {
                return Err(
                    "Each baseline entry needs a fingerprint, rationale, and reviewer.".into(),
                );
            }
        }
        Ok(policy)
    }
}

impl Rules {
    pub const fn max_words(&self) -> usize {
        self.sentence.max_words
    }
    pub fn markers(&self) -> &[String] {
        &self.requirement.markers
    }
    pub fn modals(&self) -> &[String] {
        &self.requirement.modals
    }
}

impl Configuration {
    pub fn parse(policy: Policy, glossary: &str, vocabulary: &str) -> Result<Self, String> {
        let glossary: Glossary = decode(glossary, "Glossary")?;
        for (key, definition) in &glossary.abbreviations {
            let mut bytes = key.bytes();
            if key.len() < 2
                || !bytes.next().is_some_and(|first| first.is_ascii_uppercase())
                || !bytes
                    .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'-')
                || definition.trim().is_empty()
            {
                return Err(
                    "Glossary entries must map an uppercase abbreviation to a definition.".into(),
                );
            }
        }
        let vocabulary: Vocabulary = decode(vocabulary, "Vocabulary")?;
        check_strings(&vocabulary.banned_terms, "Banned terms")?;
        check_strings(&vocabulary.imperative_verbs, "Imperative verbs")?;
        for item in &vocabulary.deprecated_terms {
            if item.term.trim().is_empty()
                || item
                    .replacement
                    .as_ref()
                    .is_some_and(|value| value.trim().is_empty())
            {
                return Err("Deprecated terms and supplied replacements must contain text.".into());
            }
        }
        for item in &vocabulary.terminology {
            if item.canonical.trim().is_empty() {
                return Err("A terminology entry needs a canonical term.".into());
            }
            check_strings(&item.inconsistent, "Terminology alternatives")?;
        }
        Ok(Self {
            policy,
            glossary,
            vocabulary,
        })
    }

    pub(crate) fn has_abbreviation(&self, key: &str) -> bool {
        self.glossary.abbreviations.contains_key(key)
    }
}
