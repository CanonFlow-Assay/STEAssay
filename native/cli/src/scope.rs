use std::{
    collections::BTreeSet,
    fs::{self, File},
    io::{self, Read},
    path::{Path, PathBuf},
};

use globset::{GlobBuilder, GlobMatcher};
use same_file::Handle;
use serde::Serialize;
use steassay_core::{Configuration, Policy, canonical, sha256};
use walkdir::WalkDir;

const MAX_BYTES: u64 = 4 * 1024 * 1024;
const MAX_TOTAL: usize = 64 * 1024 * 1024;
const MAX_ENTRIES: usize = 100_000;

pub(crate) struct Target {
    pub requested: PathBuf,
    pub root: PathBuf,
    pub file: Option<String>,
    root_identity: Handle,
}

impl Target {
    pub fn open(path: &Path) -> io::Result<Self> {
        let requested = std::path::absolute(path)?;
        let kind = fs::symlink_metadata(&requested)?;
        let (root, file) = if kind.is_dir() {
            (requested.clone(), None)
        } else if kind.is_file() {
            let parent = requested
                .parent()
                .ok_or_else(|| io::Error::other("Target has no parent."))?;
            let file = requested
                .file_name()
                .and_then(|name| name.to_str())
                .ok_or_else(|| io::Error::other("Target name is not UTF-8."))?;
            (parent.to_path_buf(), Some(file.into()))
        } else {
            return Err(io::Error::other(
                "Target must be a regular Markdown file or directory.",
            ));
        };
        let root_identity = Handle::from_path(&root)?;
        Ok(Self {
            requested,
            root,
            file,
            root_identity,
        })
    }

    pub fn same_root(&self, next: &Self) -> bool {
        self.root == next.root && self.file == next.file && self.root_identity == next.root_identity
    }
}

pub(crate) struct Loaded {
    pub data: Configuration,
    pub files: [PathBuf; 3],
    pub hashes: [String; 3],
}

pub(crate) fn load(root: &Path) -> Result<Loaded, String> {
    let policy_path = root.join(".steassay.json");
    let policy = input(&policy_path)?;
    let decoded = Policy::parse(&policy)?;
    let glossary_path = root.join(&decoded.glossary_path);
    let vocabulary_path = root.join(&decoded.vocabulary_path);
    let glossary = input(&glossary_path)?;
    let vocabulary = input(&vocabulary_path)?;
    let data = Configuration::parse(decoded, &glossary, &vocabulary)?;
    Ok(Loaded {
        data,
        files: [policy_path, glossary_path, vocabulary_path],
        hashes: [sha256(policy), sha256(glossary), sha256(vocabulary)],
    })
}

fn input(path: &Path) -> Result<String, String> {
    let read = || -> io::Result<String> {
        if !fs::metadata(path)?.is_file() {
            return Err(io::Error::other("Expected a regular file."));
        }
        let mut bytes = Vec::new();
        File::open(path)?
            .take(MAX_BYTES + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 > MAX_BYTES {
            return Err(io::Error::other("File exceeds the byte limit."));
        }
        String::from_utf8(bytes).map_err(io::Error::other)
    };
    read().map_err(|error| format!("Cannot read {}: {error}", path.display()))
}

#[derive(Clone, Default, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Scope {
    pub scanned_paths: Vec<String>,
    pub excluded_paths: Vec<String>,
    pub unmatched_globs: Vec<String>,
    pub unloaded_paths: Vec<String>,
    pub complete: bool,
}

pub(crate) struct Source {
    pub path: String,
    pub text: String,
}

pub(crate) struct Snapshot {
    pub scope: Scope,
    pub sources: Vec<Source>,
    pub digest: String,
}

fn glob(value: &str) -> Result<GlobMatcher, String> {
    if value.starts_with('!')
        || ["@(", "!(", "?(", "+(", "*("]
            .iter()
            .any(|syntax| value.contains(syntax))
        || Path::new(value).is_absolute()
        || value.split('/').any(|part| part == "..")
    {
        return Err(format!("Native scope cannot observe this glob: {value}"));
    }
    GlobBuilder::new(value)
        .literal_separator(true)
        .build()
        .map(|parsed| parsed.compile_matcher())
        .map_err(|error| format!("Invalid glob {value}: {error}"))
}

