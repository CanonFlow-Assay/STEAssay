use steassay_core::{Analyzer, Configuration, Policy, RULES_JSON};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub fn preview(
    markdown: &str,
    policy: &str,
    glossary: &str,
    vocabulary: &str,
) -> Result<String, JsError> {
    if [markdown, policy, glossary, vocabulary]
        .iter()
        .any(|input| input.len() > 512 * 1024)
    {
        return Err(JsError::new(
            "The playground input exceeds the 512 KiB limit.",
        ));
    }
    let policy = Policy::parse(policy).map_err(|error| JsError::new(&error))?;
    let config =
        Configuration::parse(policy, glossary, vocabulary).map_err(|error| JsError::new(&error))?;
    let analyzer = Analyzer::new(&config).map_err(|error| JsError::new(&error.to_string()))?;
    let observations = analyzer
        .observe("playground.md", markdown)
        .map_err(|error| JsError::new(&error))?;
    serde_json::to_string(&observations).map_err(|error| JsError::new(&error.to_string()))
}

#[wasm_bindgen]
pub fn catalogue() -> String {
    RULES_JSON.into()
}
