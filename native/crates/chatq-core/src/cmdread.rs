//! A shell command read as words, and what its statements name: the reader
//! the collector's pickup log (`actions_feed`) and the risk labels
//! ([crate::risk]) both ask. It reads text alone and runs nothing.

use std::fs;
use std::ops::Range;
use std::path::Path;

// ---- shell commands -----------------------------------------------------

#[derive(Clone, Debug, Default)]
pub struct Word {
    pub text: String,
    /// holds a variable or a substitution: not to be guessed at
    pub dynamic: bool,
    /// the first heredoc's body inside a substitution in it
    pub doc: Option<String>,
    /// how much of `text` stood before the first of those
    pub lead: Option<usize>,
    /// no word of the command's but what stood between two: `(`, `)`, `{`,
    /// `}`, `;` or `||`, a statement alone
    pub mark: bool,
    /// PowerShell's, begun with a quote and not called by `&`: a string where
    /// a command would stand
    pub quoted: bool,
}

impl Word {
    fn vary(&mut self) {
        self.dynamic = true;
        self.lead.get_or_insert(self.text.len());
    }
}

/// A command split into its statements' words: quotes, heredocs, here-strings,
/// comments, redirections and substitutions taken for what they are, so that a
/// command named inside one of them is no statement.
struct Lexer {
    c: Vec<char>,
    i: usize,
    /// PowerShell: `\` is an ordinary character, a backtick escapes
    ps: bool,
    /// what a substitution or a bracketed argument runs is kept too, each a
    /// bracketed run of statements ahead of the one that holds it
    deep: bool,
}

/// What one level of the lexer came to: a command, or a substitution in one.
#[derive(Default)]
struct Level {
    statements: Vec<Vec<Word>>,
    word: Option<Word>,
    words: Vec<Word>,
    /// the next word is a redirection's file
    skip: bool,
    /// heredocs named on this line: the closing word, `<<-`, and whether a
    /// shell is fed it, so that the body is run
    docs: Vec<(String, bool, bool)>,
    /// how many of them were named before the statement being read
    from: usize,
    /// those of the statement whose output this one reads
    piped: Range<usize>,
    /// a `&` stands before the statement being read
    called: bool,
    doc: Option<String>,
}

impl Level {
    fn word(&mut self) -> &mut Word {
        self.word.get_or_insert_default()
    }

    fn end_word(&mut self) {
        if let Some(w) = self.word.take()
            && !std::mem::take(&mut self.skip)
        {
            self.words.push(w);
        }
    }

    /// A subshell's brackets, whose `cd`s end with it, and what else says
    /// whether a statement is sure to have run.
    fn mark(&mut self, c: &str) {
        self.end_statement();
        self.statements.push(vec![Word {
            text: c.to_string(),
            mark: true,
            ..Word::default()
        }]);
    }

    fn end_statement(&mut self) {
        self.end_word();
        self.skip = false;
        self.called = false;
        if !self.words.is_empty() {
            self.feed();
            self.from = self.docs.len();
            self.piped = 0..0;
            self.statements.push(std::mem::take(&mut self.words));
        }
    }

    /// Where the statement is a shell reading its commands from its input,
    /// marks its heredocs and those of the command piped into it.
    fn feed(&mut self) {
        if self.docs.is_empty() || !reads_stdin(&self.words) {
            return;
        }
        for named in [self.from..self.docs.len(), self.piped.clone()] {
            for doc in self.docs.get_mut(named).unwrap_or_default() {
                doc.2 = true;
            }
        }
    }
}

/// A shell with no script of its own, whatever only runs it taken off.
fn reads_stdin(words: &[Word]) -> bool {
    program(unwrapped(words)).is_some_and(|(name, args)| {
        matches!(name.as_str(), "bash" | "sh" | "zsh")
            && args.iter().all(|w| w.text.starts_with('-'))
    })
}

/// The words of `@('a','b')`'s statements as the one list they write, None
/// where any is worked out as it runs.
fn literal_list(statements: &[Vec<Word>]) -> Option<String> {
    let words: Vec<&Word> = statements.iter().flatten().filter(|w| !w.mark).collect();
    let (_, before) = words.split_last()?;
    let listed = before.iter().all(|w| w.text.ends_with(',')) && words.iter().all(|w| !w.dynamic);
    listed.then(|| words.iter().map(|w| w.text.as_str()).collect())
}

