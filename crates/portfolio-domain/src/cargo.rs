//! Cargo manifest inventory from revision-pinned bytes (#1029).
//!
//! A bounded, hand-written reader for the manifest subset that matters here (no `toml` crate). Manifest
//! text is untrusted evidence (D11): nothing is executed, no build script runs, nothing is fetched.
//! Records are `observed` facts of what the manifest says, never proof it builds. Constructs the
//! reader does not understand become explicit [`Gap`]s, never guesses.
use crate::content::{gap, ContentFile, Gap, GapKind};
use crate::Status;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Analyzer identity and version.
pub const ANALYZER: &str = "cargo-inventory/1";
const MAX_DEPTH: u8 = 8;
/// Longest multi-line value (lines) joined before the reader gives up.
const MAX_VALUE_LINES: usize = 500;

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DepKind {
    Normal,
    Dev,
    Build,
}

#[derive(Clone, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum DepSource {
    Registry,
    /// Repository-relative directory the dependency points at.
    Path(String),
    Git(String),
    /// `workspace = true`: resolved against a `[workspace.dependencies]` entry.
    Inherited,
    /// No `version`, `path`, `git` or `workspace`.
    Unknown,
    /// An absolute path or one that leaves the repository. Never read, and no other field overrides it.
    Unsafe,
}

#[derive(Clone, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
pub struct Dep {
    /// The key as written (the local rename, if any).
    pub name: String,
    /// The real package name (`package = "..."`, else the key).
    pub package: String,
    pub kind: DepKind,
    /// `cfg(...)` or target triple of a `[target.X.dependencies]` table.
    pub target: Option<String>,
    pub source: DepSource,
    pub optional: bool,
    /// Declared in `[workspace.dependencies]` rather than used by a package.
    pub workspace_decl: bool,
    pub line: u32,
}

/// Exact provenance of one manifest.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Provenance {
    pub commit: String,
    pub path: String,
    pub blob_id: String,
    /// SHA-256 of the file's exact UTF-8 bytes.
    pub sha256: String,
}

