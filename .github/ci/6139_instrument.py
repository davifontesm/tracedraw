from pathlib import Path

app = Path("apps/tracedraw/src/app.rs")
source = app.read_text()
anchor = "        let mut app = Self::build(open);\n"
assert source.count(anchor) == 1
app.write_text(source.replace(anchor, anchor + '''        if std::env::var_os("TRACE_NAME_FIELD").is_some() {
            app.show_welcome = false;
            app.settings.system_save_dialog = false;
            app.settings.formats.save_new_as_cdr = false;
            app.new_document();
            app.save_as_dialog();
            if let crate::ui::dialogs::Dialog::SaveAs(state) = &mut app.dialog {
                if let Some(dir) = std::env::var_os("TRACE_NAME_OUTPUT") {
                    state.open_dir(std::path::PathBuf::from(dir));
                }
            }
        }
'''))

dialog = Path("apps/tracedraw/src/ui/save_as.rs")
source = dialog.read_text()
anchor = "        if name.changed() {\n            st.replace = None;\n"
assert source.count(anchor) == 1
dialog.write_text(source.replace(anchor, '''        if let Ok(path) = std::env::var("TRACE_NAME_FIELD") {
            let p = name.rect.center();
            let ppp = ui.ctx().pixels_per_point();
            let data = format!("{:?}\\n", (p.x * ppp, p.y * ppp, &st.name));
            let tmp = format!("{}.tmp", path);
            std::fs::write(&tmp, data).unwrap();
            std::fs::rename(tmp, path).unwrap();
        }
''' + anchor))
