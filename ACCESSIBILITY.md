# accessibility (yes, it matters)

A window showing up on screen doesn't mean everyone can use it. Shocking, we know.

Glacex exposes accessibility information through [AccessKit](https://accesskit.dev/). The integration is still a work in progress. This page describes what currently exists; it is not a claim of WCAG conformance or complete support on every platform. Let's not invent achievements. There are enough of those on the internet already.

## what works right now?

- Applications can enable accessibility with `App::accessibility_enabled(true)`.
- Built-in widgets expose roles and labels where implemented.
- AccessKit connects to platform accessibility APIs: AT-SPI on Linux, UI Automation on Windows, and NSAccessibility on macOS.

Accessibility is disabled by default. Applications need to enable it and test the actual accessibility tree with the assistive technology they plan to support. A successful build does not count. Neither does staring at the UI and deciding it looks accessible.

## if you're building an app

Enable the integration when creating your app:

```rust
App::new(root_widget)
    .accessibility_enabled(true)
    .run();
```

Then, the less glamorous part:

- Give interactive controls meaningful labels and stable IDs.
- Make keyboard focus visible. People should not have to play hide and seek with it.
- Keep the focus order logical.
- Don't use colour, icons, animation, or position as the only way to communicate something.
- Make inputs understandable and validation errors useful.
- Respect reduced-motion preferences where your app provides animation controls.
- Expose state and value changes to assistive technology.

And no, adding a label to a widget does not magically make it accessible. Test what assistive technology actually receives.

## testing (the part people skip)

Glacex has been tested with Orca and Accerciser on Linux. That's useful coverage. It does NOT prove that every widget works, or that Windows and macOS have equivalent support.

When testing your app, check that:

- Controls appear in the accessibility tree with the right role and accessible name.
- Every interactive control can be reached and operated with the keyboard.
- Focus is visible and moves in a predictable order.
- State and value changes are announced.
- Text and focus indicators remain perceivable across themes and display settings.

Test on the platforms you ship. One successful Orca session is not a universal accessibility certification. Would be convenient, though.

## found a problem?

Open an [issue](https://github.com/artemtsitronov/glacex/issues) and include:

- Your operating system and version.
- Assistive technology and version, if applicable.
- Glacex version or commit.
- A small reproduction, what you expected, and what actually happened.

Leave personal or sensitive information out of public reports. If the issue is also a security vulnerability, follow [SECURITY.md](SECURITY.md) and report it privately.