impl Lexer {
    fn peek(&self, n: usize) -> Option<char> {
        self.c.get(self.i + n).copied()
    }

    /// The line from here, without its end; the place moved past it.
    fn line(&mut self) -> String {
        let from = self.i;
        while self.i < self.c.len() && self.c[self.i] != '\n' {
            self.i += 1;
        }
        let s: String = self
            .c
            .get(from..self.i)
            .unwrap_or_default()
            .iter()
            .collect();
        self.i += 1;
        s.trim_end_matches('\r').to_string()
    }

    fn take_docs(&mut self, l: &mut Level, depth: u8) {
        for (end, tabs, run) in std::mem::take(&mut l.docs) {
            let mut body = Vec::new();
            while self.i < self.c.len() {
                let mut s = self.line();
                if tabs {
                    s = s.trim_start_matches('\t').to_string();
                }
                if s == end {
                    break;
                }
                body.push(s);
            }
            if run && self.deep && depth < 16 {
                self.run(l, &body.join("\n"), depth);
            }
            l.doc.get_or_insert_with(|| body.join("\n"));
        }
        l.from = 0;
        l.piped = 0..0;
    }

    /// Marks a word that the quote here begins, or begins after `$x=` or
    /// `[void]`, as PowerShell's string.
    fn string(&self, l: &mut Level) {
        if !self.ps || !self.deep || l.called {
            return;
        }
        let begins = l.word.as_ref().is_none_or(|w| {
            w.text.eq_ignore_ascii_case("[void]")
                || w.text.starts_with('$') && w.text.ends_with('=')
        });
        if begins {
            l.word().quoted = true;
        }
    }

    /// What an inner level ran, kept where `deep` asks for it.
    fn keep(&mut self, l: &mut Level, inner: Vec<Vec<Word>>) {
        if !self.deep || inner.is_empty() {
            return;
        }
        let mark = |c: &str| {
            vec![Word {
                text: c.to_string(),
                mark: true,
                ..Word::default()
            }]
        };
        l.statements.push(mark("("));
        l.statements.extend(inner);
        l.statements.push(mark(")"));
    }

    /// A Bash script inside this command, kept as what a substitution runs is.
    fn run(&mut self, l: &mut Level, script: &str, depth: u8) {
        let mut inner = Lexer {
            c: script.chars().collect(),
            i: 0,
            ps: false,
            deep: true,
        };
        let got = inner.level(false, depth + 1);
        self.keep(l, got.statements);
    }

    /// A Bash backtick's command, from after the first to past the last.
    fn backticks(&mut self, l: &mut Level, depth: u8) {
        l.word().vary();
        let from = self.i;
        while self.peek(0).is_some_and(|c| c != '`') {
            self.i += 1;
        }
        let to = self.i.min(self.c.len());
        self.i += 1;
        if self.deep && depth < 16 {
            let script: String = self.c.get(from..to).unwrap_or_default().iter().collect();
            self.run(l, &script, depth);
        }
    }

    /// `$` and what it takes with it, onto the current word.
    fn dollar(&mut self, l: &mut Level, depth: u8) {
        match self.peek(0) {
            Some('(') if depth < 16 => {
                self.i += 1;
                let inner = self.level(true, depth + 1);
                self.keep(l, inner.statements);
                let w = l.word();
                w.vary();
                w.doc = w.doc.take().or(inner.doc);
            }
            Some('{') => {
                let w = l.word();
                w.vary();
                w.text.push('$');
                while let Some(c) = self.peek(0) {
                    self.i += 1;
                    l.word().text.push(c);
                    if c == '}' {
                        break;
                    }
                }
            }
            Some(c) if c.is_alphanumeric() || matches!(c, '_' | '?' | '@' | '*') => {
                let w = l.word();
                w.vary();
                w.text.push('$');
            }
            _ => l.word().text.push('$'),
        }
    }

    fn double_quoted(&mut self, l: &mut Level, depth: u8) {
        l.word();
        while let Some(c) = self.peek(0) {
            self.i += 1;
            let next = self.peek(0);
            match c {
                '"' if self.ps && next == Some('"') => {
                    l.word().text.push('"');
                    self.i += 1;
                }
                '"' => break,
                '`' if self.ps => {
                    if let Some(n) = next {
                        l.word().text.push(n);
                        self.i += 1;
                    }
                }
                '`' => self.backticks(l, depth),
                '\\' if !self.ps && matches!(next, Some('"' | '\\' | '$' | '`' | '\n')) => {
                    if let Some(n) = next.filter(|&n| n != '\n') {
                        l.word().text.push(n);
                    }
                    self.i += 1;
                }
                '$' => self.dollar(l, depth),
                c => l.word().text.push(c),
            }
        }
    }

