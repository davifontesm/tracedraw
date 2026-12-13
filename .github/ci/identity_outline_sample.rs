use std::{hint::black_box, path::PathBuf, time::Instant};
use tracedraw_core::{
    Affine, BezPath, Color, Document, Fill, Rect, Shape, ShapeId, ShapeKind, Size, Stroke,
};
use tracedraw_render::{render_page, set_quick_curves, RenderOptions, ViewTransform};

#[test]
fn compare_identity_curve_frames() {
    let output = PathBuf::from(std::env::var_os("RENDER_SAMPLE_OUTPUT").expect("output directory"));
    std::fs::create_dir_all(&output).expect("create output directory");
    let mut doc = Document::new("curves", Size::new(224.0, 144.0));
    let page = doc.pages[0].id;
    let mut shapes = Vec::new();
    for i in 0..384_u32 {
        let x = f64::from(i % 24) * 9.0 + 5.0;
        let y = f64::from(i / 24) * 8.0 + 6.0;
        let mut path = BezPath::new();
        path.move_to((x, y));
        for j in 0..64 {
            let left = x + f64::from(j) / 10.0;
            let control_y = y + if j % 2 == 0 { 1.1 } else { -0.5 };
            path.curve_to(
                (left + 0.025, control_y),
                (left + 0.075, control_y),
                (left + 0.1, y),
            );
        }
        path.line_to((x + 6.4, y - 3.0));
        path.line_to((x, y - 3.0));
        path.close_path();
        let mut curve = Shape::new(
            ShapeId(u64::from(i) + 1),
            ShapeKind::Path { path, closed: true },
        );
        curve.fill = Fill::Solid(Color::rgb8(40, 115, 220));
        curve.stroke = Some(Stroke::new(Color::BLACK, 0.25));
        if i % 16 == 0 {
            let mut group = Shape::new(
                ShapeId(1000 + u64::from(i)),
                ShapeKind::Group {
                    children: vec![curve],
                },
            );
            group.transform = Affine::translate((0.25, 0.5)) * Affine::rotate(0.006);
            shapes.push(group);
        } else {
            shapes.push(curve);
        }
    }
    let mut oval = Shape::new(
        ShapeId(2000),
        ShapeKind::Ellipse {
            rect: Rect::new(2.0, 2.0, 12.0, 12.0),
            arc: None,
        },
    );
    oval.fill = Fill::Solid(Color::rgb8(210, 40, 55));
    shapes.push(oval);
    doc.pages[0].layers[0].shapes = shapes;
    set_quick_curves(true);
    for (quality, draft) in [("full", false), ("draft", true)] {
        let opts = RenderOptions {
            width: 896,
            height: 576,
            view: ViewTransform {
                zoom: 3.8,
                origin_x: 3.375,
                origin_y: 561.625,
                stretch_y: 1.0,
            },
            draft,
            ..Default::default()
        };
        let frame = render_page(&doc, page, &opts).expect("reference frame");
        assert!(frame
            .data()
            .chunks_exact(4)
            .any(|pixel| pixel == [40, 115, 220, 255]));
        std::fs::write(output.join(format!("{quality}.rgba")), frame.data()).expect("write pixels");
        let mut times: Vec<_> = (0..13)
            .map(|_| {
                let start = Instant::now();
                black_box(render_page(&doc, page, &opts).expect("sample frame"));
                start.elapsed()
            })
            .collect();
        times.sort_unstable();
        println!(
            "CPU render {quality}: {:.3} ms per frame (median of 13)",
            times[times.len() / 2].as_secs_f64() * 1_000.0
        );
    }
}
