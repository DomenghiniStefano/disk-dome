// as: dome-ui-harness/tests/chip_headless.rs
// An off-screen test with its own copy of a helper `Headless` holds: `headless.settle()` is the one to call.
fn settle(headless: &mut Headless) {
    headless.frame();
    headless.frame();
}