    /// Bash's `$'..'`, from the quote on.
    fn ansi_quoted(&mut self, l: &mut Level) {
        self.i += 1;
        l.word();
        while let Some(c) = self.peek(0) {
            self.i += 1;
            match c {
                '\'' => break,
                '\\' => {
                    let Some(n) = self.peek(0) else { break };
                    self.i += 1;
                    let w = l.word();
                    match n {
                        'n' => w.text.push('\n'),
                        't' => w.text.push('\t'),
                        '\\' | '\'' => w.text.push(n),
                        _ => w.text.extend(['\\', n]),
                    }
                }
                c => l.word().text.push(c),
            }
        }
    }

    /// PowerShell's `@'` .. `'@`, from after the `@`.
    fn here_string(&mut self, l: &mut Level, quote: char) {
        self.i += 1;
        self.line();
        let mut body = Vec::new();
        while self.i < self.c.len() {
            if self.peek(0) == Some(quote) && self.peek(1) == Some('@') {
                self.i += 2;
                break;
            }
            body.push(self.line());
        }
        let text = body.join("\n");
        let w = l.word();
        if quote == '"' && text.contains('$') {
            w.vary();
        }
        w.text.push_str(&text);
    }

    fn redirect(&mut self, l: &mut Level, c: char) {
        // `2>`, and PowerShell's `*>`: the redirection's, no word
        if l.word.as_ref().is_some_and(|w| {
            w.text.chars().all(|c| c.is_ascii_digit()) || self.ps && c == '>' && w.text == "*"
        }) {
            l.word = None;
        }
        l.end_word();
        if c == '<' && !self.ps && self.peek(0) == Some('<') && self.peek(1) != Some('<') {
            self.i += 1;
            let tabs = self.peek(0) == Some('-');
            self.i += usize::from(tabs);
            while matches!(self.peek(0), Some(' ' | '\t')) {
                self.i += 1;
            }
            let mut end = String::new();
            while let Some(c) = self.peek(0) {
                if c.is_whitespace() || matches!(c, ';' | '&' | '|' | ')' | '<' | '>') {
                    break;
                }
                self.i += 1;
                if !matches!(c, '\'' | '"' | '\\') {
                    end.push(c);
                }
            }
            if !end.is_empty() {
                // [Level::feed] says at the statement's end who reads it
                l.docs.push((end, tabs, false));
            }
            return;
        }
        while matches!(self.peek(0), Some('>' | '<' | '&' | '|')) {
            self.i += 1;
        }
        l.skip = true;
    }

