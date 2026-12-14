//! Reproduction and phase timings for the one-device-pixel stroke switch (#5773).

use super::*;
use std::hint::black_box;
use std::time::{Duration, Instant};
use tracedraw_core::Size;

const WIDTH_MM: f64 = 0.3528;
const FIT: f64 = 1379.0 / 1000.0;
const SIDE: u32 = 256;

fn sample() -> Document {
    let mut doc = Document::new("One-pixel outlines", Size::new(1000.0, 1000.0));
    for row in 0..8 {
        for col in 0..8 {
            let mut path = BezPath::new();
            path.move_to((0.0, 0.0));
            path.curve_to((2.0, 0.4), (11.0, -0.6), (15.8, 3.6));
            path.curve_to((9.6, 3.8), (8.5, 5.2), (11.25, 10.0));
            path.curve_to((13.0, 13.4), (2.0, 12.25), (0.8, 9.3));
            path.curve_to((-0.9, 7.4), (1.65, 3.9), (0.0, 0.0));
            path.close_path();
            path.move_to((3.75, 4.3));
            path.curve_to((3.8, 2.3), (7.6, 2.2), (7.8, 4.4));
            path.curve_to((7.7, 7.25), (3.4, 7.3), (3.75, 4.3));
            path.close_path();
            let offset = (f64::from(col) * 11.4 - 4.75, f64::from(row) * 11.95 - 5.5);
            let mut shape = Shape::new(
                doc.ids_mut().shape(),
                ShapeKind::Path { path, closed: true },
            );
            shape.transform = Affine::translate(offset);
            shape.fill = Fill::Solid(Color::rgb8(47, 150, 220));
            shape.stroke = Some(Stroke::new(Color::rgb8(140, 22, 80), WIDTH_MM));
            shape.opacity = 0.5;
            doc.pages[0].layers[0].shapes.push(shape);
        }
    }
    doc
}

// These are logical-to-device zooms. At 125% rendering either side of the
// same device-pixel threshold requires a smaller logical zoom.
fn cases() -> impl Iterator<Item = (String, RenderOptions)> {
    let exact = 1.0 / (FIT * WIDTH_MM);
    [1.0, 1.25].into_iter().flat_map(move |dpi| {
        [("below", 2.04), ("exact", exact), ("above", 2.07)]
            .into_iter()
            .flat_map(move |(label, device_zoom)| {
                [false, true].into_iter().map(move |anti_alias| {
                    let logical_zoom = device_zoom / dpi;
                    let name = format!("dpi{:.0}-{label}-aa{anti_alias}", dpi * 100.0);
                    let opts = RenderOptions {
                        width: SIDE,
                        height: SIDE,
                        view: ViewTransform {
                            zoom: FIT * logical_zoom * dpi,
                            origin_x: 3.25 * dpi,
                            origin_y: 241.625 + 0.5 * dpi,
                            stretch_y: 1.0,
                        },
                        anti_alias,
                        ..Default::default()
                    };
                    (name, opts)
                })
            })
    })
}

struct StrokeSample {
    layer: Pixmap,
    path: SkPath,
    paint: Paint<'static>,
    stroke: SkStroke,
}

fn stroke_samples(doc: &Document, opts: &RenderOptions) -> Vec<StrokeSample> {
    let mut tile = Pixmap::new(opts.width, opts.height).unwrap();
    let renderer = Renderer {
        pixmap: &mut tile,
        screen: opts.view.affine(),
        zoom: opts.view.zoom,
        flags: Flags::from_options(opts),
        symbols: &doc.symbols,
        preview: None,
        bounds: None,
        origin: (0, 0),
        cancel: None,
    };
    doc.pages[0].layers[0]
        .shapes
        .iter()
        .map(|shape| {
            let (x, y, w, h) = renderer.layer_area(shape, Affine::IDENTITY);
            let mut layer = Pixmap::new(w, h).unwrap();
            let screen = Affine::translate((-f64::from(x), -f64::from(y))) * renderer.screen;
            let page = shape.transform * shape.local_path();
            let path = to_sk_path_in(screen, &page).unwrap();
            let mut fill = Paint::default();
            fill.anti_alias = opts.anti_alias;
            fill.set_color(sk_color(Color::rgb8(47, 150, 220)));
            layer.fill_path(
                &path,
                &fill,
                shape_fill_rule(shape, false),
                Transform::identity(),
                None,
            );
            let (paint, stroke) =
                renderer.stroke_paint(shape.stroke.as_ref().unwrap(), shape.transform);
            StrokeSample {
                layer,
                path,
                paint,
                stroke,
            }
        })
        .collect()
}

// The production calls use identity transforms and undashed input. This
// lets us split the thick-stroke operation without changing either phase.
fn contours(samples: &[StrokeSample]) -> Vec<Option<SkPath>> {
    samples
        .iter()
        .map(|s| {
            let hairline = s.stroke.width == 0.0 || (s.paint.anti_alias && s.stroke.width == 1.0);
            (!hairline).then(|| s.path.stroke(&s.stroke, 1.0).unwrap())
        })
        .collect()
}

