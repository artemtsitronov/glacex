# Accessibility

A window appearing on screen is not proof that everyone can use it. Rendering is the beginning of the job, not the end.

Glacex exposes accessibility information through [AccessKit](https://accesskit.dev/). The integration is still a work in progress. This page describes the current support; it does not claim WCAG conformance or complete support on every platform.

## What is supported

- Applications can enable accessibility with `App::accessibility_enabled(true)`.
- Built-in widgets expose roles and labels where implemented.
- AccessKit connects to platform accessibility APIs: AT-SPI on Linux, UI Automation on Windows, and NSAccessibility on macOS.

Accessibility is disabled by default. Applications must enable it and test the actual accessibility tree with the assistive technology they intend to support. A green build badge cannot do that for you.

## For application authors

Enable the integration when creating the app:

```rust
App::new(root_widget)
    .accessibility_enabled(true)
    .run();
```

Then check the details that are easy to forget:

- Give interactive controls meaningful labels and stable IDs.
- Make keyboard focus visible and keep the focus order logical.
- Do not use colour, icons, animation, or position as the only way to communicate information.
- Make inputs understandable and validation errors useful.
- Respect reduced-motion preferences where your application provides animation controls.
- Expose state and value changes to assistive technology.

A label is not a magic accessibility certificate. Test what assistive technology actually receives.

## Testing

Glacex has been tested with Orca and Accerciser on Linux. That is useful coverage, not proof that every widget works or that Windows and macOS have equivalent support.

When testing an application, check:

- Controls appear in the accessibility tree with the right role and accessible name.
- Every interactive control can be reached and operated with the keyboard.
- Focus is visible and moves in a predictable order.
- State and value changes are announced.
- Text and focus indicators remain perceivable across themes and display settings.

Test on the platforms you ship. One successful Orca session does not certify every screen reader on the planet.

## Report an accessibility problem

Open an [issue](https://github.com/artemtsitronov/glacex/issues) with:

- Operating system and version.
- Assistive technology and version, if applicable.
- Glacex version or commit.
- A small reproduction, expected behaviour, and actual behaviour.

Leave personal or sensitive information out of public reports. If the issue is also a security vulnerability, follow [SECURITY.md](SECURITY.md) and report it privately.
