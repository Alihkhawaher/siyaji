//! Draws the program's icon and the tray icons into pixels: a rounded square with the sign of the state.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    Protecting,
    Monitoring,
    NotProtected,
}

fn to_line(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    let (d, e) = ([b[0] - a[0], b[1] - a[1]], [p[0] - a[0], p[1] - a[1]]);
    let t = ((d[0] * e[0] + d[1] * e[1]) / (d[0] * d[0] + d[1] * d[1])).clamp(0.0, 1.0);
    ((e[0] - t * d[0]).powi(2) + (e[1] - t * d[1]).powi(2)).sqrt()
}

/// RGBA, `size` x `size`.
pub fn icon(state: State, size: usize) -> Vec<u8> {
    let back = match state {
        State::Protecting => [0x0F, 0x7F, 0x88],
        State::Monitoring => [0x5A, 0x5F, 0xC4],
        State::NotProtected => [0xC0, 0x43, 0x2C],
    };
    // as in the design's icon.svg, icon-monitoring.svg and icon-not-protected.svg, on a square of 16
    let (lines, dot, wide): (&[[f32; 2]], [f32; 3], f32) = match state {
        State::Protecting => (&[[6.0, 12.0], [4.0, 12.0], [4.0, 4.0], [12.0, 4.0], [12.0, 12.0], [10.0, 12.0]], [8.0, 8.0, 1.0], 1.0),
        State::Monitoring => (&[[2.5, 8.0], [5.0, 5.3], [8.0, 4.3], [11.0, 5.3], [13.5, 8.0], [11.0, 10.7], [8.0, 11.7], [5.0, 10.7], [2.5, 8.0]], [8.0, 8.0, 1.7], 0.8),
        State::NotProtected => (&[[8.0, 4.0], [8.0, 8.0]], [8.0, 12.0, 1.0], 1.0),
    };
    let one = 16.0 / size as f32;
    let mut out = Vec::with_capacity(size * size * 4);
    for y in 0..size {
        for x in 0..size {
            let p = [(x as f32 + 0.5) * one, (y as f32 + 0.5) * one];
            // distance to the edge of a rounded square, and to the sign
            let (qx, qy) = (((p[0] - 8.0).abs() - 5.0).max(0.0), ((p[1] - 8.0).abs() - 5.0).max(0.0));
            let edge = (qx * qx + qy * qy).sqrt() - 3.0;
            let sign = lines.windows(2).map(|w| to_line(p, w[0], w[1]) - wide).fold(f32::MAX, f32::min);
            let (dx, dy) = ((p[0] - dot[0]).abs(), (p[1] - dot[1]).abs());
            let sign = sign.min(if state == State::Monitoring { (dx * dx + dy * dy).sqrt() } else { dx.max(dy) } - dot[2]);
            let cover = |d: f32| (0.5 - d / one).clamp(0.0, 1.0);
            let s = cover(sign);
            out.extend(back.map(|c: u8| (c as f32 * (1.0 - s) + 255.0 * s) as u8));
            out.push((cover(edge) * 255.0) as u8);
        }
    }
    out
}

/// A Windows icon file with the usual sizes.
pub fn ico() -> Vec<u8> {
    let sizes = [16usize, 20, 24, 32, 40, 48, 64, 128, 256];
    let (mut head, mut body) = (vec![0, 0, 1, 0, sizes.len() as u8, 0], vec![]);
    for s in sizes {
        let mask = s.div_ceil(32) * 4 * s;
        let bytes = 40 + s * s * 4 + mask;
        head.extend([s as u8, s as u8, 0, 0, 1, 0, 32, 0]);
        head.extend((bytes as u32).to_le_bytes());
        head.extend(((6 + 16 * sizes.len() + body.len()) as u32).to_le_bytes());
        for v in [40u32, s as u32, 2 * s as u32, 1 | 32 << 16, 0, 0, 0, 0, 0, 0] {
            body.extend(v.to_le_bytes());
        }
        let rgba = icon(State::Protecting, s);
        for row in rgba.chunks(s * 4).rev() {
            row.chunks(4).for_each(|p| body.extend([p[2], p[1], p[0], p[3]]));
        }
        body.extend(std::iter::repeat_n(0, mask));
    }
    head.extend(body);
    head
}
