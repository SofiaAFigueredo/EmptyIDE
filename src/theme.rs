//! Cores, fontes e estilo: escuro azulado, cantos arredondados e um azul de destaque.

use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, RichText, Stroke};
use std::sync::Arc;

/// O nome que aparece na janela. Os dados continuam na pasta `EmptyIDE`.
pub const APP_NAME: &str = "EmptyIDE";

/// Fundo do editor e da tela inicial.
pub const BG: Color32 = Color32::from_rgb(0x17, 0x18, 0x22);
/// Menu, barras laterais, painel inferior e barra de status.
pub const SIDEBAR: Color32 = Color32::from_rgb(0x1b, 0x1c, 0x28);
/// Cartões sobre o fundo do editor.
pub const CARD: Color32 = Color32::from_rgb(0x20, 0x22, 0x30);
pub const BORDER: Color32 = Color32::from_rgb(0x2c, 0x2f, 0x41);
pub const INPUT: Color32 = Color32::from_rgb(0x23, 0x25, 0x35);
pub const HOVER: Color32 = Color32::from_rgb(0x2c, 0x2f, 0x45);
/// Fundo do item escolhido no menu lateral.
pub const SELECTED: Color32 = Color32::from_rgb(0x23, 0x33, 0x5c);
pub const ACCENT: Color32 = Color32::from_rgb(0x4d, 0x7d, 0xff);
pub const LINK: Color32 = Color32::from_rgb(0x6f, 0x9c, 0xff);
pub const TEXT: Color32 = Color32::from_rgb(0xc9, 0xcc, 0xda);
pub const STRONG: Color32 = Color32::from_rgb(0xf1, 0xf2, 0xf8);
pub const MUTED: Color32 = Color32::from_rgb(0x95, 0x98, 0xac);
pub const SUCCESS: Color32 = Color32::from_rgb(0x4a, 0xde, 0x80);
pub const WARNING: Color32 = Color32::from_rgb(0xe6, 0xb8, 0x4c);
pub const ERROR: Color32 = Color32::from_rgb(0xf4, 0x87, 0x7b);

/// Fontes do sistema, em ordem de preferência: (normal, para títulos). Sem nenhuma, fica a do egui.
const FONTS: [(&str, &str); 4] = [
    ("/usr/share/fonts/truetype/roboto/unhinted/RobotoTTF/Roboto-Regular.ttf", "/usr/share/fonts/truetype/roboto/unhinted/RobotoTTF/Roboto-Medium.ttf"),
    ("/usr/share/fonts/TTF/Roboto-Regular.ttf", "/usr/share/fonts/TTF/Roboto-Medium.ttf"),
    ("/usr/share/fonts/truetype/ubuntu/Ubuntu-R.ttf", "/usr/share/fonts/truetype/ubuntu/Ubuntu-M.ttf"),
    ("C:\\Windows\\Fonts\\segoeui.ttf", "C:\\Windows\\Fonts\\seguisb.ttf"),
];

/// A família dos títulos.
fn bold_family() -> FontFamily {
    FontFamily::Name("bold".into())
}

pub fn bold(size: f32) -> FontId {
    FontId::new(size, bold_family())
}

/// Um título: fonte mais pesada e cor forte.
pub fn title(text: impl Into<String>, size: f32) -> RichText {
    RichText::new(text).font(bold(size)).color(STRONG)
}

fn fonts() -> FontDefinitions {
    let mut defs = FontDefinitions::default();
    let found = FONTS.iter().find_map(|(regular, medium)| {
        let regular = std::fs::read(regular).ok()?;
        let medium = std::fs::read(medium).unwrap_or_else(|_| regular.clone());
        Some((regular, medium))
    });
    let mut proportional = defs.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let mut bold = proportional.clone();
    if let Some((regular, medium)) = found {
        defs.font_data.insert("ui".into(), Arc::new(FontData::from_owned(regular)));
        defs.font_data.insert("ui-bold".into(), Arc::new(FontData::from_owned(medium)));
        proportional.insert(0, "ui".into());
        bold.insert(0, "ui-bold".into());
    }
    defs.families.insert(FontFamily::Proportional, proportional);
    // A família precisa existir mesmo sem fonte do sistema.
    defs.families.insert(bold_family(), bold);
    defs
}

pub fn apply(ctx: &egui::Context) {
    ctx.set_fonts(fonts());
    // O app é sempre escuro, mesmo com o sistema no tema claro.
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|style| {
        let v = &mut style.visuals;
        v.panel_fill = BG;
        v.window_fill = CARD;
        v.window_stroke = Stroke::new(1.0, BORDER);
        v.window_corner_radius = CornerRadius::same(12);
        v.menu_corner_radius = CornerRadius::same(8);
        v.extreme_bg_color = INPUT;
        v.faint_bg_color = CARD;
        v.override_text_color = Some(TEXT);
        v.hyperlink_color = LINK;
        v.selection.bg_fill = Color32::from_rgb(0x2b, 0x44, 0x7e);
        v.selection.stroke = Stroke::new(1.0, ACCENT);
        let radius = CornerRadius::same(7);
        let w = &mut v.widgets;
        for state in [&mut w.noninteractive, &mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
            state.corner_radius = radius;
            state.expansion = 0.0;
        }
        w.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
        w.inactive.weak_bg_fill = INPUT;
        // O fundo e a borda das caixas de marcar precisam aparecer sobre os cartões.
        w.inactive.bg_fill = Color32::from_rgb(0x2c, 0x2f, 0x43);
        w.inactive.bg_stroke = Stroke::new(1.0, Color32::from_rgb(0x41, 0x46, 0x62));
        w.hovered.weak_bg_fill = HOVER;
        w.hovered.bg_fill = HOVER;
        w.hovered.bg_stroke = Stroke::new(1.0, Color32::from_rgb(0x46, 0x4b, 0x68));
        w.active.weak_bg_fill = HOVER;
        w.active.bg_fill = HOVER;
        w.active.bg_stroke = Stroke::new(1.0, ACCENT);
        w.open.weak_bg_fill = HOVER;

        style.spacing.item_spacing = egui::vec2(8.0, 7.0);
        style.spacing.button_padding = egui::vec2(12.0, 5.0);
        style.spacing.interact_size.y = 26.0;

        use egui::TextStyle;
        for (text_style, size, family) in [
            (TextStyle::Heading, 24.0, bold_family()),
            (TextStyle::Body, 14.0, FontFamily::Proportional),
            (TextStyle::Button, 14.0, FontFamily::Proportional),
            (TextStyle::Small, 12.0, FontFamily::Proportional),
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
pub fn section(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).font(bold(12.0)).color(MUTED));
}

/// A moldura dos cartões.
pub fn card_frame() -> egui::Frame {
    egui::Frame::new().fill(CARD).stroke(Stroke::new(1.0, BORDER)).corner_radius(10.0).inner_margin(16.0)
}

/// Cartão com título, usando toda a largura disponível.
pub fn card(ui: &mut egui::Ui, text: &str, body: impl FnOnce(&mut egui::Ui)) {
    card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(title(text, 15.5));
        ui.add_space(4.0);
        body(ui);
    });
    ui.add_space(12.0);
}
