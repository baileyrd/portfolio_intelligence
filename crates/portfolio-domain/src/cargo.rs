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
        ["package", "name"] => match &e.value {
            Val::Str(s) => m.package = Some(s.clone()),
            _ => gaps.push(gap(file_path, Some(e.line), GapKind::Unsupported)),
        },
        // `package = { name = "x", .. }`: the inline form is read; an inline table without a string name is a gap.
        ["package"] => match &e.value {
            Val::Table(t) if t.is_empty() => {} // the `[package]` header itself
            Val::Table(t) => match t.iter().find(|(k, _)| k == "name") {
                Some((_, Val::Str(s))) => m.package = Some(s.clone()),
                _ => gaps.push(gap(file_path, Some(e.line), GapKind::Unsupported)),
            },
            _ => gaps.push(gap(file_path, Some(e.line), GapKind::Unsupported)),
        },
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

/// Entries read, and the 1-based line of the first construct the reader could not read. Parsing stops
/// there (fail closed): text after an unreadable construct may be the inside of a string or container,
/// so none of it is interpreted. Everything before it is kept.
fn parse(text: &str) -> (Vec<Entry>, Vec<u32>) {
    let starts: Vec<usize> = std::iter::once(0)
        .chain(text.match_indices('\n').map(|(i, _)| i + 1))
        .collect();
    let line = |at: usize| starts.partition_point(|&s| s <= at) as u32;
    let mut p = Scan {
        s: text.as_bytes(),
        i: 0,
    };
    let (mut out, mut table) = (Vec::new(), Vec::<String>::new());
    loop {
        p.skip_blank();
        if p.i >= p.s.len() {
            return (out, vec![]);
        }
        let at = p.i;
        match p.statement(&mut table) {
            Some((path, value)) => out.push(Entry {
                path,
                value,
                line: line(at),
            }),
            None => return (out, vec![line(at)]),
        }
    }
}

/// One scanner over the whole text, so strings and containers are read as the tokens they are rather
/// than line by line: nothing inside a (multi-line) string can be mistaken for a header or key.
struct Scan<'a> {
    s: &'a [u8],
    i: usize,
}

