# Contributing

Thanks for helping with CodeDesk!

## Bugs and ideas

Open an [issue](https://github.com/reezanahamed/codedesk/issues) with the **Bug report** or
**Idea** form. For a bug, the version, your Linux distribution and the end of the log help most
(the newest file in `~/.local/share/dev.codedesk.desktop/logs/`; remove anything private).
Security problems: see [SECURITY.md](SECURITY.md), not an issue.

## Pull requests

Small fixes are welcome as pull requests. For anything bigger, open an issue first, so we can
agree on the way before you spend time on it. The maintainer brings accepted changes into the
next release.

Before you send one:

```bash
pnpm lint && pnpm test
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
pnpm e2e        # end-to-end tests in the real app
```

- Keep a change to one thing, with tests for it.
- Rust: `cargo fmt`; TypeScript and Svelte: `pnpm format`.
- No values without a name: put sizes, times and limits in a named constant.
- Plain, short English in the app's texts.
- Commit messages: [Conventional Commits](https://www.conventionalcommits.org/), for example
  `fix: keep the tab order after a reconnect`.

By sending a pull request you agree that your change is published under the
[MIT License](LICENSE).

## Code of conduct

Please follow the [Code of Conduct](CODE_OF_CONDUCT.md).
