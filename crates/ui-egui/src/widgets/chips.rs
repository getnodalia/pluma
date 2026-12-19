use super::drag::{PanelDrag, drag_source};
use nodalia_theme::creator::color_pair as pair;

use super::{Color32, Paint, Rect, Response, Sense, Stroke, StrokeKind, Tokens, Ui, Vec2, icons, pos2, vec2};

/// Draw a paint preview (swatch chip) into `rect`.
pub fn paint_chip(ui: &Ui, rect: Rect, paint: &Paint) {
    let p = ui.painter();
    match paint {
        Paint::None => {
            p.rect_filled(rect, 0.0, Color32::WHITE);
            p.line_segment([rect.left_bottom(), rect.right_top()], Stroke::new(1.6, Color32::from_rgb(0xe0, 0x20, 0x20)));
        }
        Paint::Solid { color, .. } => {
            let [r, g, b, _] = color.to_rgba8(1.0);
            p.rect_filled(rect, 0.0, Color32::from_rgb(r, g, b));
        }
        Paint::Gradient(gp) => gradient_chip(ui, rect, gp),
        Paint::Pattern { .. } => {
            p.rect_filled(rect, 0.0, Color32::from_gray(200));
            for i in 0..4 {
                let x = rect.left() + rect.width() * i as f32 / 4.0;
                p.line_segment([pos2(x, rect.bottom()), pos2(x + rect.width() / 4.0, rect.top())], Stroke::new(1.0, Color32::from_gray(90)));
            }
        }
    }
}

/// Draw a gradient preview into `rect`, laid out as the gradient would be on an object of that
/// shape: linear along its angle, radial from the centre, freeform from its colour points. The
/// rect is rounded to whole pixels, as filled rectangles are when drawn, so the chip lines up with
/// a colour chip beside it (#3826).
pub fn gradient_chip(ui: &Ui, rect: Rect, gradient: &pluma_color::GradientPaint) {
    let rect = egui::emath::GuiRounding::round_to_pixels(rect, ui.pixels_per_point());
    if !(rect.width() > 0.0 && rect.height() > 0.0) {
        return;
    }
    let (cols, rows) = chip_grid(&gradient.gradient, rect.width(), rect.height());
    let colors = gradient_chip_colors(gradient, rect.width(), rect.height(), cols, rows);
    // Stops below full opacity show a checkerboard through them.
    if colors.iter().any(|c| c.a() < u8::MAX) {
        checkerboard(ui, rect);
    }
    let mut mesh = egui::Mesh::default();
    for (k, color) in colors.into_iter().enumerate() {
        let (i, j) = (k % (cols + 1), k / (cols + 1));
        let at = pos2(rect.left() + rect.width() * i as f32 / cols as f32, rect.top() + rect.height() * j as f32 / rows as f32);
        mesh.colored_vertex(at, color);
    }
    for j in 0..rows as u32 {
        for i in 0..cols as u32 {
            let v = j * (cols as u32 + 1) + i;
            mesh.add_triangle(v, v + 1, v + cols as u32 + 1);
            mesh.add_triangle(v + 1, v + cols as u32 + 2, v + cols as u32 + 1);
        }
    }
    ui.painter().add(egui::Shape::mesh(mesh));
}

/// Most grid cells across (and down) a chip of a gradient that repeats or reflects.
const SPREAD_CHIP_CELLS: usize = 128;