    fn level(&mut self, inner: bool, depth: u8) -> Level {
        let mut l = Level::default();
        // the subshells' `(` not yet closed
        let mut open = 0u32;
        while let Some(c) = self.peek(0) {
            self.i += 1;
            let next = self.peek(0);
            let alone = next.is_none_or(|n| n.is_whitespace() || n == ';');
            match c {
                '\n' => {
                    l.end_word();
                    l.feed();
                    self.take_docs(&mut l, depth);
                    l.mark(";");
                }
                ' ' | '\t' | '\r' => l.end_word(),
                '\\' if !self.ps => {
                    if next == Some('\r') {
                        self.i += 1;
                    }
                    if let Some(n) = self.peek(0) {
                        self.i += 1;
                        if n != '\n' {
                            l.word().text.push(n);
                        }
                    }
                }
                '`' if self.ps => {
                    if let Some(n) = next {
                        self.i += 1;
                        if !matches!(n, '\n' | '\r') {
                            l.word().text.push(n);
                        }
                    }
                }
                '`' => self.backticks(&mut l, depth),
                '\'' => {
                    self.string(&mut l);
                    l.word();
                    while let Some(c) = self.peek(0) {
                        self.i += 1;
                        if c == '\'' {
                            if !(self.ps && self.peek(0) == Some('\'')) {
                                break;
                            }
                            self.i += 1;
                        }
                        l.word().text.push(c);
                    }
                }
                '"' => {
                    self.string(&mut l);
                    self.double_quoted(&mut l, depth);
                }
                '@' if self.ps
                    && matches!(next, Some('\'' | '"'))
                    && matches!(self.peek(1), Some('\n' | '\r')) =>
                {
                    self.string(&mut l);
                    self.here_string(&mut l, next.unwrap_or('\''));
                }
                '$' if !self.ps && next == Some('\'') => self.ansi_quoted(&mut l),
                '$' => self.dollar(&mut l, depth),
                '#' if l.word.is_none() => {
                    while self.peek(0).is_some_and(|c| c != '\n') {
                        self.i += 1;
                    }
                }
                '|' if next == Some('|') => {
                    self.i += 1;
                    l.mark("||");
                }
                ';' => l.mark(";"),
                '|' => {
                    let feeds = l.from..l.docs.len();
                    l.end_statement();
                    l.piped = feeds;
                }
                '&' if next == Some('>') => self.redirect(&mut l, '>'),
                '&' => {
                    l.end_statement();
                    // `&&` calls nothing
                    if next == Some('&') {
                        self.i += 1;
                    } else {
                        l.called = true;
                    }
                }
                '>' | '<' => self.redirect(&mut l, c),
                '(' if l.words.is_empty() && l.word.is_none() => {
                    open += 1;
                    l.mark("(");
                }
                // an argument in brackets is worked out as the command runs
                '(' if depth < 16 => {
                    // `@('a','b')` is a list written out
                    let list = self.ps
                        && self.deep
                        && l.word.as_ref().is_some_and(|w| w.text == "@")
                        && self
                            .c
                            .get(self.i..)
                            .unwrap_or_default()
                            .iter()
                            .find(|c| !c.is_whitespace())
                            .is_some_and(|&c| matches!(c, '\'' | '"'));
                    let from = self.i;
                    let got = self.level(true, depth + 1);
                    // longer than its source, a list inside is in it twice
                    let written = list
                        .then(|| literal_list(&got.statements))
                        .flatten()
                        .filter(|t| t.chars().count() <= self.i - from);
                    self.keep(&mut l, got.statements);
                    let w = l.word();
                    match written {
                        Some(text) => {
                            w.text = text;
                            w.quoted = true;
                        }
                        None => {
                            w.vary();
                            w.doc = w.doc.take().or(got.doc);
                        }
                    }
                }
                ')' if open > 0 => {
                    open -= 1;
                    l.mark(")");
                }
                ')' if inner => break,
                ')' => l.end_statement(),
                // PowerShell's opens a block inside a word too (`%{`, `try{`);
                // `${` is taken with its `$`. The pickup log reads as before.
                '{' if self.ps && self.deep => l.mark("{"),
                '{' if l.word.is_none() && (self.ps || alone) => l.mark("{"),
                '}' if self.ps || (l.word.is_none() && alone) => l.mark("}"),
                c => l.word().text.push(c),
            }
        }
        l.end_statement();
        l
    }
}

pub fn statements(command: &str, ps: bool) -> Vec<Vec<Word>> {
    read(command, ps, false)
}

/// [statements] with what each substitution, backtick and bracketed argument
/// runs, ahead of the statement that holds it and in brackets of its own.
pub fn all_statements(command: &str, ps: bool) -> Vec<Vec<Word>> {
    read(command, ps, true)
}

fn read(command: &str, ps: bool, deep: bool) -> Vec<Vec<Word>> {
    let mut lx = Lexer {
        c: command.chars().collect(),
        i: 0,
        ps,
        deep,
    };
    lx.level(false, 0).statements
}

/// A statement's program, lower case with no folder or `.exe`, and the words
/// after it; what only leads up to it (`sudo`, `then`, `X=1`) passed over.
pub fn program(words: &[Word]) -> Option<(String, &[Word])> {
    let mut rest = words;
    loop {
        let (first, more) = rest.split_first()?;
        let t = first.text.as_str();
        // `command -v rm` asks where `rm` is and runs nothing
        if t == "command"
            && more
                .first()
                .is_some_and(|w| matches!(w.text.as_str(), "-v" | "-V"))
        {
            return None;
        }
        let lead = matches!(
            t,
            "sudo"
                | "then"
                | "do"
                | "else"
                | "elif"
                | "if"
                | "while"
                | "!"
                | "time"
                | "command"
                | "nohup"
                | "env"
        ) || t.split_once('=').is_some_and(|(n, _)| {
            !n.is_empty() && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        }) || (rest.len() < words.len() && t.starts_with('-'));
        if !lead {
            let name = t.rsplit(['/', '\\']).next().unwrap_or(t).to_lowercase();
            let name = [".exe", ".cmd"]
                .iter()
                .find_map(|x| name.strip_suffix(x))
                .unwrap_or(&name)
                .to_string();
            return Some((name, more));
        }
        rest = more;
    }
}