fn hidden(path: &Path) -> bool {
    path.components().any(|part| {
        part.as_os_str()
            .to_str()
            .is_some_and(|part| part.starts_with('.'))
    })
}

fn admits_hidden(glob: &str) -> bool {
    glob.split('/').any(|part| part.starts_with('.'))
}

pub(crate) fn observe(target: &Target, policy: &Policy) -> Result<Snapshot, String> {
    let include = policy
        .include_globs
        .iter()
        .map(|value| glob(value).map(|matcher| (value, matcher)))
        .collect::<Result<Vec<_>, _>>()?;
    let exclude = policy
        .excluded_globs
        .iter()
        .map(|value| glob(value).map(|matcher| (value, matcher)))
        .collect::<Result<Vec<_>, _>>()?;
    let keep_hidden = include
        .iter()
        .chain(&exclude)
        .any(|(value, _)| admits_hidden(value));
    let mut matched = BTreeSet::new();
    let mut wanted = BTreeSet::new();
    let mut excluded = BTreeSet::new();
    let mut unloaded = BTreeSet::new();
    let walk = WalkDir::new(&target.root)
        .follow_links(false)
        .into_iter()
        .filter_entry(|entry| {
            entry.depth() == 0
                || !entry.file_name().to_str().is_some_and(|name| {
                    name == ".git"
                        || name == ".ste-assay"
                        || (!keep_hidden && name.starts_with('.'))
                })
        });
    for (index, entry) in walk.enumerate() {
        if index >= MAX_ENTRIES {
            return Err("The filesystem scope exceeds the entry limit.".into());
        }
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => {
                let path = error
                    .path()
                    .map(|path| relative(&target.root, path))
                    .unwrap_or_else(|| ".".into());
                unloaded.insert(path);
                continue;
            }
        };
        if entry.file_type().is_dir() {
            continue;
        }
        let path = relative(&target.root, entry.path());
        let dot = hidden(Path::new(&path));
        let matches = |pattern: &str, matcher: &GlobMatcher| {
            (!dot || admits_hidden(pattern)) && matcher.is_match(&path)
        };
        if exclude
            .iter()
            .any(|(value, matcher)| matches(value, matcher))
        {
            excluded.insert(path.clone());
        }
        let mut candidate = false;
        for (value, matcher) in &include {
            if matches(value, matcher) {
                matched.insert(value.as_str());
                candidate = true;
            }
        }
        if candidate && target.file.as_ref().is_none_or(|only| only == &path) {
            if entry.file_type().is_file() && entry.path().to_str().is_some() {
                wanted.insert(path);
            } else {
                unloaded.insert(path);
            }
        }
    }
    let mut sources = Vec::new();
    let mut total = 0;
    for path in wanted.difference(&excluded) {
        if !path.to_ascii_lowercase().ends_with(".md") {
            unloaded.insert(path.clone());
            continue;
        }
        match input(&target.root.join(path)) {
            Ok(text) if total + text.len() <= MAX_TOTAL => {
                total += text.len();
                sources.push(Source {
                    path: path.clone(),
                    text,
                });
            }
            _ => {
                unloaded.insert(path.clone());
            }
        }
    }
    let unmatched_globs: Vec<_> = policy
        .include_globs
        .iter()
        .filter(|glob| !matched.contains(glob.as_str()))
        .cloned()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let scan: Vec<_> = sources
        .iter()
        .map(|file| serde_json::json!({"path":file.path,"contentDigest":sha256(&file.text)}))
        .collect();
    let digest = sha256(canonical(&scan).map_err(|error| error.to_string())?);
    let scope = Scope {
        complete: !sources.is_empty() && unmatched_globs.is_empty() && unloaded.is_empty(),
        scanned_paths: sources.iter().map(|source| source.path.clone()).collect(),
        excluded_paths: excluded.into_iter().collect(),
        unmatched_globs,
        unloaded_paths: unloaded.into_iter().collect(),
    };
    Ok(Snapshot {
        scope,
        sources,
        digest,
    })
}

pub(crate) fn relative(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}