/// The grid (columns, rows) a `width` x `height` chip of gradient `g` is sampled on: a cell about
/// every 3 points (at most 64 a side, 16 for a freeform gradient, whose sampling is costly per
/// spot; the mesh interpolates between them), and for a gradient that repeats or reflects at
/// least 4 cells a run along each side (at most one a point, and [`SPREAD_CHIP_CELLS`]), so the
/// grid's points do not all fall at the same place in a run and paint the chip one color. For
/// such a gradient a side gets a cell or two more when its points would fall at fewer than three
/// places in a run.
pub(super) fn chip_grid(g: &pluma_color::Gradient, width: f32, height: f32) -> (usize, usize) {
    let freeform = g.kind == pluma_color::GradientKind::Freeform;
    let max = if freeform { 16 } else { 64 };
    let runs = if g.is_spread() { g.repeat_count() as usize } else { 1 };
    let least = if runs > 1 { (4 * runs).min(SPREAD_CHIP_CELLS) } else { 1 };
    let gcd = |mut a: usize, mut b: usize| {
        while b != 0 {
            (a, b) = (b, a % b);
        }
        a
    };
    let side = |len: f32| {
        let mut cells = ((len / 3.0).ceil() as usize).clamp(1, max).max(least.min(len.ceil() as usize));
        // Points `i / cells` of the way along fall at `cells / gcd(cells, runs)` places in a run.
        while runs > 1 && cells / gcd(cells, runs) < 3 {
            cells += 1;
        }
        cells
    };
    (side(width), side(height))
}

/// A white and light gray checkerboard filling `rect`, with cells a quarter of its shorter side
/// (3 to 8 points).
fn checkerboard(ui: &Ui, rect: Rect) {
    let p = ui.painter();
    p.rect_filled(rect, 0.0, Color32::WHITE);
    let cell = (rect.width().min(rect.height()) / 4.0).clamp(3.0, 8.0);
    let cols = (rect.width() / cell).ceil() as usize;
    let rows = (rect.height() / cell).ceil() as usize;
    for j in 0..rows {
        for i in (j % 2..cols).step_by(2) {
            let min = pos2(rect.left() + cell * i as f32, rect.top() + cell * j as f32);
            let square = Rect::from_min_size(min, Vec2::splat(cell)).intersect(rect);
            p.rect_filled(square, 0.0, Color32::from_gray(204));
        }
    }
}

/// The colours at the `(cols + 1) x (rows + 1)` grid points (row by row) of a `width` x `height`
/// chip showing `gp` as it would look on an object of that size, with the gradient's opacity as
/// their alpha.
pub(super) fn gradient_chip_colors(gp: &pluma_color::GradientPaint, width: f32, height: f32, cols: usize, rows: usize) -> Vec<Color32> {
    use pluma_color::{GradientGeom, GradientKind};
    let b = pluma_geom::kurbo::Rect::new(0.0, 0.0, width as f64, height as f64);
    let rgba = |(c, a): (pluma_color::Color, f32)| {
        let [r, g, b, a] = c.to_rgba8(if a.is_finite() { a } else { 1.0 });
        Color32::from_rgba_unmultiplied(r, g, b, a)
    };
    let at = |k: usize| {
        let (i, j) = (k % (cols + 1), k / (cols + 1));
        pluma_geom::kurbo::Point::new(b.width() * i as f64 / cols as f64, b.height() * j as f64 / rows as f64)
    };
    let n = (cols + 1) * (rows + 1);
    if gp.gradient.kind == GradientKind::Freeform {
        let Some(painted) = pluma_color::freeform::painted_box(b) else { return vec![Color32::TRANSPARENT; n] };
        let field = gp.freeform_on(painted).model_field(pluma_color::freeform::spread_scale(painted));
        return (0..n)
            .map(|k| {
                let ([r, g, b], a) = field.display_sample(at(k));
                let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
                Color32::from_rgba_unmultiplied(q(r), q(g), q(b), q(if a.is_finite() { a } else { 1.0 }))
            })
            .collect();
    }
    // A placed gradient keeps its direction; a fresh one is fitted to the chip at its angle.
    let angle = gp.geom.map_or(gp.angle, |g| g.angle_deg());
    let mut geom = GradientGeom::fit(gp.gradient.kind, b, if angle.is_finite() { angle } else { 0.0 });
    // A mirrored conic's chip turns the way the gradient does on its object.
    if gp.gradient.kind == GradientKind::Conic && gp.geom.is_some_and(|g| g.is_mirrored()) {
        geom.aspect = -1.0;
    }
    (0..n)
        .map(|k| {
            let t = gp.gradient.spread_param(geom.param_at(gp.gradient.kind, at(k))).clamp(0.0, 1.0) as f32;
            rgba(gp.gradient.sample(t))
        })
        .collect()
}

