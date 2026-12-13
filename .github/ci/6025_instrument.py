from pathlib import Path

app = Path("apps/tracedraw/src/app.rs")
source = app.read_text()
anchor = "        let mut app = Self::build(open);\n"
assert source.count(anchor) == 1
app.write_text(source.replace(anchor, anchor + '''        if let Ok(scene) = std::env::var("TRACE_WHEEL_SCENE") {
            app.show_welcome = false;
            app.settings.language = "pt-BR".into();
            crate::i18n::set_language("pt-BR");
            app.settings.theme = if scene == "dark" { "dark" } else { "light" }.into();
            app.settings.ui_size = if scene == "dark" { 1.25 } else { 1.0 };
            app.new_document();
            app.run(tracedraw_core::Command::SetColorStyles {
                styles: [(0.0, 0.45, 0.54), (135.0, 0.62, 0.68), (260.0, 0.55, 0.80)]
                    .iter().enumerate().map(|(i, &(h, s, b))| tracedraw_core::ColorStyle {
                        name: format!("Cor {}", i + 1),
                        color: tracedraw_core::Color::from_hsb(h, s, b),
                        harmony: Some("Harmonia de teste".into()),
                    }).collect(),
            });
            app.open_docker(DockerTab::ColorStyles);
            app.color_styles_sel = vec![0, 1, 2];
        }
'''))

docker = Path("apps/tracedraw/src/ui/color_styles_docker.rs")
source = docker.read_text()
anchor = "    // The ring of hues.\n"
assert source.count(anchor) == 1
docker.write_text(source.replace(anchor, '''    if let Ok(path) = std::env::var("TRACE_WHEEL_DATA") {
        let ppp = ui.ctx().pixels_per_point();
        let colors = sel.iter().map(|&i| styles[i].color.to_hsb()).collect::<Vec<_>>();
        let data = format!("{:?}\\n", (c.x * ppp, c.y * ppp, r * ppp, colors, ppp));
        let tmp = format!("{}.tmp", path);
        std::fs::write(&tmp, data).unwrap();
        std::fs::rename(tmp, path).unwrap();
    }
''' + anchor))
