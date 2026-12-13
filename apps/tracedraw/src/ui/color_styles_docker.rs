//! The Color Styles docker (#778): the styles as a list or as swatches,
//! loose ones first and then each harmony; styles picked to fill or
//! outline with, swap, merge, group into a harmony, change together on
//! the harmony wheel, shade into a gradient; and the harmony rules. The
//! work is in `color_styles.rs`; see `docs/behavior/color-styles.md`.

use crate::ui::btn_icons::IconUi;
use crate::app::App;
use crate::color_styles::{self as cs, Change};
use crate::i18n::{tr, trf};
use crate::theme::Tokens;
use crate::ui::tips::{keyed, pair, RichTip};
use egui::{Color32, Pos2, Rect, Response, Sense, Ui, Vec2};
use tracedraw_core::{Color, ColorStyle, Command};

fn dim(ui: &mut Ui, text: String) {
    ui.label(
        egui::RichText::new(text)
            .color(Tokens::text_dim())
            .size(11.0),
    );
}

fn c32(c: Color) -> Color32 {
    crate::canvas::to_color32(c)
}

/// How the styles show (kept for the session).
#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum View {
    #[default]
    List,
    Swatches,
}

fn view_id() -> egui::Id {
    egui::Id::new("color_styles_view")
}

/// The adjust sliders' values since the pick last changed, and the
/// pick they belong to.
#[derive(Clone, Default)]
struct Adjust {
    pick: Vec<usize>,
    hue: f64,
    sat: f64,
    bright: f64,
    slider_origin: HsbOffset,
    wheel_offset: HsbOffset,
    wheel_drag: Option<WheelDrag>,
    /// The picked colours when the sliders started: every change is
    /// worked out from them (#6023).
    origin: Vec<Color>,
    /// The colours last set here; picked colours changed some other
    /// way (undo, a rule, the mixer) start the sliders again.
    last: Vec<Color>,
    mark: Option<Option<u64>>,
}

fn adjust_id() -> egui::Id {
    egui::Id::new("color_styles_adjust")
}

pub fn show(app: &mut App, ui: &mut Ui) {
    // Objects dragged from the drawing and let go here become colour
    // styles (#2625): where the docker is, and a frame while they are
    // over it.
    let area = ui.max_rect().intersect(ui.clip_rect());
    app.color_styles_rect = Some(area);
    if app.transforming() && app.color_styles_drop_target() {
        ui.painter().rect_stroke(
            area.shrink(1.0),
            3.0,
            egui::Stroke::new(2.0, Tokens::SELECTION),
            egui::StrokeKind::Inside,
        );
    }
    let styles = app.doc().color_styles.clone();
    app.color_styles_sel.retain(|&i| i < styles.len());
    new_row(app, ui);
    if styles.is_empty() {
        dim(ui, tr("docker.cs_drop_hint"));
    } else {
        view_row(app, ui);
        let view = ui.data(|d| d.get_temp::<View>(view_id()).unwrap_or_default());
        match view {
            View::List => list(app, ui, &styles),
            View::Swatches => swatches(app, ui, &styles),
        }
        picked_actions(app, ui);
        adjust(app, ui);
    }
    gradient_row(app, ui);
    ui.separator();
    harmony_editor(app, ui);
}

/// New from selection, New color style, New from document and the menu.
fn new_row(app: &mut App, ui: &mut Ui) {
    ui.horizontal_wrapped(|ui| {
        if ui
            .ibutton("docker.new_from_selection")
            .rich_tip(pair(
                "docker.new_from_selection",
                "docker.cs_new_from_selection_desc",
            ))
            .clicked()
        {
            let n = app.color_styles_from_selection();
            app.status = trf("status.cs_added", &[("n", &n.to_string())]);
        }
        if ui
            .ibutton("docker.new_color_style")
            .rich_tip(keyed("docker.new_color_style"))
            .clicked()
        {
            crate::ui::dockers2::add_color_style(app, app.mixer_color);
        }
        if ui
            .ibutton("docker.cs_from_document")
            .rich_tip(keyed("docker.cs_from_document"))
            .clicked()
        {
            let n = app.color_styles_from_document();
            app.status = trf("status.cs_added", &[("n", &n.to_string())]);
        }
        ui.menu_button(crate::ui::color_docker::MORE_ACTIONS, |ui| {
            more_menu(app, ui)
        })
        .response
        .rich_tip(keyed("docker.cs_more"));
    });
}

