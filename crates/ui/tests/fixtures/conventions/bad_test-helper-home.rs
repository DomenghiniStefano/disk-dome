// as: dome-ui-harness/tests/chip_headless.rs
// An off-screen test with its own copy of a helper `Headless` holds: `headless.settle()` is the one to call.
fn settle(headless: &mut Headless) {
    headless.frame();
    headless.frame();
}

// Its own copy of a colour comparison `pixels::near` holds.
fn near(got: [u8; 4], want: [u8; 4]) -> bool {
    got.iter().zip(want).all(|(&a, b)| a.abs_diff(b) <= 2)
}
