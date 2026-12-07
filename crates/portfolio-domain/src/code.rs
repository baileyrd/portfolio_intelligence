//! Std-only Rust source scanner for the Layer 2 code graph (#1719 slice 2, D139, D140).
//!
//! A hand-written lexer and a shallow item parser: definitions (functions, methods, types, traits,
//! constants, macros, modules, impls) and name references (calls, method calls, macro calls, paths).
//! Source text is untrusted evidence (D11): nothing here compiles, expands macros or follows `mod`
//! files. Resolution of references to definitions is inferred by name elsewhere and never exact.
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const ANALYZER: &str = "code-graph/1";

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DefKind {
    Module,
    Fn,
    Method,
    Struct,
    Enum,
    Trait,
    Type,
    Const,
    Static,
    Macro,
    Impl,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RefKind {
    Call,
    Method,
    Macro,
    Use,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RawDef {
    pub kind: DefKind,
    pub name: String,
    /// Names of the enclosing modules, impls and traits (not the crate or file module).
    pub scope: Vec<String>,
    pub line: u32,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RawRef {
    /// Index into `FileScan::defs`; `None` for references at file level.
    pub owner: Option<usize>,
    pub segments: Vec<String>,
    pub kind: RefKind,
    pub line: u32,
    /// The `Self` type in scope, when the reference sits inside an impl or trait.
    pub self_type: Option<String>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct FileScan {
    pub crate_name: String,
    pub module: Vec<String>,
    pub defs: Vec<RawDef>,
    pub refs: Vec<RawRef>,
    /// `use` aliases: the name in scope to the full path as written.
    pub uses: BTreeMap<String, Vec<String>>,
    /// Aliases imported to different paths in this file. Scopes are not tracked, so such a name is
    /// never resolved through `uses`; the reference falls back to name-based resolution.
    pub conflicting_uses: BTreeSet<String>,
    /// Lines with generic arguments the scanner does not parse (braced const expressions, array types
    /// in a turbofish). Calls inside or after them can be missed, so each becomes a gap.
    pub unsupported: Vec<u32>,
    /// Glob imports (`use a::b::*`): the path before the `*`.
    pub globs: Vec<Vec<String>>,
}

/// Deepest `use a::{b::{c}}` group nesting the scanner follows; deeper is a scan error, not a crash.
const MAX_USE_NESTING: u32 = 32;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ScanError {
    pub line: u32,
    pub what: &'static str,
}

impl std::fmt::Display for ScanError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "line {}: {}", self.line, self.what)
    }
}
impl std::error::Error for ScanError {}

#[derive(Clone, Debug, Eq, PartialEq)]
enum Tok {
    Id(String),
    P(char),
    Lit,
}
#[derive(Clone, Debug)]
struct Token {
    t: Tok,
    line: u32,
}

fn id_start(c: char) -> bool {
    c == '_' || c.is_alphabetic()
}
fn id_char(c: char) -> bool {
    c == '_' || c.is_alphanumeric()
}

/// Length in chars of a (raw, byte) string literal starting at `i`, with its line count, if one starts there.
fn string_literal(c: &[char], i: usize) -> Option<Result<(usize, u32), ScanError>> {
    let mut j = i;
    if c.get(j) == Some(&'b') {
        j += 1;
    }
    let raw = c.get(j) == Some(&'r');
    let mut hashes = 0;
    if raw {
        j += 1;
        while c.get(j) == Some(&'#') {
            hashes += 1;
            j += 1;
        }
    }
    if c.get(j) != Some(&'"') {
        return None;
    }
    j += 1;
    let mut lines = 0;
    while j < c.len() {
        match c[j] {
            '\n' => lines += 1,
            '\\' if !raw => {
                if c.get(j + 1) == Some(&'\n') {
                    lines += 1;
                }
                j += 1;
            }
            '"' if (0..hashes).all(|k| c.get(j + 1 + k) == Some(&'#')) => {
                return Some(Ok((j + 1 + hashes - i, lines)));
            }
            _ => {}
        }
        j += 1;
    }
    Some(Err(ScanError {
        line: 0,
        what: "unterminated string",
    }))
}

fn lex(src: &str) -> Result<Vec<Token>, ScanError> {
    let c: Vec<char> = src.chars().collect();
    let (mut i, mut line) = (0, 1u32);
    let mut out = Vec::new();
    fn push(t: Tok, line: u32, out: &mut Vec<Token>) {
        out.push(Token { t, line });
    }
    while i < c.len() {
        let ch = c[i];
        let next = c.get(i + 1).copied();
        if ch == '\n' {
            line += 1;
            i += 1;
        } else if ch.is_whitespace() {
            i += 1;
        } else if ch == '/' && next == Some('/') {
            while i < c.len() && c[i] != '\n' {
                i += 1;
            }
        } else if ch == '/' && next == Some('*') {
            let (start, mut depth) = (line, 1);
            i += 2;
            while depth > 0 {
                let Some(&k) = c.get(i) else {
                    return Err(ScanError {
                        line: start,
                        what: "unterminated block comment",
                    });
                };
                match (k, c.get(i + 1).copied()) {
                    ('/', Some('*')) => (depth, i) = (depth + 1, i + 2),
                    ('*', Some('/')) => (depth, i) = (depth - 1, i + 2),
                    ('\n', _) => (line, i) = (line + 1, i + 1),
                    _ => i += 1,
                }
            }
        } else if let Some(lit) = (ch == '"' || ch == 'b' || ch == 'r')
            .then(|| string_literal(&c, i))
            .flatten()
        {
            let (len, lines) = lit.map_err(|e| ScanError { line, ..e })?;
            push(Tok::Lit, line, &mut out);
            (i, line) = (i + len, line + lines);
        } else if ch == '\'' {
            if next == Some('\\') {
                i += 3; // the quote, the backslash and the escaped character (which may be `'`)
                while i < c.len() && c[i] != '\'' {
                    i += 1;
                }
                i += 1;
                push(Tok::Lit, line, &mut out);
            } else if c.get(i + 2) == Some(&'\'') {
                i += 3;
                push(Tok::Lit, line, &mut out);
            } else {
                i += 1; // a lifetime or label
                while i < c.len() && id_char(c[i]) {
                    i += 1;
                }
            }
        } else if ch.is_ascii_digit() {
            while i < c.len() && id_char(c[i]) {
                i += 1;
            }
            push(Tok::Lit, line, &mut out);
        } else if id_start(ch) {
            // raw identifier `r#name`
            let raw = ch == 'r' && next == Some('#') && c.get(i + 2).is_some_and(|x| id_start(*x));
            if raw {
                i += 2;
            }
            let start = i;
            while i < c.len() && id_char(c[i]) {
                i += 1;
            }
            let name: String = c[start..i].iter().collect();
            // `r#match` is an ordinary name; keep the prefix only where it keeps it from being a keyword.
            let name = if raw && KEYWORDS.contains(&name.as_str()) {
                format!("r#{name}")
            } else {
                name
            };
            push(Tok::Id(name), line, &mut out);
        } else {
            push(Tok::P(ch), line, &mut out);
            i += 1;
        }
    }
    Ok(out)
}

const KEYWORDS: &[&str] = &[
    "as", "async", "await", "break", "const", "continue", "dyn", "else", "enum", "extern", "false",
    "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref",
    "return", "static", "struct", "trait", "true", "type", "unsafe", "use", "where", "while",
];

fn is_keyword(s: &str) -> bool {
    KEYWORDS.contains(&s)
}

/// Where a file sits in its crate: the crate name and module path, from the path alone (no manifest is read).
pub fn module_path(file: &str) -> (String, Vec<String>) {
    let fix = |s: &str| s.replace('-', "_");
    let parts: Vec<&str> = file.split('/').collect();
    let (name, dirs) = parts.split_last().unwrap_or((&"", &[]));
    let stem = name.strip_suffix(".rs").unwrap_or(name);
    let mut module: Vec<String>;
    let mut crate_name;
    if let Some(src) = dirs.iter().rposition(|d| *d == "src") {
        crate_name = fix(src.checked_sub(1).map_or("crate", |k| dirs[k]));
        module = dirs[src + 1..].iter().map(|d| fix(d)).collect();
        if module.first().map(String::as_str) == Some("bin") {
            module.remove(0);
            if !module.is_empty() {
                crate_name = module.remove(0);
            } else if stem != "main" {
                return (fix(stem), module);
            }
        }
    } else {
        crate_name = fix(dirs.last().copied().unwrap_or("crate"));
        module = Vec::new();
    }
    if !matches!(stem, "lib" | "main" | "mod") {
        module.push(fix(stem));
    }
    (crate_name, module)
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum ScopeKind {
    Module,
    Impl,
    Trait,
    Fn,
    Item,
    /// A `const` or `static` initializer: it runs to its `;`, not to the first closing brace.
    Init,
}

struct Scope {
    kind: ScopeKind,
    def: Option<usize>,
    /// Path segment this scope adds to nested definitions.
    name: Option<String>,
    self_type: Option<String>,
    nest0: u32,
    /// Brace depth where the scope started (an `Init` scope ends at a `;` on this depth).
    depth0: u32,
    /// Brace depth inside the scope once its `{` was seen.
    open: Option<u32>,
}

struct Parser<'a> {
    t: &'a [Token],
    out: FileScan,
    stack: Vec<Scope>,
    depth: u32,
    nest: u32,
    /// Line of the first `use` whose groups nest too deeply; the file is then not scanned.
    too_deep: Option<u32>,
}

fn id(t: &Token) -> Option<&str> {
    match &t.t {
        Tok::Id(s) => Some(s),
        _ => None,
    }
}

impl Parser<'_> {
    fn at(&self, i: usize) -> Option<&Tok> {
        self.t.get(i).map(|t| &t.t)
    }
    fn p(&self, i: usize, c: char) -> bool {
        self.at(i) == Some(&Tok::P(c))
    }
    fn id_at(&self, i: usize) -> Option<&str> {
        self.t.get(i).and_then(id)
    }
    /// A token that can precede an item keyword.
    fn item_start(&self, i: usize) -> bool {
        match i.checked_sub(1).and_then(|k| self.at(k)) {
            None | Some(Tok::Lit) => true,
            Some(Tok::P(c)) => matches!(c, '{' | '}' | ';' | ']' | ')'),
            Some(Tok::Id(s)) => matches!(
                s.as_str(),
                "pub" | "unsafe" | "async" | "extern" | "default" | "const"
            ),
        }
    }
    fn owner(&self) -> Option<usize> {
        self.stack.iter().rev().find_map(|s| s.def)
    }
    fn self_type(&self) -> Option<String> {
        self.stack.iter().rev().find_map(|s| s.self_type.clone())
    }
    fn scope_names(&self) -> Vec<String> {
        self.stack.iter().filter_map(|s| s.name.clone()).collect()
    }
    fn define(&mut self, kind: DefKind, name: &str, line: u32) -> usize {
        self.out.defs.push(RawDef {
            kind,
            name: name.into(),
            scope: self.scope_names(),
            line,
        });
        self.out.defs.len() - 1
    }
    fn push(
        &mut self,
        kind: ScopeKind,
        def: Option<usize>,
        name: Option<String>,
        self_type: Option<String>,
    ) {
        self.stack.push(Scope {
            kind,
            def,
            name,
            self_type,
            nest0: self.nest,
            depth0: self.depth,
            open: None,
        });
    }
    /// Index after the bracket group starting at `i` (any of `( [ {`), or the end.
    fn skip_group(&self, mut i: usize) -> usize {
        let mut d = 0i32;
        while let Some(t) = self.at(i) {
            match t {
                Tok::P('(' | '[' | '{') => d += 1,
                Tok::P(')' | ']' | '}') => d -= 1,
                _ => {}
            }
            i += 1;
            if d <= 0 {
                break;
            }
        }
        i
    }
    /// Index after the `<...>` group starting at `i`; `->` does not close it.
    fn skip_angles(&self, mut i: usize) -> usize {
        let mut d = 0i32;
        while let Some(t) = self.at(i) {
            match t {
                Tok::P('<') => d += 1,
                Tok::P('>') if !(i > 0 && self.p(i - 1, '-')) => d -= 1,
                // A braced const argument (`::<{ 1 + 1 }>`) sits right after `<` or `,`: step over it whole.
                Tok::P('{') if d > 0 && i > 0 && (self.p(i - 1, '<') || self.p(i - 1, ',')) => {
                    i = self.skip_group(i);
                    continue;
                }
                Tok::P('{' | ';') => break,
                _ => {}
            }
            i += 1;
            if d <= 0 {
                break;
            }
        }
        i
    }

    fn run(&mut self) {
        let mut i = 0;
        while i < self.t.len() {
            i = self.step(i);
        }
    }

    fn step(&mut self, i: usize) -> usize {
        let line = self.t[i].line;
        match &self.t[i].t {
            Tok::P('#') if self.p(i + 1, '[') || (self.p(i + 1, '!') && self.p(i + 2, '[')) => {
                self.skip_group(i + 1 + usize::from(self.p(i + 1, '!')))
            }
            Tok::P('(' | '[') => {
                self.nest += 1;
                i + 1
            }
            Tok::P(')' | ']') => {
                self.nest = self.nest.saturating_sub(1);
                i + 1
            }
            Tok::P('{') => {
                self.depth += 1;
                if let Some(s) = self.stack.last_mut() {
                    if s.open.is_none() && s.nest0 == self.nest && s.kind != ScopeKind::Init {
                        s.open = Some(self.depth);
                    }
                }
                i + 1
            }
            Tok::P('}') => {
                if self
                    .stack
                    .last()
                    .is_some_and(|s| s.open == Some(self.depth))
                {
                    self.stack.pop();
                }
                self.depth = self.depth.saturating_sub(1);
                i + 1
            }
            Tok::P(';') => {
                if self.stack.last().is_some_and(|s| {
                    s.open.is_none()
                        && s.nest0 == self.nest
                        && (s.kind != ScopeKind::Init || s.depth0 == self.depth)
                }) {
                    self.stack.pop();
                }
                i + 1
            }
            Tok::Id(word) => {
                let word = word.clone();
                self.word(i, &word, line)
            }
            _ => i + 1,
        }
    }

    fn word(&mut self, i: usize, word: &str, line: u32) -> usize {
        let item = self.item_start(i);
        let named = self.id_at(i + 1).map(str::to_string);
        match (word, named) {
            ("fn", Some(n)) if item => {
                let top = self.stack.last().map(|s| (s.kind, s.open.is_some()));
                let kind = match top {
                    Some((ScopeKind::Impl | ScopeKind::Trait, true)) => DefKind::Method,
                    _ => DefKind::Fn,
                };
                let d = self.define(kind, &n, line);
                self.push(ScopeKind::Fn, Some(d), None, None);
                i + 2
            }
            ("struct" | "enum" | "union", Some(n)) if item => {
                let kind = if word == "enum" {
                    DefKind::Enum
                } else {
                    DefKind::Struct
                };
                let d = self.define(kind, &n, line);
                self.push(ScopeKind::Item, Some(d), None, None);
                i + 2
            }
            ("trait", Some(n)) if item => {
                let d = self.define(DefKind::Trait, &n, line);
                self.push(ScopeKind::Trait, Some(d), Some(n.clone()), Some(n));
                i + 2
            }
            ("type", Some(n)) if item => {
                let d = self.define(DefKind::Type, &n, line);
                self.push(ScopeKind::Item, Some(d), None, None);
                i + 2
            }
            ("const" | "static", Some(n))
                if item && !matches!(n.as_str(), "fn" | "unsafe" | "async" | "extern" | "_") =>
            {
                let kind = if word == "const" {
                    DefKind::Const
                } else {
                    DefKind::Static
                };
                let (n, skip) = if n == "mut" {
                    (self.id_at(i + 2).unwrap_or("_").to_string(), 3)
                } else {
                    (n, 2)
                };
                let d = self.define(kind, &n, line);
                self.push(ScopeKind::Init, Some(d), None, None);
                i + skip
            }
            ("mod", Some(n)) if item => {
                let inline = self.p(i + 2, '{');
                let d = inline.then(|| self.define(DefKind::Module, &n, line));
                self.push(ScopeKind::Module, d, Some(n), None);
                i + 2
            }
            ("macro_rules", _) if self.p(i + 1, '!') && self.id_at(i + 2).is_some() => {
                let n = self.id_at(i + 2).unwrap_or("_").to_string();
                self.define(DefKind::Macro, &n, line);
                self.skip_group(i + 3) // the rules are not scanned
            }
            ("impl", _) if item => self.impl_header(i, line),
            ("use", _) if item => self.use_decl(i),
            _ => self.reference(i, word, line),
        }
    }

    fn impl_header(&mut self, i: usize, line: u32) -> usize {
        let mut j = i + 1;
        if self.p(j, '<') {
            j = self.skip_angles(j);
        }
        let (mut before, mut after, mut seen_for) = (Vec::new(), Vec::new(), false);
        let mut angle = 0i32;
        while let Some(t) = self.at(j) {
            match t {
                Tok::P('{' | ';') => break,
                Tok::P('<') => angle += 1,
                Tok::P('>') if !self.p(j - 1, '-') => angle -= 1,
                Tok::Id(s) if angle == 0 && s == "where" => break,
                Tok::Id(s) if angle == 0 && s == "for" => seen_for = true,
                Tok::Id(s) if angle == 0 && !is_keyword(s) => {
                    if seen_for { &mut after } else { &mut before }.push(s.clone());
                }
                _ => {}
            }
            j += 1;
        }
        let ty = after.last().or(before.last()).cloned();
        let name = match (seen_for, before.last(), &ty) {
            (true, Some(tr), Some(t)) => format!("{tr} for {t}"),
            (_, _, Some(t)) => t.clone(),
            _ => "?".into(),
        };
        let d = self.define(DefKind::Impl, &name, line);
        self.push(ScopeKind::Impl, Some(d), ty.clone(), ty);
        i + 1
    }

    fn use_decl(&mut self, i: usize) -> usize {
        let mut j = i + 1;
        let mut leaves = Vec::new();
        if !self.use_tree(&mut j, &[], 0, &mut leaves) {
            self.too_deep.get_or_insert(self.t[i].line);
            return self.t.len();
        }
        let owner = self.owner();
        let line = self.t[i].line;
        for (alias, path) in leaves {
            if alias == "*" {
                self.out.globs.push(path);
                continue;
            }
            self.out.refs.push(RawRef {
                owner,
                segments: path.clone(),
                kind: RefKind::Use,
                line,
                self_type: None,
            });
            if self.out.uses.get(&alias).is_some_and(|old| *old != path) {
                self.out.conflicting_uses.insert(alias.clone());
            }
            self.out.uses.insert(alias, path);
        }
        while j < self.t.len() && !self.p(j, ';') {
            j += 1;
        }
        j + 1
    }

    /// Returns false when the groups nest deeper than `MAX_USE_NESTING`: bundles are untrusted text.
    fn use_tree(
        &self,
        i: &mut usize,
        prefix: &[String],
        level: u32,
        out: &mut Vec<(String, Vec<String>)>,
    ) -> bool {
        if level > MAX_USE_NESTING {
            return false;
        }
        let mut path = prefix.to_vec();
        loop {
            match self.at(*i) {
                Some(Tok::Id(s)) if s == "as" => {
                    let alias = self.id_at(*i + 1).unwrap_or("_").to_string();
                    *i += 2;
                    if path.last().map(String::as_str) == Some("self") && path.len() > 1 {
                        path.pop();
                    }
                    out.push((alias, path));
                    return true;
                }
                Some(Tok::Id(s)) => {
                    path.push(s.clone());
                    *i += 1;
                }
                Some(Tok::P('{')) => {
                    *i += 1;
                    loop {
                        if !self.use_tree(i, &path, level + 1, out) {
                            return false;
                        }
                        if self.p(*i, ',') {
                            *i += 1;
                        } else {
                            break;
                        }
                    }
                    if self.p(*i, '}') {
                        *i += 1;
                    }
                    return true;
                }
                Some(Tok::P('*')) => {
                    *i += 1;
                    out.push(("*".into(), path));
                    return true;
                }
                Some(Tok::P(':')) => *i += 1,
                _ => break,
            }
        }
        if path.len() > prefix.len() {
            if path.last().map(String::as_str) == Some("self") {
                path.pop();
            }
            if let Some(alias) = path.last().cloned() {
                out.push((alias, path));
            }
        }
        true
    }

    fn reference(&mut self, i: usize, first: &str, line: u32) -> usize {
        let prev_dot = i > 0 && self.p(i - 1, '.');
        let prev_path = i > 1 && self.p(i - 1, ':') && self.p(i - 2, ':');
        if prev_path || (is_keyword(first) && !matches!(first, "Self")) {
            return i + 1;
        }
        let owner = self.owner();
        let self_type = self.self_type();
        if prev_dot {
            let mut j = i + 1;
            if self.p(j, ':') && self.p(j + 1, ':') && self.p(j + 2, '<') {
                j = self.skip_angles(j + 2);
            }
            if self.p(j, '(') {
                self.out.refs.push(RawRef {
                    owner,
                    segments: vec![first.into()],
                    kind: RefKind::Method,
                    line,
                    self_type,
                });
            }
            return i + 1;
        }
        let mut segments = vec![first.to_string()];
        let mut j = i + 1;
        while self.p(j, ':') && self.p(j + 1, ':') {
            if let Some(s) = self.id_at(j + 2) {
                segments.push(s.to_string());
                j += 3;
            } else if self.p(j + 2, '<') {
                j = self.skip_angles(j + 2);
            } else {
                break;
            }
        }
        let kind = if self.p(j, '!') && !self.p(j + 1, '=') {
            RefKind::Macro
        } else if self.p(j, '(') {
            RefKind::Call
        } else {
            RefKind::Use
        };
        let lower = first
            .chars()
            .next()
            .is_some_and(|c| c.is_lowercase() || c == '_');
        let path_word = matches!(first, "crate" | "self" | "super");
        if segments.len() == 1 && kind == RefKind::Use && (lower || path_word) {
            return j.max(i + 1); // a variable, field or module word, not a reference
        }
        let n = segments.len();
        if n >= 2
            && segments[n - 2]
                .chars()
                .next()
                .is_some_and(char::is_uppercase)
        {
            self.out.refs.push(RawRef {
                owner,
                segments: segments[..n - 1].to_vec(),
                kind: RefKind::Use,
                line,
                self_type: self_type.clone(),
            });
        }
        self.out.refs.push(RawRef {
            owner,
            segments,
            kind,
            line,
            self_type,
        });
        j.max(i + 1)
    }
}