/// The menu of the styles: delete unused, sort, convert, to the palette.
fn more_menu(app: &mut App, ui: &mut Ui) {
    let styles = app.doc().color_styles.clone();
    let picked = picked_or_all(app, &styles);
    let item = |ui: &mut Ui, key: &str, on: bool| {
        ui.add_enabled(on, crate::ui::btn_icons::Ib::new(key))
            .rich_tip(keyed(key))
            .clicked()
    };
    if item(ui, "docker.cs_delete_unused", !styles.is_empty()) {
        let gone = cs::unused(&styles, app.doc());
        app.color_styles_sel.clear();
        app.change_color_styles(cs::delete(&styles, &gone));
        app.status = trf("status.cs_deleted", &[("n", &gone.len().to_string())]);
        ui.close();
    }
    if item(ui, "docker.cs_sort_name", styles.len() > 1) {
        app.color_styles_sel.clear();
        app.run(Command::SetColorStyles {
            styles: cs::sort(&styles, false),
        });
        ui.close();
    }
    if item(ui, "docker.cs_sort_hue", styles.len() > 1) {
        app.color_styles_sel.clear();
        app.run(Command::SetColorStyles {
            styles: cs::sort(&styles, true),
        });
        ui.close();
    }
    ui.separator();
    if item(ui, "docker.cs_to_cmyk", !picked.is_empty()) {
        app.change_color_styles(cs::convert(&styles, &picked, "CMYK"));
        ui.close();
    }
    if item(ui, "docker.cs_to_rgb", !picked.is_empty()) {
        app.change_color_styles(cs::convert(&styles, &picked, "RGB"));
        ui.close();
    }
    if item(ui, "docker.cs_to_palette", !picked.is_empty()) {
        let mut colors = app.doc().palette.clone();
        for &i in &picked {
            let c = styles[i].color;
            if !colors.contains(&c) {
                colors.push(c);
            }
        }
        app.run(Command::SetDocumentPalette { colors });
        ui.close();
    }
}

/// The picked styles, or every style when none is picked.
fn picked_or_all(app: &App, styles: &[ColorStyle]) -> Vec<usize> {
    if app.color_styles_sel.is_empty() {
        (0..styles.len()).collect()
    } else {
        app.color_styles_sel.clone()
    }
}

/// List or Swatches, and Pick all / Pick none.
fn view_row(app: &mut App, ui: &mut Ui) {
    let mut view = ui.data(|d| d.get_temp::<View>(view_id()).unwrap_or_default());
    ui.horizontal(|ui| {
        ui.selectable_value(&mut view, View::List, tr("docker.cs_view_list"))
            .rich_tip(keyed("docker.cs_view_list"));
        ui.selectable_value(&mut view, View::Swatches, tr("docker.cs_view_swatches"))
            .rich_tip(keyed("docker.cs_view_swatches"));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .small_button(tr("docker.cs_pick_none"))
                .rich_tip(keyed("docker.cs_pick_none"))
                .clicked()
            {
                app.color_styles_sel.clear();
            }
            if ui
                .small_button(tr("docker.cs_pick_all"))
                .rich_tip(keyed("docker.cs_pick_all"))
                .clicked()
            {
                app.color_styles_sel = (0..app.doc().color_styles.len()).collect();
            }
        });
    });
    ui.data_mut(|d| d.insert_temp(view_id(), view));
}

/// Click picks one style; Ctrl adds or takes one away; Shift picks the
/// run from the last one picked.
fn pick(app: &mut App, ui: &Ui, i: usize) {
    let m = ui.input(|i| i.modifiers);
    let sel = &mut app.color_styles_sel;
    if m.shift {
        if let Some(&from) = sel.last() {
            let (a, b) = (from.min(i), from.max(i));
            for k in a..=b {
                if !sel.contains(&k) {
                    sel.push(k);
                }
            }
            return;
        }
    }
    if m.command {
        if let Some(p) = sel.iter().position(|&k| k == i) {
            sel.remove(p);
        } else {
            sel.push(i);
        }
        return;
    }
    *sel = vec![i];
}

/// The groups the styles show in: the loose ones, then each harmony.
fn groups(styles: &[ColorStyle]) -> Vec<(Option<String>, Vec<usize>)> {
    let loose: Vec<usize> = styles
        .iter()
        .enumerate()
        .filter(|(_, s)| s.harmony.is_none())
        .map(|(i, _)| i)
        .collect();
    let mut out = Vec::new();
    if !loose.is_empty() {
        out.push((None, loose));
    }
    for h in cs::harmonies(styles) {
        let m = cs::members(styles, &h);
        out.push((Some(h), m));
    }
    out
}

/// The harmony to scroll into sight at the next frame.
fn reveal_id() -> egui::Id {
    egui::Id::new("color_styles_reveal")
}

