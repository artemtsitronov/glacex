# contributing

Thanks for taking an interest in Glacex.

You don't need to ask before fixing a typo or reporting a bug. For bigger changes, it's a good idea to open an issue or discussion first so we can talk about the approach before you spend time writing code.

## getting started

1. Check the existing issues and pull requests. The same thing might already be in progress.
2. Fork the repository and make a branch from `main`.
3. Use Rust 1.88 or newer (edition 2024).

## building and testing

Before opening a PR, run:

```sh
cargo fmt --all -- --check
cargo check --workspace
cargo clippy --all-targets --all-features -- -D warnings
cargo test --workspace --all-features
```

If something fails, try to fix it before sending the PR. If you can't run a command on your system, mention that in the PR and include the output. Please don't say tests passed if you didn't run them.

## making changes

Try to keep each PR about one thing. It makes the review easier and makes it easier to work out what went wrong if something breaks.

A few other things:

- Follow the style already used in the project.
- Add tests for bug fixes and behaviour changes.
- Add rustdoc comments for new public APIs.
- Update examples or docs if the change affects them.
- Don't add a dependency without a good reason.
- Mention breaking changes in the PR.

## opening a pull request

Explain what you changed, why you changed it, and how you tested it. If there are limitations or things you couldn't test, mention those too.

Commit messages like `fix:`, `feat:`, `refactor:`, `docs:`, and `chore:` are fine.

## reporting bugs

Open an [issue](https://github.com/artemtsitronov/glacex/issues). Include your Glacex version or commit, operating system, GPU and driver, Rust version, and steps to reproduce the problem.

Logs are useful. A small example that reproduces the bug is even better. Try to include what you expected to happen and what happened instead.

## a few project policies

- [AI code policy](AI_POLICY.md)
- [Code of Conduct](CODE_OF_CONDUCT.md)
- [Security](SECURITY.md)
- [Accessibility](ACCESSIBILITY.md)

Please read the relevant one before contributing.

## license

By contributing, you agree that your contributions are provided under the project's MIT License.
