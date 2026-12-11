# contributing

Found a bug or want to improve something? Contributions are welcome.

You can report a bug or fix a typo without asking first. For bigger changes, open an issue or discussion before starting work. It helps avoid spending time on a change that doesn't fit the project.

## getting started

1. Check open issues and pull requests first.
2. Fork the repo and create a branch from `main`.
3. Use Rust 1.88 or newer (edition 2024).

## build and test

Before opening a PR, run:

```sh
cargo fmt --all -- --check
cargo check --workspace
cargo clippy --all-targets --all-features -- -D warnings
cargo test --workspace --all-features
```

If a command fails, try to fix it. If you can't run one, say so in the PR and include the output. Don't say the tests passed if you didn't run them.

## making changes

Keep PRs focused. One change at a time is easier to review and debug.

- Follow the style already used in the project.
- Add tests for bug fixes and behaviour changes.
- Add rustdoc comments for new public APIs.
- Update examples and docs when needed.
- Don't add dependencies without a good reason.
- Mention breaking changes in the PR.

## opening a PR

Say what changed, why, and how you tested it. Mention anything you couldn't test.

Conventional commit prefixes like `fix:`, `feat:`, `refactor:`, `docs:`, and `chore:` are fine.

## reporting bugs

[Open an issue](https://github.com/artemtsitronov/glacex/issues). Include your Glacex version or commit, OS, GPU and driver, Rust version, and steps to reproduce the problem.

Logs help. A small reproduction helps even more. Say what you expected and what happened instead.

## project policies

- [AI policy](AI_POLICY.md)
- [Code of Conduct](CODE_OF_CONDUCT.md)
- [Security](SECURITY.md)
- [Accessibility](ACCESSIBILITY.md)

Please read the relevant one before contributing.

## license

By contributing, you agree that your contributions are provided under the project's MIT License.
