//! The agents the app knows (custom agents are v2). Commands and signals checked
//! against the official docs / source on 2026-12-02 (agy: 2026-12-07).

use crate::AgentState;

/// A program an installer needs.
#[derive(Debug, PartialEq, Eq)]
pub struct Requirement {
    /// Program that must be found.
    pub program: &'static str,
    /// A program whose `--version` must be at least this major version.
    pub min_major: Option<(&'static str, u32)>,
    /// What to tell the user if it's missing.
    pub label: &'static str,
    /// Where to get it.
    pub url: &'static str,
}

/// How to install and update an agent: the official commands.
#[derive(Debug, PartialEq, Eq)]
pub struct AgentSetup {
    /// Installs the agent.
    pub install: &'static str,
    /// Updates it.
    pub update: &'static str,
    /// Needed by `install`.
    pub requires: Requirement,
}

/// What a window title says about the agent.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct TitleRules {
    /// The title has one of these → needs the user. Checked first.
    pub needs: &'static [&'static str],
    /// The title starts with one of these → working. Braille spinners always count.
    pub working: &'static [char],
    /// The title starts with one of these → ready.
    pub ready: &'static [char],
    /// Any other title means ready (the agent only adds a spinner while working).
    pub other_is_ready: bool,
}

/// What a desktop notification (OSC 9 / 777) says about the agent.
#[derive(Debug, PartialEq, Eq)]
pub struct MessageRules {
    /// The text has one of these → the state in `matched`.
    pub contains: &'static [&'static str],
    /// State for a match.
    pub matched: AgentState,
    /// State for any other text.
    pub other: AgentState,
}

/// One known agent.
#[derive(Debug, PartialEq, Eq)]
pub struct AgentDef {
    /// Id and display name, also the command you type.
    pub id: &'static str,
    /// Names of its process.
    pub programs: &'static [&'static str],
    /// Its `app` in OSC 7501 reports.
    pub apps: &'static [&'static str],
    /// Window title rules.
    pub title: TitleRules,
    /// Desktop notification rules.
    pub messages: MessageRules,
    /// Continues the last conversation (Phase 11, restored tabs).
    pub continue_command: Option<&'static str>,
    /// Official install commands; `None` = detection only.
    pub setup: Option<AgentSetup>,
}

const CURL: Requirement = Requirement {
    program: "curl",
    min_major: None,
    label: "curl",
    url: "https://curl.se/download.html",
};

const NO_TITLE: TitleRules = TitleRules {
    needs: &[],
    working: &[],
    ready: &[],
    other_is_ready: false,
};

/// A notification without further knowledge is a call for attention.
const ATTENTION: MessageRules = MessageRules {
    contains: &[],
    matched: AgentState::Needs,
    other: AgentState::Needs,
};

/// Every known agent. The ones with `setup` are listed on the welcome screen.
pub static AGENTS: &[AgentDef] = &[
    AgentDef {
        id: "claude",
        programs: &["claude"],
        apps: &["claude-code", "claude"],
        title: TitleRules {
            needs: &[],
            working: &[],
            ready: &['✳'],
            other_is_ready: false,
        },
        messages: MessageRules {
            contains: &["waiting for your input"],
            matched: AgentState::Done,
            other: AgentState::Needs,
        },
        continue_command: Some("claude --continue"),
        setup: Some(AgentSetup {
            install: "curl -fsSL https://claude.ai/install.sh | bash",
            update: "claude update",
            requires: CURL,
        }),
    },
    AgentDef {
        id: "codex",
        programs: &["codex"],
        apps: &["codex"],
        title: TitleRules {
            needs: &["Action Required"],
            working: &[],
            ready: &[],
            other_is_ready: true,
        },
        messages: MessageRules {
            contains: &[
                "Approval requested",
                "Codex wants to edit",
                "Plan mode prompt",
                "Question:",
            ],
            matched: AgentState::Needs,
            other: AgentState::Done,
        },
        continue_command: Some("codex resume --last"),
        setup: Some(AgentSetup {
            install: "curl -fsSL https://chatgpt.com/codex/install.sh | sh",
            update: "codex update",
            requires: CURL,
        }),
    },
    // Antigravity CLI, Google's successor of Gemini CLI for personal accounts
    // (decision #246). Its window title and notifications are off by default
    // (antigravity.google/docs/cli/title, settings `notifications`): the process
    // name is what shows it; a notification, when turned on, asks for attention.
    AgentDef {
        id: "agy",
        programs: &["agy"],
        apps: &["agy", "antigravity", "antigravity-cli"],
        title: NO_TITLE,
        messages: ATTENTION,
        continue_command: Some("agy -c"),
        setup: Some(AgentSetup {
            install: "curl -fsSL https://antigravity.google/cli/install.sh | bash",
            update: "agy update",
            requires: CURL,
        }),
    },
    AgentDef {
        id: "gemini",
        programs: &["gemini"],
        apps: &["gemini", "gemini-cli"],
        title: TitleRules {
            needs: &["✋"],
            working: &['✦'],
            ready: &['◇'],
            other_is_ready: false,
        },
        messages: MessageRules {
            contains: &["complete"],
            matched: AgentState::Done,
            other: AgentState::Needs,
        },
        continue_command: Some("gemini --resume latest"),
        setup: Some(AgentSetup {
            install: "npm install -g @google/gemini-cli",
            update: "npm install -g @google/gemini-cli@latest",
            requires: Requirement {
                program: "npm",
                min_major: Some(("node", 20)),
                label: "Node.js 20 or newer",
                url: "https://nodejs.org/en/download",
            },
        }),
    },
    AgentDef {
        id: "opencode",
        programs: &["opencode"],
        apps: &["opencode"],
        title: NO_TITLE,
        messages: ATTENTION,
        continue_command: None,
        setup: None,
    },
    AgentDef {
        id: "aider",
        programs: &["aider"],
        apps: &["aider"],
        title: NO_TITLE,
        messages: MessageRules {
            contains: &[],
            matched: AgentState::Done,
            other: AgentState::Done,
        },
        continue_command: None,
        setup: None,
    },
];