/// A Fill chip of `paint` into `rect` or, with `ring`, a Stroke chip: a frame `ring` wide round a
/// panel-coloured hole (returned; the whole chip for fills). A selection whose paints differ
/// (`mixed`) shows a white chip with a "?" (in the hole for strokes).
pub fn proxy_chip(ui: &Ui, rect: Rect, paint: &Paint, mixed: bool, ring: Option<f32>) -> Rect {
    let t = Tokens::get(ui.ctx());
    if t.nodalia {
        return round_chip(ui, rect, paint, mixed, ring);
    }
    if mixed {
        ui.painter().rect_filled(rect, 0.0, Color32::WHITE);
    } else {
        paint_chip(ui, rect, paint);
    }
    let (hole, mark) = match ring {
        Some(w) => {
            let inner = rect.shrink(w);
            ui.painter().rect_filled(inner, 0.0, t.panel);
            (inner, t.text_strong)
        }
        None => (rect, Color32::BLACK),
    };
    if mixed {
        ui.painter().text(hole.center(), egui::Align2::CENTER_CENTER, "?", egui::FontId::proportional(hole.height() * 0.8), mark);
    }
    hole
}

/// The inks the creator suite's round colour chips are drawn with, on the panel colour.
pub(crate) fn pair_inks(t: &Tokens) -> pair::Inks {
    pair::Inks { ground: t.panel, rim_light: t.text.gamma_multiply(0.9), rim_dark: t.input_border, ink: t.icon, ink_hot: t.text, hover: t.hover }
}

/// [`proxy_chip`] in the Nodalia scheme: the creator suite's round chip (`nodalia_theme`'s
/// `creator::color_pair`, the one Lienzo's foreground and background are), a disc for a fill and a
/// ring `ring` wide for a stroke, with its rims. Returns the square inside the ring's opening (the
/// whole chip for a disc). Nothing is painted outside the chip's own shape.
fn round_chip(ui: &Ui, rect: Rect, paint: &Paint, mixed: bool, ring: Option<f32>) -> Rect {
    let t = Tokens::get(ui.ctx());
    let inks = pair_inks(&t);
    let p = ui.painter();
    // A square chip is asked for; a wider rect gets the disc at its centre.
    let side = rect.width().min(rect.height());
    let rect = Rect::from_center_size(rect.center(), Vec2::splat(side));
    let hole = ring.map_or(0.0, |w| pair::hole(rect, w));
    let opening = if hole > 0.0 { Rect::from_center_size(rect.center(), Vec2::splat(hole * 2.0)) } else { rect };
    if mixed {
        pair::solid(p, &inks, rect, hole, Color32::WHITE);
        let mark = if hole > 0.0 { t.text_strong } else { Color32::BLACK };
        let size = if hole > 0.0 { hole * 1.6 } else { side * 0.7 };
        p.text(rect.center(), egui::Align2::CENTER_CENTER, "?", egui::FontId::proportional(size), mark);
        return opening;
    }
    match paint {
        Paint::None => {
            pair::solid(p, &inks, rect, hole, Color32::WHITE);
            pair::slash(p, rect);
        }
        Paint::Solid { color, .. } => {
            let [r, g, b, _] = color.to_rgba8(1.0);
            pair::solid(p, &inks, rect, hole, Color32::from_rgb(r, g, b));
        }
        Paint::Gradient(gp) => {
            let (cols, rows) = chip_grid(&gp.gradient, side, side);
            let colors = gradient_chip_colors(gp, side, side, cols, rows);
            if colors.iter().any(|c| c.a() < u8::MAX) {
                pair::checker(p, rect, hole);
            }
            pair::sampled(p, rect, hole, |u| grid_color(&colors, cols, rows, u));
            pair::rims(p, &inks, rect, hole);
        }
        Paint::Pattern { .. } => {
            pair::solid(p, &inks, rect, hole, Color32::from_gray(200));
            // The square chip's hatching, each line cut to the disc; the rims cover a ring's
            // opening again.
            let (c, r) = (rect.center(), side / 2.0 - 1.0);
            for i in -1..4 {
                let x = rect.left() + side * (i as f32 + 0.5) / 4.0;
                if let Some(chord) = chord(c, r, pos2(x, rect.bottom()), pos2(x + side / 4.0, rect.top())) {
                    p.line_segment(chord, Stroke::new(1.0, Color32::from_gray(90)));
                }
            }
            pair::rims(p, &inks, rect, hole);
        }
    }
    opening
}

