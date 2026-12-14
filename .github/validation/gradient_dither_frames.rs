use std::{hint::black_box, path::Path, time::Instant};
use tracedraw_core::{
    geometry::{rect_path, BezPath, Rect, Size},
    Color, Document, Fill, Fountain, FountainKind, Shape, ShapeId, ShapeKind,
};
use tracedraw_render::{render_page_on_one_thread, RenderOptions, ViewTransform};

const WIDTH: u32 = 3840;
const HEIGHT: u32 = 2160;

fn ribbon(thickness: f64) -> BezPath {
    let mut path = BezPath::new();
    let end = 2157.75 - thickness;
    path.move_to((2.25, 2.875));
    path.curve_to((640.25, 0.35 * end), (2650.75, 0.58 * end), (3837.75, end));
    path.line_to((3837.75, end + thickness));
    path.curve_to(
        (2650.75, 0.58 * end + thickness),
        (640.25, 0.35 * end + thickness),
        (2.25, 2.875 + thickness),
    );
    path.close_path();
    path
}

#[test]
fn gradient_dither_4k_frames() {
    let output = std::env::var_os("DITHER_OUTPUT").unwrap();
    let output = Path::new(&output);
    std::fs::create_dir_all(output).unwrap();
    let opts = RenderOptions {
        width: WIDTH,
        height: HEIGHT,
        view: ViewTransform {
            zoom: 1.0,
            origin_x: 0.0,
            origin_y: f64::from(HEIGHT),
            stretch_y: 1.0,
        },
        anti_alias: true,
        ..Default::default()
    };

    for (label, path) in [
        ("narrow-ribbon", ribbon(8.0)),
        ("wide-ribbon", ribbon(640.0)),
        (
            "full-rectangle",
            rect_path(Rect::new(0.0, 0.0, 3840.0, 2160.0), 0.0),
        ),
    ] {
        let mut doc = Document::new("Dither timing", Size::new(WIDTH.into(), HEIGHT.into()));
        let page = doc.pages[0].id;
        let layer = doc.pages[0].layers[0].id;
        let mut shape = Shape::new(ShapeId(1), ShapeKind::Path { path, closed: true });
        let mut fill = Fountain::two(
            FountainKind::Linear,
            Color::rgb8(55, 76, 94),
            Color::rgb8(164, 189, 219),
            6.0,
        );
        shape.fill = Fill::Fountain(fill.clone());
        shape.stroke = None;
        doc.layer_mut(layer).unwrap().shapes.push(shape);
        let plain = render_page_on_one_thread(&doc, page, &opts).unwrap();
        fill.dither = true;
        doc.layer_mut(layer).unwrap().shapes[0].fill = Fill::Fountain(fill);

        for _ in 0..3 {
            black_box(render_page_on_one_thread(&doc, page, &opts).unwrap());
        }
        let mut samples = [0.0; 17];
        for sample in &mut samples {
            let start = Instant::now();
            let image = black_box(render_page_on_one_thread(&doc, page, &opts).unwrap());
            *sample = start.elapsed().as_secs_f64() * 1000.0;
            black_box(image.data());
        }
        let image = render_page_on_one_thread(&doc, page, &opts).unwrap();
        assert!(image.data() != plain.data(), "dither must affect {label}");
        std::fs::write(output.join(format!("{label}.rgba")), image.data()).unwrap();
        samples.sort_by(f64::total_cmp);
        println!("{label} {:.3} ms (median of 17 frames)", samples[8]);
    }
}
