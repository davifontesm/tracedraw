//! A native CDR larger than the available stream budget still carries
//! both pictures, in document order, through the disk-backed reader.
#![cfg(all(target_os = "linux", target_pointer_width = "64"))]

use std::io::{self, Cursor, Read};
use tracedraw_core::{Document, Rect, Shape, ShapeKind, Size};
use zip::write::SimpleFileOptions;

fn drawing() -> Vec<u8> {
    let mut doc = Document::new("Pictures", Size::new(120.0, 60.0));
    for (index, colour) in [[0u8, 80, 200, 255], [240, 10, 40, 255]]
        .into_iter()
        .enumerate()
    {
        let mut png = Cursor::new(Vec::new());
        let image = image::RgbaImage::from_pixel(2, 2, image::Rgba(colour));
        image.write_to(&mut png, image::ImageFormat::Png).unwrap();
        let x = 10.0 + index as f64 * 30.0;
        let id = doc.ids_mut().shape();
        doc.pages[0].layers[0].shapes.push(Shape::new(
            id,
            ShapeKind::Bitmap {
                rect: Rect::new(x, 10.0, x + 20.0, 30.0),
                width_px: 2,
                height_px: 2,
                png: png.into_inner().into(),
                fx: None,
            },
        ));
    }
    tracedraw_cdr::write::document_to_cdr(&doc)
}

#[test]
fn native_spilled_cdr_matches_the_in_memory_drawing() {
    let original = drawing();
    let (expected, expected_report) = tracedraw_cdr::open_bytes(&original, "pictures").unwrap();
    assert_eq!(expected_report.shapes, 2);
    let mut archive = zip::ZipArchive::new(Cursor::new(&original)).unwrap();
    let mut output = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let mut padded = false;
    for i in 0..archive.len() {
        let mut file = archive.by_index(i).unwrap();
        let name = file.name().unwrap().into_owned();
        output.start_file(&name, opts).unwrap();
        io::copy(&mut file, &mut output).unwrap();
        if name == "content/data/Bitmaps.dat" {
            io::copy(&mut io::repeat(0).take(68 << 20), &mut output).unwrap();
            padded = true;
        }
    }
    assert!(padded, "fixture has an external bitmap stream");
    let bytes = output.finish().unwrap().into_inner();
    tracedraw_cdr::set_open_ram(32 << 20);
    assert!(matches!(
        tracedraw_cdr::open_bytes(&bytes, "pictures"),
        Err(tracedraw_cdr::Error::NeedsMemory { .. })
    ));
    // Exercise the same native callbacks used by both the UI and the CLI.
    // A scratch write that fails must never publish an incomplete drawing.
    let disk_full: tracedraw_cdr::container::StoreStream = |_, _| {
        Err(io::Error::new(
            io::ErrorKind::StorageFull,
            "scratch disk full",
        ))
    };
    assert!(matches!(tracedraw_cdr::open_reader_with_storage(
        Cursor::new(&bytes), "pictures", || Ok(()), Some(disk_full)
    ), Err(tracedraw_cdr::Error::Io(e)) if e.kind() == io::ErrorKind::StorageFull));
    let (actual, report) = tracedraw_cdr::open_reader_with_storage(
        Cursor::new(&bytes),
        "pictures",
        || Ok(()),
        Some(tracedraw_io::scratch_stream::store),
    )
    .unwrap();
    assert_eq!(report.shapes, expected_report.shapes);
    assert_eq!(report.skipped_objects, 0);
    assert_eq!(report.warnings, expected_report.warnings);
    let pictures = |doc: &Document| {
        doc.all_layers()
            .flat_map(|l| &l.shapes)
            .map(|s| match &s.kind {
                ShapeKind::Bitmap {
                    rect,
                    width_px,
                    height_px,
                    png,
                    ..
                } => (
                    *rect,
                    *width_px,
                    *height_px,
                    image::load_from_memory(png).unwrap().to_rgba8(),
                ),
                _ => panic!("expected bitmap"),
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(pictures(&actual), pictures(&expected));
}
