import sys
from pathlib import Path

source = Path("crates/render/src/image_cache.rs")
text = source.read_text()
start = text.index("fn decode_png_for_cache(bytes: &[u8]) -> Option<Pixmap> {")
end = text.index("\n}\n", start) + 3
profiled = text[start:end]

def insert(old: str, new: str):
    global profiled
    assert profiled.count(old) == 1, old
    profiled = profiled.replace(old, new)

insert(
    "fn decode_png_for_cache(bytes: &[u8])",
    "#[cfg(test)]\nfn decode_png_profiled(bytes: &[u8], phases: &mut [std::time::Duration; 2])",
)
insert(
    "        let row = reader.next_row().ok()??;",
    "        let start = std::time::Instant::now();\n"
    "        let row = reader.next_row().ok()??;\n"
    "        phases[0] += start.elapsed();",
)
header = "        if opaque_rgb {" if "        if opaque_rgb {" in profiled else "        for (src, dst) in"
insert(header, "        let start = std::time::Instant::now();\n" + header)
if "        if opaque_rgb {" in profiled:
    insert("            continue;", "            phases[1] += start.elapsed();\n            continue;")
insert(
    "    }\n    // Like next_frame",
    "        phases[1] += start.elapsed();\n"
    "    }\n    // Like next_frame",
)
insert(
    "    if reader.next_row().ok()?.is_some() {",
    "    let start = std::time::Instant::now();\n"
    "    let extra = reader.next_row().ok()?.is_some();\n"
    "    phases[0] += start.elapsed();\n"
    "    if extra {",
)
source.write_text(text + "\n" + profiled + "\n" + Path(sys.argv[1]).read_text())