/// The words with what only runs the rest taken off their front: `sudo`,
/// `env`, `nice`, `timeout`, `xargs` and their own options.
pub fn unwrapped(mut words: &[Word]) -> &[Word] {
    loop {
        let Some((head, rest)) = words.split_first() else {
            return words;
        };
        let t = head.text.as_str();
        let name = t.rsplit(['/', '\\']).next().unwrap_or(t).to_lowercase();
        let name = name.strip_suffix(".exe").unwrap_or(&name);
        let assigned = t.split_once('=').is_some_and(|(n, _)| {
            !n.is_empty() && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        });
        // each wrapper's options that take the next word as their value, and
        // the plain words it takes before the command
        let (valued, mut plain): (&[&str], u8) = match name {
            "then" | "do" | "else" | "elif" | "if" | "while" | "!" | "nohup" | "setsid"
            | "builtin" => (&[], 0),
            "time" => (&["-o", "-f"], 0),
            "exec" => (&["-a"], 0),
            "stdbuf" => (&["-i", "-o", "-e", "--input", "--output", "--error"], 0),
            // `-e` and `--` are flags of its own, passed over as such
            "wsl" => (
                &[
                    "-d",
                    "--distribution",
                    "-u",
                    "--user",
                    "--cd",
                    "--shell-type",
                ],
                0,
            ),
            "command" => {
                if rest
                    .first()
                    .is_some_and(|w| w.text == "-v" || w.text == "-V")
                {
                    return &[];
                }
                (&[], 0)
            }
            "sudo" | "doas" => (
                &[
                    "-u", "-g", "-U", "-C", "-D", "-h", "-p", "-r", "-t", "-T", "--user", "--group",
                ],
                0,
            ),
            "env" => (&["-u", "-C", "--unset", "--chdir"], 0),
            "nice" => (&["-n", "--adjustment"], 0),
            "timeout" => (&["-s", "-k", "--signal", "--kill-after"], 1),
            "xargs" => (&["-I", "-n", "-P", "-L", "-d", "-E", "-s", "-a"], 0),
            _ if assigned => (&[], 0),
            _ => return words,
        };
        let mut rest = rest;
        while let Some((w, more)) = rest.split_first() {
            let t = w.text.as_str();
            if t.len() > 1 && t.starts_with('-') {
                rest = if valued.contains(&t) {
                    more.get(1..).unwrap_or_default()
                } else {
                    more
                };
            } else if plain > 0 {
                plain -= 1;
                rest = more;
            } else {
                break;
            }
        }
        words = rest;
    }
}

/// git's subcommand and what follows it, its own options passed over.
pub fn git_sub(args: &[Word]) -> Option<(&str, &[Word])> {
    let mut i = 0;
    while let Some(w) = args.get(i) {
        match w.text.as_str() {
            "-C" | "-c" | "--git-dir" | "--work-tree" | "--namespace" => i += 2,
            t if t.starts_with('-') => i += 1,
            t => return Some((t, args.get(i + 1..).unwrap_or_default())),
        }
    }
    None
}

pub fn force_push(args: &[Word]) -> bool {
    args.iter().any(|w| {
        let t = w.text.as_str();
        t == "--force"
            || t == "--force-with-lease"
            || t.starts_with("--force-with-lease=")
            || (t.len() > 1 && t.starts_with('+'))
            || t.strip_prefix('-')
                .is_some_and(|c| !c.starts_with('-') && c.contains('f'))
    })
}

pub fn dry_run(args: &[Word]) -> bool {
    args.iter()
        .any(|w| matches!(w.text.as_str(), "--dry-run" | "--help"))
}

/// `-n` too, a dry run to `push` and `rm` (to `commit` it is no-verify).
pub fn rehearsal(args: &[Word]) -> bool {
    dry_run(args)
        || args.iter().take_while(|w| w.text != "--").any(|w| {
            w.text.strip_prefix('-').is_some_and(|c| {
                // `-o`'s value is none of its flags
                !c.starts_with('-') && c.chars().take_while(|&c| c != 'o').any(|c| c == 'n')
            })
        })
}

