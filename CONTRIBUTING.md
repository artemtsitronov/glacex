# contributing

so you want to contribute to glacex. nice.

bug fixes, small improvements, typo fixes, whatever. contributions are welcome.

if you're planning something bigger, open an issue or discussion first. i'd rather talk about an idea for five minutes than have you spend a weekend building something that doesn't fit.

## getting started

1. check the open issues and pull requests.
2. fork the repo and create a branch from `main`.
3. make sure you have Rust 1.88 or newer. the project uses edition 2024.

## building and testing

before opening a PR, run these:

```sh
cargo fmt --all -- --check
cargo check --workspace
cargo clippy --all-targets --all-features -- -D warnings
cargo test --workspace --all-features
```

if something fails, try to fix it. if you can't run a command, just mention that in your PR and include the output.

please don't say everything passes if you haven't actually run it.

## making changes

a few things i'd appreciate:

- keep PRs focused. huge unrelated changes are a pain to review.
- add tests when fixing bugs or changing behaviour.
- add rustdoc comments for new public APIs.
- update examples and docs when they become outdated.
- don't add a dependency just because it saves three lines.
- mention breaking changes clearly.

follow the existing code style. no need to reformat half the project while fixing one bug.

## opening a PR

explain what you changed and why. mention how you tested it, and anything you couldn't test.

small PRs are usually easier to review. that's not a hard rule, though.

conventional commit prefixes like `fix:`, `feat:`, `refactor:`, `docs:` and `chore:` are welcome.

## found a bug?

[open an issue](https://github.com/artemtsitronov/glacex/issues).

include your Glacex version or commit, OS, GPU and driver, Rust version, and steps to reproduce it.

also mention what you expected to happen and what actually happened. logs or a small reproduction are always helpful.

## a few project policies

- [AI policy](AI_POLICY.md)
- [Code of Conduct](CODE_OF_CONDUCT.md)
- [Security](SECURITY.md)
- [Accessibility](ACCESSIBILITY.md)

give them a read before contributing.

## license

contributions are made under the project's MIT License.
