//! A tela inicial: boas-vindas, projetos recentes, atalhos e o que falta instalar.

use super::{App, Bottom};
use crate::icons::{self, Icon};
use crate::recent;
use crate::theme::{self, ACCENT, BORDER, CARD, HOVER, MUTED, STRONG, SUCCESS, TEXT};
use eframe::egui::{self, Align2, Color32, FontId, Rect, RichText, Stroke, pos2, vec2};
use std::path::{Path, PathBuf};

/// Abaixo desta largura, as duas colunas viram uma.
const TWO_COLUMNS: f32 = 760.0;
const ROW: f32 = 46.0;

enum Action {
    Open(PathBuf),
    Forget(PathBuf),
}

impl App {
    pub(super) fn home_page(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().id_salt("home").auto_shrink(false).show(ui, |ui| {
            let width = (ui.available_width() - 48.0).min(1080.0);
            let side = ((ui.available_width() - width) / 2.0).max(0.0);
            ui.horizontal(|ui| {
                ui.add_space(side);
                ui.vertical(|ui| {
                    ui.set_width(width);
                    ui.add_space(20.0);
                    self.hero(ui);
                    ui.add_space(12.0);
                    if search_bar(ui, width.min(760.0)) {
                        self.open_palette();
                    }
                    ui.add_space(24.0);
                    if width < TWO_COLUMNS {
                        self.recent_column(ui);
                        ui.add_space(18.0);
                        self.shortcuts_column(ui);
                    } else {
                        let right = (width * 0.34).min(360.0);
                        ui.horizontal_top(|ui| {
                            ui.allocate_ui_with_layout(vec2(width - right - 24.0, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                                ui.set_width(width - right - 24.0);
                                self.recent_column(ui);
                            });
                            ui.add_space(16.0);
                            ui.allocate_ui_with_layout(vec2(right, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                                ui.set_width(right);
                                self.shortcuts_column(ui);
                            });
                        });
                    }
                    ui.add_space(20.0);
                    self.components_banner(ui);
                    ui.add_space(16.0);
                });
            });
        });
    }

    fn hero(&mut self, ui: &mut egui::Ui) {
        let wide = ui.available_width() >= TWO_COLUMNS;
        ui.horizontal_top(|ui| {
            let text_width = if wide { ui.available_width() - 300.0 } else { ui.available_width() };
            ui.allocate_ui_with_layout(vec2(text_width, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.set_width(text_width);
                ui.add_space(28.0);
                let mut title = egui::text::LayoutJob::default();
                let font = theme::bold(36.0);
                title.append("Bem-vindo ao ", 0.0, egui::TextFormat::simple(font.clone(), STRONG));
                title.append(theme::APP_NAME, 0.0, egui::TextFormat::simple(font, ACCENT));
                ui.label(title);
                ui.label(RichText::new("Crie, compile e teste apps Android gastando pouco do seu computador.").size(16.0).color(MUTED));
            });
            if wide {
                let (rect, _) = ui.allocate_exact_size(vec2(280.0, 170.0), egui::Sense::hover());
                illustration(ui.painter(), rect);
            }
        });
    }

    fn recent_column(&mut self, ui: &mut egui::Ui) {
        heading(ui, Icon::Folder, "Projetos recentes");
        let now = recent::now();
        let mut action = None;
        theme::card_frame().inner_margin(0.0).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 0.0;
            if self.recent.is_empty() {
                ui.allocate_ui_with_layout(vec2(ui.available_width(), ROW * 2.0), egui::Layout::centered_and_justified(egui::Direction::TopDown), |ui| {
                    ui.label(RichText::new("Os projetos que você abrir aparecem aqui.").color(MUTED));
                });
            }
            for (i, r) in self.recent.iter().take(6).enumerate() {
                if let Some(a) = recent_row(ui, r, now, i > 0) {
                    action = Some(a);
                }
            }
        });
        match action {
            Some(Action::Open(path)) => self.open_project(&path),
            Some(Action::Forget(path)) => self.forget_project(&path),
            None => {}
        }
    }

    fn shortcuts_column(&mut self, ui: &mut egui::Ui) {
        heading(ui, Icon::Play, "Atalhos rápidos");
        ui.spacing_mut().item_spacing.y = 10.0;
        if shortcut(ui, Icon::FolderPlus, "Criar um novo projeto", "Comece do zero") {
            self.ask_new_project();
        }
        if shortcut(ui, Icon::Folder, "Abrir uma pasta", "Continue um projeto que já existe") {
            self.ask_folder();
        }
        if shortcut(ui, Icon::Terminal, "Abrir o terminal", "Execute comandos rapidamente") {
            self.show_home = false;
            self.open_panel(Bottom::Terminal);
        }
    }

    /// O que ainda falta instalar para as escolhas da pessoa.
    fn components_banner(&mut self, ui: &mut egui::Ui) {
        let (title, detail) = if self.catalog_rx.is_some() {
            ("Lendo o catálogo do Google…".to_owned(), "Em instantes dá para ver o que falta instalar.")
        } else if self.catalog.packages.is_empty() {
            ("Sem o catálogo do Google".to_owned(), "Verifique a conexão e reabra o app.")
        } else if self.plan().is_empty() {
            ("Tudo pronto para desenvolver".to_owned(), "O que você marcou em Componentes já está instalado.")
        } else {
            (self.setup_summary(), "O app baixa só o que você marcou. Nada além disso ocupa o seu disco.")
        };
        let frame = theme::card_frame().fill(Color32::from_rgb(0x22, 0x2a, 0x55)).stroke(Stroke::new(1.0, Color32::from_rgb(0x34, 0x41, 0x7c)));
        frame.show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                icons::show(ui, Icon::Components, 30.0, ACCENT);
                ui.add_space(10.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(theme::title(title, 15.0));
                    ui.label(RichText::new(detail).color(TEXT));
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(theme::primary("Ver componentes").corner_radius(16).min_size(vec2(150.0, 32.0))).clicked() {
                        self.show_setup = true;
                    }
                });
            });
        });
    }
}