/// Lines where generic arguments use a form the scanner cannot follow: a braced const argument
/// (`<{ .. }>`, `<u8, { .. }>`) in any generic list or, in a turbofish, a brace or `;` before the
/// closing `>` (`::<[u8; 4]>`). Conservative: a comparison such as `a <{ b }` is flagged too,
/// which only adds a gap.
fn unsupported_generic_args(t: &[Token]) -> Vec<u32> {
    let punct = |i: usize, c: char| matches!(t.get(i).map(|x| &x.t), Some(Tok::P(p)) if *p == c);
    let mut lines = BTreeSet::new();
    for i in 0..t.len() {
        if !punct(i, '<') {
            continue;
        }
        let turbofish = i >= 2 && punct(i - 1, ':') && punct(i - 2, ':');
        let mut depth = 0i32;
        for j in i..t.len().min(i + 256) {
            match &t[j].t {
                Tok::P('<') => depth += 1,
                Tok::P('>') if !(j > 0 && punct(j - 1, '-')) => depth -= 1,
                Tok::P('{') if j > i && (punct(j - 1, '<') || punct(j - 1, ',')) => {
                    lines.insert(t[i].line);
                    break;
                }
                Tok::P('{') if j == i + 1 => {
                    lines.insert(t[i].line);
                    break;
                }
                Tok::P('{' | ';') if turbofish => {
                    lines.insert(t[i].line);
                    break;
                }
                Tok::P('{' | ';') => break,
                _ => {}
            }
            if depth <= 0 {
                break;
            }
        }
    }
    lines.into_iter().collect()
}

/// Scan one Rust file. An unterminated string or comment fails the file with a line number.
pub fn scan(file: &str, text: &str) -> Result<FileScan, ScanError> {
    let tokens = lex(text)?;
    let (crate_name, module) = module_path(file);
    let mut parser = Parser {
        t: &tokens,
        out: FileScan {
            crate_name,
            module,
            ..FileScan::default()
        },
        stack: Vec::new(),
        depth: 0,
        nest: 0,
        too_deep: None,
    };
    parser.run();
    parser.out.unsupported = unsupported_generic_args(&tokens);
    if let Some(line) = parser.too_deep {
        return Err(ScanError {
            line,
            what: "use groups nested too deeply",
        });
    }
    Ok(parser.out)
}
