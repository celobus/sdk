//! Translations of a plugin's texts: `locales/<tag>.yaml` files a plugin registers in code (Rust
//! `.locale("es", include_str!("../locales/es.yaml"))`), read when it describes itself into the UI document's
//! `ui.texts[<tag>]`, a flat map of keys to ICU templates. English is the text next to each key in code.
//!
//! A file is a YAML mapping of keys to texts. Nested mappings flatten to dotted keys and flat dotted keys are allowed
//! too, mixed in one file: `orders: { title: Pedidos }` and `orders.title: Pedidos` are the same key. A key with no
//! value (`orders.title:`) is not translated yet: the screens show its English, and the coverage counts it missing.
//!
//! Checks, for an SDK reading a registered locale: [`check_locale`] gives `E_I18N_LOCALE` (a tag that is not
//! canonical, `en`, a locale registered twice), [`parse`] `E_I18N_YAML` (not YAML, not a map of strings, a key given
//! both nested and flat), [`check_keys`] `E_I18N_KEY_UNKNOWN` (a key with no English text) and `E_I18N_DUPLICATE` (a
//! key the same locale also has in code), each at its file's line. On the merged descriptor, whatever SDK made it,
//! [`validate`] gives `E_I18N_ARG` (a translation with an argument its English text doesn't have); a catalog's key
//! with no English text and its tag are checked there too, with the same codes (`ui_check::validate_texts`:
//! `E_I18N_KEY_UNKNOWN`, `E_I18N_LOCALE`), and its templates by `E_UI_TEXT_TEMPLATE`. Missing translations are not
//! errors: [`coverage`] counts them per locale.

use std::collections::{BTreeMap, BTreeSet};

use crate::ui_check::canonical_tag;
use crate::{Descriptor, Error};

/// The default locale: the texts in code.
pub const DEFAULT_LOCALE: &str = "en";

/// Where a locale's file is, by convention: `locales/es.yaml`. Errors of a file name it, with the line.
pub fn file_of(tag: &str) -> String {
    format!("locales/{tag}.yaml")
}

/// `E_I18N_LOCALE`: a locale a plugin registers must be a canonical tag other than `en`, once.
pub fn check_locale(tag: &str, registered_before: bool) -> Option<Error> {
    let path = format!("locales[{tag}]");
    if registered_before {
        return Some(Error::new(
            "E_I18N_LOCALE",
            path,
            format!("locale {tag} is registered twice"),
        ));
    }
    match canonical_tag(tag) {
        None => Some(
            Error::new(
                "E_I18N_LOCALE",
                path,
                format!("{tag:?} is not a locale tag"),
            )
            .help("name a locale by its language (es) or language and region (es-MX)"),
        ),
        Some(c) if c != tag => Some(
            Error::new(
                "E_I18N_LOCALE",
                path,
                format!("{tag:?} is not the canonical form of the tag"),
            )
            .help(format!("write {c} (and name the file locales/{c}.yaml)")),
        ),
        Some(c) if c == DEFAULT_LOCALE => Some(
            Error::new(
                "E_I18N_LOCALE",
                path,
                "en is the default locale: its texts are the ones in code",
            )
            .help("remove the en registration and locales/en.yaml; change an English text where it is declared"),
        ),
        Some(_) => None,
    }
}