/// PowerShell's parameters of a removal whose value is no target
const PS_VALUED: [&str; 7] = [
    "-erroraction",
    "-ea",
    "-warningaction",
    "-errorvariable",
    "-include",
    "-exclude",
    "-filter",
];

/// The targets of a removal: the plain ones, and whether any was not plain.
/// A temporary folder's are left out.
#[derive(Default)]
pub struct Removed {
    pub plain: Vec<String>,
    pub unknown: bool,
    /// `plain`'s as full paths, a `/c/..`, `/mnt/c/..` or `~` form as written
    pub paths: Vec<String>,
}

/// Whether a variable's word starts with the temporary folder's, the whole
/// name: `$templates` is none of them.
fn temp_var(t: &str) -> bool {
    let low = t.to_lowercase().replace(['{', '}'], "");
    ["$temp", "$tmp", "$tmpdir", "$env:temp", "$env:tmp"]
        .iter()
        .any(|p| {
            low.strip_prefix(p).is_some_and(|rest| {
                rest.is_empty() || rest.starts_with(['/', '\\']) || rest.starts_with(":-")
            })
        })
}

/// Whether a word with a variable in it is in the temporary folder all the
/// same: its literal start is, or that start is relative and the folder in
/// force is.
fn in_temp(w: &Word, dir: &Dir, cwd: &str, places: &Places) -> bool {
    let start = w.text.get(..w.lead.unwrap_or(0)).unwrap_or_default();
    if start.is_empty() {
        return false;
    }
    // whole folders alone: `Temp$x` may be beside it
    let folder = start
        .rfind(['/', '\\'])
        .and_then(|i| start.get(..=i))
        .unwrap_or_default();
    let from = if relative(start) {
        let Some(d) = dir else { return false };
        d
    } else if folder.is_empty() {
        return false;
    } else {
        dir.as_deref().unwrap_or(cwd)
    };
    under(folder, "/tmp").is_some() || places.temp(&full(from, &places.home, folder))
}

/// A PowerShell provider's drive (`Env:`, `Function:`): no file. A disk's
/// has one letter.
fn provider(p: &str) -> bool {
    p.split_once(':')
        .is_some_and(|(d, _)| d.len() > 1 && d.chars().all(|c| c.is_ascii_alphabetic()))
}

/// Whether `p` means something only from a folder.
fn relative(p: &str) -> bool {
    !p.starts_with(['/', '\\', '~']) && p.as_bytes().get(1) != Some(&b':')
}

/// Where a statement runs: the folder relative paths are taken from, None
/// when a `cd` went somewhere that cannot be told.
pub type Dir = Option<String>;

/// Where a `cd`, `pushd` or `Set-Location` with these words goes from `from`.
pub fn moved(args: &[Word], ps: bool, from: &Dir, places: &Places) -> Dir {
    let to = args.iter().find(|w| {
        let t = w.text.as_str();
        !(t.len() > 1 && t.starts_with('-')) && !(t.len() == 2 && t.eq_ignore_ascii_case("/d"))
    });
    let Some(w) = to else {
        // bare: home
        return Some(places.home.clone());
    };
    let t = w.text.as_str();
    if w.dynamic {
        return places.temp.first().filter(|_| temp_var(t)).cloned();
    }
    if t == "-" || t.is_empty() || (ps && provider(t)) || (from.is_none() && relative(t)) {
        return None;
    }
    Some(full(from.as_deref().unwrap_or_default(), &places.home, t))
}

