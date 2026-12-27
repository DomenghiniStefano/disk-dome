//! Colours as the frame holds them, for the pixel tests (`docs/slint.md` › Off-screen tests): a token's colour as a
//! pixel, a translucent one laid over a ground with the software renderer's own arithmetic, and a pixel compared with
//! a colour give or take that rounding.

/// `colour` as red, green, blue and alpha: what the frame holds where it is drawn opaque (premultiplied is plain then).
pub fn rgba(colour: slint::Color) -> [u8; 4] {
    [colour.red(), colour.green(), colour.blue(), colour.alpha()]
}

/// A translucent `colour` (red, green, blue, alpha, not premultiplied) laid over an opaque `ground` pixel, rounded as
/// Slint's software renderer rounds it: the colour is premultiplied, the ground scaled by what the colour leaves of
/// it, each part cut down to a whole number before they are added (`i-slint-renderer-software`,
/// `PremultipliedRgbaColor::premultiply` and `TargetPixel::blend`).
pub fn over(colour: [u8; 4], ground: [u8; 4]) -> [u8; 4] {
    let alpha = u16::from(colour[3]);
    let full = u16::from(u8::MAX);
    let mix = |top: u8, under: u8| {
        let part = |channel: u8, share: u16| u16::from(channel) * share / full;
        u8::try_from(part(top, alpha) + part(under, full - alpha)).unwrap_or(u8::MAX)
    };
    [
        mix(colour[0], ground[0]),
        mix(colour[1], ground[1]),
        mix(colour[2], ground[2]),
        u8::MAX,
    ]
}

/// How far a blended pixel may be from its computed value, per channel: the renderer's rounding.
const BLEND_TOLERANCE: u8 = 2;

/// Whether a pixel is `want`, give or take the renderer's rounding (`BLEND_TOLERANCE` per channel): a translucent fill
/// read over its ground.
pub fn near(got: [u8; 4], want: [u8; 4]) -> bool {
    near_within(got, want, BLEND_TOLERANCE)
}

/// Whether a pixel is `want` within `tolerance` on each channel: an antialiased edge or an icon's stroke, which stray
/// further from their colour than a blend's rounding.
pub fn near_within(got: [u8; 4], want: [u8; 4], tolerance: u8) -> bool {
    got.iter()
        .zip(want)
        .all(|(&a, b)| a.abs_diff(b) <= tolerance)
}

#[cfg(test)]
mod tests {
    use super::over;

    #[test]
    fn over_keeps_the_ends() {
        let ground = [10, 20, 30, 255];
        assert_eq!(over([200, 100, 50, 0], ground), ground);
        assert_eq!(over([200, 100, 50, 255], ground), [200, 100, 50, 255]);
    }

    #[test]
    fn over_rounds_each_part_down_as_the_renderer() {
        // 7 × 85 / 255 = 2 and 7 × 170 / 255 = 4: 6, where one division of the sum (1785 / 255) gives 7.
        assert_eq!(over([7, 7, 7, 85], [7, 7, 7, 255])[0], 6);
    }
}