/// A locale's file read into a flat map of keys to texts (keys without a value left out), or its `E_I18N_YAML`
/// problems, each at `locales/<tag>.yaml:<line>` where the line is known.
pub fn parse(tag: &str, yaml: &str) -> Result<BTreeMap<String, String>, Vec<Error>> {
    let file = file_of(tag);
    let doc: serde_norway::Value = serde_norway::from_str(yaml).map_err(|e| {
        let at = match e.location() {
            Some(l) => format!("{file}:{}", l.line()),
            None => file.clone(),
        };
        vec![
            Error::new("E_I18N_YAML", at, format!("not valid YAML: {e}"))
                .help("quote a text that starts with `{` or holds `: ` or ` #`"),
        ]
    })?;
    let root = match doc {
        serde_norway::Value::Null => return Ok(BTreeMap::new()), // an empty file
        serde_norway::Value::Mapping(m) => m,
        _ => {
            return Err(vec![
                Error::new("E_I18N_YAML", file, "not a map of keys to texts")
                    .help("write `key: text` lines, e.g. `orders.title: Pedidos`"),
            ]);
        }
    };
    let lines = key_lines(yaml);
    let at = |key: &str| match line_of(&lines, key) {
        Some(n) => format!("{file}:{n}"),
        None => file.clone(),
    };
    // the second spelling of a key given twice
    let again = |key: &str| match lines.get(key).filter(|l| l.len() > 1) {
        Some(l) => format!("{file}:{}", l[l.len() - 1]),
        None => at(key),
    };
    let mut out = BTreeMap::new();
    let mut errors = vec![];
    let mut stack: Vec<(String, serde_norway::Mapping)> = vec![(String::new(), root)];
    // a key as the file spelt it: `orders.title` flat or `orders: {title}` nested, to tell one given both ways
    let mut spelt: BTreeMap<String, bool> = BTreeMap::new();
    while let Some((prefix, map)) = stack.pop() {
        for (k, v) in map {
            let name = match &k {
                serde_norway::Value::String(s) => s.clone(),
                serde_norway::Value::Number(n) => n.to_string(),
                serde_norway::Value::Bool(b) => b.to_string(),
                _ => {
                    errors.push(Error::new(
                        "E_I18N_YAML",
                        file.clone(),
                        format!("a key under {:?} is not a string", prefix),
                    ));
                    continue;
                }
            };
            let key = if prefix.is_empty() {
                name
            } else {
                format!("{prefix}.{name}")
            };
            match v {
                serde_norway::Value::Mapping(m) => {
                    stack.push((key, m));
                }
                serde_norway::Value::String(s) => {
                    let nested = !prefix.is_empty();
                    if spelt.insert(key.clone(), nested).is_some() {
                        errors.push(
                            Error::new(
                                "E_I18N_YAML",
                                again(&key),
                                format!("{key} is given twice: nested and as a flat dotted key"),
                            )
                            .help("keep one of them"),
                        );
                        continue;
                    }
                    out.insert(key, s);
                }
                serde_norway::Value::Null => {} // not translated yet
                other => errors.push(
                    Error::new(
                        "E_I18N_YAML",
                        at(&key),
                        format!("the text of {key} is not a string: {}", short(&other)),
                    )
                    .help("quote it: `count.none: \"0\"`"),
                ),
            }
        }
    }
    if errors.is_empty() {
        Ok(out)
    } else {
        // in the order of their lines
        errors.sort_by_key(|e| {
            e.path
                .rsplit_once(':')
                .and_then(|(_, n)| n.parse::<usize>().ok())
                .unwrap_or(0)
        });
        Err(errors)
    }
}

/// The keys of a locale's file checked against the English texts (`E_I18N_KEY_UNKNOWN`: no English text, a
/// misspelt key) and the texts code gave the same locale (`E_I18N_DUPLICATE`), each at its line of the file.
pub fn check_keys(
    tag: &str,
    yaml: &str,
    texts: &BTreeMap<String, String>,
    en: &BTreeMap<String, String>,
    in_code: Option<&BTreeMap<String, String>>,
) -> Vec<Error> {
    let file = file_of(tag);
    let lines = key_lines(yaml);
    let mut out: Vec<(usize, Error)> = vec![];
    for key in texts.keys() {
        let line = line_of(&lines, key);
        let at = match line {
            Some(n) => format!("{file}:{n}"),
            None => file.clone(),
        };
        if !en.contains_key(key) {
            let e = Error::new(
                "E_I18N_KEY_UNKNOWN",
                at,
                if en.is_empty() {
                    format!("{key} has no English text: the plugin declares no texts")
                } else {
                    format!("{key} has no English text in the plugin's code")
                },
            );
            out.push((
                line.unwrap_or(0),
                match closest(key, en.keys()) {
                    Some(c) => e.help(format!("did you mean {c}?")),
                    None => {
                        e.help(
                            "a key is the key of an English text in code: t(key, \"English\") on a screen, \
                             text!(NAME = key, \"English\") for a text the code builds",
                        )
                    }
                },
            ));
        } else if in_code.is_some_and(|c| c.contains_key(key)) {
            out.push((
                line.unwrap_or(0),
                Error::new(
                    "E_I18N_DUPLICATE",
                    at,
                    format!("{key} of {tag} is given both in code and in the file"),
                )
                .help(format!(
                    "keep one: drop {key} from the {tag} texts in code, or from the file"
                )),
            ));
        }
    }
    out.sort_by_key(|(n, _)| *n);
    out.into_iter().map(|(_, e)| e).collect()
}