/// The colour at `u` (a point of the unit square) of a chip sampled at the `(cols + 1) x
/// (rows + 1)` grid points `colors`, row by row: blended from the four grid points round it, so
/// points at one distance along a gradient get one colour.
fn grid_color(colors: &[Color32], cols: usize, rows: usize, u: Vec2) -> Color32 {
    // A cell index and the fraction across it; both stay inside the grid for any `v`.
    let at = |v: f32, n: usize| {
        let x = if v.is_finite() { v.clamp(0.0, 1.0) * n as f32 } else { 0.0 };
        let cell = (x.floor() as usize).min(n.saturating_sub(1));
        (cell, (x - cell as f32).clamp(0.0, 1.0))
    };
    let ((cx, fx), (cy, fy)) = (at(u.x, cols), at(u.y, rows));
    let get = |x: usize, y: usize| colors.get(y.min(rows) * (cols + 1) + x.min(cols)).copied().unwrap_or(Color32::TRANSPARENT);
    let (top, bottom) = (get(cx, cy).lerp_to_gamma(get(cx + 1, cy), fx), get(cx, cy + 1).lerp_to_gamma(get(cx + 1, cy + 1), fx));
    top.lerp_to_gamma(bottom, fy)
}

/// The part of the line through `a` and `b` inside the circle of radius `r` about `c`.
fn chord(c: egui::Pos2, r: f32, a: egui::Pos2, b: egui::Pos2) -> Option<[egui::Pos2; 2]> {
    let d = b - a;
    let len = d.length();
    if !(len > 0.0 && r > 0.0) {
        return None;
    }
    let d = d / len;
    let along = (c - a).dot(d);
    let foot = a + d * along;
    let off = (foot - c).length();
    if off >= r {
        return None;
    }
    let half = (r * r - off * off).sqrt();
    Some([foot - d * half, foot + d * half])
}

/// A chip that opens something (the Control bar's and Properties' Fill/Stroke chips, the Control
/// bar's Style picker): `draw` paints the `size`-square chip, which gets a frame, and with
/// `chevron` a chevron follows it.
pub fn chip_button(ui: &mut Ui, size: f32, chevron: bool, draw: impl FnOnce(&Ui, Rect)) -> Response {
    chip_button_named(ui, size, chevron, "", draw)
}

/// [`chip_button`] with the tool tip `tip`, which screen readers also call it (none when empty).
pub fn chip_button_named(ui: &mut Ui, size: f32, chevron: bool, tip: &str, draw: impl FnOnce(&Ui, Rect)) -> Response {
    chip_button_framed(ui, size, chevron, tip, true, draw)
}

/// A [`chip_button_named`] whose chip is a paint ([`proxy_chip`]): in the Nodalia scheme that chip
/// is round and carries its own rims, so it gets no square frame.
pub fn paint_chip_button(ui: &mut Ui, size: f32, chevron: bool, tip: &str, draw: impl FnOnce(&Ui, Rect)) -> Response {
    let framed = !Tokens::get(ui.ctx()).nodalia;
    chip_button_framed(ui, size, chevron, tip, framed, draw)
}

