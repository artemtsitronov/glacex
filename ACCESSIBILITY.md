# Accessibility

Glacex aims to make accessible desktop interfaces possible for Rust applications. Accessibility support is provided through [AccessKit](https://accesskit.dev/) and is still evolving. This document describes the current integration and how to report gaps; it is not a claim of WCAG conformance or complete accessibility.

## Current support

- Accessibility can be enabled on an application with `App::accessibility_enabled(true)`.
- Built-in widgets expose accessibility information where implemented, including roles and labels for common controls.
- AccessKit maps to native accessibility APIs, including AT-SPI on Linux, UI Automation on Windows, and NSAccessibility on macOS.

Accessibility is disabled by default. Applications must enable it and should verify the resulting accessibility tree with the assistive technology and platform they support.

## Guidance for application authors

- Enable accessibility when constructing the app:
  ```rust
  App::new(root_widget)
      .accessibility_enabled(true)
      .run();
  ```
- Give interactive widgets stable IDs and meaningful, user-facing labels.
- Do not rely on colour, icons, animation, or position alone to communicate state or meaning.
- Keep keyboard interaction available and predictable. Check focus order, visible focus, and operation without a pointer.
- Use clear labels and instructions for inputs, and make validation errors understandable.
- Avoid unnecessary motion and ensure that important information is not conveyed only through animation.
- Test with real assistive technology on each target platform. A successful build does not establish accessibility.

## Testing

The project has been tested with Orca and Accerciser on Linux. That testing is limited and does not imply equivalent coverage on Windows or macOS.

When testing an application built with Glacex, check at least:

- Whether controls appear in the accessibility tree with the expected role and accessible name.
- Whether keyboard focus reaches every interactive control in a logical order.
- Whether control state and value changes are announced.
- Whether text, focus indicators, and control boundaries remain perceivable with different themes and display settings.

## Reporting an accessibility issue

Please open a [GitHub issue](https://github.com/artemtsitronov/glacex/issues) and include:

- Your operating system and version.
- The assistive technology and version, if applicable.
- The Glacex version or commit.
- A small reproduction or example, expected behaviour, and actual behaviour.

Avoid sharing personal or sensitive information in issue reports. If the report also exposes a security vulnerability, follow [SECURITY.md](SECURITY.md) instead.
