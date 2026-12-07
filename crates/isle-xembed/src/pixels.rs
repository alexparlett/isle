//! An icon window's pixels as a StatusNotifierItem pixmap.

/// A pixmap as `IconPixmap` carries it: width, height, ARGB32 in network byte order.
pub type Pixmap = (i32, i32, Vec<u8>);

/// Converts a Z-format image of a 24- or 32-bit window, 32 bits a pixel in the server's
/// LSB-first order, to straight ARGB. A 32-bit icon is premultiplied, cut to its painted
/// part and centred in a square; a 24-bit one is opaque and kept whole. `None` while a
/// 32-bit icon has nothing painted.
pub fn to_pixmap(data: &[u8], width: usize, height: usize, depth: u8) -> Option<Pixmap> {
    if width == 0 || height == 0 || data.len() < width * height * 4 {
        return None;
    }
    let at = |x: usize, y: usize| {
        let i = (y * width + x) * 4;
        let [b, g, r, a] = [data[i], data[i + 1], data[i + 2], data[i + 3]];
        if depth == 32 {
            [a, r, g, b]
        } else {
            [0xff, r, g, b]
        }
    };
    let (mut left, mut top, mut right, mut bottom) = (0, 0, width, height);
    if depth == 32 {
        let painted = |x, y| at(x, y)[0] != 0;
        let rows: Vec<usize> = (0..height)
            .filter(|&y| (0..width).any(|x| painted(x, y)))
            .collect();
        let columns: Vec<usize> = (0..width)
            .filter(|&x| (0..height).any(|y| painted(x, y)))
            .collect();
        let (Some(&t), Some(&b), Some(&l), Some(&r)) =
            (rows.first(), rows.last(), columns.first(), columns.last())
        else {
            return None;
        };
        (left, top, right, bottom) = (l, t, r + 1, b + 1);
    }
    let (w, h) = (right - left, bottom - top);
    let side = w.max(h);
    let (dx, dy) = ((side - w) / 2, (side - h) / 2);
    let mut out = vec![0u8; side * side * 4];
    for y in 0..h {
        for x in 0..w {
            let [a, r, g, b] = at(left + x, top + y);
            let straight = |c: u8| {
                if a == 0 || a == 0xff {
                    c
                } else {
                    ((c as u32 * 255 + a as u32 / 2) / a as u32).min(255) as u8
                }
            };
            let o = ((dy + y) * side + dx + x) * 4;
            out[o..o + 4].copy_from_slice(&[a, straight(r), straight(g), straight(b)]);
        }
    }
    Some((side as i32, side as i32, out))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(width: usize, height: usize, paint: impl Fn(usize, usize) -> [u8; 4]) -> Vec<u8> {
        (0..height)
            .flat_map(|y| (0..width).map(move |x| (x, y)))
            .flat_map(|(x, y)| paint(x, y))
            .collect()
    }

    #[test]
    fn a_32_bit_icon_is_cut_to_its_painted_part_and_squared() {
        // A 4x2 red block at (2, 3) in an 8x8 window, as B, G, R, A.
        let data = image(8, 8, |x, y| {
            if (2..6).contains(&x) && (3..5).contains(&y) {
                [0, 0, 0xff, 0xff]
            } else {
                [0; 4]
            }
        });
        let (w, h, px) = to_pixmap(&data, 8, 8, 32).unwrap();
        assert_eq!((w, h), (4, 4));
        let pixel = |x: usize, y: usize| &px[(y * 4 + x) * 4..(y * 4 + x) * 4 + 4];
        assert_eq!(pixel(0, 0), [0, 0, 0, 0], "the square's padding");
        assert_eq!(pixel(0, 1), [0xff, 0xff, 0, 0]);
        assert_eq!(pixel(3, 2), [0xff, 0xff, 0, 0]);
        assert_eq!(pixel(3, 3), [0, 0, 0, 0]);
    }

    #[test]
    fn premultiplied_colour_comes_out_straight() {
        let data = image(1, 1, |_, _| [0, 0, 0x40, 0x80]);
        let (_, _, px) = to_pixmap(&data, 1, 1, 32).unwrap();
        assert_eq!(px, [0x80, 0x80, 0, 0]);
    }

    #[test]
    fn a_24_bit_icon_is_opaque_and_whole() {
        let data = image(2, 3, |_, _| [0x10, 0x20, 0x30, 0]);
        let (w, h, px) = to_pixmap(&data, 2, 3, 24).unwrap();
        assert_eq!((w, h), (3, 3));
        assert_eq!(&px[0..4], [0xff, 0x30, 0x20, 0x10]);
        assert_eq!(&px[8..12], [0, 0, 0, 0], "padding to the square");
    }

    #[test]
    fn nothing_painted_is_no_icon() {
        assert!(to_pixmap(&image(4, 4, |_, _| [0; 4]), 4, 4, 32).is_none());
    }
}
