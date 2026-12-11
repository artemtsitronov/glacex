# accessibility

Glacex has some accessibility support through [AccessKit](https://accesskit.dev/). It's not finished yet, and support isn't the same on every platform. This page is what we know about it right now.

## current support

- Applications can turn accessibility on with `App::accessibility_enabled(true)`.
- Built-in widgets expose roles and labels where those have been implemented.
- AccessKit connects to the platform APIs: AT-SPI on Linux, UI Automation on Windows, and NSAccessibility on macOS.

Accessibility is off by default. An application has to enable it. It also needs to be tested with the screen reader or other assistive technology it intends to support.

For example:

```rust
App::new(root_widget)
    .accessibility_enabled(true)
    .run();
```

## if you're making an application

A few things are worth checking while building your UI:

- Give controls useful labels and stable IDs.
- Make sure keyboard focus is visible.
- Keep the focus order sensible.
- Don't rely on colour, icons, animation, or position alone to explain something.
- Make input fields and validation errors understandable.
- Respect reduced-motion preferences if your app has animations.
- Make sure changes to values and state are exposed to assistive technology.

Having a label doesn't automatically make a widget accessible. Check the accessibility tree and try using the app.

## testing

Glacex has been tested with Orca and Accerciser on Linux. Testing on Linux doesn't tell us whether everything works on Windows or macOS, and it doesn't mean every widget is covered.

When testing, check that controls have the right role and name, that keyboard navigation works, and that focus and state changes are announced properly. Test on the platforms you actually support.

This documentation does not claim WCAG conformance.

## reporting a problem

Please [open an issue](https://github.com/artemtsitronov/glacex/issues) with:

- Your operating system and version.
- The assistive technology you're using, including its version.
- Your Glacex version or commit.
- Steps to reproduce the problem and what you expected to happen.

Don't include private or sensitive information in the issue. For security problems, use the private reporting process in [SECURITY.md](SECURITY.md).
