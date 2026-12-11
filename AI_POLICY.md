# AI code policy

Glacex accepts human-written code. Code written by a generative AI does not qualify, even if you gave it a clever prompt, changed the variable names, and asked it to sound confident.

This is a project rule, not a debate about whether a particular model is impressive.

## The rule

**Do not submit AI-generated code to Glacex.**

That includes code generated or substantially authored by:

- Chatbots and coding agents.
- AI-powered code completion when you accept generated code as the implementation.
- Automated agents that inspect the repository and produce patches.
- Tools that generate tests, examples, scripts, or build configuration.

Changing names, rearranging functions, or running a formatter over generated code does not turn it into human-written code. A fresh coat of paint is still the same car.

## What is allowed

Normal development tools are fine:

- Compilers and compiler diagnostics.
- Formatters such as `rustfmt`.
- Linters such as Clippy.
- Language servers, static analysis, and debuggers.
- Search, documentation, and ordinary editor features that do not generate the submitted implementation.

The distinction is straightforward: tools that help you inspect and validate your work are fine. Tools that write the work for you are not.

## What contributors are responsible for

Write the implementation yourself. You must understand the design, the trade-offs, and the code you submit. If you cannot explain why a line exists, it probably should not be in the patch.

If a pull request contains AI-generated code, it will be closed. Do not try to disguise generated work or make the reviewer play detective.

## Why this policy exists

Glacex wants contributions that their authors understand and can maintain. A patch is not useful merely because it compiles on the first try. It has to fit the project, survive review, and make sense six months later when nobody remembers the prompt.

Questions about whether a tool crosses this line? Ask before submitting the patch.