/// Parece uma caixa de texto; clicar abre a busca rápida.
fn search_bar(ui: &mut egui::Ui, width: f32) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 46.0), egui::Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Busca rápida"));
    let p = ui.painter();
    let border = if resp.hovered() { ACCENT } else { BORDER };
    p.rect(rect, 10.0, theme::INPUT, Stroke::new(1.0, border), egui::StrokeKind::Inside);
    icons::draw(p, Rect::from_center_size(rect.left_center() + vec2(26.0, 0.0), vec2(20.0, 20.0)), Icon::Search, TEXT);
    p.text(rect.left_center() + vec2(52.0, 0.0), Align2::LEFT_CENTER, "Buscar projetos, arquivos ou comandos…", FontId::proportional(14.5), MUTED);
    let chip = Rect::from_center_size(rect.right_center() - vec2(42.0, 0.0), vec2(62.0, 24.0));
    p.rect_filled(chip, 6.0, HOVER);
    p.text(chip.center(), Align2::CENTER_CENTER, "Ctrl + K", FontId::proportional(12.0), TEXT);
    resp.on_hover_cursor(egui::CursorIcon::Text).clicked()
}

fn heading(ui: &mut egui::Ui, icon: Icon, text: &str) {
    ui.horizontal(|ui| {
        icons::show(ui, icon, 18.0, ACCENT);
        ui.label(theme::title(text, 17.0));
    });
    ui.add_space(6.0);
}

/// `~/…` em vez da pasta pessoal inteira.
fn short_path(path: &Path) -> String {
    match dirs::home_dir().and_then(|home| path.strip_prefix(home).ok()) {
        Some(rest) => format!("~/{}", rest.display()),
        None => path.display().to_string(),
    }
}

fn recent_row(ui: &mut egui::Ui, r: &recent::Recent, now: u64, divider: bool) -> Option<Action> {
    let name = r.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| r.path.display().to_string());
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), egui::Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Abrir {name}")));
    let mut action = None;
    if resp.hovered() {
        ui.painter().rect_filled(rect.shrink(2.0), 8.0, HOVER);
    }
    if divider {
        ui.painter().hline(rect.x_range(), rect.top(), Stroke::new(1.0, BORDER));
    }
    let more = Rect::from_center_size(rect.right_center() - vec2(24.0, 0.0), vec2(30.0, 28.0));
    let when = more.left_center() - vec2(10.0, 0.0);
    {
        let p = ui.painter();
        icons::draw(p, Rect::from_center_size(rect.left_center() + vec2(28.0, 0.0), vec2(20.0, 20.0)), Icon::Folder, ACCENT);
        p.text(rect.left_center() + vec2(52.0, 0.0), Align2::LEFT_CENTER, &name, FontId::proportional(14.5), STRONG);
        // A pasta some antes de atropelar a data numa janela estreita.
        let path_left = rect.left() + (rect.width() * 0.34).max(190.0);
        let path_clip = Rect::from_min_max(pos2(path_left, rect.top()), pos2(when.x - 96.0, rect.bottom()));
        p.with_clip_rect(path_clip.intersect(p.clip_rect()))
            .text(pos2(path_left, rect.center().y), Align2::LEFT_CENTER, short_path(&r.path), FontId::proportional(12.5), MUTED);
        p.text(when, Align2::RIGHT_CENTER, recent::ago(r.opened, now), FontId::proportional(12.5), MUTED);
    }
    let button = ui.interact(more, resp.id.with("more"), egui::Sense::click());
    button.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Opções de {name}")));
    icons::draw(ui.painter(), Rect::from_center_size(more.center(), vec2(16.0, 16.0)), Icon::More, if button.hovered() { STRONG } else { MUTED });
    egui::Popup::menu(&button).show(|ui| {
        if ui.button("Abrir").clicked() {
            action = Some(Action::Open(r.path.clone()));
            ui.close();
        }
        if ui.button("Tirar da lista").on_hover_text("Não apaga nada do disco").clicked() {
            action = Some(Action::Forget(r.path.clone()));
            ui.close();
        }
    });
    if resp.clicked() {
        action = Some(Action::Open(r.path.clone()));
    }
    action
}