/// A harmony's title: click picks all its styles.
fn harmony_title(app: &mut App, ui: &mut Ui, name: &str, members: &[usize]) {
    let all = !members.is_empty() && members.iter().all(|i| app.color_styles_sel.contains(i));
    let text = egui::RichText::new(format!("\u{23F7} {name}")).strong();
    let title = ui.selectable_label(all, text);
    // A harmony just made is scrolled into sight: made at the end of a
    // long list, it seemed that New gradient did nothing (#6021).
    if ui.data(|d| d.get_temp::<String>(reveal_id())).as_deref() == Some(name) {
        title.scroll_to_me(Some(egui::Align::TOP));
        ui.data_mut(|d| d.remove::<String>(reveal_id()));
    }
    if title.rich_tip(keyed("docker.cs_harmony")).clicked() {
        if ui.input(|i| i.modifiers.command) {
            for &i in members {
                if !app.color_styles_sel.contains(&i) {
                    app.color_styles_sel.push(i);
                }
            }
        } else {
            app.color_styles_sel = members.to_vec();
        }
    }
}

/// A row a style: picked, colour, name, Fill, Outline, x.
fn list(app: &mut App, ui: &mut Ui, styles: &[ColorStyle]) {
    let mut st = styles.to_vec();
    let mut edited: Option<(usize, Color)> = None;
    let mut renamed = false;
    let mut remove = None;
    for (harmony, members) in groups(styles) {
        if let Some(h) = &harmony {
            harmony_title(app, ui, h, &members);
        }
        for i in members {
            ui.horizontal(|ui| {
                if harmony.is_some() {
                    ui.add_space(10.0);
                }
                let mut on = app.color_styles_sel.contains(&i);
                if ui
                    .checkbox(&mut on, "")
                    .rich_tip(keyed("docker.cs_pick"))
                    .clicked()
                {
                    if on {
                        app.color_styles_sel.push(i);
                    } else {
                        app.color_styles_sel.retain(|&k| k != i);
                    }
                }
                let mut c = st[i].color;
                if crate::ui::color_picker::color_button(ui, &mut c) {
                    edited = Some((i, c));
                }
                let field = egui::Id::new(("color_style_name", i));
                let (_, typed) = crate::ui::dockers2::kept_text(
                    ui,
                    field,
                    i,
                    &st[i].name.clone(),
                    |ui, text| {
                        ui.add(egui::TextEdit::singleline(text).desired_width(90.0))
                            .rich_tip(keyed("docker.cs_name"))
                    },
                );
                if let Some(name) = typed {
                    st[i].name = name;
                    renamed = true;
                }
                if ui
                    .small_button(tr("docker.fill"))
                    .rich_tip(pair("docker.fill", "docker.cs_fill_desc"))
                    .clicked()
                {
                    app.apply_color_style(i, false);
                }
                if ui
                    .small_button(tr("docker.outline"))
                    .rich_tip(pair("docker.outline", "docker.cs_outline_desc"))
                    .clicked()
                {
                    app.apply_color_style(i, true);
                }
                if ui
                    .small_button("x")
                    .rich_tip(keyed("docker.cs_delete"))
                    .clicked()
                {
                    remove = Some(i);
                }
            });
        }
    }
    if let Some((i, c)) = edited {
        let old = st[i].color;
        st[i].color = c;
        app.change_color_styles(Change {
            styles: st,
            pairs: vec![(old, c)],
        });
    } else if renamed {
        app.run(Command::SetColorStyles { styles: st });
    } else if let Some(i) = remove {
        app.color_styles_sel.clear();
        app.change_color_styles(cs::delete(styles, &[i]));
    }
}

/// The styles as swatches; a double click fills the selection.
fn swatches(app: &mut App, ui: &mut Ui, styles: &[ColorStyle]) {
    let size = egui::vec2(22.0, 22.0);
    for (harmony, members) in groups(styles) {
        if let Some(h) = &harmony {
            harmony_title(app, ui, h, &members);
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(3.0, 3.0);
            for i in members {
                let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
                let p = ui.painter();
                p.rect_filled(rect, 3.0, c32(styles[i].color));
                let picked = app.color_styles_sel.contains(&i);
                let stroke = if picked {
                    egui::Stroke::new(2.0, Tokens::SELECTION)
                } else {
                    egui::Stroke::new(1.0, Tokens::control_border())
                };
                p.rect_stroke(rect, 3.0, stroke, egui::StrokeKind::Inside);
                let resp = resp.rich_tip_with(|| {
                    format!(
                        "{}\n{}\n{}",
                        styles[i].name,
                        styles[i].color.to_hex(),
                        tr("docker.cs_swatch_desc")
                    )
                });
                if resp.double_clicked() {
                    app.apply_color_style(i, false);
                } else if resp.clicked() {
                    pick(app, ui, i);
                }
            }
        });
    }
}