/// The English key nearest to a misspelt one (at most 3 edits).
fn closest<'a>(key: &str, keys: impl Iterator<Item = &'a String>) -> Option<&'a str> {
    keys.map(|k| (distance(key, k), k))
        .filter(|(d, _)| *d <= 3)
        .min_by_key(|(d, _)| *d)
        .map(|(_, k)| k.as_str())
}

fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut prev = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let cur = row[j + 1];
            row[j + 1] = (prev + usize::from(ca != *cb)).min(row[j] + 1).min(cur + 1);
            prev = cur;
        }
    }
    row[b.len()]
}

/// `E_I18N_ARG`: a translation names an argument the English text of its key doesn't have (the screen has no value
/// for it). A template that doesn't parse is left to the UI check (`E_UI_TEXT_TEMPLATE`).
pub fn validate(d: &Descriptor) -> Vec<Error> {
    let mut out = vec![];
    let Some(ui) = &d.ui else { return out };
    let Some(en) = ui.texts.get(DEFAULT_LOCALE) else {
        return out;
    };
    for (tag, catalog) in &ui.texts {
        if tag == DEFAULT_LOCALE {
            continue;
        }
        for (key, text) in catalog {
            let (Some(english), Some(theirs)) = (en.get(key).and_then(|t| args(t)), args(text))
            else {
                continue;
            };
            let extra: Vec<&String> = theirs.difference(&english).collect();
            if !extra.is_empty() {
                let names = |s: &[&String]| {
                    s.iter()
                        .map(|a| format!("{{{a}}}"))
                        .collect::<Vec<_>>()
                        .join(", ")
                };
                let en_args: Vec<&String> = english.iter().collect();
                out.push(
                    Error::new(
                        "E_I18N_ARG",
                        format!("ui.texts[{tag}][{key}]"),
                        format!(
                            "the {tag} text names {}, which the English text doesn't have",
                            names(&extra)
                        ),
                    )
                    .help(if en_args.is_empty() {
                        "the English text has no arguments".to_string()
                    } else {
                        format!("the English text's arguments: {}", names(&en_args))
                    }),
                );
            }
        }
    }
    out
}

/// How much of the English texts a locale translates.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Coverage {
    pub locale: String,
    /// keys of `en` the locale has a text for
    pub translated: usize,
    /// keys of `en`
    pub total: usize,
    /// keys of `en` the locale has no text for (its screens show the English)
    pub missing: Vec<String>,
}

/// The coverage of every locale but `en`, in the order of their tags.
pub fn coverage(d: &Descriptor) -> Vec<Coverage> {
    let Some(ui) = &d.ui else { return vec![] };
    let empty = BTreeMap::new();
    let en = ui.texts.get(DEFAULT_LOCALE).unwrap_or(&empty);
    ui.texts
        .iter()
        .filter(|(tag, _)| tag.as_str() != DEFAULT_LOCALE)
        .map(|(tag, catalog)| {
            let missing: Vec<String> = en
                .keys()
                .filter(|k| !catalog.contains_key(*k))
                .cloned()
                .collect();
            Coverage {
                locale: tag.clone(),
                translated: en.len() - missing.len(),
                total: en.len(),
                missing,
            }
        })
        .collect()
}