fn chip_button_framed(ui: &mut Ui, size: f32, chevron: bool, tip: &str, framed: bool, draw: impl FnOnce(&Ui, Rect)) -> Response {
    let t = Tokens::get(ui.ctx());
    let (r, resp) = ui.allocate_exact_size(vec2(if chevron { size + 16.0 } else { size }, size), Sense::click());
    let chip = Rect::from_min_size(r.min, vec2(size, size)).shrink(2.0);
    draw(ui, chip);
    if framed {
        ui.painter().rect_stroke(chip, 0.0, Stroke::new(1.0, t.input_border), StrokeKind::Outside);
    }
    if chevron {
        icons::paint(ui, "chevron-down", Rect::from_center_size(pos2(chip.right() + 9.0, r.center().y), vec2(12.0, 12.0)), t.text_dim);
    }
    if tip.is_empty() {
        return resp;
    }
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), tl!(tip)));
    resp.on_hover_text(tl!(tip))
}

/// What the user did on a [`fill_stroke_proxy`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProxyClicks {
    pub fill: bool,
    pub stroke: bool,
    pub swap: bool,
    pub default: bool,
    /// Double-clicked a square: open the Color Picker for it (`true` = the stroke).
    pub pick: Option<bool>,
    /// A paint dragged from the other proxy (or a swatch) dropped on the fill square.
    pub dropped_fill: Option<serde_json::Value>,
    /// A paint dropped on the stroke square.
    pub dropped_stroke: Option<serde_json::Value>,
}

/// Where a [`fill_stroke_proxy`] is drawn, which decides how its two chips lie.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ProxyPlace {
    /// In a panel, in a square this many points a side: the chips at opposite corners.
    Panel(f32),
    /// At the foot of the toolbar, which has one column of tools or `two`. In the Nodalia scheme
    /// the chips are stacked in one column and side by side in two, as Lienzo's are.
    Toolbar { two: bool },
}