/// What the picked styles can do: fill, outline, swap, merge, group,
/// ungroup, select their objects, delete.
fn picked_actions(app: &mut App, ui: &mut Ui) {
    let sel = app.color_styles_sel.clone();
    if sel.is_empty() {
        dim(ui, tr("docker.cs_pick_hint"));
        return;
    }
    let styles = app.doc().color_styles.clone();
    dim(
        ui,
        trf("docker.cs_picked", &[("n", &sel.len().to_string())]),
    );
    ui.horizontal_wrapped(|ui| {
        let button = |ui: &mut Ui, key: &str, on: bool| {
            ui.add_enabled(on, crate::ui::btn_icons::Ib::new(key).small())
                .rich_tip_always(keyed(key))
                .clicked()
        };
        if button(ui, "docker.cs_fill_picked", true) {
            app.apply_color_style(sel[0], false);
        }
        if button(ui, "docker.cs_outline_picked", true) {
            app.apply_color_style(sel[0], true);
        }
        if button(ui, "docker.cs_swap", sel.len() == 2) {
            if let Some(c) = cs::swap(&styles, sel[0], sel[1]) {
                app.change_color_styles(c);
            }
        }
        if button(ui, "docker.cs_merge", sel.len() >= 2) {
            if let Some(c) = cs::merge(&styles, &sel) {
                app.color_styles_sel.clear();
                app.change_color_styles(c);
            }
        }
        if button(ui, "docker.cs_group", true) {
            let name = cs::fresh_name(&tr("docker.cs_harmony"), &cs::harmonies(&styles));
            let c = cs::group(&styles, &sel, &name);
            app.change_color_styles(c);
            app.color_styles_sel = cs::members(&app.doc().color_styles, &name);
        }
        let grouped = sel.iter().any(|&i| styles[i].harmony.is_some());
        if button(ui, "docker.cs_ungroup", grouped) {
            app.change_color_styles(cs::ungroup(&styles, &sel));
        }
        if button(ui, "docker.cs_select_objects", true) {
            let n = app.select_color_style_objects(&sel);
            app.status = trf("status.cs_selected", &[("n", &n.to_string())]);
        }
        if button(ui, "docker.cs_delete_picked", true) {
            app.color_styles_sel.clear();
            app.change_color_styles(cs::delete(&styles, &sel));
        }
    });
}

/// The picked styles changed together: the harmony wheel, the rule of
/// a harmony picked whole, and hue, saturation and brightness.
fn adjust(app: &mut App, ui: &mut Ui) {
    let sel = app.color_styles_sel.clone();
    if sel.is_empty() {
        return;
    }
    let styles = app.doc().color_styles.clone();
    let mut a = ui.data(|d| d.get_temp::<Adjust>(adjust_id()).unwrap_or_default());
    let now: Vec<Color> = sel.iter().filter_map(|&i| styles.get(i).map(|s| s.color)).collect();
    if a.pick != sel || a.last != now {
        a = Adjust {
            pick: sel.clone(),
            origin: now.clone(),
            last: now,
            mark: a.mark.take(),
            ..Default::default()
        };
    }
    ui.strong(tr("docker.cs_adjust"));
    let wheel = wheel_response(ui);
    let wheel_started = wheel.drag_started_by(egui::PointerButton::Primary);
    if wheel_started {
        if let Some(pos) = ui.input(|i| i.pointer.press_origin()) {
            let center = wheel.rect.center();
            let radius = wheel_radius(wheel.rect);
            let hit = sel
                .iter()
                .map(|&i| marker(center, radius, styles[i].color))
                .filter(|at| at.distance_sq(pos) <= MARKER_HIT_RADIUS.powi(2))
                .min_by(|a, b| a.distance_sq(pos).total_cmp(&b.distance_sq(pos)));
            a.wheel_drag = Some(WheelDrag::new(
                pos,
                hit.unwrap_or(pos),
                wheel.rect,
                wheel_mode(ui),
            ));
        }
    }
    let mut wheel_changed = false;
    if let Some(drag) = &mut a.wheel_drag {
        if let Some(pos) = wheel.interact_pointer_pos() {
            let before = drag.offset;
            let offset = drag.update(pos, wheel.rect, wheel_mode(ui));
            if offset != before {
                if !drag.moved {
                    // Start from what is visible, including colors clipped by a previous drag.
                    a.origin.clone_from(&a.last);
                    a.slider_origin = HsbOffset {
                        hue: a.hue,
                        saturation: a.sat / 100.0,
                        brightness: a.bright / 100.0,
                    };
                    drag.moved = true;
                }
                a.wheel_offset = offset;
                wheel_changed = true;
            }
        }
    }
    let wheel_stopped = !wheel.dragged() && a.wheel_drag.take().is_some();
    // A harmony picked whole: its rule.
    let whole: Option<String> = styles[sel[0]].harmony.clone().filter(|h| {
        let m = cs::members(&styles, h);
        m.len() == sel.len() && m.iter().all(|i| sel.contains(i))
    });
    if let Some(h) = &whole {
        let mut rule = None;
        egui::ComboBox::from_id_salt("cs_rule")
            .selected_text(tr("docker.cs_rule"))
            .show_ui(ui, |ui| {
                for r in crate::palette::Harmony::ALL {
                    if ui
                        .selectable_label(false, tr(r.key()))
                        .rich_tip_with(|| {
                            format!("{}\n{}", tr(r.key()), tr(&format!("{}_desc", r.key())))
                        })
                        .clicked()
                    {
                        rule = Some(r);
                    }
                }
            })
            .response
            .rich_tip(keyed("docker.cs_rule"));
        if let Some(r) = rule {
            app.change_color_styles(cs::set_rule(&styles, h, r));
            app.color_styles_sel = cs::members(&app.doc().color_styles, h);
        }
    }
    let slider = |ui: &mut Ui, v: &mut f64, range: std::ops::RangeInclusive<f64>, key: &str| {
        let before = *v;
        let r = ui
            .add(egui::Slider::new(v, range).text(tr(key)))
            .rich_tip(keyed(key));
        (r, *v != before)
    };
    let (rh, dh) = slider(ui, &mut a.hue, -180.0..=180.0, "docker.cs_hue");
    let (rs, ds) = slider(ui, &mut a.sat, -100.0..=100.0, "docker.cs_saturation");
    let (rb, db) = slider(ui, &mut a.bright, -100.0..=100.0, "docker.cs_brightness");
    if wheel_started || rh.drag_started() || rs.drag_started() || rb.drag_started() {
        a.mark = Some(app.engine.begin_group());
    }
    if dh || ds || db || wheel_changed {
        let c = cs::adjust_from(
            &styles,
            &sel,
            &a.origin,
            a.hue - a.slider_origin.hue + a.wheel_offset.hue,
            a.sat / 100.0 - a.slider_origin.saturation + a.wheel_offset.saturation,
            a.bright / 100.0 - a.slider_origin.brightness + a.wheel_offset.brightness,
        );
        app.change_color_styles(c);
        let st = &app.doc().color_styles;
        a.last = sel
            .iter()
            .filter_map(|&i| st.get(i).map(|s| s.color))
            .collect();
    }
    if wheel_stopped || rh.drag_stopped() || rs.drag_stopped() || rb.drag_stopped() {
        if let Some(mark) = a.mark.take() {
            app.engine.end_group(mark, "Color Styles");
        }
    }
    paint_wheel(
        ui,
        wheel.rect,
        &app.doc().color_styles,
        &app.color_styles_sel,
    );
    ui.data_mut(|d| d.insert_temp(adjust_id(), a));
}