/// The skeleton of a new locale's file: every key of the English texts with no value, its English as a comment
/// above it (`celobus plugin i18n add <tag>`).
pub fn skeleton(tag: &str, plugin: &str, en: &BTreeMap<String, String>) -> String {
    let mut s = format!(
        "# The {tag} texts of the plugin {plugin}. Write each text after its key; a key without one shows its English\n\
         # (the comment above it). Quote a text that starts with `{{` or holds `: ` or ` #`.\n"
    );
    for (k, v) in en {
        s.push('\n');
        for l in v.lines() {
            s.push_str("# ");
            s.push_str(l);
            s.push('\n');
        }
        s.push_str(&yaml_key(k));
        s.push_str(":\n");
    }
    s
}

/// A key as YAML writes it: plain when it may be, else quoted.
fn yaml_key(k: &str) -> String {
    let plain = !k.is_empty()
        && k.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
        && !k.starts_with(['-', '.'])
        && !matches!(
            k.to_ascii_lowercase().as_str(),
            "true" | "false" | "yes" | "no" | "on" | "off" | "null" | "y" | "n" | "~"
        )
        && k.parse::<f64>().is_err();
    if plain {
        k.to_string()
    } else {
        format!("{k:?}")
    }
}

/// The arguments a template names (`{name}`, `{n, plural, …}` and those inside its branches), or none when it
/// doesn't parse. `'` quotes as ICU does: `''` is a quote, `'{` starts quoted text.
pub fn args(template: &str) -> Option<BTreeSet<String>> {
    let chars: Vec<char> = template.chars().collect();
    let mut p = Args {
        c: &chars,
        i: 0,
        out: BTreeSet::new(),
    };
    p.message(false)?;
    (p.i == chars.len()).then_some(p.out)
}

struct Args<'a> {
    c: &'a [char],
    i: usize,
    out: BTreeSet<String>,
}

