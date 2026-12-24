//! The Pluma brand mark: the app icon (René Descartes, `assets/app-icon/`, see its
//! README). It is drawn at the size it is shown, so it stays crisp from the 18 pt app-bar mark to
//! the About box.

use egui::{Color32, Context, Rect, TextureHandle, Ui, pos2};

/// The icon at `points`, made once per size and kept in the context.
fn texture(ctx: &Context, points: f32) -> Option<TextureHandle> {
    nodalia_app_icon::texture(ctx, &nodalia_app_icon::apps::PLUMA, nodalia_app_icon::Style::Face, points)
}

/// Paint the mark into `r` (square).
pub fn paint_mark(ui: &Ui, r: Rect) {
    paint_mark_on(ui.painter(), r);
}

/// [`paint_mark`] with a painter (the creator suite's Home screen hands one over).
pub fn paint_mark_on(painter: &egui::Painter, r: Rect) {
    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    if let Some(texture) = texture(painter.ctx(), r.width()) {
        painter.image(texture.id(), r, uv, Color32::WHITE);
    }
}

/// The app-bar mark's texture id (tests: find the painted marks among the shapes).
#[cfg(test)]
pub fn texture_id(ctx: &Context) -> egui::TextureId {
    texture(ctx, 18.0).unwrap().id()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PlumaApp;

    #[test]
    fn the_icon_is_drawn_at_the_size_it_is_shown() {
        let ctx = Context::default();
        for points in [20.0, 96.0] {
            assert_eq!(texture(&ctx, points).map(|t| t.size()), Some([points as usize; 2]));
        }
    }

    #[test]
    fn the_app_bar_paints_the_icon_from_one_cached_texture() {
        let ctx = Context::default();
        crate::theme::install_fonts(&ctx);
        let mut app = PlumaApp::new(pluma_engine::Session::new(), Default::default());
        // The system title bar hides the in-app mark (the OS draws its own icon), so paint the
        // app-drawn bar here.
        app.custom_titlebar = true;
        let mut frame = || {
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| crate::chrome::app_bar(&mut app, ui));
            let uploads = out.textures_delta.set.values().flat_map(|d| d.iter()).filter(|d| d.image.size() == [18, 18]).count();
            out.textures_delta.clear();
            let marks: Vec<Rect> = out
                .shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Mesh(m) if m.texture_id == texture_id(&ctx) => Some(m.calc_bounds()),
                    _ => None,
                })
                .collect();
            (uploads, marks)
        };
        let (uploads, marks) = frame();
        assert_eq!(uploads, 1);
        assert_eq!(marks.len(), 1);
        assert_eq!(marks[0].size(), egui::vec2(18.0, 18.0));
        // Later frames reuse the texture.
        let (uploads, marks) = frame();
        assert_eq!((uploads, marks.len()), (0, 1));
    }
}
