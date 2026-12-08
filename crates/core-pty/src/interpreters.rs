//! The script an interpreter runs (`node /x/bin/codex.js` → `codex`): its own options
//! are skipped, also the ones that take a value (`node -r ./hook.js codex`).

/// What is known about one interpreter's command line.
struct Interpreter {
    /// Its program names; `python` also matches versioned names (`python3.12`).
    names: &'static [&'static str],
    /// Options followed by a separate value (`-r hook.js`). `--opt=value` is one word.
    takes_value: &'static [&'static str],
    /// Options and words after which there is no script (`-c code`, `deno eval`).
    no_script: &'static [&'static str],
    /// The option naming a module to run instead of a script (`python -m aider`).
    module: Option<&'static str>,
    /// Words before the script (`deno run app.ts`).
    subcommands: &'static [&'static str],
}

const INTERPRETERS: &[Interpreter] = &[
    Interpreter {
        names: &["node", "nodejs"],
        takes_value: &[
            "-r",
            "--require",
            "--import",
            "--loader",
            "--experimental-loader",
            "-C",
            "--conditions",
            "--input-type",
            "--title",
            "--env-file",
            "--inspect-port",
        ],
        no_script: &["-e", "--eval", "-p", "--print"],
        module: None,
        subcommands: &[],
    },
    Interpreter {
        names: &["bun"],
        takes_value: &["-r", "--preload", "--cwd", "--env-file", "--config", "-c"],
        no_script: &["-e", "--eval", "-p", "--print", "repl"],
        module: None,
        subcommands: &["run"],
    },
    Interpreter {
        names: &["deno"],
        takes_value: &[
            "-c",
            "--config",
            "--import-map",
            "--location",
            "--seed",
            "-L",
            "--log-level",
        ],
        no_script: &["eval", "repl"],
        module: None,
        subcommands: &["run"],
    },
    Interpreter {
        names: &["python"],
        takes_value: &["-W", "-X", "--check-hash-based-pycs"],
        no_script: &["-c"],
        module: Some("-m"),
        subcommands: &[],
    },
    Interpreter {
        names: &["ruby"],
        takes_value: &["-I", "-r", "-C", "-E", "--encoding"],
        no_script: &["-e"],
        module: None,
        subcommands: &[],
    },
    Interpreter {
        names: &["perl"],
        takes_value: &["-I", "-M", "-m"],
        no_script: &["-e", "-E"],
        module: None,
        subcommands: &[],
    },
];

/// Python has many versioned names (`python3`, `python3.12`).
const PYTHON_PREFIX: &str = "python";

fn find(program: &str) -> Option<&'static Interpreter> {
    INTERPRETERS.iter().find(|interpreter| {
        interpreter.names.iter().any(|name| {
            program == *name || (*name == PYTHON_PREFIX && program.starts_with(PYTHON_PREFIX))
        })
    })
}

/// `program` is an interpreter whose script is a better name.
pub(crate) fn is_interpreter(program: &str) -> bool {
    find(program).is_some()
}

/// The script or module `program` runs with these arguments (after its own name), as
/// written; `None` without one (a REPL, `-c code`) or for other programs.
pub(crate) fn script<S: AsRef<str>>(program: &str, args: &[S]) -> Option<String> {
    let interpreter = find(program)?;
    let mut args = args.iter().map(AsRef::as_ref);
    let mut first_word = true;
    while let Some(arg) = args.next() {
        if interpreter.no_script.contains(&arg) {
            return None;
        }
        if arg == "--" {
            return args.next().map(str::to_owned);
        }
        if Some(arg) == interpreter.module {
            return args.next().map(str::to_owned);
        }
        if interpreter.takes_value.contains(&arg) {
            args.next();
        } else if arg.starts_with('-') && arg.len() > 1 {
            // An option without a value, or `--opt=value` / `-Wignore` in one word.
        } else if first_word && interpreter.subcommands.contains(&arg) {
            first_word = false;
        } else {
            return Some(arg.to_owned());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(command: &str) -> Option<String> {
        let mut words = command.split(' ');
        let program = words.next().unwrap();
        script(program, &words.collect::<Vec<_>>())
    }

    #[test]
    fn options_with_a_value_are_not_the_script() {
        assert_eq!(run("node -r ./hook.js codex").as_deref(), Some("codex"));
        assert_eq!(
            run("node --require=./hook.js codex").as_deref(),
            Some("codex")
        );
        assert_eq!(run("python3 -W ignore app.py").as_deref(), Some("app.py"));
        assert_eq!(run("python3 -Wignore app.py").as_deref(), Some("app.py"));
        assert_eq!(run("ruby -I lib bin/rails").as_deref(), Some("bin/rails"));
    }

    #[test]
    fn subcommands_and_modules() {
        assert_eq!(run("deno run -A app.ts").as_deref(), Some("app.ts"));
        assert_eq!(run("bun run dev.ts").as_deref(), Some("dev.ts"));
        assert_eq!(run("python3.12 -m aider --yes").as_deref(), Some("aider"));
        assert_eq!(run("node -- run.js").as_deref(), Some("run.js"));
        // `run` is a script name for node.
        assert_eq!(run("node run").as_deref(), Some("run"));
    }

    #[test]
    fn code_and_repls_have_no_script() {
        assert_eq!(run("python3 -c print(1)"), None);
        assert_eq!(run("node -e 1"), None);
        assert_eq!(run("deno eval 1"), None);
        assert_eq!(run("node --no-warnings"), None);
        assert_eq!(run("vim a.txt"), None);
    }
}
