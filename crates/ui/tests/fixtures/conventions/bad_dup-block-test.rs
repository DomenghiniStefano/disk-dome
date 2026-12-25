// as: dome-ui-harness/tests/chip_headless.rs
// An off-screen test whose two tests write the same reading of the pixels: it belongs in one helper.
#[test]
fn the_chip_is_filled() {
    let (mut headless, harness) = open();
    let x = harness.get_chip_x() as usize;
    let y = harness.get_chip_y() as usize;
    let ground = headless.pixel(x - 2, y);
    let fill = headless.pixel(x + 4, y + 4);
    let edge = headless.pixel(x, y + 4);
    assert_ne!(fill, ground, "the chip is filled");
}

#[test]
fn the_chip_is_filled_in_the_light_theme() {
    let (mut headless, harness) = open();
    harness.set_light(true);
    headless.settle();
    let x = harness.get_chip_x() as usize;
    let y = harness.get_chip_y() as usize;
    let ground = headless.pixel(x - 2, y);
    let fill = headless.pixel(x + 4, y + 4);
    let edge = headless.pixel(x, y + 4);
    assert_ne!(fill, ground, "the chip is filled");
}
