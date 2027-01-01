# Changelog

`pravel-openapi` follows [Semantic Versioning](https://semver.org). Before 1.0, a new minor version may break code, and its entry says what to write instead.

## 0.3.0

For [pravel](https://github.com/praveldev/pravel) 0.3.0.

- A row of `#[entity]` gets its schema from the feature `openapi` of `pravel-orm`, and a DTO from that of `pravel-validation`: neither needs `serde` or `schemars` in your manifest. The message for a type without a schema says so.

## 0.2.0

- The error for a type without a schema names the feature `openapi` of `pravel-validation`, which writes the schema of a `#[dto]`.

## 0.1.0

- The first version, for [pravel](https://github.com/praveldev/pravel) 0.1.0.
