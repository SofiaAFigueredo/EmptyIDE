//! A marca do EmptyIDE: o conjunto vazio (∅), desenhado pelo próprio app para ficar nítido em qualquer
//! tamanho, o piloto e o ícone da janela.

use eframe::egui::{self, Color32, Painter, Rect, Stroke, vec2};

#[derive(Clone, Copy, Debug)]
pub enum Pose {
    /// Sentado, digitando no notebook, com o terminal ao lado.
    Coding,
    /// Sentado com o notebook, pensando.
    Thinking,
}

impl Pose {
    fn name(self) -> &'static str {
        match self {
            Pose::Coding => "coding",
            Pose::Thinking => "laptop",
        }
    }

    fn png(self) -> &'static [u8] {
        match self {
            Pose::Coding => include_bytes!("../../assets/coding.png"),
            Pose::Thinking => include_bytes!("../../assets/laptop.png"),
        }
    }
}

const ICON: &[u8] = include_bytes!("../../assets/app-icon.png");

/// O ícone da janela.
pub fn icon() -> egui::IconData {
    eframe::icon_data::from_png_bytes(ICON).unwrap_or_default()
}

/// Desenha o ∅ no centro de `rect`.
pub fn logo(p: &Painter, rect: Rect, color: Color32) {
    let (center, side) = (rect.center(), rect.size().min_elem());
    let (radius, width) = (side * 0.34, side * 0.1);
    let stroke = Stroke::new(width, color);
    p.circle_stroke(center, radius, stroke);
    let arm = vec2(radius, -radius) * 1.1;
    p.line_segment([center - arm, center + arm], stroke);
    for end in [center - arm, center + arm] {
        p.circle_filled(end, width / 2.0, color);
    }
}

/// A textura de uma pose: criada na primeira vez e reaproveitada.
fn texture(ctx: &egui::Context, pose: Pose) -> egui::TextureHandle {
    let id = egui::Id::unique(("pilot", pose.name()));
    if let Some(texture) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return texture;
    }
    let image = eframe::icon_data::from_png_bytes(pose.png()).unwrap_or_default();
    let size = [image.width as usize, image.height as usize];
    let image = egui::ColorImage::from_rgba_unmultiplied(size, &image.rgba);
    // Com mipmaps o desenho não serrilha quando reduzido.
    let options = egui::TextureOptions { mipmap_mode: Some(egui::TextureFilter::Linear), ..egui::TextureOptions::LINEAR };
    let texture = ctx.load_texture(pose.name(), image, options);
    ctx.data_mut(|d| d.insert_temp(id, texture.clone()));
    texture
}

/// Desenha o piloto com `height` de altura.
pub fn pilot(ui: &mut egui::Ui, pose: Pose, height: f32) {
    let texture = texture(ui.ctx(), pose);
    let [w, h] = texture.size();
    let size = vec2(height * w as f32 / h.max(1) as f32, height);
    ui.add(egui::Image::new((texture.id(), size)).alt_text("Piloto do EmptyIDE"));
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_window_icon_decodes() {
        assert_eq!(super::icon().width, 256);
    }

    #[test]
    fn the_pilot_images_decode() {
        for pose in [super::Pose::Coding, super::Pose::Thinking] {
            let image = eframe::icon_data::from_png_bytes(pose.png()).unwrap();
            assert_eq!(image.height, 480, "{pose:?}");
            assert_eq!(image.rgba[3], 0, "{pose:?}: o canto precisa ser transparente");
        }
    }
}
