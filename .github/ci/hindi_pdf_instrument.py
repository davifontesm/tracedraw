"""Report the actual font and import time for the synthetic PDF cases."""

from pathlib import Path

path = Path("crates/io/tests/devanagari_pdf.rs")
source = path.read_text()
start = source.index("fn glyphs(text:")
end = source.index("/// A PDF of", start)
old = ".map(|g| (g.glyph_id, g.text))"
piece = source[start:end]
assert piece.count(old) == 1
piece = piece.replace(old, '''.map(|g| {
            static FIRST: std::sync::Once = std::sync::Once::new();
            FIRST.call_once(|| {
                let actual = ttf_parser::Face::parse(&g.font.data, g.font.index).expect("shaping face");
                let embedded = ttf_parser::Face::parse(NOTO_DEVA, 0).expect("embedded face");
                eprintln!(
                    "hindi_pdf_fixture: shaped_with_embedded_bytes={}, shaped_glyphs={}, embedded_glyphs={}",
                    g.font.index == 0 && g.font.data.as_slice() == NOTO_DEVA,
                    actual.number_of_glyphs(),
                    embedded.number_of_glyphs(),
                );
            });
            (g.glyph_id, g.text)
        })''')
source = source[:start] + piece + source[end:]
old = '    let imp = tracedraw_io::pdf_import::parse(bytes, &mut ids).expect("reads");'
assert source.count(old) == 1
source = source.replace(old, '''    let begin = std::time::Instant::now();
''' + old + '''
    eprintln!("hindi_pdf_import_ms={:.3}", begin.elapsed().as_secs_f64() * 1000.0);''')
path.write_text(source)
