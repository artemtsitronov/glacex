# Contributing to Glacex

Glacex is built in the open. Bug reports, useful tests, documentation fixes, and carefully considered code are welcome.

A small, correct patch beats a large patch nobody can explain.

## Before you start

1. Check existing issues and pull requests so work is not duplicated.
2. For a substantial change, open an issue or discussion first.
3. Fork the repository and create a branch from `main`.
4. Use Rust 1.88 or newer (2024 edition).

## Build and test

Run these before opening a pull request:

```sh
cargo fmt --all -- --check
cargo check --workspace
cargo clippy --all-targets --all-features -- -D warnings
cargo test --workspace --all-features
```

Fix warnings; do not silence them just to get a green check. If a command cannot run on your platform, say so and include the relevant output.

## Code changes

- Keep the patch focused. Unrelated cleanup makes review harder.
- Follow the existing Rust style and naming.
- Add tests for behaviour changes and bug fixes.
- Add rustdoc comments for new public APIs.
- Update examples and documentation when behaviour or APIs change.
- Avoid adding dependencies unless they solve a real problem.
- Explain breaking changes clearly.

## Pull requests

A useful pull request explains:

- What changed.
- Why the change is needed.
- How it was tested.
- Any platform-specific limitations or trade-offs.

Keep one logical change per pull request. Make the diff easy to review. If the reviewer has to reverse-engineer the intention, the description needs work.

Use a clear commit subject, such as `fix:`, `feat:`, `refactor:`, `docs:`, or `chore:`.

## Reporting bugs

Open an [issue](https://github.com/artemtsitronov/glacex/issues). Include the Glacex version or commit, operating system, GPU and driver, Rust version, steps to reproduce, and what you expected to happen.

A short reproducer is worth ten paragraphs of guesswork.

## AI-generated code

**Glacex accepts human-written code only. Do not submit code generated or authored by generative AI.**

This includes code produced by chatbots, coding agents, automated patch generators, or AI autocomplete when the generated suggestion is accepted as the implementation. Renaming variables or lightly editing generated code does not make it human-written.

Write the implementation yourself. You must be able to explain every line and take responsibility for its behaviour. If a contribution contains AI-generated code, it will be closed rather than merged.

This rule applies to source code, tests, examples, scripts, and build configuration. It does not prohibit ordinary non-generative tools such as formatters, linters, compilers, or language-server diagnostics.

## Community policies

- Read the [Code of Conduct](CODE_OF_CONDUCT.md).
- Report security vulnerabilities privately using [SECURITY.md](SECURITY.md).
- Read [ACCESSIBILITY.md](ACCESSIBILITY.md) for the current accessibility support and testing guidance.

## License

By contributing, you agree that your contributions are provided under the project's MIT License.