/// The Fill/Stroke proxy pair. In the Nodalia scheme they are the creator suite's round chips, a
/// disc for the fill and a ring for the stroke, drawn by the code that draws Lienzo's foreground
/// and background; in the other schemes two overlapping squares. `mixed` (fill, stroke) draws a
/// "?" chip for a selection whose objects differ.
pub fn fill_stroke_proxy(ui: &mut Ui, fill: &Paint, stroke: &Paint, mixed: (bool, bool), fill_active: bool, place: ProxyPlace) -> ProxyClicks {
    let t = Tokens::get(ui.ctx());
    let inks = pair_inks(&t);
    // The chips' rectangles, the stroke's ring width, and whether Switch is the suite's curve.
    let (layout, ring, curve) = match place {
        ProxyPlace::Toolbar { two } if t.nodalia => {
            let arrangement = if two { pair::Arrangement::Side } else { pair::Arrangement::Stacked };
            let (rect, _) = ui.allocate_exact_size(pair::size(arrangement), Sense::hover());
            (pair::layout(rect, arrangement), pair::CHIP * 0.28, true)
        }
        _ => {
            let size = match place {
                ProxyPlace::Panel(size) => size,
                ProxyPlace::Toolbar { two } => {
                    if two {
                        54.0
                    } else {
                        36.0
                    }
                }
            };
            let (rect, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
            (pair::diagonal(rect, size * 0.62), size * 0.62 * 0.28, false)
        }
    };
    let (fill_r, stroke_r, swap_r, def_r) = (layout.front, layout.back, layout.swap, layout.default);
    // The fill is in front, so it is registered last and takes the pointer where the two overlap.
    // Round chips overlap as circles: a pointer on the ring but in a corner of the fill's square
    // is the stroke's.
    let on_stroke_only = t.nodalia
        && ui.input(|i| i.pointer.interact_pos().or(i.pointer.hover_pos())).is_some_and(|p| {
            let inside = |r: Rect| (p - r.center()).length() <= r.width() / 2.0;
            inside(stroke_r) && !inside(fill_r)
        });
    let (stroke_resp, fill_resp) = if on_stroke_only {
        let fill = ui.interact(fill_r, ui.scope_id().with("fill-proxy"), Sense::click_and_drag());
        (ui.interact(stroke_r, ui.scope_id().with("stroke-proxy"), Sense::click_and_drag()), fill)
    } else {
        let stroke = ui.interact(stroke_r, ui.scope_id().with("stroke-proxy"), Sense::click_and_drag());
        (stroke, ui.interact(fill_r, ui.scope_id().with("fill-proxy"), Sense::click_and_drag()))
    };
    let dropped_fill = if mixed.0 { None } else { proxy_paint_drop(ui, &fill_resp) };
    let dropped_stroke = if mixed.1 { None } else { proxy_paint_drop(ui, &stroke_resp) };
    // A proxy drags its paint (onto the Swatches panel or art), unless it shows "?".
    for (resp, paint, mixed) in [(&fill_resp, fill, mixed.0), (&stroke_resp, stroke, mixed.1)] {
        if !mixed {
            drag_source(ui, resp, || PanelDrag::paint(paint.clone()));
        }
    }
    let draw_fill = |ui: &Ui, over: bool| {
        if t.nodalia {
            if over {
                pair::lift(ui.painter(), &inks, fill_r);
            }
            proxy_chip(ui, fill_r, fill, mixed.0, None);
            return;
        }
        proxy_chip(ui, fill_r, fill, mixed.0, None);
        ui.painter().rect_stroke(fill_r, 0.0, Stroke::new(1.0, Color32::from_gray(20)), StrokeKind::Inside);
        ui.painter().rect_stroke(fill_r.expand(1.0), 0.0, Stroke::new(1.0, Color32::from_gray(150)), StrokeKind::Outside);
    };
    let draw_stroke = |ui: &Ui, over: bool| {
        if t.nodalia {
            if over {
                pair::lift(ui.painter(), &inks, stroke_r);
            }
            proxy_chip(ui, stroke_r, stroke, mixed.1, Some(ring));
            return;
        }
        let inner = proxy_chip(ui, stroke_r, stroke, mixed.1, Some(ring));
        ui.painter().rect_stroke(stroke_r, 0.0, Stroke::new(1.0, Color32::from_gray(20)), StrokeKind::Inside);
        ui.painter().rect_stroke(inner, 0.0, Stroke::new(1.0, Color32::from_gray(20)), StrokeKind::Outside);
        ui.painter().rect_stroke(stroke_r.expand(1.0), 0.0, Stroke::new(1.0, Color32::from_gray(150)), StrokeKind::Outside);
    };
    if fill_active {
        draw_stroke(ui, false);
        draw_fill(ui, true);
    } else {
        draw_fill(ui, false);
        draw_stroke(ui, true);
    }
    // Swap and default: the suite's curve and dots under the toolbar's chips, mini buttons at the
    // square's free corners (top right, bottom left) in a panel.
    let swap = ui.interact(swap_r, ui.scope_id().with("swap-proxy"), Sense::click());
    let def = ui.interact(def_r, ui.scope_id().with("default-proxy"), Sense::click());
    if curve {
        pair::swap_curve(ui.painter(), &inks, swap_r, swap.hovered());
    } else {
        icons::paint(ui, "dc-swap", swap_r.shrink(1.0), if swap.hovered() { t.text } else { t.icon });
    }
    if t.nodalia {
        // The default paints: a white fill over a black stroke.
        pair::default_dots(ui.painter(), &inks, def_r, curve && def.hovered(), Color32::WHITE, Color32::BLACK);
    } else {
        let size = def_r.width() / 0.3;
        let a = Rect::from_min_size(def_r.min + vec2(1.0, 1.0), Vec2::splat(size * 0.14));
        let b = Rect::from_min_size(def_r.min + vec2(size * 0.1, size * 0.1), Vec2::splat(size * 0.14));
        ui.painter().rect_filled(b, 0.0, Color32::BLACK);
        ui.painter().rect_stroke(b, 0.0, Stroke::new(1.0, Color32::WHITE), StrokeKind::Inside);
        ui.painter().rect_filled(a, 0.0, Color32::WHITE);
        ui.painter().rect_stroke(a, 0.0, Stroke::new(1.0, Color32::BLACK), StrokeKind::Inside);
    }
    let pick = if fill_resp.double_clicked() {
        Some(false)
    } else if stroke_resp.double_clicked() {
        Some(true)
    } else {
        None
    };
    let on = ui.is_enabled();
    fill_resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, on, fill_active, tl!("Fill (X), double-click for the Color Picker")));
    stroke_resp
        .widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, on, !fill_active, tl!("Stroke (X), double-click for the Color Picker")));
    swap.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, on, tl!("Swap Fill and Stroke (Shift+X)")));
    def.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, on, tl!("Default Fill and Stroke (D)")));
    ProxyClicks {
        fill: fill_resp.on_hover_text(tl!("Fill (X), double-click for the Color Picker")).clicked(),
        stroke: stroke_resp.on_hover_text(tl!("Stroke (X), double-click for the Color Picker")).clicked(),
        swap: swap.on_hover_text(tl!("Swap Fill and Stroke (Shift+X)")).clicked(),
        default: def.on_hover_text(tl!("Default Fill and Stroke (D)")).clicked(),
        pick,
        dropped_fill,
        dropped_stroke,
    }
}

