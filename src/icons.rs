//! Ícones de traço desenhados pelo app, numa grade de 24×24, para não depender de fontes de símbolos.

use eframe::egui::{self, Color32, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, vec2};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Icon {
    Home,
    Folder,
    Files,
    Search,
    Phone,
    Components,
    Gear,
    Play,
    Stop,
    Hammer,
    Camera,
    Terminal,
    More,
    Chevron,
    Arrow,
    Close,
    Check,
    FilePlus,
    FolderPlus,
}

pub fn draw(p: &Painter, rect: Rect, icon: Icon, color: Color32) {
    let s = rect.width().min(rect.height()) / 24.0;
    let origin = rect.center() - vec2(12.0, 12.0) * s;
    let at = |x: f32, y: f32| origin + vec2(x, y) * s;
    let stroke = Stroke::new((1.7 * s).max(1.0), color);
    let line = |points: &[(f32, f32)]| {
        p.add(Shape::line(points.iter().map(|&(x, y)| at(x, y)).collect(), stroke));
    };
    let closed = |points: &[(f32, f32)]| {
        p.add(Shape::closed_line(points.iter().map(|&(x, y)| at(x, y)).collect(), stroke));
    };
    let boxed = |x0: f32, y0: f32, x1: f32, y1: f32, r: f32| {
        p.rect_stroke(Rect::from_min_max(at(x0, y0), at(x1, y1)), r * s, stroke, StrokeKind::Middle);
    };
    let ring = |x: f32, y: f32, r: f32| {
        p.circle_stroke(at(x, y), r * s, stroke);
    };
    let dot = |x: f32, y: f32, r: f32| {
        p.circle_filled(at(x, y), r * s, color);
    };
    match icon {
        Icon::Home => {
            line(&[(3.0, 11.5), (12.0, 3.5), (21.0, 11.5)]);
            line(&[(5.5, 10.0), (5.5, 20.0), (18.5, 20.0), (18.5, 10.0)]);
            line(&[(10.0, 20.0), (10.0, 14.5), (14.0, 14.5), (14.0, 20.0)]);
        }
        Icon::Folder => closed(&[(3.0, 5.5), (9.0, 5.5), (11.5, 8.5), (21.0, 8.5), (21.0, 19.0), (3.0, 19.0)]),
        Icon::Files => {
            line(&[(8.0, 7.0), (8.0, 3.0), (19.0, 3.0), (19.0, 17.0), (15.0, 17.0)]);
            boxed(5.0, 7.0, 15.0, 21.0, 1.0);
        }
        Icon::Search => {
            ring(10.5, 10.5, 6.5);
            line(&[(15.5, 15.5), (21.0, 21.0)]);
        }
        Icon::Phone => {
            boxed(6.5, 2.5, 17.5, 21.5, 2.5);
            line(&[(10.5, 18.5), (13.5, 18.5)]);
        }
        Icon::Components => {
            boxed(3.0, 4.5, 10.0, 11.5, 1.0);
            boxed(3.0, 13.5, 10.0, 20.5, 1.0);
            boxed(12.0, 13.5, 19.0, 20.5, 1.0);
            boxed(14.0, 3.0, 21.0, 10.0, 1.0);
        }
        Icon::Gear => {
            let points: Vec<Pos2> = (0..32)
                .map(|i| {
                    let angle = i as f32 / 32.0 * std::f32::consts::TAU;
                    let r = if i % 4 < 2 { 9.5 } else { 7.2 };
                    at(12.0 + r * angle.cos(), 12.0 + r * angle.sin())
                })
                .collect();
            p.add(Shape::closed_line(points, stroke));
            ring(12.0, 12.0, 3.0);
        }
        Icon::Play => closed(&[(7.0, 4.5), (19.5, 12.0), (7.0, 19.5)]),
        Icon::Stop => {
            p.rect_filled(Rect::from_min_max(at(6.0, 6.0), at(18.0, 18.0)), 2.0 * s, color);
        }
        Icon::Hammer => {
            line(&[(4.0, 20.0), (13.0, 11.0)]);
            closed(&[(9.5, 7.5), (13.5, 3.5), (20.5, 10.5), (16.5, 14.5)]);
        }
        Icon::Camera => {
            boxed(3.0, 7.5, 21.0, 19.5, 2.0);
            line(&[(8.0, 7.5), (9.5, 4.5), (14.5, 4.5), (16.0, 7.5)]);
            ring(12.0, 13.5, 3.5);
        }
        Icon::Terminal => {
            boxed(2.5, 4.0, 21.5, 20.0, 2.5);
            line(&[(6.5, 9.0), (9.5, 12.0), (6.5, 15.0)]);
            line(&[(12.0, 15.5), (17.0, 15.5)]);
        }
        Icon::More => [5.0, 12.0, 19.0].into_iter().for_each(|y| dot(12.0, y, 1.8)),
        Icon::Chevron => line(&[(9.0, 5.0), (16.0, 12.0), (9.0, 19.0)]),
        Icon::Arrow => {
            line(&[(4.0, 12.0), (20.0, 12.0)]);
            line(&[(14.0, 6.0), (20.0, 12.0), (14.0, 18.0)]);
        }
        Icon::Close => {
            line(&[(6.5, 6.5), (17.5, 17.5)]);
            line(&[(17.5, 6.5), (6.5, 17.5)]);
        }
        Icon::Check => {
            ring(12.0, 12.0, 9.5);
            line(&[(7.5, 12.5), (10.5, 15.5), (16.5, 9.0)]);
        }
        Icon::FilePlus => {
            line(&[(12.0, 21.0), (5.0, 21.0), (5.0, 3.0), (14.0, 3.0), (19.0, 8.0), (19.0, 11.0)]);
            line(&[(17.0, 14.0), (17.0, 22.0)]);
            line(&[(13.0, 18.0), (21.0, 18.0)]);
        }
        Icon::FolderPlus => {
            line(&[(11.0, 19.0), (3.0, 19.0), (3.0, 5.5), (9.0, 5.5), (11.5, 8.5), (21.0, 8.5), (21.0, 11.0)]);
            line(&[(17.0, 13.5), (17.0, 21.5)]);
            line(&[(13.0, 17.5), (21.0, 17.5)]);
        }
    }
}