fn raster(samples: &[StrokeSample], contours: &[Option<SkPath>], layers: &mut [Pixmap]) {
    for ((s, contour), layer) in samples.iter().zip(contours).zip(layers) {
        if let Some(contour) = contour {
            if !short_stroke::paint_for_profile(layer, contour, &s.paint) {
                layer.fill_path(
                    contour,
                    &s.paint,
                    FillRule::Winding,
                    Transform::identity(),
                    None,
                );
            }
        } else {
            layer.stroke_path(&s.path, &s.paint, &s.stroke, Transform::identity(), None);
        }
    }
}

#[test]
fn split_stroke_phases_match_the_rasterizer() {
    let doc = sample();
    for (case, opts) in cases() {
        let shapes = stroke_samples(&doc, &opts);
        let mut layers: Vec<_> = shapes.iter().map(|s| s.layer.clone()).collect();
        raster(&shapes, &contours(&shapes), &mut layers);
        for (i, (s, split)) in shapes.iter().zip(layers).enumerate() {
            let mut reference = s.layer.clone();
            reference.stroke_path(&s.path, &s.paint, &s.stroke, Transform::identity(), None);
            assert!(
                reference.data() == split.data(),
                "{case}, shape {i}, raster phase"
            );
            let mut actual = s.layer.clone();
            let used_mask = short_stroke::try_draw(&mut actual, &s.path, &s.paint, &s.stroke);
            assert_eq!(
                used_mask,
                opts.anti_alias && s.stroke.width > 1.0,
                "{case}, shape {i}"
            );
            if used_mask {
                assert!(
                    reference.data() == actual.data(),
                    "{case}, shape {i}, complete stroke"
                );
            }
        }
    }
}

#[test]
fn coverage_mask_keeps_open_stroke_caps_and_joins() {
    let mut builder = PathBuilder::new();
    builder.move_to(-2.5, 18.125);
    builder.cubic_to(6.0, -1.0, 25.5, 4.75, 31.625, 3.25);
    builder.line_to(19.125, 6.625);
    builder.line_to(14.0, 33.75);
    let path = builder.finish().unwrap();
    let mut backdrop = Pixmap::new(37, 29).unwrap();
    for (i, pixel) in backdrop.pixels_mut().iter_mut().enumerate() {
        let alpha = (i % 256) as u8;
        *pixel = tiny_skia::ColorU8::from_rgba(203, (i % 137) as u8, 41, alpha).premultiply();
    }
    let mut paint = Paint::default();
    paint.set_color_rgba8(249, 60, 127, 255);
    for width in [1.0_f32.next_up(), 1.125, 2.0] {
        for line_cap in [LineCap::Butt, LineCap::Square, LineCap::Round] {
            for line_join in [LineJoin::Miter, LineJoin::Bevel, LineJoin::Round] {
                let stroke = SkStroke {
                    width,
                    line_cap,
                    line_join,
                    ..Default::default()
                };
                let mut reference = backdrop.clone();
                reference.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
                let mut masked = backdrop.clone();
                assert!(short_stroke::try_draw(&mut masked, &path, &paint, &stroke));
                assert!(
                    reference.data() == masked.data(),
                    "{width}, {line_cap:?}, {line_join:?}"
                );
            }
        }
    }
}

fn median_ms(mut timings: Vec<Duration>) -> f64 {
    timings.sort_unstable();
    timings[timings.len() / 2].as_secs_f64() * 1000.0
}

#[test]
#[ignore = "release-mode CPU profiling"]
fn profile_one_pixel_strokes() {
    let doc = sample();
    let page = doc.pages[0].id;
    let output = std::env::var_os("STROKE_PROFILE_RGBA").map(std::path::PathBuf::from);
    if let Some(output) = &output {
        std::fs::create_dir_all(output).unwrap();
    }
    println!("case,device_width_px,shapes,contour_ms,raster_ms,tile_ms");
    for (case, opts) in cases() {
        let samples = stroke_samples(&doc, &opts);
        let mut construction = Vec::new();
        let mut rasterization = Vec::new();
        let mut tiles = Vec::new();
        for trial in 0..81 {
            let mut layers: Vec<_> = samples.iter().map(|s| s.layer.clone()).collect();
            let start = Instant::now();
            let paths = black_box(contours(black_box(&samples)));
            let contour = start.elapsed();
            let start = Instant::now();
            raster(&samples, &paths, black_box(&mut layers));
            let stroke = start.elapsed();
            let start = Instant::now();
            let tile = black_box(render_page_on_one_thread(&doc, page, &opts).unwrap());
            let elapsed = start.elapsed();
            if trial > 0 {
                construction.push(contour);
                rasterization.push(stroke);
                tiles.push(elapsed);
            }
            if trial == 0 {
                assert!(tile.data().chunks_exact(4).any(|px| px[3] > 0));
                if let Some(output) = &output {
                    std::fs::write(output.join(format!("{case}.rgba")), tile.data()).unwrap();
                    let mut panned = opts.clone();
                    panned.view.origin_x -= 17.375;
                    panned.view.origin_y += 5.625;
                    let tile = render_page_on_one_thread(&doc, page, &panned).unwrap();
                    std::fs::write(output.join(format!("{case}-pan.rgba")), tile.data()).unwrap();
                }
            }
        }
        println!(
            "{case},{:.5},{},{:.4},{:.4},{:.4}",
            WIDTH_MM * opts.view.zoom,
            samples.len(),
            median_ms(construction),
            median_ms(rasterization),
            median_ms(tiles),
        );
    }
}
