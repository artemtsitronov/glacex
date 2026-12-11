# accessibility

Glacex uses [AccessKit](https://accesskit.dev/) for accessibility. It's still a work in progress. Some widgets expose accessibility information, and some don't. Platform support needs more testing too.

## current support

- Enable it with `App::accessibility_enabled(true)`.
- Built-in widgets expose roles and labels where implemented.
- AccessKit connects to the native accessibility APIs:
  - Linux: AT-SPI
  - Windows: UI Automation
  - macOS: NSAccessibility

Accessibility is off by default. To turn it on:

```rust
App::new(root_widget)
    .accessibility_enabled(true)
    .run();
```

That only turns it on. It doesn't mean your UI is accessible. You'll still need to test it.

## building your UI

A few things to check:

- Give controls useful labels. `button-1` tells nobody much.
- Keep keyboard focus visible.
- Make keyboard navigation predictable.
- Don't use colour as the only way to show information.
- Make input fields and errors understandable.
- Respect reduced-motion preferences if you use animations.
- Expose value and state changes to assistive technology.

A label alone doesn't make a widget accessible. Check the accessibility tree and try the app with the tools people actually use.

## testing

Glacex has been tested with Orca and Accerciser on Linux. Windows and macOS need testing too. Not every widget has been checked.

If something doesn't work, [open an issue](https://github.com/artemtsitronov/glacex/issues). Include your OS, assistive technology and version, Glacex version or commit, and steps to reproduce the problem.

This project does not claim WCAG conformance. Please don't include private information in an issue. For security problems, see [SECURITY.md](SECURITY.md).
