# ai code policy

This one's pretty straightforward: **Glacex accepts human-written code only.**

Don't submit code generated or substantially written by AI. Not as a PR, not hidden in a giant refactor, not with the variable names changed and a little hat on it.

This is a project rule. It isn't an invitation to spend 40 comments arguing about whether your favourite model is different.

## what counts?

Don't submit code generated or substantially authored by:

- Chatbots.
- Coding agents.
- AI code completion when you accept the generated suggestion as the implementation.
- Automated agents that inspect the repository and produce patches.
- Tools that generate tests, examples, scripts, or build configuration.

Changing variable names doesn't make generated code yours. Neither does moving a few functions around, running rustfmt, or asking another model to rewrite it. The code didn't magically become human-written. Sorry.

This applies to source code, tests, examples, scripts, and build configuration.

## what is fine?

Normal development tools are fine. We're not asking you to write Rust in a cave with a sharpened stick.

- Compilers and compiler diagnostics.
- Formatters such as `rustfmt`.
- Linters such as Clippy.
- Language servers, static analysis, and debuggers.
- Search, documentation, and editor features that don't generate the implementation you submit.

The difference is simple: tools that help you inspect, understand, and check your own work are fine. Tools that write the work for you aren't.

## what we expect

Write the implementation yourself. Understand the design, the trade-offs, and the code you're submitting. You should be able to explain why it exists and what it does without asking the chatbot that wrote it. Yes, really.

If a PR contains AI-generated code, it will be closed rather than merged. Don't try to disguise generated work or make the maintainer play detective. Nobody has time for that.

## why?

We want contributions their authors understand and can maintain. Code isn't good just because it compiles. It has to fit the project, survive review, and still make sense six months later when nobody remembers the prompt.

If you're unsure whether a tool crosses the line, ask before submitting. Much easier than having the PR closed and then being surprised about it.