/// Whether the statement named a target at all. A target is taken from
/// `dir` and named from the chat's `cwd`.
pub fn removed(
    program: &str,
    args: &[Word],
    ps: bool,
    dir: &Dir,
    cwd: &str,
    places: &Places,
    out: &mut Removed,
) -> bool {
    let mut named = false;
    let slashed = matches!(program, "del" | "erase" | "rd" | "rmdir");
    let mut flags = true;
    let mut skip = false;
    for w in args {
        let t = w.text.as_str();
        if std::mem::take(&mut skip) {
            continue;
        }
        if flags && t == "--" {
            flags = false;
            continue;
        }
        if flags && t.len() > 1 && t.starts_with('-') {
            skip = ps && PS_VALUED.contains(&t.to_lowercase().as_str());
            continue;
        }
        if slashed && t.len() == 2 && t.starts_with('/') {
            continue;
        }
        named = true;
        if w.dynamic || t.is_empty() {
            out.unknown |= !temp_var(t) && !in_temp(w, dir, cwd, places);
            continue;
        }
        let parts: Vec<&str> = if ps {
            t.split(',').filter(|s| !s.is_empty()).collect()
        } else {
            vec![t]
        };
        for p in parts {
            if ps && provider(p) {
                continue;
            }
            if dir.is_none() && relative(p) {
                out.unknown = true;
                continue;
            }
            let path = full(dir.as_deref().unwrap_or(cwd), &places.home, p);
            if places.temp(&path) || under(p, "/tmp").is_some() {
                continue;
            }
            let shown = match under(&path, &full("", "", cwd)) {
                Some(r) if !r.is_empty() => r,
                _ => match under(&path, &places.home) {
                    Some(r) if !r.is_empty() => format!("~/{r}"),
                    _ => path.clone(),
                },
            };
            out.plain.push(shown);
            out.paths.push(path);
        }
    }
    named
}

/// An option's value that is not a package, by the installer
fn valued(tool: &str, flag: &str) -> bool {
    let list: &[&str] = match tool {
        "npm" => &[
            "--cache",
            "--loglevel",
            "--userconfig",
            "--tag",
            "--omit",
            "--include",
            "--prefix",
            "-w",
            "--workspace",
            "--registry",
            "-C",
            "--filter",
            "--dir",
            "--cwd",
        ],
        "pip" => &[
            "-r",
            "--requirement",
            "-c",
            "--constraint",
            "-e",
            "--editable",
            "-t",
            "--target",
            "--cache-dir",
            "--log",
            "--proxy",
            "--timeout",
            "--retries",
            "--trusted-host",
            "--platform",
            "--python-version",
            "--only-binary",
            "--no-binary",
            "--implementation",
            "--abi",
            "--progress-bar",
            "--upgrade-strategy",
            "--report",
            "--src",
            "--config-settings",
            "--cert",
            "-i",
            "--index-url",
            "--extra-index-url",
            "-f",
            "--find-links",
            "--prefix",
            "--root",
            "--python",
            "-p",
        ],
        "cargo" => &[
            "--path",
            "--git",
            "--version",
            "--vers",
            "--features",
            "-F",
            "--root",
            "--manifest-path",
            "--target",
            "--target-dir",
            "-p",
            "--package",
            "--config",
            "--rename",
            "--branch",
            "--tag",
            "--rev",
            "--profile",
            "-j",
            "--jobs",
            "--registry",
        ],
        "uv" => &[
            "--directory",
            "--project",
            "--python",
            "-p",
            "--config-file",
            "--cache-dir",
            "--color",
        ],
        _ => &[
            "-s",
            "--source",
            "-v",
            "--version",
            "--scope",
            "-l",
            "--location",
            "--override",
            "-a",
            "--architecture",
            "-t",
            "--target-release",
            "-o",
        ],
    };
    list.contains(&flag)
}

/// Where the words after one of `verbs` begin, `tool`'s options and their
/// values passed over; None where another word comes first.
pub fn verb_at(tool: &str, args: &[Word], verbs: &[&str]) -> Option<usize> {
    let mut i = 0;
    while let Some(w) = args.get(i) {
        let t = w.text.as_str();
        // `cargo +nightly install`: the toolchain is no verb
        if i == 0 && tool == "cargo" && t.starts_with('+') {
            i += 1;
            continue;
        }
        if verbs.contains(&t) {
            return Some(i + 1);
        }
        if !t.starts_with('-') {
            return None;
        }
        i += 1 + usize::from(valued(tool, t));
    }
    None
}

/// Where a statement's installing verb stands: the words from there on are
/// what it installs, by the installer named. None for one that installs
/// nothing, a dry run too.
pub fn install_verb(program: &str, args: &[Word]) -> Option<(usize, String)> {
    if dry_run(args) {
        return None;
    }
    let text: Vec<&str> = args.iter().map(|w| w.text.as_str()).collect();
    let after = |tool: &str, verbs: &[&str]| -> Option<(usize, String)> {
        verb_at(tool, args, verbs).map(|i| (i, tool.to_string()))
    };
    match program {
        "npm" | "pnpm" => after("npm", &["i", "install", "add"]),
        "yarn" => match text.first() {
            Some(&"global") if text.get(1) == Some(&"add") => Some((2, "npm".into())),
            _ => after("npm", &["add", "install"]),
        },
        "pip" | "pip3" => after("pip", &["install"]),
        "uv" if text.first() == Some(&"pip") && text.get(1) == Some(&"install") => {
            Some((2, "pip".into()))
        }
        "uv" => None,
        "python" | "python3" | "py" => text
            .windows(3)
            .position(|w| w == ["-m", "pip", "install"])
            .map(|i| (i + 3, "pip".into())),
        "cargo" => after("cargo", &["install", "add"]),
        "winget" | "choco" | "scoop" | "apt" | "apt-get" | "brew" => after("os", &["install"]),
        _ => None,
    }
}

