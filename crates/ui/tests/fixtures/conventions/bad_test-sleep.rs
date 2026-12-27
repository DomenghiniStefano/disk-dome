// as: dome-ui-harness/tests/chip_headless.rs
// An off-screen test that waits by the wall clock: the frame it reads next has not moved.
fn waits() {
    std::thread::sleep(std::time::Duration::from_millis(90));
}