/// A [`PanelDrag::Paint`] released on a Fill/Stroke proxy square: highlight while held over it.
fn proxy_paint_drop(ui: &Ui, resp: &Response) -> Option<serde_json::Value> {
    if let Some(drag) = resp.dnd_hover_payload::<PanelDrag>()
        && let PanelDrag::Paint { params, .. } = &*drag
        && !params.is_null()
    {
        let t = Tokens::get(ui.ctx());
        if t.nodalia {
            ui.painter().circle_stroke(resp.rect.center(), resp.rect.width() / 2.0 + 1.0, Stroke::new(2.0, t.accent));
        } else {
            ui.painter().rect_stroke(resp.rect, 0.0, Stroke::new(2.0, t.accent), StrokeKind::Outside);
        }
    }
    resp.dnd_release_payload::<PanelDrag>().and_then(|d| {
        let PanelDrag::Paint { params, .. } = &*d else { return None };
        (!params.is_null()).then_some(params.clone())
    })
}

/// One swatch tile (Illustrator: 1 px dark frame, white inset on hover/selection).
pub fn swatch_tile(ui: &Ui, rect: Rect, paint: &Paint, selected: bool, hovered: bool) {
    let t = Tokens::get(ui.ctx());
    paint_chip(ui, rect, paint);
    ui.painter().rect_stroke(rect, 0.0, Stroke::new(1.0, t.border), StrokeKind::Inside);
    if selected || hovered {
        ui.painter().rect_stroke(rect.shrink(1.0), 0.0, Stroke::new(1.0, Color32::WHITE), StrokeKind::Inside);
        ui.painter().rect_stroke(rect, 0.0, Stroke::new(1.0, if selected { t.accent } else { t.text }), StrokeKind::Outside);
    }
}

#[cfg(test)]
mod round_chip_tests {
    use super::*;
    use crate::theme::{Accent, Brightness, Scheme};
    use egui::{Event, PointerButton, RawInput};

    const SCREEN: Rect = Rect::from_min_max(egui::Pos2::ZERO, pos2(300.0, 200.0));

    fn nodalia() -> egui::Context {
        let ctx = egui::Context::default();
        crate::theme::apply_with(&ctx, Brightness::Dark, Accent::default(), Scheme::Nodalia);
        ctx
    }

