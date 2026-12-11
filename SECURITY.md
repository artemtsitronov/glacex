# security stuff

so, you found a security bug. first: thanks for taking the time to report it. second: **please don't post the details in a public issue.**

We enjoy fixing bugs. We enjoy surprise public exploit write-ups a lot less.

## what versions are covered?

Security fixes target the latest release. Older releases might not get backports. If you're running a build from Git, include the exact commit. "latest-ish" is not a version number, sadly.

## found something?

Send an email to **artemtsitronov@gmail.com**.

Include whatever helps us understand the problem:

- What you found, and what someone could do with it.
- The affected release or commit.
- Steps to reproduce it, or a small proof of concept.
- Relevant OS, GPU, driver, and dependency versions.

Please don't attach passwords, tokens, private user data, or other secrets. We need a useful report, not a second incident to clean up.

The maintainer will acknowledge the report, investigate it, and coordinate a fix and disclosure with you. Give that process a little time before publishing the details.

Not sure if it's security-related? Email privately anyway. Better to be slightly over-cautious than to turn the issue tracker into a free exploit newsletter.
