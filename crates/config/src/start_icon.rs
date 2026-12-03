//! Start button picture picker: one button per bundled picture, with a small preview.

use eframe::egui;
use tessera_core::StartIcon;

/// The choices in the order shown. The PNGs are the ones the shell draws.
const CHOICES: [(StartIcon, &str, &[u8]); 4] = [
    (StartIcon::Windows, "Windows", include_bytes!("../../shell/assets/windows-11.png")),
    (StartIcon::HiddenT, "Hidden T", include_bytes!("../../shell/assets/start-hidden-t.png")),
    (StartIcon::Cube, "Cube", include_bytes!("../../shell/assets/start-cube.png")),
    (StartIcon::Split, "Split", include_bytes!("../../shell/assets/start-split.png")),
];

/// Preview side in points.
const PREVIEW: f32 = 20.0;

/// The preview texture of `name`, decoded on first use and kept in the context.
fn preview(ctx: &egui::Context, name: &str, png: &[u8]) -> Option<egui::TextureHandle> {
    let id = egui::Id::new(("start_icon_preview", name));
    if let Some(texture) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return Some(texture);
    }
    let icon = eframe::icon_data::from_png_bytes(png).ok()?;
    let image = egui::ColorImage::from_rgba_unmultiplied([icon.width as usize, icon.height as usize], &icon.rgba);
    // Mipmaps keep a 256 px source smooth at preview size.
    let options =
        egui::TextureOptions { mipmap_mode: Some(egui::TextureFilter::Linear), ..egui::TextureOptions::LINEAR };
    let texture = ctx.load_texture(name, image, options);
    ctx.data_mut(|d| d.insert_temp(id, texture.clone()));
    Some(texture)
}

/// A row of selectable previews. Returns true when the choice changed.
pub fn picker(ui: &mut egui::Ui, value: &mut StartIcon) -> bool {
    let mut changed = false;
    ui.horizontal_wrapped(|ui| {
        for (icon, name, png) in &CHOICES {
            let button = match preview(ui.ctx(), name, png) {
                Some(t) => {
                    let image = egui::Image::new((t.id(), egui::Vec2::splat(PREVIEW)));
                    egui::Button::image_and_text(image, *name)
                }
                None => egui::Button::new(*name),
            };
            if ui.add(button.selected(value == icon)).clicked() && value != icon {
                *value = icon.clone();
                changed = true;
            }
        }
    });
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_preview_decodes() {
        for (_, name, png) in &CHOICES {
            let icon = eframe::icon_data::from_png_bytes(png).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert!(icon.width == icon.height && icon.width >= 96, "{name}");
        }
    }

    #[test]
    fn default_is_offered() {
        assert!(CHOICES.iter().any(|c| c.0 == StartIcon::default()));
    }
}
