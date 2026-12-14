//! Painting the expanded contour of a small solid outline through an AA mask.

use tiny_skia::{
    BlendMode, ColorSpace, FillRule, Mask, Paint, Path, Pixmap, Shader, Stroke, Transform,
};

const MAX_SIDE: u32 = 96;

/// Paint a thin expanded stroke on a small target, keeping the scan converter
/// and clip of the ordinary stroke. For short AA spans the general RGBA
/// pipeline spends much of its time loading, blending and storing SIMD tails.
/// An 8-bit mask lets us blend the same coverages in one pass.
pub(super) fn try_draw(
    pixmap: &mut Pixmap,
    path: &Path,
    paint: &Paint<'_>,
    stroke: &Stroke,
) -> bool {
    if !(paint.anti_alias && stroke.width > 1.0 && stroke.width <= 2.0)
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
    let bounds = contour.bounds();
    let left = (bounds.left().floor() as usize).min(pixmap.width() as usize);
    let right = (bounds.right().ceil() as usize).min(pixmap.width() as usize);
    let top = (bounds.top().floor() as usize).min(pixmap.height() as usize);
    let bottom = (bounds.bottom().ceil() as usize).min(pixmap.height() as usize);
    if left >= right || top >= bottom {
        return true;
    }
    let Some(mut coverage) = Mask::new(pixmap.width(), pixmap.height()) else {
        return false;
    };
    coverage.fill_path(contour, FillRule::Winding, true, Transform::identity());
    let width = pixmap.width() as usize;
    let pixels = pixmap.data_mut().chunks_exact_mut(width * 4);
    let masks = coverage.data().chunks_exact(width);
    let color = color.to_color_u8();
    let source = [color.red(), color.green(), color.blue(), color.alpha()].map(u16::from);
    for (pixels, mask) in pixels.zip(masks).take(bottom).skip(top) {
        blend_row(&mut pixels[left * 4..right * 4], &mask[left..right], source);
    }
    true
}

#[cfg(test)]
pub(super) fn paint_for_profile(pixmap: &mut Pixmap, contour: &Path, paint: &Paint<'_>) -> bool {
    if !paint.anti_alias || pixmap.width() > MAX_SIDE || pixmap.height() > MAX_SIDE {
        return false;
    }
    let Shader::SolidColor(color) = paint.shader else {
        return false;
    };
    paint_contour(pixmap, contour, color)
}

fn blend_row(pixels: &mut [u8], mask: &[u8], source: [u16; 4]) {
    for (pixel, &alpha) in pixels.chunks_exact_mut(4).zip(mask) {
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
