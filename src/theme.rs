//! Cores e estilo, no padrão escuro moderno do VS Code.

use eframe::egui::{self, Color32, CornerRadius, RichText, Stroke};

/// Fundo do editor.
pub const BG: Color32 = Color32::from_rgb(0x1f, 0x1f, 0x1f);
/// Barras laterais, painel inferior e barra de status.
pub const SIDEBAR: Color32 = Color32::from_rgb(0x18, 0x18, 0x18);
/// Cartões sobre o fundo do editor.
pub const CARD: Color32 = Color32::from_rgb(0x26, 0x26, 0x26);
pub const BORDER: Color32 = Color32::from_rgb(0x2b, 0x2b, 0x2b);
pub const INPUT: Color32 = Color32::from_rgb(0x31, 0x31, 0x31);
pub const HOVER: Color32 = Color32::from_rgb(0x3c, 0x3c, 0x3c);
pub const ACCENT: Color32 = Color32::from_rgb(0x00, 0x78, 0xd4);
pub const LINK: Color32 = Color32::from_rgb(0x4d, 0xaa, 0xfc);
pub const TEXT: Color32 = Color32::from_rgb(0xcc, 0xcc, 0xcc);
pub const STRONG: Color32 = Color32::from_rgb(0xf0, 0xf0, 0xf0);
pub const MUTED: Color32 = Color32::from_rgb(0x9d, 0x9d, 0x9d);
pub const SUCCESS: Color32 = Color32::from_rgb(0x4e, 0xc9, 0xb0);
pub const WARNING: Color32 = Color32::from_rgb(0xcc, 0xa7, 0x00);
pub const ERROR: Color32 = Color32::from_rgb(0xf4, 0x87, 0x71);

pub fn apply(ctx: &egui::Context) {
    // O app é sempre escuro, mesmo com o sistema no tema claro.
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|style| {
        let v = &mut style.visuals;
        v.panel_fill = BG;
        v.window_fill = CARD;
        v.window_stroke = Stroke::new(1.0, HOVER);
        v.window_corner_radius = CornerRadius::same(8);
        v.menu_corner_radius = CornerRadius::same(6);
        v.extreme_bg_color = INPUT;
        v.faint_bg_color = CARD;
        v.override_text_color = Some(TEXT);
        v.hyperlink_color = LINK;
        v.selection.bg_fill = Color32::from_rgb(0x04, 0x45, 0x72);
        v.selection.stroke = Stroke::new(1.0, ACCENT);
        let radius = CornerRadius::same(4);
        let w = &mut v.widgets;
        for state in [&mut w.noninteractive, &mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
            state.corner_radius = radius;
            state.expansion = 0.0;
        }
        w.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
        w.inactive.weak_bg_fill = INPUT;
        w.inactive.bg_fill = INPUT;
        w.inactive.bg_stroke = Stroke::new(1.0, HOVER);
        w.hovered.weak_bg_fill = HOVER;
        w.hovered.bg_fill = HOVER;
        w.hovered.bg_stroke = Stroke::new(1.0, Color32::from_rgb(0x55, 0x55, 0x55));
        w.active.weak_bg_fill = HOVER;
        w.active.bg_stroke = Stroke::new(1.0, ACCENT);

        style.spacing.item_spacing = egui::vec2(8.0, 6.0);
        style.spacing.button_padding = egui::vec2(10.0, 4.0);
        style.spacing.interact_size.y = 24.0;

        use egui::{FontFamily, FontId, TextStyle};
        for (text_style, size, family) in [
            (TextStyle::Heading, 22.0, FontFamily::Proportional),
            (TextStyle::Body, 13.5, FontFamily::Proportional),
            (TextStyle::Button, 13.5, FontFamily::Proportional),
            (TextStyle::Small, 11.5, FontFamily::Proportional),
            (TextStyle::Monospace, 13.0, FontFamily::Monospace),
        ] {
            style.text_styles.insert(text_style, FontId::new(size, family));
        }
    });
}

/// O botão da ação principal da tela.
pub fn primary(text: impl Into<String>) -> egui::Button<'static> {
    egui::Button::new(RichText::new(text).color(Color32::WHITE)).fill(ACCENT).stroke(Stroke::NONE)
}

/// Título de seção das barras laterais (`EXPLORADOR`).
pub fn section(ui: &mut egui::Ui, title: &str) {
    ui.label(RichText::new(title).small().strong().color(MUTED));
}

/// Cartão com borda, usando toda a largura disponível.
pub fn card(ui: &mut egui::Ui, title: &str, body: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(CARD)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(8.0)
        .inner_margin(14.0)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(title).size(15.0).strong().color(STRONG));
            ui.add_space(4.0);
            body(ui);
        });
    ui.add_space(10.0);
}