/// The packages a statement installs by name; none for a bare install of
/// what a project already lists, or of the project itself.
pub fn installed(program: &str, args: &[Word]) -> Vec<String> {
    let Some((from, tool)) = install_verb(program, args) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut skip = false;
    for w in args.get(from..).unwrap_or_default() {
        let t = w.text.as_str();
        if std::mem::take(&mut skip) {
            continue;
        }
        let t = t.strip_prefix("--id=").unwrap_or(t);
        if t.starts_with('-') {
            skip = valued(&tool, t);
            continue;
        }
        let local = t.starts_with('.') || (tool == "pip" && t.ends_with(".whl"));
        if !w.dynamic && !t.is_empty() && !local {
            out.push(t.to_string());
        }
    }
    out
}

/// `p` as a full path with `/`, `.` and `..` worked out: `~`, Git Bash's
/// `/c/..` and a path relative to `cwd` taken for what they mean.
pub fn full(cwd: &str, home: &str, p: &str) -> String {
    let p = p.replace('\\', "/");
    let drive = |s: &str| s.len() >= 2 && s.as_bytes()[1] == b':';
    let joined = if p == "~" || p.starts_with("~/") {
        format!("{home}{}", p.get(1..).unwrap_or_default())
    } else if let [b'/', d, rest @ ..] = p.as_bytes()
        && d.is_ascii_alphabetic()
        && matches!(rest.first(), None | Some(b'/'))
        && drive(&cwd.replace('\\', "/"))
    {
        format!("{}:{}", *d as char, p.get(2..).unwrap_or_default())
    } else if p.starts_with('/') || drive(&p) || cwd.is_empty() {
        p
    } else {
        format!("{}/{p}", cwd.replace('\\', "/"))
    };
    let lead: String = joined.chars().take_while(|&c| c == '/').collect();
    let mut parts: Vec<&str> = Vec::new();
    for s in joined.split('/') {
        match s {
            "" | "." => {}
            ".." if parts.len() > 1 => {
                parts.pop();
            }
            s => parts.push(s),
        }
    }
    format!("{lead}{}", parts.join("/"))
}

/// The rest of `path` under `dir`, case-blind; "" for `dir` itself.
pub fn under(path: &str, dir: &str) -> Option<String> {
    let dir = dir.trim_end_matches('/');
    if dir.is_empty() {
        return None;
    }
    let mut rest = path.split('/');
    for d in dir.split('/') {
        if rest.next()?.to_lowercase() != d.to_lowercase() {
            return None;
        }
    }
    Some(rest.collect::<Vec<_>>().join("/"))
}

/// The repository a worktree's top is one of: the main one's folder where its
/// `.git` is a file that points into `.git/worktrees`, else the top itself.
pub fn repository(top: &Path, text: &str) -> String {
    let link = fs::read_to_string(top.join(".git")).unwrap_or_default();
    link.trim()
        .strip_prefix("gitdir: ")
        .and_then(|dir| {
            let dir = full(text, "", dir);
            dir.rsplit_once("/.git/worktrees/")
                .map(|(main, _)| main.to_string())
        })
        .unwrap_or_else(|| text.to_string())
}

/// The places a path is judged by, each a full path with `/`.
pub struct Places {
    pub home: String,
    pub temp: Vec<String>,
    /// where the programs keep their own: Claude's transcripts, memory,
    /// scratch and plans, Antigravity's and Copilot's plans
    pub own: Vec<String>,
}

impl Places {
    pub fn temp(&self, path: &str) -> bool {
        self.temp.iter().any(|t| under(path, t).is_some())
    }

    /// Whether a write there is nobody's news.
    pub fn private(&self, path: &str) -> bool {
        self.temp(path) || self.own.iter().any(|d| under(path, d).is_some())
    }
}