/// `app` in the reports of our own install script (see [`crate::setup`]).
pub const SETUP_APP: &str = "codedesk-setup";

/// The install script as an "agent": its tab shows working / done / error too.
pub static SETUP_AGENT: AgentDef = AgentDef {
    id: "install",
    programs: &[],
    apps: &[SETUP_APP],
    title: NO_TITLE,
    messages: ATTENTION,
    continue_command: None,
    setup: None,
};

/// The agent with this process name (`pty://foreground`).
#[must_use]
pub fn by_program(name: &str) -> Option<&'static AgentDef> {
    AGENTS.iter().find(|agent| agent.programs.contains(&name))
}

/// The agent with this OSC 7501 `app`.
#[must_use]
pub fn by_app(app: &str) -> Option<&'static AgentDef> {
    AGENTS.iter().find(|agent| agent.apps.contains(&app))
}

/// What continues the last conversation of agent `id` in the current folder
/// (the "Continue conversation" button of a restored tab). `None` = unknown agent
/// or none.
#[must_use]
pub fn continue_command(id: &str) -> Option<&'static str> {
    AGENTS.iter().find(|agent| agent.id == id)?.continue_command
}

/// Agents the app can install, with their commands.
pub fn installable() -> impl Iterator<Item = (&'static AgentDef, &'static AgentSetup)> {
    AGENTS
        .iter()
        .filter_map(|agent| agent.setup.as_ref().map(|setup| (agent, setup)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn continue_commands_follow_the_official_docs() {
        // Checked online 2026-12-06 (decision #215).
        assert_eq!(continue_command("claude"), Some("claude --continue"));
        assert_eq!(continue_command("codex"), Some("codex resume --last"));
        assert_eq!(continue_command("gemini"), Some("gemini --resume latest"));
        // Checked online 2026-12-07 (decision #246).
        assert_eq!(continue_command("agy"), Some("agy -c"));
        for id in ["bash", "", "Claude", SETUP_APP] {
            assert_eq!(continue_command(id), None, "{id:?}");
        }
    }

    #[test]
    fn finds_agents_by_process_and_app() {
        assert_eq!(by_program("claude").unwrap().id, "claude");
        assert_eq!(by_app("claude-code").unwrap().id, "claude");
        assert_eq!(by_app("codex").unwrap().id, "codex");
        assert_eq!(by_program("agy").unwrap().id, "agy");
        for name in ["bash", "claude2", "Claude", "", "node"] {
            assert!(by_program(name).is_none(), "{name:?}");
        }
        assert!(by_app("brew").is_none());
        assert!(by_app(SETUP_APP).is_none());
    }

    #[test]
    fn names_are_unique_and_commands_are_safe() {
        for agent in AGENTS {
            for program in agent.programs {
                assert_eq!(by_program(program), Some(agent));
            }
        }
        assert_eq!(
            installable().map(|(agent, _)| agent.id).collect::<Vec<_>>(),
            ["claude", "codex", "agy", "gemini"]
        );
        for (_, setup) in installable() {
            for command in [setup.install, setup.update] {
                assert!(!command.contains("sudo"), "{command}");
                // They are put in single quotes in the install script.
                assert!(!command.contains('\''), "{command}");
            }
        }
    }
}