    /// A gradient chip's colour is blended between its grid points: two points at one distance
    /// along the gradient get one colour, whatever cell row they fall in.
    #[test]
    fn a_sampled_chip_blends_between_its_grid_points() {
        let (white, black) = (Color32::WHITE, Color32::BLACK);
        // Three columns by two rows of cells, white to black left to right.
        let row = [white, Color32::from_gray(170), Color32::from_gray(85), black];
        let colors: Vec<Color32> = row.iter().chain(&row).chain(&row).copied().collect();
        let at = |x: f32, y: f32| grid_color(&colors, 3, 2, vec2(x, y));
        assert_eq!(at(0.0, 0.3), white);
        assert_eq!(at(1.0, 0.9), black);
        assert_eq!(at(0.4, 0.1), at(0.4, 0.8), "one distance along the gradient, one colour");
        let mid = at(0.5, 0.5).r();
        assert!((120..=135).contains(&mid), "halfway is mid grey, not the nearest stop: {mid}");
        assert_eq!(at(f32::NAN, f32::INFINITY), at(0.0, 1.0));
        assert_eq!(grid_color(&[], 3, 2, vec2(0.5, 0.5)), Color32::TRANSPARENT);
    }

    /// A patterned stroke keeps its hatching on the ring, so it does not read as a plain grey.
    #[test]
    fn a_patterned_stroke_ring_is_hatched() {
        let ctx = nodalia();
        let paint = Paint::Pattern { pattern: "dots".into(), xf: Default::default() };
        let lines = |ring: Option<f32>| {
            let mut out = ctx.run_ui(RawInput { screen_rect: Some(SCREEN), ..Default::default() }, |ui| {
                proxy_chip(ui, Rect::from_min_size(pos2(20.0, 20.0), vec2(30.0, 30.0)), &paint, false, ring);
            });
            out.textures_delta.clear();
            out.shapes.iter().filter(|s| matches!(s.shape, egui::Shape::LineSegment { .. })).count()
        };
        assert!(lines(None) > 0);
        assert_eq!(lines(Some(8.0)), lines(None));
    }

    /// Where the two round chips' squares overlap, the pointer goes to the chip whose circle it is
    /// on: a click on the stroke's ring beside the fill's disc targets the stroke.
    #[test]
    fn a_click_on_the_ring_beside_the_fill_disc_is_the_strokes() {
        let ctx = nodalia();
        let mut time = 0.0;
        let origin = std::cell::Cell::new(egui::Pos2::ZERO);
        let mut frame = |events: Vec<Event>| {
            time += 1.0 / 60.0;
            let mut clicks = ProxyClicks::default();
            let input = RawInput { screen_rect: Some(SCREEN), events, time: Some(time), ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| {
                origin.set(ui.cursor().min);
                clicks = fill_stroke_proxy(ui, &Paint::None, &Paint::None, (false, false), true, ProxyPlace::Toolbar { two: true });
            });
            out.textures_delta.clear();
            clicks
        };
        frame(vec![]);
        let layout = pair::layout(Rect::from_min_size(origin.get(), pair::size(pair::Arrangement::Side)), pair::Arrangement::Side);
        let inside = |r: Rect, p: egui::Pos2| (p - r.center()).length() <= r.width() / 2.0 - 1.0;
        // A corner of the fill's square that lies on the stroke's ring.
        let corner = (0..30)
            .flat_map(|x| (0..30).map(move |y| (x, y)))
            .map(|(x, y)| layout.front.min + vec2(x as f32 + 0.5, y as f32 + 0.5))
            .find(|&p| inside(layout.back, p) && (p - layout.front.center()).length() > layout.front.width() / 2.0 + 1.0)
            .expect("the chips' squares overlap beside the fill's disc");
        let click = |pos: egui::Pos2, frame: &mut dyn FnMut(Vec<Event>) -> ProxyClicks| {
            frame(vec![Event::PointerMoved(pos)]);
            let press = |pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Default::default() };
            frame(vec![press(true)]);
            frame(vec![press(false)])
        };
        let on_ring = click(corner, &mut frame);
        assert!(on_ring.stroke && !on_ring.fill, "{on_ring:?}");
        let on_disc = click(layout.front.center(), &mut frame);
        assert!(on_disc.fill && !on_disc.stroke, "{on_disc:?}");
    }
}
