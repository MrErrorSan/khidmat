//! Tray icon image: the Khidmat logo with a state badge in the bottom-right corner (BRAND.md, UI-SPEC "Tray").
//! Raasta's drawing, with only its two Khidmat badges.

use slint::{Color, Image, Rgba8Pixel, SharedPixelBuffer};

use crate::Tray;

/// Check on green (≥ 1 service runs), Off on grey (none).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Badge {
    Check,
    Off,
}

pub fn icon(tray: &Tray, badge: Badge, taskbar_light: bool) -> Image {
    let base = tray.get_logo();
    let Some(mut buf) = base.to_rgba8() else { return base };
    let status =
        |light: u32, dark: u32| Color::from_argb_encoded(0xff000000 | if taskbar_light { light } else { dark });
    let ink = if taskbar_light {
        Color::from_rgb_u8(255, 255, 255)
    } else {
        Color::from_rgb_u8(0, 0, 0)
    };
    let fill = match badge {
        Badge::Check => status(0x0f7b0f, 0x6ccb5f),
        Badge::Off => status(0x616161, 0xc5c5c5),
    };
    draw_badge(&mut buf, badge, fill, ink);
    Image::from_rgba8(buf)
}

/// One line of a badge mark: from and to.
type Stroke = ((f32, f32), (f32, f32));

/// The mark's strokes in badge units (radius 1, centre 0,0). Off is the mock's short bar.
fn strokes(badge: Badge) -> &'static [Stroke] {
    match badge {
        Badge::Check => &[((-0.45, 0.02), (-0.13, 0.34)), ((-0.13, 0.34), (0.45, -0.3))],
        Badge::Off => &[((-0.42, 0.0), (0.42, 0.0))],
    }
}

fn segment_distance(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len = dx * dx + dy * dy;
    let t = if len == 0.0 {
        0.0
    } else {
        (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / len).clamp(0.0, 1.0)
    };
    let (qx, qy) = (a.0 + t * dx - p.0, a.1 + t * dy - p.1);
    (qx * qx + qy * qy).sqrt()
}

fn mix(a: Rgba8Pixel, b: Color, k: f32) -> Rgba8Pixel {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * k).round() as u8;
    Rgba8Pixel {
        r: m(a.r, b.red()),
        g: m(a.g, b.green()),
        b: m(a.b, b.blue()),
        a: m(a.a, 255),
    }
}

/// A filled circle cut out of the logo with a 1 px transparent ring, with its mark; edges anti-aliased.
fn draw_badge(buf: &mut SharedPixelBuffer<Rgba8Pixel>, badge: Badge, fill: Color, mark: Color) {
    let w = buf.width() as f32;
    let r = (0.27 * w).round().max(4.0);
    let (cx, cy) = (w - r, w - r);
    let half = 0.15 * r;
    let width = buf.width() as usize;
    for (i, px) in buf.make_mut_slice().iter_mut().enumerate() {
        let (x, y) = ((i % width) as f32 + 0.5, (i / width) as f32 + 0.5);
        let dist = ((x - cx).powi(2) + (y - cy).powi(2)).sqrt();
        if dist > r + 1.5 {
            continue;
        }
        // The ring: fade the logo out between r + 1.5 and r + 0.5.
        let keep = (dist - r - 0.5).clamp(0.0, 1.0);
        let mut out = Rgba8Pixel {
            r: px.r,
            g: px.g,
            b: px.b,
            a: (px.a as f32 * keep) as u8,
        };
        let inside = (r - dist + 0.5).clamp(0.0, 1.0);
        if inside > 0.0 {
            let p = ((x - cx) / r, (y - cy) / r);
            let d = strokes(badge)
                .iter()
                .map(|&(a, b)| segment_distance(p, a, b))
                .fold(f32::MAX, f32::min)
                * r;
            let on_mark = (half + 0.5 - d).clamp(0.0, 1.0);
            let disc = mix(
                Rgba8Pixel {
                    r: fill.red(),
                    g: fill.green(),
                    b: fill.blue(),
                    a: 255,
                },
                mark,
                on_mark,
            );
            out = Rgba8Pixel {
                r: (out.r as f32 + (disc.r as f32 - out.r as f32) * inside) as u8,
                g: (out.g as f32 + (disc.g as f32 - out.g as f32) * inside) as u8,
                b: (out.b as f32 + (disc.b as f32 - out.b as f32) * inside) as u8,
                a: (out.a as f32 + (255.0 - out.a as f32) * inside) as u8,
            };
        }
        *px = out;
    }
}
