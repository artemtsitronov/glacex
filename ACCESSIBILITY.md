# accessibility

Glacex has accessibility support through [AccessKit](https://accesskit.dev/).

It's not complete. Some widgets expose accessibility information, some don't, and platform support still needs work. So no, we're not going to claim that everything is accessible just because AccessKit is in the dependency tree.

## what works

- Enable accessibility with `App::accessibility_enabled(true)`.
- Built-in widgets expose roles and labels where implemented.
- AccessKit handles the connection to native accessibility APIs:
  - Linux: AT-SPI
  - Windows: UI Automation
  - macOS: NSAccessibility

Accessibility is off by default. Turn it on in your application:

```rust
App::new(root_widget)
    .accessibility_enabled(true)
    .run();
```

That's the easy part. Making sure the UI actually works with assistive technology is the part that takes testing.

## building your UI

A few things that are easy to forget:

- Give controls meaningful labels. `button-1` isn't exactly helpful.
- Keep keyboard focus visible. Focus that disappears is not a feature.
- Make keyboard navigation predictable.
- Don't communicate things through colour alone.
- Give input fields and validation errors proper descriptions.
- Respect reduced-motion preferences if your application uses animation.
- Expose changes in values and state to assistive technology.

And please don't assume that adding a label magically fixes everything. It doesn't. Check the accessibility tree and actually try the application.

## testing

Glacex has been tested with Orca and Accerciser on Linux.

Windows and macOS still need their own testing. Linux working doesn't mean the other platforms work too. Computers are annoyingly good at being different.

Also, not every widget has been tested. If something doesn't behave correctly, an issue is welcome.

This project does not currently claim WCAG conformance.

## found something broken?

[Open an issue](https://github.com/artemtsitronov/glacex/issues).

Include:

- Your operating system and version.
- The screen reader or assistive technology you're using.
- Your Glacex version or commit.
- What you were trying to do and what actually happened.

A small reproduction helps a lot.

Please don't include private or sensitive information. If the problem is security-related, use the private reporting process in [SECURITY.md](SECURITY.md).
