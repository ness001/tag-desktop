use std::sync::OnceLock;

use ab_glyph::{point, Font, FontArc, PxScale, ScaleFont};
use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Stroke, Transform};

static FONT: OnceLock<Result<FontSet, String>> = OnceLock::new();

#[derive(Clone)]
struct FontSet {
    primary: FontArc,
    cjk: Option<FontArc>,
}

pub fn prepare_font() -> Result<(), String> {
    load_fonts().map(|_| ())
}

pub fn render_badge_at(color: &str, label: &str, size: u32) -> Result<Vec<u8>, String> {
    let (r, g, b) = parse_rgb(color)?;
    let mut pixmap = Pixmap::new(size, size).ok_or("could not allocate icon image")?;
    let scale_factor = size as f32 / 64.0;
    let mut fill = Paint::default();
    fill.set_color(Color::from_rgba8(r, g, b, 255));
    fill.anti_alias = true;

    let unit = size as f32 / 64.0;
    let rect = tiny_skia::Rect::from_xywh(3.0 * unit, 3.0 * unit, 58.0 * unit, 58.0 * unit)
        .ok_or("invalid badge bounds")?;
    let mut builder = PathBuilder::new();
    let (left, top, right, bottom) = (rect.left(), rect.top(), rect.right(), rect.bottom());
    let radius = 14.0 * unit;
    builder.move_to(left + radius, top);
    builder.line_to(right - radius, top);
    builder.quad_to(right, top, right, top + radius);
    builder.line_to(right, bottom - radius);
    builder.quad_to(right, bottom, right - radius, bottom);
    builder.line_to(left + radius, bottom);
    builder.quad_to(left, bottom, left, bottom - radius);
    builder.line_to(left, top + radius);
    builder.quad_to(left, top, left + radius, top);
    builder.close();
    let path = builder.finish().ok_or("invalid rounded rectangle")?;
    pixmap.fill_path(&path, &fill, FillRule::Winding, Transform::identity(), None);

    let border = if luminance(r, g, b) < 0.35 { 255 } else { 0 };
    let mut edge = Paint::default();
    edge.set_color(Color::from_rgba8(border, border, border, 70));
    edge.anti_alias = true;
    pixmap.stroke_path(
        &path,
        &edge,
        &Stroke {
            width: 2.0,
            ..Stroke::default()
        },
        Transform::identity(),
        None,
    );
    draw_label(&mut pixmap, label, luminance(r, g, b) < 0.45, scale_factor)?;
    Ok(pixmap.take())
}

fn load_fonts() -> Result<FontSet, String> {
    FONT.get_or_init(|| {
        let primary_candidates = [
            r"C:\Windows\Fonts\segoeuib.ttf",
            r"C:\Windows\Fonts\msyhbd.ttc",
            r"C:\Windows\Fonts\arialbd.ttf",
        ];
        let cjk_candidates = [
            r"C:\Windows\Fonts\msyhbd.ttc",
            r"C:\Windows\Fonts\msyh.ttc",
            r"C:\Windows\Fonts\simhei.ttf",
        ];
        let primary = primary_candidates
            .iter()
            .find_map(|path| {
                std::fs::read(path)
                    .ok()
                    .and_then(|bytes| FontArc::try_from_vec(bytes).ok())
            })
            .ok_or_else(|| "no supported system font found".to_owned())?;
        let cjk = cjk_candidates.iter().find_map(|path| {
            std::fs::read(path)
                .ok()
                .and_then(|bytes| FontArc::try_from_vec(bytes).ok())
        });
        Ok(FontSet { primary, cjk })
    })
    .clone()
}

fn select_font<'a>(fonts: &'a FontSet, label: &str) -> &'a FontArc {
    let missing_in_primary = label
        .chars()
        .any(|ch| fonts.primary.glyph_id(ch) == ab_glyph::GlyphId(0));
    if missing_in_primary {
        if let Some(cjk) = &fonts.cjk {
            return cjk;
        }
    }
    &fonts.primary
}

fn is_cjk_label(label: &str) -> bool {
    label.chars().any(|ch| {
        matches!(
            ch as u32,
            0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF | 0x20000..=0x2A6DF
        )
    })
}

fn draw_label(
    pixmap: &mut Pixmap,
    label: &str,
    light_text: bool,
    scale_factor: f32,
) -> Result<(), String> {
    let fonts = load_fonts()?;
    let font = select_font(&fonts, label);
    let dim = 64.0 * scale_factor;
    let max_width = 56.0 * scale_factor;
    let base = if label.chars().count() > 1 {
        36.0
    } else if is_cjk_label(label) {
        44.0
    } else {
        50.0
    };
    let mut scale = base * scale_factor;
    let mut scaled = font.as_scaled(PxScale::from(scale));
    let mut width: f32 = label
        .chars()
        .map(|ch| scaled.h_advance(scaled.scaled_glyph(ch).id))
        .sum();
    if width > max_width {
        scale *= max_width / width;
        scaled = font.as_scaled(PxScale::from(scale));
        width = label
            .chars()
            .map(|ch| scaled.h_advance(scaled.scaled_glyph(ch).id))
            .sum();
    }
    let glyphs: Vec<_> = label.chars().map(|ch| scaled.scaled_glyph(ch)).collect();
    let mut x = (dim - width) / 2.0;
    let baseline = (dim - scaled.height()) / 2.0 + scaled.ascent();
    let color = if light_text {
        [255, 255, 255, 255]
    } else {
        [17, 24, 39, 255]
    };

    for glyph in glyphs {
        let glyph_id = glyph.id;
        let glyph = ab_glyph::Glyph {
            position: point(x, baseline),
            ..glyph
        };
        if let Some(bounds) = scaled.outline_glyph(glyph) {
            let rect = bounds.px_bounds();
            let (left, top) = (rect.min.x as i32, rect.min.y as i32);
            bounds.draw(|gx, gy, coverage| {
                let (px, py) = (left + gx as i32, top + gy as i32);
                if (0..pixmap.width() as i32).contains(&px)
                    && (0..pixmap.height() as i32).contains(&py)
                {
                    let offset = (py as usize * pixmap.width() as usize + px as usize) * 4;
                    let alpha = coverage.clamp(0.0, 1.0);
                    let data = pixmap.data_mut();
                    for channel in 0..3 {
                        let background = data[offset + channel] as f32;
                        data[offset + channel] =
                            (color[channel] as f32 * alpha + background * (1.0 - alpha)) as u8;
                    }
                    data[offset + 3] = 255;
                }
            });
        }
        x += scaled.h_advance(glyph_id);
    }
    Ok(())
}

fn parse_rgb(value: &str) -> Result<(u8, u8, u8), String> {
    let hex = value.trim().strip_prefix('#').unwrap_or(value.trim());
    if hex.len() != 6 {
        return Err("expected #RRGGBB".into());
    }
    let value = u32::from_str_radix(hex, 16).map_err(|e| e.to_string())?;
    Ok(((value >> 16) as u8, (value >> 8) as u8, value as u8))
}

fn luminance(r: u8, g: u8, b: u8) -> f32 {
    fn channel(v: u8) -> f32 {
        let n = v as f32 / 255.0;
        if n <= 0.04045 {
            n / 12.92
        } else {
            ((n + 0.055) / 1.055).powf(2.4)
        }
    }
    0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b)
}