/// What the tree listing shows beside a manifest (never read, only named).
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct Layout {
    pub lib: bool,
    /// Binary entry file stems (`main` for `src/main.rs`, else `src/bin/<stem>.rs`).
    pub bins: Vec<String>,
    pub tests: bool,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Manifest {
    pub repository_id: String,
    pub status: Status,
    pub analyzer: String,
    pub provenance: Provenance,
    /// Repository-relative directory of the manifest; empty for the root.
    pub dir: String,
    pub package: Option<String>,
    /// `[workspace]` present (virtual root or package root).
    pub workspace: bool,
    /// Members as written, unexpanded.
    pub members: Vec<String>,
    pub exclude: Vec<String>,
    pub deps: Vec<Dep>,
    /// Feature name and the members it enables, as written.
    pub features: Vec<(String, Vec<String>)>,
    pub layout: Layout,
}

#[derive(Clone, Debug, PartialEq)]
enum Val {
    Str(String),
    Bool(bool),
    List(Vec<Val>),
    Table(Vec<(String, Val)>),
    Other,
}

struct Entry {
    path: Vec<String>,
    value: Val,
    line: u32,
}

/// Parse one manifest. Unsupported syntax is a gap; whatever parsed before and after it is kept.
pub fn parse_manifest(file: &ContentFile) -> (Manifest, Vec<Gap>) {
    let (entries, bad) = parse(&file.text);
    let mut gaps: Vec<Gap> = bad
        .into_iter()
        .map(|n| gap(&file.path, Some(n), GapKind::Unsupported))
        .collect();
    let dir = file
        .path
        .rsplit_once('/')
        .map_or("", |(d, _)| d)
        .to_string();
    let mut m = Manifest {
        repository_id: file.repository_id.clone(),
        status: Status::Observed,
        analyzer: ANALYZER.into(),
        provenance: Provenance {
            commit: file.commit.clone(),
            path: file.path.clone(),
            blob_id: file.blob_id.clone(),
            sha256: format!("{:x}", Sha256::digest(file.text.as_bytes())),
        },
        dir,
        package: None,
        workspace: false,
        members: vec![],
        exclude: vec![],
        deps: vec![],
        features: vec![],
        layout: Layout::default(),
    };
    for e in &entries {
        interpret(&mut m, e, &mut gaps, &file.path);
    }
    m.deps.sort();
    m.deps.dedup();
    (m, gaps)
}

fn strs(v: &Val) -> Vec<String> {
    match v {
        Val::List(l) => l
            .iter()
            .filter_map(|x| match x {
                Val::Str(s) => Some(s.clone()),
                _ => None,
            })
            .collect(),
        _ => vec![],
    }
}

fn interpret(m: &mut Manifest, e: &Entry, gaps: &mut Vec<Gap>, file_path: &str) {
    let p: Vec<&str> = e.path.iter().map(String::as_str).collect();
    match p.as_slice() {
        ["package", "name"] => {
            if let Val::Str(s) = &e.value {
                m.package = Some(s.clone());
            }
        }
        ["workspace", ..] => {
            m.workspace = true;
            match p.as_slice() {
                ["workspace", "members"] => m.members = strs(&e.value),
                ["workspace", "exclude"] => m.exclude = strs(&e.value),
                ["workspace", "dependencies", name, rest @ ..] => dep(
                    m,
                    None,
                    DepKind::Normal,
                    true,
                    name,
                    rest,
                    e,
                    gaps,
                    file_path,
                ),
                _ => {}
            }
        }
        ["features", name] => m.features.push(((*name).into(), strs(&e.value))),
        [k @ ("dependencies" | "dev-dependencies" | "build-dependencies"), name, rest @ ..] => {
            dep(m, None, kind(k), false, name, rest, e, gaps, file_path)
        }
        ["target", t, k @ ("dependencies" | "dev-dependencies" | "build-dependencies"), name, rest @ ..] => {
            dep(m, Some(t), kind(k), false, name, rest, e, gaps, file_path)
        }
        _ => {}
    }
}

fn kind(table: &str) -> DepKind {
    match table {
        "dev-dependencies" => DepKind::Dev,
        "build-dependencies" => DepKind::Build,
        _ => DepKind::Normal,
    }
}

/// Fold one entry of a dependency spec (`name = "1"`, `name = {..}`, `name.path = ".."`,
/// `[dependencies.name]` + `path = ".."`) into the dependency list.
#[allow(clippy::too_many_arguments)]
fn dep(
    m: &mut Manifest,
    target: Option<&str>,
    kind: DepKind,
    workspace_decl: bool,
    name: &str,
    rest: &[&str],
    e: &Entry,
    gaps: &mut Vec<Gap>,
    file_path: &str,
) {
    let fields: Vec<(&str, &Val)> = match (rest, &e.value) {
        ([], Val::Str(_)) => vec![("version", &e.value)],
        ([], Val::Table(t)) => t.iter().map(|(k, v)| (k.as_str(), v)).collect(),
        ([f], v) => vec![(*f, v)],
        _ => {
            gaps.push(gap(file_path, Some(e.line), GapKind::Unsupported));
            return;
        }
    };
    let idx = m.deps.iter().position(|d| {
        d.name == name
            && d.kind == kind
            && d.workspace_decl == workspace_decl
            && d.target.as_deref() == target
    });
    let i = idx.unwrap_or_else(|| {
        m.deps.push(Dep {
            name: name.into(),
            package: name.into(),
            kind,
            target: target.map(Into::into),
            source: DepSource::Unknown,
            optional: false,
            workspace_decl,
            line: e.line,
        });
        m.deps.len() - 1
    });
    for (f, v) in fields {
        let d = &mut m.deps[i];
        match (f, v) {
            ("package", Val::Str(s)) => d.package = s.clone(),
            ("optional", Val::Bool(b)) => d.optional = *b,
            ("workspace", Val::Bool(true)) if d.source != DepSource::Unsafe => {
                d.source = DepSource::Inherited
            }
            ("git", Val::Str(s)) if d.source != DepSource::Unsafe => {
                d.source = DepSource::Git(s.clone())
            }
            ("path", Val::Str(s)) if d.source != DepSource::Unsafe => match join(&m.dir, s) {
                Some(p) => d.source = DepSource::Path(p),
                None => {
                    d.source = DepSource::Unsafe;
                    gaps.push(gap(file_path, Some(e.line), GapKind::UnsafePath));
                }
            },
            ("version", Val::Str(_)) if d.source == DepSource::Unknown => {
                d.source = DepSource::Registry
            }
            _ => {}
        }
    }
}

/// Repository-relative path of `rel` below `dir`; `None` when it is absolute, empty or escapes the root.
pub fn join(dir: &str, rel: &str) -> Option<String> {
    if rel.is_empty()
        || rel.starts_with('/')
        || rel.contains('\\')
        || rel.chars().any(char::is_control)
    {
        return None;
    }
    let mut parts: Vec<&str> = dir.split('/').filter(|s| !s.is_empty()).collect();
    for s in rel.split('/') {
        match s {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            s => parts.push(s),
        }
    }
    Some(parts.join("/"))
}

/// What the tree listing shows beside the manifest in `dir`.
pub fn layout(dir: &str, paths: &[String]) -> Layout {
    let at = |rest: &str| join(dir, rest).unwrap_or_default();
    let (lib, main, bin, tests) = (
        at("src/lib.rs"),
        at("src/main.rs"),
        at("src/bin/"),
        at("tests/"),
    );
    let mut l = Layout::default();
    for p in paths {
        if *p == lib {
            l.lib = true;
        } else if *p == main {
            l.bins.push("main".into());
        } else if let Some(n) = p
            .strip_prefix(&format!("{bin}/"))
            .and_then(|r| r.strip_suffix(".rs"))
        {
            if !n.contains('/') {
                l.bins.push(n.into());
            }
        } else if p
            .strip_prefix(&format!("{tests}/"))
            .is_some_and(|r| r.ends_with(".rs"))
        {
            l.tests = true;
        }
    }
    l.bins.sort();
    l
}

/// Whether `pattern` (a workspace `members` entry; `*` matches one whole path segment) names `dir`.
pub fn member_matches(pattern: &str, dir: &str) -> bool {
    let (p, d): (Vec<&str>, Vec<&str>) = (
        pattern.trim_end_matches('/').split('/').collect(),
        dir.split('/').collect(),
    );
    p.len() == d.len() && p.iter().zip(&d).all(|(a, b)| *a == "*" || a == b)
}

// ---- TOML subset ----

/// Returns entries and the 1-based numbers of lines that could not be read.
fn parse(text: &str) -> (Vec<Entry>, Vec<u32>) {
    let (mut out, mut bad) = (Vec::new(), Vec::new());
    let (mut table, mut lines): (Vec<String>, _) = (vec![], text.lines().enumerate());
    while let Some((i, raw)) = lines.next() {
        let n = (i + 1) as u32;
        let line = strip_comment(raw).trim().to_string();
        if line.is_empty() {
            continue;
        }
        if let Some(h) = line.strip_prefix('[') {
            let inner = h.strip_prefix('[').unwrap_or(h);
            let inner = inner
                .strip_suffix(']')
                .and_then(|s| s.strip_suffix(']').or(Some(s)));
            match inner.and_then(|s| key_path(s).filter(|(_, rest)| rest.is_empty())) {
                Some((path, _)) => {
                    // A header with no keys still declares its table (`[workspace]`, `[dependencies.x]`).
                    out.push(Entry {
                        path: path.clone(),
                        value: Val::Table(vec![]),
                        line: n,
                    });
                    table = path;
                }
                None => {
                    bad.push(n);
                    table = vec![];
                }
            }
            continue;
        }
        // A multi-line string value is skipped whole, whatever its key looks like, so its text can
        // never act as a table or key.
        if let Some((d, after)) = multiline_opener(&line) {
            bad.push(n);
            let mut rest = after.to_string();
            while !closes(&rest, d) {
                match lines.next() {
                    Some((_, more)) => rest = more.to_string(),
                    None => break,
                }
            }
            continue;
        }
        let Some((key, rest)) = key_path(&line) else {
            bad.push(n);
            continue;
        };
        let Some(mut value) = rest.trim_start().strip_prefix('=').map(str::to_string) else {
            bad.push(n);
            continue;
        };
        let mut joined = 0;
        while depth(&value) > 0 && joined < MAX_VALUE_LINES {
            let Some((_, more)) = lines.next() else { break };
            value.push('\n');
            value.push_str(strip_comment(more));
            joined += 1;
        }
        match parse_value(&value) {
            Some(v) => out.push(Entry {
                path: table.iter().chain(&key).cloned().collect(),
                value: v,
                line: n,
            }),
            None => bad.push(n),
        }
    }
    (out, bad)
}

/// `key = """..."""` or `key = \'\'\'...\'\'\'`: the delimiter and the text after it, found from the first `=`
/// outside quotes, so a malformed key cannot hide the opener.
fn multiline_opener(line: &str) -> Option<(&'static str, &str)> {
    let (mut quote, mut esc) = (None, false);
    for (i, c) in line.char_indices() {
        match (quote, c) {
            (Some('"'), '\\') if !esc => {
                esc = true;
                continue;
            }
            (Some(q), c) if c == q && !esc => quote = None,
            (None, '"' | '\'') => quote = Some(c),
            (None, '=') => {
                let rest = line[i + 1..].trim_start();
                return [r#"""""#, "\'\'\'"]
                    .into_iter()
                    .find_map(|d| rest.strip_prefix(d).map(|after| (d, after)));
            }
            _ => {}
        }
        esc = false;
    }
    None
}

/// Whether `s` holds the closing delimiter of a multi-line string. In a basic (`"""`) string a
/// backslash escapes the next character, so `\"""` does not close it while `\\"""` does. Literal
/// (`\'\'\'`) strings have no escapes. Per line: an escaped line break cannot start a closer.
fn closes(s: &str, d: &str) -> bool {
    let (b, d) = (s.as_bytes(), d.as_bytes());
    let mut i = 0;
    while i < b.len() {
        if d[0] == b'"' && b[i] == b'\\' {
            i += 2;
        } else if b[i..].starts_with(d) {
            return true;
        } else {
            i += 1;
        }
    }
    false
}

/// Remove a `#` comment that is outside a string.
fn strip_comment(line: &str) -> &str {
    let (mut quote, mut esc) = (None, false);
    for (i, c) in line.char_indices() {
        match (quote, c) {
            (Some('"'), '\\') if !esc => {
                esc = true;
                continue;
            }
            (Some(q), c) if c == q && !esc => quote = None,
            (None, '"' | '\'') => quote = Some(c),
            (None, '#') => return &line[..i],
            _ => {}
        }
        esc = false;
    }
    line
}

/// Open brackets minus closed ones, outside strings.
fn depth(s: &str) -> i32 {
    let (mut d, mut quote, mut esc) = (0, None, false);
    for c in s.chars() {
        match (quote, c) {
            (Some('"'), '\\') if !esc => {
                esc = true;
                continue;
            }
            (Some(q), c) if c == q && !esc => quote = None,
            (None, '"' | '\'') => quote = Some(c),
            (None, '[' | '{') => d += 1,
            (None, ']' | '}') => d -= 1,
            _ => {}
        }
        esc = false;
    }
    d
}

/// `a.'b c'."d"` -> (segments, rest after the key, untrimmed).
fn key_path(s: &str) -> Option<(Vec<String>, &str)> {
    let mut segs = Vec::new();
    let mut rest = s.trim_start();
    loop {
        let (seg, r) = match rest.chars().next()? {
            q @ ('"' | '\'') => {
                let body = &rest[1..];
                let end = body.find(q)?;
                // Escapes in basic quoted keys are not decoded: refuse rather than alter an identity.
                if q == '"' && body[..end].contains('\\') {
                    return None;
                }
                (body[..end].to_string(), &body[end + 1..])
            }
            _ => {
                let end = rest
                    .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-'))
                    .unwrap_or(rest.len());
                if end == 0 {
                    return None;
                }
                (rest[..end].to_string(), &rest[end..])
            }
        };
        segs.push(seg);
        rest = r.trim_start();
        match rest.strip_prefix('.') {
            Some(r) => rest = r.trim_start(),
            None => return Some((segs, rest)),
        }
    }
}

fn parse_value(s: &str) -> Option<Val> {
    let mut c = Cur {
        s: s.as_bytes(),
        i: 0,
    };
    let v = c.value(0)?;
    c.ws();
    (c.i == c.s.len()).then_some(v)
}

struct Cur<'a> {
    s: &'a [u8],
    i: usize,
}

impl Cur<'_> {
    fn ws(&mut self) {
        while self.s.get(self.i).is_some_and(u8::is_ascii_whitespace) {
            self.i += 1;
        }
    }
    fn eat(&mut self, b: u8) -> bool {
        self.ws();
        let ok = self.s.get(self.i) == Some(&b);
        self.i += usize::from(ok);
        ok
    }
    fn string(&mut self, q: u8) -> Option<String> {
        if self.s[self.i..].starts_with(&[q, q, q]) {
            return None; // multi-line strings are consumed by the caller, never read as values
        }
        self.i += 1;
        let mut out = Vec::new();
        while let Some(&b) = self.s.get(self.i) {
            self.i += 1;
            match b {
                _ if b == q => return String::from_utf8(out).ok(),
                b'\\' if q == b'"' => {
                    let c = self.escape()?;
                    out.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes());
                }
                b'\n' => return None,
                _ => out.push(b),
            }
        }
        None
    }
    /// One TOML escape after the backslash; an unknown or malformed one makes the value unsupported.
    fn escape(&mut self) -> Option<char> {
        let b = *self.s.get(self.i)?;
        self.i += 1;
        let width = match b {
            b'b' => return Some('\u{8}'),
            b't' => return Some('\t'),
            b'n' => return Some('\n'),
            b'f' => return Some('\u{c}'),
            b'r' => return Some('\r'),
            b'"' => return Some('"'),
            b'\\' => return Some('\\'),
            b'u' => 4,
            b'U' => 8,
            _ => return None,
        };
        let hex = std::str::from_utf8(self.s.get(self.i..self.i + width)?).ok()?;
        self.i += width;
        char::from_u32(u32::from_str_radix(hex, 16).ok()?)
    }
    fn value(&mut self, depth: u8) -> Option<Val> {
        if depth > MAX_DEPTH {
            return None;
        }
        self.ws();
        match *self.s.get(self.i)? {
            q @ (b'"' | b'\'') => self.string(q).map(Val::Str),
            b'[' => {
                self.i += 1;
                let mut items = Vec::new();
                while !self.eat(b']') {
                    items.push(self.value(depth + 1)?);
                    if !self.eat(b',')
                        && self
                            .s
                            .get(self.i..)?
                            .iter()
                            .find(|b| !b.is_ascii_whitespace())
                            != Some(&b']')
                    {
                        return None;
                    }
                }
                Some(Val::List(items))
            }
            b'{' => {
                self.i += 1;
                let mut fields = Vec::new();
                while !self.eat(b'}') {
                    let text = std::str::from_utf8(&self.s[self.i..]).ok()?;
                    let (key, rest) = key_path(text)?;
                    self.i = self.s.len() - rest.len();
                    if !self.eat(b'=') {
                        return None;
                    }
                    let v = self.value(depth + 1)?;
                    // Dotted keys inside an inline table nest as one name; only the first segment matters here.
                    fields.push((key.join("."), v));
                    if !self.eat(b',')
                        && self
                            .s
                            .get(self.i..)?
                            .iter()
                            .find(|b| !b.is_ascii_whitespace())
                            != Some(&b'}')
                    {
                        return None;
                    }
                }
                Some(Val::Table(fields))
            }
            _ => {
                let start = self.i;
                while self
                    .s
                    .get(self.i)
                    .is_some_and(|b| !b",]} \t\r\n".contains(b))
                {
                    self.i += 1;
                }
                match &self.s[start..self.i] {
                    b"true" => Some(Val::Bool(true)),
                    b"false" => Some(Val::Bool(false)),
                    [] => None,
                    _ => Some(Val::Other),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn join_stays_inside_the_repository() {
        assert_eq!(join("a/b", "../c").as_deref(), Some("a/c"));
        assert_eq!(join("", "./x/").as_deref(), Some("x"));
        for bad in ["", "/etc", "a\\b", "../../x"] {
            assert_eq!(join("a", bad), None, "{bad}");
        }
        assert_eq!(join("a", "../../x"), None);
        assert_eq!(join("a", "/etc"), None);
    }

    #[test]
    fn members_glob_matches_whole_segments_only() {
        assert!(member_matches("crates/*", "crates/core"));
        assert!(!member_matches("crates/*", "crates/core/inner"));
        assert!(!member_matches("crates/*", "other/core"));
        assert!(member_matches("tools/cli/", "tools/cli"));
    }

    #[test]
    fn comments_inside_strings_are_kept() {
        assert_eq!(strip_comment(r#"a = "x # y" # z"#), r#"a = "x # y" "#);
        assert_eq!(strip_comment(r#"a = 'it''s' #c"#), "a = 'it''s' ");
        assert_eq!(depth(r#"x = ["]", "[""#), 1);
    }

    #[test]
    fn deep_nesting_is_refused_not_recursed() {
        let deep = format!("a = {}1{}", "[".repeat(50), "]".repeat(50));
        assert_eq!(parse(&deep).1, [1]);
    }

    fn parsed(text: &str) -> (Manifest, Vec<Gap>) {
        parse_manifest(&ContentFile {
            repository_id: "r".into(),
            path: "Cargo.toml".into(),
            commit: "c".into(),
            blob_id: "b".into(),
            text: text.into(),
        })
    }

    #[test]
    fn escapes_are_decoded_or_the_value_is_unsupported() {
        let (m, g) = parsed(
            "[dependencies]\na = { path = \"\\u0063rates/core\" }\nb = { path = \"x\\qy\" }\n",
        );
        let d = |n: &str| {
            m.deps
                .iter()
                .find(|d| d.name == n)
                .map(|d| d.source.clone())
        };
        assert_eq!(d("a"), Some(DepSource::Path("crates/core".into())));
        assert_eq!(d("b"), None, "an unknown escape is not read as a value");
        assert_eq!(g.len(), 1);
    }

    #[test]
    fn an_unsafe_path_stays_unsafe_whatever_the_field_order() {
        let text = "[dependencies]\na = { version = \"1\", path = \"../x\" }\nb = { path = \"../x\", version = \"1\" }\nc.path = \"/abs\"\nc.git = \"u\"\n[dependencies.d]\npath = \"../x\"\nversion = \"1\"\n";
        let (m, g) = parsed(text);
        for n in ["a", "b", "c", "d"] {
            assert_eq!(
                m.deps.iter().find(|d| d.name == n).unwrap().source,
                DepSource::Unsafe,
                "{n}"
            );
        }
        assert_eq!(
            g.iter().filter(|g| g.kind == GapKind::UnsafePath).count(),
            4
        );
    }

    #[test]
    fn multi_line_strings_are_skipped_through_their_closing_delimiter() {
        let text = "[package]\nname = \"p\"\ndescription = \"\"\"\n[dependencies]\nx = \"1\"\n\"\"\"\n[dependencies]\ny = \"1\"\nz = '''a\n[workspace]\n'''\n";
        let (m, g) = parsed(text);
        let names: Vec<_> = m.deps.iter().map(|d| d.name.as_str()).collect();
        assert_eq!((names, m.workspace, g.len()), (vec!["y"], false, 2));
    }

    #[test]
    fn escaped_basic_quoted_keys_are_unsupported_not_altered() {
        let text = "[dependencies]\n\"a\\u0062\" = \"1\"\n'lit\\x' = \"1\"\n[target.\"cfg\\u0028unix)\".dependencies]\nz = \"1\"\n";
        let (m, g) = parsed(text);
        let names: Vec<_> = m.deps.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(
            names,
            ["lit\\x"],
            "literal keys keep their backslash; escaped basic keys are refused"
        );
        assert!(g.iter().filter(|g| g.kind == GapKind::Unsupported).count() >= 2);
    }

    #[test]
    fn a_multi_line_value_under_a_refused_key_is_still_skipped() {
        let text = "[package]\nname = \"p\"\n\"a\\u0062\" = \"\"\"\n[dependencies]\nx = \"1\"\n\"\"\"\n'lit = \"\"\"' = 1\n[dependencies]\ny = \"1\"\n";
        let (m, _) = parsed(text);
        let names: Vec<_> = m.deps.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(
            names,
            ["y"],
            "no dependency may come from inside the string"
        );
    }

    #[test]
    fn an_escaped_quote_run_does_not_close_a_multi_line_string() {
        // `\"""` is content; the string really ends at the last line, so nothing inside may parse.
        let text = "[package]\nname = \"p\"\nd = \"\"\"\nprose \\\"\"\" still inside\n[dependencies]\nevil = \"1\"\n\"\"\"\n[dependencies]\nok = \"1\"\n";
        let (m, _) = parsed(text);
        let names: Vec<_> = m.deps.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, ["ok"]);
    }

    #[test]
    fn an_escaped_backslash_before_the_delimiter_does_close_it() {
        let text = "[package]\nname = \"p\"\nd = \"\"\"\nends here \\\\\"\"\"\n[dependencies]\nok = \"1\"\nk = \"\"\"a \\\"\"\" b\"\"\"\nafter = \"1\"\n";
        let (m, _) = parsed(text);
        let names: Vec<_> = m.deps.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(
            names,
            ["after", "ok"]
                .iter()
                .filter(|n| **n == "ok")
                .copied()
                .collect::<Vec<_>>()
                .into_iter()
                .chain(["after"])
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn an_unterminated_multi_line_string_swallows_the_rest_and_never_parses_it() {
        let (m, g) = parsed("[package]\nname = \"p\"\nd = \"\"\"\n[dependencies]\nx = \"1\"\n");
        assert!(m.deps.is_empty());
        assert_eq!(g.len(), 1);
    }
}
