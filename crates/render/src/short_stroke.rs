//! Painting the expanded contour of a small solid outline through an AA mask.

use tiny_skia::{BlendMode, ColorSpace, FillRule, Mask, Paint, Path, Pixmap, Shader, Stroke, Transform};

/// Paint a thin expanded stroke on a small target, keeping the scan converter
/// and clip of the ordinary stroke. For short AA spans the general RGBA
/// pipeline spends much of its time loading, blending and storing SIMD tails.
/// An 8-bit mask lets us blend the same coverages in one pass.
pub(super) fn try_draw(pixmap: &mut Pixmap, path: &Path, paint: &Paint<'_>, stroke: &Stroke) -> bool {
    const MAX_SIDE: u32 = 64;
    if !paint.anti_alias
        || !(stroke.width > 1.0 && stroke.width <= 2.0)
        || stroke.dash.is_some()
        || pixmap.width() > MAX_SIDE
        || pixmap.height() > MAX_SIDE
        || paint.blend_mode != BlendMode::SourceOver
        || paint.colorspace != ColorSpace::default()
        || paint.force_hq_pipeline
    {
        return false;
    }
    let Shader::SolidColor(color) = &paint.shader else {
        return false;
    };
    if !color.is_opaque() {
        return false;
    }
    let Some(contour) = path.stroke(stroke, 1.0) else {
        return false;
    };
    paint_contour(pixmap, &contour, *color)
}

fn paint_contour(pixmap: &mut Pixmap, contour: &Path, color: tiny_skia::Color) -> bool {
    let Some(mut coverage) = Mask::new(pixmap.width(), pixmap.height()) else {
        return false;
    };
    coverage.fill_path(contour, FillRule::Winding, true, Transform::identity());
    blend_mask(pixmap, &coverage, color);
    true
}

#[cfg(test)]
pub(super) fn paint_for_profile(pixmap: &mut Pixmap, contour: &Path, paint: &Paint<'_>) -> bool {
    if !paint.anti_alias || pixmap.width() > 64 || pixmap.height() > 64 {
        return false;
    }
    let Shader::SolidColor(color) = paint.shader else {
        return false;
    };
    paint_contour(pixmap, contour, color)
}

fn blend_mask(pixmap: &mut Pixmap, coverage: &Mask, color: tiny_skia::Color) {
    let color = color.to_color_u8();
    let source = [color.red(), color.green(), color.blue(), color.alpha()].map(u16::from);
    for (pixel, &alpha) in pixmap.data_mut().chunks_exact_mut(4).zip(coverage.data()) {
        if alpha == 0 {
            continue;
        }
        // tiny-skia 0.12 uses Source for an opaque solid SourceOver paint.
        // Its low-precision coverage lerp rounds with this integer formula.
        let coverage = u16::from(alpha);
        let inverse = 255 - coverage;
        for (channel, src) in pixel.iter_mut().zip(source) {
            let dst = u16::from(*channel);
            *channel = ((dst * inverse + src * coverage + 255) >> 8) as u8;
        }
    }
}
