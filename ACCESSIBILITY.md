# accessibility

i use [accesskit](https://accesskit.dev/) for accessibility support in glacex.

it's still a bit rough around the edges. i've tested some of it, but definitely not everything. if something is missing or broken, let me know.

## enabling it

it's disabled by default.

```rust
App::new(root_widget)
    .accessibility_enabled(true)
    .run();
```

## platform support

- linux: AT-SPI
- windows: UI Automation
- macOS: NSAccessibility

i've tested it with Orca and Accerciser on Arch Linux. that's about as far as testing has gone for now.

## building with glacex

please give your controls proper labels. keyboard navigation and visible focus matter too.

and if possible, test the app with an actual screen reader. there are things you just won't notice by looking at the UI.

## found something weird?

[open an issue](https://github.com/artemtsitronov/glacex/issues).

include your OS, screen reader and what happened. a small example that reproduces the problem is even better.

accessibility is still being worked on. i'm not claiming WCAG compliance.

for security issues, see [SECURITY.md](SECURITY.md).
