# Security policy

## Supported versions

`pravel-openapi` is in development and has no stable release. Only the latest state of the `main` branch gets security fixes.

## Report a vulnerability

Please do not open a public issue. Use [private vulnerability reporting](https://github.com/praveldev/openapi/security/advisories/new) on GitHub, which only the maintainers can read. Include:

- what an attacker can do, and what they need for it
- the smallest program or request that shows it
- the commit, the features you use and the version of Rust

We confirm the report, tell you whether we can reproduce it, and agree with you on when to publish it. You are named in the advisory unless you prefer not to be.

## What counts

Examples: a document that shows routes that were excluded, a page that runs a script from elsewhere, and input that is written into the page without being escaped.

A vulnerability of Swagger UI, whose files are in `assets`, is best reported to [its project](https://github.com/swagger-api/swagger-ui/security). Tell us as well when a new version fixes it.
