//! T-OA-23: the mistakes of section 5.1 that the compiler reports.

/// Each file of `ui` fails with its stored message.
#[test]
fn compile_errors() {
    trybuild::TestCases::new().compile_fail("tests/ui/*.rs");
}
