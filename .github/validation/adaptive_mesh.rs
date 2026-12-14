use super::*;
use std::cell::RefCell;
use std::hint::black_box;
use std::io::{BufWriter, Write};
use std::time::{Duration, Instant};
use tracedraw_core::style::MeshHandle::{Down, Left, Right, Up};

thread_local! {
    static LEAVES: RefCell<Option<[usize; 65]>> = const { RefCell::new(None) };
}

pub(super) fn record_leaf(steps: usize) {
    LEAVES.with_borrow_mut(|counts| {
        if let Some(counts) = counts {
            counts[steps] += 1;
        }
    });
}

fn curved_mesh() -> tracedraw_core::Mesh {
    let mut mesh =
        tracedraw_core::Mesh::new(Rect::new(-73.5, 82.25, 1231.0, 1251.5), 1, 1, Color::BLACK);
    for (node, handle, (x, y)) in [
        (0, Right, (307.0, -109.0)),
        (1, Down, (1143.0, 328.0)),
        (2, Up, (102.0, 703.0)),
        (3, Left, (831.0, 1182.0)),
    ] {
        mesh.nodes[node].set_handle(handle, Point::new(x, y));
    }
    mesh
}

fn tapered_mesh() -> tracedraw_core::Mesh {
    let size = 2100.0;
    let mut mesh = tracedraw_core::Mesh::new(Rect::new(0.0, 0.0, size, size), 1, 1, Color::BLACK);
    // A cubic distribution along both axes packs small leaves into the upper corner.
    for (node, handle, (x, y)) in [
        (0, Right, (0.125, 0.0)),
        (1, Left, (0.25, 0.0)),
        (2, Right, (0.125, size)),
        (3, Left, (0.25, size)),
        (0, Down, (0.0, 0.125)),
        (2, Up, (0.0, 0.25)),
        (1, Down, (size, 0.125)),
        (3, Up, (size, 0.25)),
    ] {
        mesh.nodes[node].set_handle(handle, Point::new(x, y));
    }
    mesh
}

fn median(repeat: u32, mut frame: impl FnMut()) -> Duration {
    frame();
    let mut samples = Vec::new();
    for _ in 0..7 {
        let start = Instant::now();
        for _ in 0..repeat {
            frame();
        }
        samples.push(start.elapsed() / repeat);
    }
    samples.sort_unstable();
    samples[samples.len() / 2]
}

#[test]
#[ignore]
fn adaptive_mesh_validation() {
    let output = std::path::PathBuf::from(std::env::var_os("MESH_VALIDATION_OUTPUT").unwrap());
    std::fs::create_dir_all(&output).unwrap();
    let revision = std::env::var("MESH_VALIDATION_REVISION").unwrap();
    assert_eq!(USES_BOUNDARY_CACHE, revision == "after");
    for (label, mut mesh, transform, w, h, repeat, small) in [
        (
            "curved-edge",
            curved_mesh(),
            Affine::IDENTITY,
            480u32,
            440u32,
            24,
            false,
        ),
        (
            "curved-interior",
            curved_mesh(),
            Affine::translate((-200.25, -390.5)),
            540,
            460,
            24,
            false,
        ),
        (
            "small-leaves",
            tapered_mesh(),
            Affine::translate((4.0, 4.0)),
            28,
            28,
            1000,
            true,
        ),
    ] {
        mesh.smooth = label == "curved-interior";
        for (node, (color, alpha)) in mesh.nodes.iter_mut().zip([
            ((15, 29, 110), 0.9),
            ((227, 84, 41), 0.75),
            ((46, 221, 160), 1.0),
            ((239, 210, 109), 0.8),
        ]) {
            node.color = Color::rgb8(color.0, color.1, color.2);
            node.alpha = alpha;
        }
        let (width, height) = (w as usize, h as usize);
        let mut vertices = BufWriter::new(
            std::fs::File::create(output.join(format!("{label}.vertices"))).unwrap(),
        );
        LEAVES.with_borrow_mut(|counts| *counts = Some([0; 65]));
        let mut triangle_count = 0;
        mesh_triangles(&mesh, transform, width, height, |batch| {
            triangle_count += batch.len();
            for vertex in batch.iter().flatten() {
                vertices
                    .write_all(&vertex.x.to_bits().to_le_bytes())
                    .unwrap();
                vertices
                    .write_all(&vertex.y.to_bits().to_le_bytes())
                    .unwrap();
                for component in vertex.rgba {
                    vertices
                        .write_all(&component.to_bits().to_le_bytes())
                        .unwrap();
                }
            }
        });
        vertices.flush().unwrap();
        let counts = LEAVES.with_borrow_mut(|counts| counts.take().unwrap());
        let steps: Vec<_> = counts
            .into_iter()
            .enumerate()
            .filter(|&(_, n)| n != 0)
            .collect();
        assert!(triangle_count > 0);
        assert!(steps.iter().map(|&(_, n)| n).sum::<usize>() > 1);
        if small {
            assert!(steps.iter().any(|&(k, _)| k <= 10), "{steps:?}");
        }
        let direct_evaluations: usize = steps.iter().map(|&(k, n)| 4 * (k + 1).pow(2) * n).sum();
        let reused_evaluations: usize = steps.iter().map(|&(k, n)| 4 * (k + 1) * n).sum();
        let evaluations = if USES_BOUNDARY_CACHE {
            reused_evaluations
        } else {
            direct_evaluations
        };
        let mut pixmap = Pixmap::new(w, h).unwrap();
        rasterise_mesh(&mesh, transform, &mut pixmap);
        assert!(pixmap.data().iter().any(|&byte| byte != 0));
        pixmap
            .save_png(output.join(format!("{label}.png")))
            .unwrap();
        let tessellate = median(repeat, || {
            mesh_triangles(black_box(&mesh), transform, width, height, |batch| {
                black_box(batch);
            });
        });
        let raster = median(repeat, || {
            rasterise_mesh(black_box(&mesh), transform, &mut pixmap);
            black_box(pixmap.data());
        });
        eprintln!(
            "{label}: {triangle_count} triangles, leaves (steps, count) {steps:?}, \
             {evaluations} leaf boundary evaluations from the step counts; \
             median tessellation {tessellate:?}, raster {raster:?}"
        );
    }
}