impl Args<'_> {
    fn peek(&self) -> Option<char> {
        self.c.get(self.i).copied()
    }

    /// Text and arguments up to a closing `}` (nested) or the end.
    fn message(&mut self, nested: bool) -> Option<()> {
        while let Some(ch) = self.peek() {
            match ch {
                '\'' => {
                    self.i += 1;
                    match self.peek() {
                        Some('\'') => self.i += 1,
                        Some('{' | '}' | '#' | '|') => {
                            // quoted text up to the next single quote
                            while let Some(q) = self.peek() {
                                self.i += 1;
                                if q == '\'' {
                                    if self.peek() == Some('\'') {
                                        self.i += 1;
                                        continue;
                                    }
                                    break;
                                }
                            }
                        }
                        _ => {}
                    }
                }
                '{' => {
                    self.i += 1;
                    self.argument()?;
                }
                '}' => return nested.then_some(()),
                _ => self.i += 1,
            }
        }
        (!nested).then_some(())
    }

    fn word(&mut self) -> String {
        self.ws();
        let start = self.i;
        while let Some(ch) = self.peek() {
            if matches!(ch, ',' | '}' | '{') || ch.is_whitespace() {
                break;
            }
            self.i += 1;
        }
        self.c[start..self.i].iter().collect()
    }

    fn ws(&mut self) {
        while self.peek().is_some_and(char::is_whitespace) {
            self.i += 1;
        }
    }

    /// After `{`: `name}`, `name, type}`, `name, type, style}` or `name, plural|select…, branches}`.
    fn argument(&mut self) -> Option<()> {
        let name = self.word();
        if name.is_empty() {
            return None;
        }
        self.out.insert(name);
        self.ws();
        match self.peek()? {
            '}' => {
                self.i += 1;
                Some(())
            }
            ',' => {
                self.i += 1;
                let kind = self.word();
                self.ws();
                match self.peek()? {
                    '}' => {
                        self.i += 1;
                        Some(())
                    }
                    ',' => {
                        self.i += 1;
                        if matches!(kind.as_str(), "plural" | "select" | "selectordinal") {
                            self.branches()
                        } else {
                            // a style: up to the closing brace
                            let mut depth = 0;
                            while let Some(ch) = self.peek() {
                                self.i += 1;
                                match ch {
                                    '{' => depth += 1,
                                    '}' if depth == 0 => return Some(()),
                                    '}' => depth -= 1,
                                    _ => {}
                                }
                            }
                            None
                        }
                    }
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// `offset:1 one {…} other {…}}`
    fn branches(&mut self) -> Option<()> {
        loop {
            self.ws();
            match self.peek()? {
                '}' => {
                    self.i += 1;
                    return Some(());
                }
                _ => {
                    let selector = self.word();
                    if selector.is_empty() {
                        return None;
                    }
                    if selector.starts_with("offset:") {
                        continue;
                    }
                    self.ws();
                    if self.peek()? != '{' {
                        return None;
                    }
                    self.i += 1;
                    self.message(true)?;
                    self.i += 1; // the branch's `}`
                }
            }
        }
    }
}

/// The lines of the keys of a file in block style, by their full dotted path: `orders:` then `  title:` gives
/// `orders.title`. Keys inside a flow mapping (`{ title: X }`) take their mapping's line.
fn key_lines(yaml: &str) -> BTreeMap<String, Vec<usize>> {
    let mut out = BTreeMap::new();
    let mut stack: Vec<(usize, String)> = vec![];
    for (n, line) in yaml.lines().enumerate() {
        let body = line.trim_start();
        if body.is_empty() || body.starts_with('#') || body.starts_with('-') {
            continue;
        }
        let indent = line.len() - body.len();
        let Some(key) = leading_key(body) else {
            continue;
        };
        while stack.last().is_some_and(|(i, _)| *i >= indent) {
            stack.pop();
        }
        let full = stack
            .iter()
            .map(|(_, k)| k.as_str())
            .chain([key.as_str()])
            .collect::<Vec<_>>()
            .join(".");
        out.entry(full).or_insert_with(Vec::new).push(n + 1);
        stack.push((indent, key));
    }
    out
}

/// The line (from 1) of a flat key in a locale's file, written nested or flat; none when the file doesn't have it.
pub fn line_of_key(yaml: &str, key: &str) -> Option<usize> {
    key_lines(yaml).get(key).and_then(|l| l.first().copied())
}

/// The line of a key, or of the nearest enclosing key the file has a line for.
fn line_of(lines: &BTreeMap<String, Vec<usize>>, key: &str) -> Option<usize> {
    let mut k = key;
    loop {
        if let Some(n) = lines.get(k).and_then(|l| l.first()) {
            return Some(*n);
        }
        k = &k[..k.rfind('.')?];
    }
}

/// The key a block mapping's line starts with: plain, `"double"` or `'single'` quoted, followed by `:`.
fn leading_key(body: &str) -> Option<String> {
    let (key, rest) = if let Some(r) = body.strip_prefix('"') {
        let end = r.find('"')?;
        (r[..end].replace("\\\"", "\""), &r[end + 1..])
    } else if let Some(r) = body.strip_prefix('\'') {
        let end = r.find('\'')?;
        (r[..end].to_string(), &r[end + 1..])
    } else {
        let end = body.find(':')?;
        (body[..end].trim_end().to_string(), &body[end..])
    };
    rest.trim_start().starts_with(':').then_some(key)
}

/// A YAML value in a few characters, for a message.
fn short(v: &serde_norway::Value) -> String {
    match v {
        serde_norway::Value::Sequence(_) => return "a list".into(),
        serde_norway::Value::Tagged(_) => return "a tagged value".into(),
        _ => {}
    }
    let s = serde_norway::to_string(v).unwrap_or_default();
    let s = s.trim();
    if s.chars().count() > 40 {
        format!("{}…", s.chars().take(40).collect::<String>())
    } else {
        s.to_string()
    }
}

#[cfg(test)]
#[path = "i18n_tests.rs"]
mod tests;