const MARKER_HIT_RADIUS: f32 = 8.0;
const INNER_SATURATION_RADIUS: f32 = 0.2;
const SATURATION_SPAN: f32 = 1.0 - INNER_SATURATION_RADIUS;

fn wheel_response(ui: &mut Ui) -> Response {
    // A row above the wheel can extend past the visible edge of the docker.
    let visible = ui.available_rect_before_wrap().intersect(ui.clip_rect());
    let width = visible.width().max(0.0);
    let diameter = width.min(260.0);
    let (_, space) = ui.allocate_space(egui::vec2(width, diameter));
    let id = ui.make_persistent_id("harmony_wheel");
    let center = egui::pos2(visible.center().x, space.center().y);
    let rect = Rect::from_center_size(center, Vec2::splat(diameter));
    ui.interact(rect, id, Sense::drag())
        .rich_tip(keyed("docker.cs_wheel"))
}

fn wheel_radius(rect: Rect) -> f32 {
    (rect.width() * 0.5 - MARKER_HIT_RADIUS).max(1.0)
}

fn marker(center: Pos2, radius: f32, color: Color) -> Pos2 {
    let (hue, saturation, _) = color.to_hsb();
    let angle = (hue as f32).to_radians();
    let distance = radius * (INNER_SATURATION_RADIUS + SATURATION_SPAN * saturation as f32);
    center + egui::vec2(angle.cos(), -angle.sin()) * distance
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct HsbOffset {
    hue: f64,
    saturation: f64,
    brightness: f64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum WheelMode {
    Free,
    Saturation,
    Brightness,
}

fn wheel_mode(ui: &Ui) -> WheelMode {
    let mods = ui.input(|i| i.modifiers);
    if mods.shift {
        WheelMode::Brightness
    } else if mods.ctrl {
        WheelMode::Saturation
    } else {
        WheelMode::Free
    }
}

#[derive(Clone, Copy)]
struct WheelPoint {
    hue: f64,
    saturation: f64,
    height: f64,
}

impl WheelPoint {
    fn from_vector(v: Vec2, radius: f32, last_hue: f64) -> Self {
        let distance = v.length();
        Self {
            hue: if distance > f32::EPSILON {
                f64::from((-v.y).atan2(v.x).to_degrees())
            } else {
                last_hue
            },
            saturation: f64::from(
                ((distance / radius - INNER_SATURATION_RADIUS) / SATURATION_SPAN).clamp(0.0, 1.0),
            ),
            height: f64::from(-v.y / radius),
        }
    }
}

/// Each segment of a drag uses one origin. Switching modifiers starts a
/// segment at the previous pointer position with the offsets already applied.
#[derive(Clone)]
struct WheelDrag {
    press: Pos2,
    grabbed: Vec2,
    start: WheelPoint,
    last: WheelPoint,
    base: HsbOffset,
    offset: HsbOffset,
    mode: WheelMode,
    moved: bool,
}

impl WheelDrag {
    fn new(pointer: Pos2, dot: Pos2, rect: Rect, mode: WheelMode) -> Self {
        let grabbed = dot - rect.center();
        let point = WheelPoint::from_vector(grabbed, wheel_radius(rect), 0.0);
        Self {
            press: pointer,
            grabbed,
            start: point,
            last: point,
            base: HsbOffset::default(),
            offset: HsbOffset::default(),
            mode,
            moved: false,
        }
    }

    fn update(&mut self, pointer: Pos2, rect: Rect, mode: WheelMode) -> HsbOffset {
        let point = WheelPoint::from_vector(
            self.grabbed + (pointer - self.press),
            wheel_radius(rect),
            self.last.hue,
        );
        if mode != self.mode {
            self.mode = mode;
            self.start = self.last;
            self.base = self.offset;
        }
        let mut offset = self.base;
        match self.mode {
            WheelMode::Free => {
                offset.hue += point.hue - self.start.hue;
                offset.saturation += point.saturation - self.start.saturation;
            }
            WheelMode::Saturation => offset.saturation += point.saturation - self.start.saturation,
            WheelMode::Brightness => offset.brightness += point.height - self.start.height,
        }
        self.last = point;
        self.offset = offset;
        offset
    }
}

fn paint_wheel(ui: &Ui, rect: Rect, styles: &[ColorStyle], sel: &[usize]) {
    let p = ui.painter();
    let c = rect.center();
    let r = wheel_radius(rect);
    // The ring of hues.
    let n = 72;
    for k in 0..n {
        let a0 = k as f32 / n as f32 * std::f32::consts::TAU;
        let a1 = (k + 1) as f32 / n as f32 * std::f32::consts::TAU;
        let at = |a: f32, rr: f32| c + egui::vec2(a.cos(), -a.sin()) * rr;
        let col = c32(Color::from_hsb(a0.to_degrees() as f64, 1.0, 1.0));
        p.add(egui::Shape::convex_polygon(
            vec![at(a0, r), at(a1, r), at(a1, r * 0.55), at(a0, r * 0.55)],
            col,
            egui::Stroke::NONE,
        ));
    }
    for &i in sel {
        let at = marker(c, r, styles[i].color);
        p.line_segment([c, at], egui::Stroke::new(1.0, Tokens::text_dim()));
        p.circle_filled(at, 5.0, c32(styles[i].color));
        p.circle_stroke(at, 5.0, egui::Stroke::new(1.5, Color32::WHITE));
        p.circle_stroke(at, 6.5, egui::Stroke::new(1.0, Color32::BLACK));
    }
}

/// New gradient: shades of the first picked style (or the Color panel's
/// colour) as a new harmony.
fn gradient_row(app: &mut App, ui: &mut Ui) {
    let id = egui::Id::new("color_styles_gradient");
    let (mut steps, mut spread) = ui.data(|d| d.get_temp::<(usize, f64)>(id).unwrap_or((5, 0.6)));
    ui.horizontal_wrapped(|ui| {
        let base = app
            .color_styles_sel
            .first()
            .and_then(|&i| app.doc().color_styles.get(i).map(|s| s.color))
            .unwrap_or(app.mixer_color);
        if ui
            .ibutton("docker.cs_new_gradient")
            .rich_tip(keyed("docker.cs_new_gradient"))
            .clicked()
        {
            let h = app.add_color_gradient(base, steps, spread);
            app.color_styles_sel = cs::members(&app.doc().color_styles, &h);
            app.status = trf(
                "status.cs_added",
                &[("n", &app.color_styles_sel.len().to_string())],
            );
            ui.data_mut(|d| d.insert_temp(reveal_id(), h));
        }
        crate::ui::tips::tip_over(ui, keyed("docker.cs_steps"), |ui| {
            ui.label(tr("docker.cs_steps"));
            ui.add(egui::DragValue::new(&mut steps).range(2..=20));
        });
        crate::ui::tips::tip_over(ui, keyed("docker.cs_spread"), |ui| {
            ui.label(tr("docker.cs_spread"));
            let mut pct = spread * 100.0;
            ui.add(
                egui::DragValue::new(&mut pct)
                    .range(0.0..=100.0)
                    .suffix("%"),
            );
            spread = pct / 100.0;
        });
    });
    ui.data_mut(|d| d.insert_temp(id, (steps, spread)));
}

/// The harmony rules: the rule of the harmony picked whole, or a new
/// harmony of the picked style's colour (the base colour with none).
fn harmony_editor(app: &mut App, ui: &mut Ui) {
    ui.strong(tr("docker.harmony_editor"));
    ui.horizontal_wrapped(|ui| {
        for h in crate::palette::Harmony::ALL {
            if ui
                .ibutton(h.key())
                .rich_tip_with(|| format!("{}\n{}", tr(h.key()), tr(&format!("{}_desc", h.key()))))
                .clicked()
            {
                // A harmony picked whole takes the rule (#6024); else a
                // new harmony round the picked style's colour, or the
                // base colour when no style is picked.
                let st = app.doc().color_styles.clone();
                let sel = app.color_styles_sel.clone();
                let whole = sel.first().and_then(|&i| st.get(i)).and_then(|s| s.harmony.clone()).filter(|h| {
                    let m = cs::members(&st, h);
                    m.len() == sel.len() && m.iter().all(|i| sel.contains(i))
                });
                let name = if let Some(hn) = whole {
                    app.change_color_styles(cs::set_rule(&st, &hn, h));
                    hn
                } else if sel.len() > 1 {
                    // Several styles picked, not one harmony: they take
                    // the rule as a harmony of their own (#6117).
                    let c = cs::rule_on(&st, &sel, &tr(h.key()), h);
                    let name = sel
                        .iter()
                        .filter_map(|&i| st.get(i))
                        .find_map(|s| {
                            c.styles
                                .iter()
                                .find(|n| n.name == s.name)
                                .and_then(|n| n.harmony.clone())
                        })
                        .unwrap_or_default();
                    app.change_color_styles(c);
                    name
                } else {
                    let base = sel.first().and_then(|&i| st.get(i)).map_or(app.mixer_color, |s| s.color);
                    let c = cs::new_harmony(&st, &tr(h.key()), h.colors(base));
                    let name = c.styles.last().and_then(|s| s.harmony.clone()).unwrap_or_default();
                    app.run(Command::SetColorStyles { styles: c.styles });
                    let n = cs::members(&app.doc().color_styles, &name).len();
                    app.status = trf("status.cs_added", &[("n", &n.to_string())]);
                    name
                };
                ui.data_mut(|d| d.insert_temp(reveal_id(), name.clone()));
                app.color_styles_sel = cs::members(&app.doc().color_styles, &name);
            }
        }
    });
    ui.horizontal(|ui| {
        ui.label(tr("docker.base_color"));
        let mut c = app.mixer_color;
        if crate::ui::color_picker::color_button(ui, &mut c) {
            app.mixer_color = c;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(ctx: &egui::Context, app: &mut App) {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(400.0, 900.0),
            )),
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| show(app, ui));
        out.textures_delta.clear();
    }

    fn adjust_frame(
        ctx: &egui::Context,
        app: &mut App,
        modifiers: egui::Modifiers,
        events: Vec<egui::Event>,
    ) -> Rect {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(800.0, 600.0))),
            events: std::iter::once(egui::Event::ModifiersChanged(modifiers))
                .chain(events)
                .collect(),
            ..Default::default()
        };
        let mut wheel_id = None;
        ctx.run_ui(input, |ui| {
            ui.set_width(360.0);
            wheel_id = Some(ui.make_persistent_id("harmony_wheel"));
            adjust(app, ui);
        })
        .textures_delta
        .clear();
        ctx.read_response(wheel_id.unwrap()).unwrap().rect
    }

    fn pointer_button(pos: Pos2, pressed: bool, modifiers: egui::Modifiers) -> egui::Event {
        egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers,
        }
    }

    fn harmony_styles() -> Vec<ColorStyle> {
        [(0.0, 0.45, 0.5), (120.0, 0.6, 0.6), (240.0, 0.65, 0.7)]
            .into_iter()
            .enumerate()
            .map(|(i, (hue, saturation, brightness))| ColorStyle {
                name: format!("Style {i}"),
                color: Color::from_hsb(hue, saturation, brightness),
                harmony: (i < 2).then(|| "Harmony".to_string()),
            })
            .collect()
    }

    #[test]
    fn harmony_wheel_scales_and_centers_in_the_visible_panel() {
        for (width, diameter) in [(190.0, 190.0), (360.0, 260.0)] {
            let ctx = crate::theme::ui_context();
            ctx.run_ui(egui::RawInput::default(), |ui| {
                // An earlier row may have made the layout wider than what can be shown.
                ui.set_width(400.0);
                let clip = Rect::from_min_size(ui.min_rect().min, egui::vec2(width, 600.0));
                ui.set_clip_rect(clip);
                let wheel = wheel_response(ui).rect;
                assert!(
                    (wheel.width() - diameter).abs() < 0.1,
                    "{clip:?}, {wheel:?}"
                );
                assert!((wheel.center().x - clip.center().x).abs() < 0.1);
            })
            .textures_delta
            .clear();
        }
    }

    #[test]
    fn harmony_wheel_drag_changes_the_selected_styles_in_one_undo_step() {
        for (mods, hue, sat, bright) in [
            (egui::Modifiers::NONE, 30.0, -0.2, 0.0),
            (egui::Modifiers::CTRL, 0.0, -0.2, 0.0),
            (egui::Modifiers::SHIFT, 0.0, 0.0, 0.2),
        ] {
            let mut app = App::headless();
            let styles = harmony_styles();
            app.run(Command::SetColorStyles {
                styles: styles.clone(),
            });
            app.color_styles_sel = vec![0, 1];
            let ctx = crate::theme::ui_context();
            let frame = |app: &mut App, events| adjust_frame(&ctx, app, mods, events);
            let wheel = frame(&mut app, vec![]);
            let center = wheel.center();
            let radius = wheel_radius(wheel);
            let color = styles[0].color;
            let (h, s, b) = color.to_hsb();
            let dot = marker(center, radius, color);
            let grab = egui::vec2(2.0, 3.0);
            let press = dot + grab;
            let end = if mods.shift {
                press - egui::vec2(0.1 * radius, 0.2 * radius)
            } else {
                marker(center, radius, Color::from_hsb(h + 30.0, s - 0.2, b)) + grab
            };
            let undo_before = app.engine.undo_len();
            frame(&mut app, vec![egui::Event::PointerMoved(press)]);
            frame(&mut app, vec![pointer_button(press, true, mods)]);
            assert_eq!(app.doc().color_styles, styles);

            for t in [0.5, 1.0, 0.0, 1.0] {
                let pos = press + (end - press) * t;
                frame(&mut app, vec![egui::Event::PointerMoved(pos)]);
                if t == 0.0 {
                    assert_eq!(app.doc().color_styles, styles);
                }
            }
            frame(&mut app, vec![pointer_button(end, false, mods)]);
            assert_eq!(app.doc().color_styles[2], styles[2]);
            for (original, changed) in styles[..2].iter().zip(&app.doc().color_styles[..2]) {
                let (h0, s0, b0) = original.color.to_hsb();
                let (h1, s1, b1) = changed.color.to_hsb();
                assert!((h1 - h0 - hue).abs() < 0.001, "{mods:?}: hue {h0} -> {h1}");
                assert!(
                    (s1 - s0 - sat).abs() < 0.001,
                    "{mods:?}: saturation {s0} -> {s1}"
                );
                assert!(
                    (b1 - b0 - bright).abs() < 0.001,
                    "{mods:?}: brightness {b0} -> {b1}"
                );
            }
            assert_eq!(app.engine.undo_len(), undo_before + 1);
            app.undo();
            assert_eq!(app.doc().color_styles, styles);
        }
    }

    #[test]
    fn harmony_wheel_switching_modifiers_preserves_the_current_offsets() {
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::splat(216.0));
        let press = rect.center() + egui::vec2(50.0, 0.0);
        let mut drag = WheelDrag::new(press, press, rect, WheelMode::Free);
        let pos = press + egui::vec2(0.0, -30.0);
        let free = drag.update(pos, rect, WheelMode::Free);
        assert_eq!(drag.update(pos, rect, WheelMode::Saturation), free);
        let sat = drag.update(pos + egui::vec2(10.0, 0.0), rect, WheelMode::Saturation);
        assert_eq!(sat.hue, free.hue);
        assert!(sat.saturation > free.saturation);
        assert_eq!(sat.brightness, free.brightness);
    }

    /// The panel draws its views, a harmony picked whole (with its rule
    /// list and the wheel) and a loose pick, without changing anything.
    #[test]
    fn the_panel_draws_every_view_and_pick() {
        let mut app = App::headless();
        let style = |n: &str, c: Color, h: Option<&str>| ColorStyle {
            name: n.into(),
            color: c,
            harmony: h.map(|s| s.to_string()),
        };
        let styles = vec![
            style("A", Color::rgb8(200, 0, 0), None),
            style("B", Color::cmyk_pct(0.0, 50.0, 100.0, 0.0), Some("H")),
            style("C", Color::rgb8(0, 0, 200), Some("H")),
        ];
        app.run(Command::SetColorStyles {
            styles: styles.clone(),
        });
        let ctx = crate::theme::ui_context();
        for view in [View::List, View::Swatches] {
            ctx.data_mut(|d| d.insert_temp(view_id(), view));
            for pick in [vec![], vec![1, 2], vec![0, 2]] {
                app.color_styles_sel = pick.clone();
                frame(&ctx, &mut app);
                frame(&ctx, &mut app);
                assert_eq!(app.color_styles_sel, pick);
            }
        }
        assert_eq!(app.doc().color_styles, styles);
        assert_eq!(groups(&styles), vec![(None, vec![0]), (Some("H".into()), vec![1, 2])]);
    }
}
