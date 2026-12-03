use regex::Regex;

use crate::{Position, Span, utf16_len};

pub(crate) struct Markdown {
    fence: Regex,
    heading: Regex,
    setext: Regex,
    tag: Regex,
    prefix: Regex,
    link: Regex,
}

pub(crate) struct Document<'a> {
    pub headings: Vec<Heading>,
    pub prose: Vec<Prose<'a>>,
}

pub(crate) struct Heading {
    pub visible: bool,
    pub position: Position,
    pub span: Span,
}

struct Line<'a> {
    origin: Position,
    utf16_start: usize,
    value: &'a str,
}

pub(crate) struct Prose<'a> {
    pub text: String,
    lines: Vec<Line<'a>>,
}

impl Prose<'_> {
    fn point(&self, byte_index: usize) -> (Position, usize) {
        let mut offset = 0;
        for line in &self.lines {
            let end = offset + line.value.len();
            if byte_index <= end {
                let relative = byte_index.saturating_sub(offset);
                let prefix = utf16_len(line.value.get(..relative).unwrap_or(line.value));
                return (
                    Position::new(line.origin.line, line.origin.column + prefix),
                    line.utf16_start + prefix,
                );
            }
            offset = end + 1;
        }
        self.lines.last().map_or((Position::new(1, 1), 0), |line| {
            let length = utf16_len(line.value);
            (
                Position::new(line.origin.line, line.origin.column + length),
                line.utf16_start + length,
            )
        })
    }

    pub(crate) fn locate(&self, start: usize, end: usize) -> (Position, Span) {
        let (position, start) = self.point(start);
        let (_, end) = self.point(end);
        (position, Span { start, end })
    }
}

impl Markdown {
    pub(crate) fn new() -> Result<Self, regex::Error> {
        Ok(Self {
            fence: Regex::new(r"^\s{0,3}(\x60{3,}|~{3,})")?,
            heading: Regex::new(r"^\s{0,3}#{1,6}(?:[ \t]*(.*?)[ \t]*#*\s*)?$")?,
            setext: Regex::new(r"^\s{0,3}(?:=+|-+)\s*$")?,
            tag: Regex::new(r"^\s*(?:<!--.*-->|<[A-Za-z][^>]*>)\s*$")?,
            prefix: Regex::new(r"^(?:\s{0,3}(?:[-+*]|\d+[.)])\s+|\s{0,3}>\s?)(.*)$")?,
            link: Regex::new(r"!?\[([^\]]*)\]\([^)]*\)")?,
        })
    }

    fn visible(&self, raw: &str) -> bool {
        self.link
            .replace_all(raw, "$1")
            .chars()
            .any(|ch| !ch.is_whitespace() && !matches!(ch, '\x60' | '*' | '_' | '~'))
    }

    pub(crate) fn parse<'a>(&self, input: &'a str) -> Result<Document<'a>, String> {
        if input.contains('\0') {
            return Err("Markdown contains a NUL byte.".into());
        }
        let mut fence = None;
        let mut document = Document {
            headings: Vec::new(),
            prose: Vec::new(),
        };
        let mut open = Vec::new();
        let mut source_offset = 0;
        let mut previous_text = false;
        for (index, full) in input.split_inclusive('\n').enumerate() {
            let raw = full
                .strip_suffix('\n')
                .map_or(full, |line| line.strip_suffix('\r').unwrap_or(line));
            let offset = source_offset;
            source_offset += utf16_len(full);
            let line = index + 1;
            let follows_text = previous_text;
            previous_text = !raw.trim().is_empty();
            if let Some(marker) = self
                .fence
                .captures(raw)
                .and_then(|parts| parts.get(1))
                .and_then(|part| part.as_str().chars().next())
            {
                match fence {
                    None => {
                        flush(&mut open, &mut document.prose);
                        fence = Some(marker);
                    }
                    Some(previous) if previous == marker => fence = None,
                    Some(_) => {}
                }
                continue;
            }
            if fence.is_some() {
                continue;
            }
            if let Some(parts) = self.heading.captures(raw) {
                flush(&mut open, &mut document.prose);
                let text = parts.get(1).map_or("", |value| value.as_str());
                let length = utf16_len(raw);
                document.headings.push(Heading {
                    visible: self.visible(text),
                    position: Position::new(line, length - utf16_len(text) + 1),
                    span: Span {
                        start: offset,
                        end: offset + length,
                    },
                });
                continue;
            }
            if follows_text && self.setext.is_match(raw) {
                flush(&mut open, &mut document.prose);
                if let Some(source) = document
                    .prose
                    .pop()
                    .and_then(|block| block.lines.into_iter().last())
                {
                    document.headings.push(Heading {
                        visible: self.visible(source.value),
                        position: source.origin,
                        span: Span {
                            start: source.utf16_start,
                            end: source.utf16_start + utf16_len(source.value),
                        },
                    });
                }
                continue;
            }
            if raw.trim().is_empty() || self.tag.is_match(raw) {
                flush(&mut open, &mut document.prose);
                continue;
            }
            let (text, indent) = self
                .prefix
                .captures(raw)
                .and_then(|parts| parts.get(1))
                .map_or_else(
                    || (raw.trim(), utf16_len(raw) - utf16_len(raw.trim_start())),
                    |part| (part.as_str(), utf16_len(raw) - utf16_len(part.as_str())),
                );
            if !text.is_empty() {
                open.push(Line {
                    origin: Position::new(line, indent + 1),
                    utf16_start: offset + indent,
                    value: text,
                });
            }
        }
        if let Some(marker) = fence {
            return Err(format!(
                "Markdown has an unclosed {marker}{marker}{marker} fenced code block."
            ));
        }
        flush(&mut open, &mut document.prose);
        Ok(document)
    }
}

fn flush<'a>(open: &mut Vec<Line<'a>>, prose: &mut Vec<Prose<'a>>) {
    if !open.is_empty() {
        let lines = std::mem::take(open);
        let text = lines
            .iter()
            .map(|line| line.value)
            .collect::<Vec<_>>()
            .join(" ");
        prose.push(Prose { text, lines });
    }
}
