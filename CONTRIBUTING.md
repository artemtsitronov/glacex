# contributing to glacex

hey, thanks for considering a contribution.

Glacex is built in the open. Bug reports, useful tests, docs fixes, and carefully considered code are welcome. You don't need to arrive with a 900-line pull request and a dramatic backstory.

A small patch that fixes one thing is usually better than a giant patch that changes twelve things and somehow breaks the thirteenth.

## before you start

1. Check existing issues and pull requests. Maybe somebody is already working on it. Wild concept, collaboration.
2. For a substantial change, open an issue or discussion first. Saves everyone a bit of time.
3. Fork the repository and create a branch from `main`.
4. Use Rust 1.88 or newer (2024 edition).

## build it. test it. all that fun stuff.

Run these before opening a pull request:

```sh
cargo fmt --all -- --check
cargo check --workspace
cargo clippy --all-targets --all-features -- -D warnings
cargo test --workspace --all-features
```

Fix warnings. Don't silence them just to get a green check. If a command doesn't run on your platform, say so and include the output. Pretending a test passed is not a testing strategy, it's creative writing.

## about the code

A few things that make reviews less painful:

- Keep the patch focused. Unrelated cleanup can go in another PR. We promise the files will still be there tomorrow.
- Follow the existing Rust style and naming.
- Add tests for behaviour changes and bug fixes.
- Add rustdoc comments for new public APIs.
- Update examples and docs when behaviour or APIs change.
- Avoid adding dependencies unless they solve an actual problem.
- Explain breaking changes. Don't make people discover them as a fun surprise.

## pull requests

A useful PR tells us:

- What changed.
- Why it needed changing.
- How you tested it.
- Any platform-specific limitations or trade-offs.

Keep one logical change per PR. Make the diff readable. If the reviewer needs a detective board and red string to figure out what happened, the description probably needs another pass.

Use a clear commit subject, like `fix:`, `feat:`, `refactor:`, `docs:`, or `chore:`.

## found a bug?

Open an [issue](https://github.com/artemtsitronov/glacex/issues).

Include the Glacex version or commit, operating system, GPU and driver, Rust version, steps to reproduce, and what you expected to happen.

Logs help. A small reproducer helps even more. "it broke" is a mood, not a bug report. Give us something to work with.

## the project rules (yes, there are rules)

- [AI code policy](AI_POLICY.md) - code must be written by humans. No AI-generated implementation.
- [Code of Conduct](CODE_OF_CONDUCT.md) - don't be a jerk.
- [Security policy](SECURITY.md) - report vulnerabilities privately.
- [Accessibility](ACCESSIBILITY.md) - current support and testing notes.

Have a read before contributing. They're short. You can do it.

## license

By contributing, you agree that your contributions are provided under the project's MIT License.