/// Cartão clicável dos atalhos.
fn shortcut(ui: &mut egui::Ui, icon: Icon, title: &str, detail: &str) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 68.0), egui::Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, title));
    let p = ui.painter();
    let fill = if resp.hovered() { HOVER } else { CARD };
    p.rect(rect, 10.0, fill, Stroke::new(1.0, if resp.hovered() { ACCENT } else { BORDER }), egui::StrokeKind::Inside);
    let center = rect.left_center() + vec2(36.0, 0.0);
    icons::draw(p, Rect::from_center_size(center, vec2(26.0, 26.0)), icon, ACCENT);
    p.text(rect.left_center() + vec2(70.0, -10.0), Align2::LEFT_CENTER, title, theme::bold(14.0), STRONG);
    p.text(rect.left_center() + vec2(70.0, 11.0), Align2::LEFT_CENTER, detail, FontId::proportional(12.5), MUTED);
    icons::draw(p, Rect::from_center_size(rect.right_center() - vec2(20.0, 0.0), vec2(14.0, 14.0)), Icon::Chevron, TEXT);
    resp.clicked()
}

/// Uma janela de código e um notebook, desenhados em formas simples.
fn illustration(p: &egui::Painter, rect: Rect) {
    let at = |x: f32, y: f32| rect.min + vec2(x, y);
    let area = |x: f32, y: f32, w: f32, h: f32| Rect::from_min_size(at(x, y), vec2(w, h));
    let fill = |r: Rect, radius: f32, color: Color32| {
        p.rect_filled(r, radius, color);
    };
    // Brilho de fundo.
    for (r, alpha) in [(84.0, 10), (66.0, 12), (46.0, 16)] {
        p.circle_filled(at(150.0, 90.0), r, Color32::from_rgba_unmultiplied(0x4d, 0x7d, 0xff, alpha));
    }
    // Janela de código.
    p.rect(area(6.0, 14.0, 150.0, 108.0), 10.0, Color32::from_rgb(0x26, 0x2d, 0x52), Stroke::new(1.0, Color32::from_rgb(0x3d, 0x49, 0x80)), egui::StrokeKind::Inside);
    for i in 0..3 {
        p.circle_filled(at(18.0 + i as f32 * 10.0, 26.0), 2.8, MUTED);
    }
    for (i, (x, w, color)) in [(18.0, 72.0, Color32::from_rgb(0x8b, 0x6c, 0xf0)), (24.0, 46.0, ACCENT), (24.0, 84.0, SUCCESS), (30.0, 52.0, Color32::from_rgb(0x8b, 0x6c, 0xf0)), (18.0, 30.0, ACCENT)]
        .into_iter()
        .enumerate()
    {
        fill(area(x, 42.0 + i as f32 * 15.0, w, 6.0), 3.0, color);
    }
    // Notebook.
    p.rect(area(150.0, 74.0, 112.0, 74.0), 8.0, Color32::from_rgb(0x2a, 0x2f, 0x48), Stroke::new(1.0, Color32::from_rgb(0x4a, 0x52, 0x7c)), egui::StrokeKind::Inside);
    p.text(at(206.0, 111.0), Align2::CENTER_CENTER, "</>", theme::bold(22.0), Color32::from_rgb(0xa9, 0xbc, 0xff));
    fill(area(130.0, 148.0, 150.0, 7.0), 3.5, Color32::from_rgb(0x4a, 0x52, 0x7c));
    // Brilhos.
    for (x, y, r) in [(176.0, 18.0, 8.0), (266.0, 52.0, 6.0), (38.0, 146.0, 5.0)] {
        let c = at(x, y);
        let stroke = Stroke::new(1.6, Color32::from_rgb(0xa9, 0x8c, 0xff));
        p.line_segment([c - vec2(r, 0.0), c + vec2(r, 0.0)], stroke);
        p.line_segment([c - vec2(0.0, r), c + vec2(0.0, r)], stroke);
    }
}