/// Um ícone como texto, sem interação.
pub fn show(ui: &mut egui::Ui, icon: Icon, size: f32, color: Color32) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(size, size), egui::Sense::hover());
    draw(ui.painter(), rect, icon, color);
    response
}

/// Botão só com o ícone; `tip` também é o nome dele para leitores de tela.
pub fn button(ui: &mut egui::Ui, icon: Icon, tip: &str, enabled: bool, color: Color32) -> egui::Response {
    let sense = if enabled { egui::Sense::click() } else { egui::Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(vec2(30.0, 28.0), sense);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, tip));
    if enabled && response.hovered() {
        ui.painter().rect_filled(rect, 6.0, crate::theme::HOVER);
    }
    let color = if enabled { color } else { color.gamma_multiply(0.35) };
    draw(ui.painter(), Rect::from_center_size(rect.center(), vec2(18.0, 18.0)), icon, color);
    response.on_hover_text(tip).on_disabled_hover_text(tip)
}

/// A marca do app: um "F" inclinado, do azul ao violeta.
pub fn logo(p: &Painter, rect: Rect) {
    let s = rect.width() / 24.0;
    let at = |x: f32, y: f32| rect.min + vec2(x, y) * s;
    let fill = |points: &[(f32, f32)], color: Color32| {
        p.add(Shape::convex_polygon(points.iter().map(|&(x, y)| at(x, y)).collect(), color, Stroke::NONE));
    };
    fill(&[(9.0, 3.0), (23.0, 3.0), (19.0, 9.0), (5.0, 9.0)], Color32::from_rgb(0x2f, 0x7b, 0xff));
    fill(&[(5.0, 11.0), (17.0, 11.0), (13.5, 16.5), (5.0, 16.5)], Color32::from_rgb(0x5b, 0x55, 0xf5));
    fill(&[(5.0, 16.5), (10.0, 16.5), (5.0, 22.0)], Color32::from_rgb(0x7a, 0x45, 0xf0));
}
