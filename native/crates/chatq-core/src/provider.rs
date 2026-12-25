//! The providers as data: the names, environment variables, mode words and
//! gauge letters the code used to repeat site by site. The PowerShell twin is
//! [$script:ChatProviders](src/providers.ps1); both are held to
//! native/vectors/providers.json (tests/provider_vectors.rs).

/// The CLI a run starts: its job's `provider`, which
/// [Invoke-ChatqRun](src/queue.ps1) branches on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cli {
    /// `claude`, and any provider that is none of the others
    Claude,
    /// `codex`
    Codex,
    /// `antigravity`, whose CLI is `agy`
    Antigravity,
    /// `copilotcli`, whose CLI is `copilot`; VS Code's Copilot Chat is
    /// `copilot` and has no CLI here
    CopilotCli,
}

impl Cli {
    /// The CLI of a job's `provider`, case-blind as PowerShell's `-eq` is.
    pub fn of(provider: &str) -> Cli {
        if provider.eq_ignore_ascii_case("codex") {
            Cli::Codex
        } else if provider.eq_ignore_ascii_case("antigravity") {
            Cli::Antigravity
        } else if provider.eq_ignore_ascii_case("copilotcli") {
            Cli::CopilotCli
        } else {
            Cli::Claude
        }
    }

    /// The provider's key, the `provider` of a job.
    pub fn name(self) -> &'static str {
        self.provider().key
    }

    /// The key as [Cli::name] writes it, exactly; None for any other word.
    pub fn named(key: &str) -> Option<Cli> {
        PROVIDERS.iter().find(|p| p.key == key)?.cli
    }

    /// The argument this CLI takes for a job's mode word (exact), None for a
    /// word it has no mode of.
    pub fn mode(self, word: &str) -> Option<&'static str> {
        let m = self.provider().modes;
        m.iter().find(|(w, _)| *w == word).map(|(_, a)| *a)
    }

    /// [Cli::mode] where case does not count (the launch's PowerShell switch).
    pub fn mode_blind(self, word: &str) -> Option<&'static str> {
        let m = self.provider().modes;
        m.iter()
            .find(|(w, _)| w.eq_ignore_ascii_case(word))
            .map(|(_, a)| *a)
    }

    /// The variable that names this CLI outright.
    pub fn exe_env(self) -> &'static str {
        self.provider().exe_env.expect("a CLI has one")
    }

    /// The variable that moves this CLI's home (not agy's).
    pub fn home_env(self) -> &'static str {
        self.provider().home_env.expect("a CLI with a home has one")
    }

    /// The `deferWhy` word of a job waiting on this CLI's chat held open elsewhere.
    pub fn held_why(self) -> &'static str {
        self.provider().held.as_ref().map_or("", |h| h.why)
    }

    /// This CLI's row of [PROVIDERS].
    pub fn provider(self) -> &'static Provider {
        PROVIDERS
            .iter()
            .find(|p| p.cli == Some(self))
            .expect("a row for every CLI")
    }
}

/// Why a job waits on a provider's chat held open elsewhere: its `deferWhy`
/// word and the words that say it.
#[derive(Debug)]
pub struct HeldWhy {
    pub why: &'static str,
    /// what a job waiting so says (Format-ChatqDeferWhy)
    pub said: &'static str,
    /// what gave up after 24 h says
    pub gave_up: &'static str,
}

/// One provider's data. Only what a call site reads.
pub struct Provider {
    /// the job's `provider`, lower case
    pub key: &'static str,
    /// the gauge's letters, none where the first two of the name stand
    pub letter: Option<&'static str>,
    /// the CLI chatq runs for it, none for a provider it only reads
    pub cli: Option<Cli>,
    /// the CLI's name on PATH
    pub exe: Option<&'static str>,
    /// the variable that names the CLI outright
    pub exe_env: Option<&'static str>,
    /// the variable that moves the CLI's home
    pub home_env: Option<&'static str>,
    /// a mode word of a job and the argument the CLI takes for it, in order
    pub modes: &'static [(&'static str, &'static str)],
    pub held: Option<HeldWhy>,
}

