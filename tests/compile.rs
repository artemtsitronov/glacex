//! The error messages authors see. If a rustc upgrade changes the wording of the
//! generic parts, regenerate the `.stderr` files with `TRYBUILD=overwrite cargo test`
//! and review the diff.

#[test]
fn derive_errors() {
    let cases = trybuild::TestCases::new();
    cases.compile_fail("tests/ui/*.rs");
}