impl Scan<'_> {
    fn peek(&self) -> Option<u8> {
        self.s.get(self.i).copied()
    }
    /// Spaces and tabs.
    fn ws(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t')) {
            self.i += 1;
        }
    }
    fn comment(&mut self) {
        while !matches!(self.peek(), None | Some(b'\n')) {
            self.i += 1;
        }
    }
    /// Whitespace, line breaks and comments.
    fn skip_blank(&mut self) {
        loop {
            self.ws();
            match self.peek() {
                Some(b'\n' | b'\r') => self.i += 1,
                Some(b'#') => self.comment(),
                _ => return,
            }
        }
    }
    fn eat(&mut self, b: u8) -> bool {
        self.ws();
        let ok = self.peek() == Some(b);
        self.i += usize::from(ok);
        ok
    }
    /// Only blanks and an optional comment may follow a statement on its line.
    fn eol(&mut self) -> Option<()> {
        self.ws();
        match self.peek() {
            None | Some(b'\n' | b'\r') => Some(()),
            Some(b'#') => {
                self.comment();
                Some(())
            }
            _ => None,
        }
    }

    /// A table header (returned as an empty table) or `key = value`; headers set the current table.
    fn statement(&mut self, table: &mut Vec<String>) -> Option<(Vec<String>, Val)> {
        if self.peek() == Some(b'[') {
            self.i += 1;
            let array = self.peek() == Some(b'[');
            self.i += usize::from(array);
            let path = self.key()?;
            if !self.eat(b']') || (array && !self.eat(b']')) {
                return None;
            }
            self.eol()?;
            *table = path.clone();
            return Some((path, Val::Table(vec![])));
        }
        let key = self.key()?;
        if !self.eat(b'=') {
            return None;
        }
        let value = self.value(0)?;
        self.eol()?;
        Some((table.iter().chain(&key).cloned().collect(), value))
    }

    /// `a.'b c'."d"` -> segments. Escapes in basic quoted keys are refused, not altered.
    fn key(&mut self) -> Option<Vec<String>> {
        let mut segs = Vec::new();
        loop {
            self.ws();
            let seg = match self.peek()? {
                q @ (b'"' | b'\'') => {
                    let body = self.i + 1;
                    let end = body + self.s[body..].iter().position(|&b| b == q || b == b'\n')?;
                    if self.s[end] != q || (q == b'"' && self.s[body..end].contains(&b'\\')) {
                        return None;
                    }
                    self.i = end + 1;
                    String::from_utf8(self.s[body..end].to_vec()).ok()?
                }
                _ => {
                    let start = self.i;
                    while self
                        .peek()
                        .is_some_and(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
                    {
                        self.i += 1;
                    }
                    if self.i == start {
                        return None;
                    }
                    String::from_utf8(self.s[start..self.i].to_vec()).ok()?
                }
            };
            segs.push(seg);
            self.ws();
            if self.peek() != Some(b'.') {
                return Some(segs);
            }
            self.i += 1;
        }
    }

    fn value(&mut self, depth: u8) -> Option<Val> {
        if depth > MAX_DEPTH {
            return None;
        }
        self.ws();
        match self.peek()? {
            q @ (b'"' | b'\'') => self.string(q),
            b'[' => {
                self.i += 1;
                let mut items = Vec::new();
                loop {
                    self.skip_blank();
                    if self.peek() == Some(b']') {
                        self.i += 1;
                        return Some(Val::List(items));
                    }
                    items.push(self.value(depth + 1)?);
                    self.skip_blank();
                    match self.peek()? {
                        b',' => self.i += 1,
                        b']' => {}
                        _ => return None,
                    }
                }
            }
            b'{' => {
                self.i += 1;
                let mut fields = Vec::new();
                loop {
                    self.skip_blank();
                    if self.peek() == Some(b'}') {
                        self.i += 1;
                        return Some(Val::Table(fields));
                    }
                    let key = self.key()?;
                    if !self.eat(b'=') {
                        return None;
                    }
                    // Dotted keys inside an inline table nest as one name; only the first segment matters here.
                    fields.push((key.join("."), self.value(depth + 1)?));
                    self.skip_blank();
                    match self.peek()? {
                        b',' => self.i += 1,
                        b'}' => {}
                        _ => return None,
                    }
                }
            }
            _ => {
                let start = self.i;
                while self
                    .peek()
                    .is_some_and(|b| b.is_ascii_alphanumeric() || b"_+-.:".contains(&b))
                {
                    self.i += 1;
                }
                match &self.s[start..self.i] {
                    b"true" => Some(Val::Bool(true)),
                    b"false" => Some(Val::Bool(false)),
                    [] => None,
                    _ => Some(Val::Other), // numbers, dates and the like: valid, not needed
                }
            }
        }
    }

    /// A basic (`"`) or literal (`'`) string, single or multi-line. In a multi-line string the closing
    /// delimiter is the first unescaped run of three quotes (up to two more are content); a basic string
    /// decodes escapes and anything unknown makes the value unreadable.
    fn string(&mut self, q: u8) -> Option<Val> {
        let triple = self.s[self.i..].starts_with(&[q, q, q]);
        self.i += if triple { 3 } else { 1 };
        if triple {
            if self.s[self.i..].starts_with(b"\r\n") {
                self.i += 2;
            } else if self.peek() == Some(b'\n') {
                self.i += 1;
            }
        }
        let mut out = Vec::new();
        loop {
            let b = self.peek()?;
            if b == q {
                let run = self.s[self.i..].iter().take_while(|&&c| c == q).count();
                if !triple {
                    self.i += 1;
                    return String::from_utf8(out).ok().map(Val::Str);
                }
                self.i += run;
                if run >= 3 {
                    if run > 5 {
                        return None;
                    }
                    out.extend(std::iter::repeat_n(q, run - 3));
                    return String::from_utf8(out).ok().map(Val::Str);
                }
                out.extend(std::iter::repeat_n(q, run));
                continue;
            }
            self.i += 1;
            match b {
                b'\\' if q == b'"' => {
                    if triple && matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
                        // line-ending backslash: trims the whitespace and breaks that follow
                        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
                            self.i += 1;
                        }
                    } else {
                        let c = self.escape()?;
                        out.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes());
                    }
                }
                b'\n' if !triple => return None,
                _ => out.push(b),
            }
        }
    }

    /// One TOML escape after the backslash; an unknown or malformed one makes the value unreadable.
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inline_package_table_is_read_and_a_nameless_one_is_a_gap() {
        let file = |text: &str| ContentFile {
            repository_id: "r".into(),
            path: "Cargo.toml".into(),
            commit: "c".into(),
            blob_id: "b".into(),
            text: text.into(),
        };
        let (m, gaps) = parse_manifest(&file("package = { name = \"inl\", version = \"1\" }\n"));
        assert_eq!(m.package.as_deref(), Some("inl"));
        assert!(gaps.is_empty(), "{gaps:?}");
        let (m, gaps) = parse_manifest(&file("package = { version = \"1\" }\n"));
        assert_eq!(m.package, None);
        assert_eq!(gaps.len(), 1);
    }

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
    fn comments_and_hashes_inside_strings_are_kept() {
        let (m, g) = parsed("[dependencies]\na = { path = \"x # y\" } # note\nb = 'it # s'\n");
        assert_eq!(m.deps.len(), 2);
        assert_eq!(m.deps[0].source, DepSource::Path("x # y".into()));
        assert!(g.is_empty());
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
    fn multi_line_strings_are_read_whole_so_their_text_is_never_a_table_or_key() {
        let text = "[package]\nname = \"p\"\ndescription = \"\"\"\n[dependencies]\nx = \"1\"\n\"\"\"\n[dependencies]\ny = \"1\"\nz = '''a\n[workspace]\n'''\n";
        let (m, g) = parsed(text);
        let names: Vec<_> = m.deps.iter().map(|d| d.name.as_str()).collect();
        assert_eq!((names, m.workspace, g.len()), (vec!["y", "z"], false, 0));
    }

    #[test]
    fn escaped_basic_quoted_keys_are_unreadable_not_altered() {
        let (m, g) =
            parsed("[dependencies]\n'lit\\x' = \"1\"\n\"a\\u0062\" = \"1\"\nlater = \"1\"\n");
        let names: Vec<_> = m.deps.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, ["lit\\x"], "literal keys keep their backslash");
        assert_eq!(g.iter().map(|g| g.line).collect::<Vec<_>>(), [Some(3)]);
        let (m, g) = parsed("[target.\"cfg\\u0028unix)\".dependencies]\nz = \"1\"\n");
        assert!(m.deps.is_empty() && g.len() == 1);
    }

    #[test]
    fn parsing_stops_at_the_first_unreadable_construct_so_nothing_after_it_is_interpreted() {
        let text = "[package]\nname = \"p\"\n\"a\\u0062\" = \"\"\"\n[dependencies]\nx = \"1\"\n\"\"\"\n[dependencies]\ny = \"1\"\n";
        let (m, g) = parsed(text);
        assert!(m.deps.is_empty(), "nothing after the refused key is read");
        assert_eq!(m.package.as_deref(), Some("p"), "what came before is kept");
        assert_eq!(g.iter().map(|g| g.line).collect::<Vec<_>>(), [Some(3)]);
    }

    #[test]
    fn a_hash_or_quote_inside_a_multi_line_string_cannot_end_it_early() {
        let text = "first = \"\"\"a \"#\"\"\"\nsecond = \"\"\"\n[dependencies]\nphantom = \"1\"\n\"\"\"\n[dependencies]\nreal = \"1\"\n";
        let (m, g) = parsed(text);
        let names: Vec<_> = m.deps.iter().map(|d| d.name.as_str()).collect();
        assert_eq!((names, g.len()), (vec!["real"], 0));
    }

    #[test]
    fn multi_line_strings_inside_arrays_are_tracked_to_their_end() {
        let text = "[package]\nnotes = [\"\"\"\n\"]\n[dependencies]\nphantom = \"1\"\n\"\"\", '''\n]\n[workspace]\n''']\n[dependencies]\nreal = \"1\"\n";
        let (m, g) = parsed(text);
        let names: Vec<_> = m.deps.iter().map(|d| d.name.as_str()).collect();
        assert_eq!((names, m.workspace, g.len()), (vec!["real"], false, 0));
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
            ["after", "k", "ok"],
            "deps are sorted; all three keys survive the strings"
        );
    }

    #[test]
    fn an_unterminated_multi_line_string_swallows_the_rest_and_never_parses_it() {
        let (m, g) = parsed("[package]\nname = \"p\"\nd = \"\"\"\n[dependencies]\nx = \"1\"\n");
        assert!(m.deps.is_empty());
        assert_eq!(g.len(), 1);
    }
}