/// `default`, `plan` and `acceptEdits` of an Antigravity job, and agy's
/// `--mode` word for each, none for default.
const AGY_MODES: &[(&str, &str)] = &[
    ("default", ""),
    ("plan", "plan"),
    ("acceptEdits", "accept-edits"),
];

/// `$script:ChatqCodexSandboxes`: the only words a Codex job's mode can be.
const CODEX_MODES: &[(&str, &str)] = &[
    ("read-only", "read-only"),
    ("workspace-write", "workspace-write"),
    ("danger-full-access", "danger-full-access"),
];

/// A Copilot CLI job's three words and the flag for each, none for default.
const COPILOT_MODES: &[(&str, &str)] = &[
    ("default", ""),
    ("plan", "--plan"),
    ("bypassPermissions", "--allow-all-tools"),
];

/// Every provider, in [$script:ChatProviders](src/providers.ps1)' order.
pub const PROVIDERS: [Provider; 6] = [
    Provider {
        key: "claude",
        letter: Some("Cl"),
        cli: Some(Cli::Claude),
        exe: Some("claude"),
        exe_env: Some("CHATQ_CLAUDE"),
        home_env: Some("CLAUDE_CONFIG_DIR"),
        modes: &[],
        held: None,
    },
    Provider {
        key: "copilot",
        letter: Some("Cp"),
        cli: None,
        exe: None,
        exe_env: None,
        home_env: None,
        modes: &[],
        held: None,
    },
    Provider {
        key: "codex",
        letter: Some("Cx"),
        cli: Some(Cli::Codex),
        exe: Some("codex"),
        exe_env: Some("CHATQ_CODEX"),
        home_env: Some("CODEX_HOME"),
        modes: CODEX_MODES,
        held: Some(HeldWhy {
            why: "codex-held",
            said: "held by VS Code's Codex extension - reload its window",
            gave_up: "VS Code's Codex extension held it for 24 h",
        }),
    },
    Provider {
        key: "gemini",
        letter: None,
        cli: None,
        exe: None,
        exe_env: None,
        home_env: None,
        modes: &[],
        held: None,
    },
    Provider {
        key: "antigravity",
        letter: Some("Ag"),
        cli: Some(Cli::Antigravity),
        exe: Some("agy"),
        exe_env: Some("CHATQ_ANTIGRAVITY"),
        home_env: None,
        modes: AGY_MODES,
        held: Some(HeldWhy {
            why: "antigravity-held",
            said: "open in another Antigravity session - close it there",
            gave_up: "an open Antigravity session held it for 24 h",
        }),
    },
    Provider {
        key: "copilotcli",
        letter: Some("Co"),
        cli: Some(Cli::CopilotCli),
        exe: Some("copilot"),
        exe_env: Some("CHATQ_COPILOTCLI"),
        home_env: Some("COPILOT_HOME"),
        modes: COPILOT_MODES,
        held: Some(HeldWhy {
            why: "copilotcli-held",
            said: "the chat is open in Copilot CLI",
            gave_up: "an open Copilot CLI held it for 24 h",
        }),
    },
];

/// The gauge letters of a provider named as the job holds it, any case.
pub fn letter_of(key: &str) -> Option<&'static str> {
    PROVIDERS
        .iter()
        .find(|p| p.key.eq_ignore_ascii_case(key))?
        .letter
}

/// A provider's row, by its key as the job holds it.
pub fn provider(key: &str) -> Option<&'static Provider> {
    PROVIDERS.iter().find(|p| p.key == key)
}

/// The row whose `deferWhy` word is `why`, case-blind.
pub fn held_by(why: &str) -> Option<&'static HeldWhy> {
    PROVIDERS
        .iter()
        .filter_map(|p| p.held.as_ref())
        .find(|h| h.why.eq_ignore_ascii_case(why))
}
