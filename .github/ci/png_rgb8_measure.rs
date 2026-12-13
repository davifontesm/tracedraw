#[cfg(test)]
mod rgb8_benchmark {
    use super::*;
    use crate::{render_page_on_one_thread, RenderOptions, ViewTransform};
    use std::{
        hint::black_box,
        path::PathBuf,
        time::{Duration, Instant},
    };
    use tracedraw_core::{Document, Fill, Rect, Shape, ShapeId, ShapeKind, Size};

    const WIDTH: u32 = 4097;
    const HEIGHT: u32 = 3072;
    const SAMPLES: usize = 9;

    fn fixture(path: &std::path::Path) -> Vec<u8> {
        if path.exists() {
            return std::fs::read(path).expect("read benchmark PNG");
        }
        let mut data = Vec::with_capacity((WIDTH * HEIGHT * 3) as usize);
        for y in 0..HEIGHT {
            for x in 0..WIDTH {
                let tiles = ((x / 32) ^ (y / 24)) as u8;
                data.extend_from_slice(&[
                    (x + 2 * y) as u8,
                    (2 * x + y) as u8 ^ tiles,
                    (x ^ (3 * y)) as u8,
                ]);
            }
        }
        let mut bytes = Vec::new();
        let mut encoder = png::Encoder::new(&mut bytes, WIDTH, HEIGHT);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_compression(png::Compression::Fast);
        let mut writer = encoder.write_header().expect("PNG header");
        writer.write_image_data(&data).expect("RGB PNG pixels");
        writer.finish().expect("PNG stream");
        std::fs::write(path, &bytes).expect("write benchmark PNG");
        bytes
    }

    fn median(label: &str, samples: &mut [Duration]) {
        samples.sort_unstable();
        println!(
            "{label}: {:.3} ms",
            samples[samples.len() / 2].as_secs_f64() * 1000.0
        );
    }

    #[test]
    fn cold_rgb8_png_benchmark() {
        let fixture_path =
            PathBuf::from(std::env::var_os("PNG_BENCH_FIXTURE").expect("fixture path"));
        let pixels_path = PathBuf::from(std::env::var_os("PNG_BENCH_FRAME").expect("frame path"));
        let bytes = fixture(&fixture_path);
        println!(
            "Fixture: {WIDTH}x{HEIGHT} RGB8, {} encoded bytes",
            bytes.len()
        );
        let expected = Pixmap::decode_png(&bytes).expect("regular decode");
        let original = decode_png_for_cache(&bytes).expect("reference cold decode");
        assert!(expected.data() == original.data(), "reference RGBA differs");
        let profiled =
            decode_png_profiled(&bytes, &mut [Duration::ZERO; 2]).expect("profiled decode");
        assert!(expected.data() == profiled.data(), "profiled RGBA differs");
        drop((original, profiled));
        let mut cold = [Duration::ZERO; SAMPLES];
        let mut read = [Duration::ZERO; SAMPLES];
        let mut expand = [Duration::ZERO; SAMPLES];
        for i in 0..SAMPLES {
            let start = Instant::now();
            let pixmap = black_box(decode_png_for_cache(&bytes).expect("cold decode"));
            cold[i] = start.elapsed();
            assert!(pixmap.data() == expected.data(), "cold RGBA differs");
            drop(pixmap);
            let mut phases = [Duration::ZERO; 2];
            let pixmap =
                black_box(decode_png_profiled(&bytes, &mut phases).expect("profiled decode"));
            [read[i], expand[i]] = phases;
            assert!(pixmap.data() == expected.data(), "profiled RGBA differs");
        }
        drop(expected);
        median("Cold decode", &mut cold);
        median("Reading PNG rows", &mut read);
        median("Expanding RGB rows", &mut expand);

        let png: tracedraw_core::SharedBytes = bytes.into();
        let opts = RenderOptions {
            width: 1024,
            height: 768,
            view: ViewTransform {
                zoom: 1.0,
                origin_x: 0.0,
                origin_y: 768.0,
                stretch_y: 1.0,
            },
            ..Default::default()
        };
        let mut doc = Document::new("RGB bitmap", Size::new(1024.0, 768.0));
        let mut shape = Shape::new(
            ShapeId(1),
            ShapeKind::Bitmap {
                rect: Rect::new(0.0, 0.0, 1024.0, 768.0),
                width_px: WIDTH,
                height_px: HEIGHT,
                png: png.clone(),
                fx: None,
            },
        );
        shape.fill = Fill::None;
        shape.stroke = None;
        doc.pages[0].layers[0].shapes.push(shape);
        let page = doc.pages[0].id;
        let frame = || render_page_on_one_thread(&doc, page, &opts).expect("frame");
        clear();
        let expected = frame();
        assert!(expected.data().chunks_exact(4).any(|p| p[3] == 255));
        std::fs::write(pixels_path, expected.data()).expect("write rendered RGBA");
        let mut times = [Duration::ZERO; SAMPLES];
        for sample in &mut times {
            clear();
            let decodes = decodes_of(&png);
            let start = Instant::now();
            let rendered = black_box(frame());
            *sample = start.elapsed();
            assert_eq!(
                decodes_of(&png),
                decodes + 1,
                "fixture must undergo a cold decode"
            );
            assert!(rendered.data() == expected.data(), "frame RGBA differs");
        }
        median("Cold bitmap frame", &mut times);
    }
}
