//! A moldura da janela: menu no topo, navegação à esquerda, abas com a barra de ferramentas,
//! painel inferior e barra de status.

use super::{App, Bottom, View};
use crate::android::components::Language;
use crate::ui::dialog::Pick;
use crate::editor::highlight;
use crate::ui::icons::{self, Icon};
use crate::ui::brand;
use crate::editor::problems::{self, Problem};
use crate::ui::theme::{self, ACCENT, BG, BORDER, HOVER, MUTED, SELECTED, SIDEBAR, STRONG, SUCCESS, TEXT, WARNING};
use crate::system::thermal;
use eframe::egui::{self, Color32, RichText, Stroke, vec2};
use std::path::PathBuf;

/// Linha fina entre duas áreas.
fn frame(fill: Color32) -> egui::Frame {
    egui::Frame::new().fill(fill)
}

impl App {
    pub(super) fn menu_bar(&mut self, ui: &mut egui::Ui) {
        egui::Panel::top("menu").exact_size(40.0).resizable(false).frame(frame(SIDEBAR).inner_margin(egui::Margin::symmetric(12, 0))).show(ui, |ui| {
            egui::MenuBar::new().ui(ui, |ui| {
                ui.set_height(40.0);
                let (rect, _) = ui.allocate_exact_size(vec2(22.0, 22.0), egui::Sense::hover());
                brand::logo(ui.painter(), rect, ACCENT);
                ui.label(theme::title(theme::APP_NAME, 14.5));
                ui.add_space(20.0);
                self.menus(ui);
            });
        });
    }

    fn menus(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let item = |ui: &mut egui::Ui, text: &str, shortcut: &str, enabled: bool| {
            let clicked = ui.add_enabled(enabled, egui::Button::new(text).shortcut_text(shortcut)).clicked();
            if clicked {
                ui.close();
            }
            clicked
        };
        let has_tab = !self.tabs.is_empty();
        ui.menu_button("Arquivo", |ui| {
            if item(ui, "Novo projeto…", "", true) {
                self.ask_new_project();
            }
            if item(ui, "Abrir projeto…", "", true) {
                self.ask_folder();
            }
            if item(ui, "Abrir arquivo…", "Ctrl+O", true) {
                self.ask_file();
            }
            if item(ui, "Salvar", "Ctrl+S", has_tab) {
                self.save_active();
            }
            if item(ui, "Fechar arquivo", "", has_tab) {
                self.close_tab(self.active);
            }
            ui.separator();
            if item(ui, "Sair", "", true) {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        });
        ui.menu_button("Editar", |ui| {
            if item(ui, "Buscar no arquivo", "Ctrl+F", has_tab) {
                self.open_find(false);
            }
            if item(ui, "Substituir", "Ctrl+H", has_tab) {
                self.open_find(true);
            }
            if item(ui, "Buscar nos arquivos", "Ctrl+Shift+F", true) {
                self.open_search();
            }
        });
        ui.menu_button("Exibir", |ui| {
            if item(ui, "Início", "", true) {
                self.go_home();
            }
            if item(ui, "Explorador", "", true) {
                self.go_to(View::Explorer);
            }
            if item(ui, "Dispositivos", "", true) {
                self.go_to(View::Devices);
            }
            if item(ui, if self.show_preview { "Esconder prévia do layout" } else { "Mostrar prévia do layout" }, "", true) {
                self.show_preview = !self.show_preview;
                ui.close();
            }
            if item(ui, if self.show_sim { "Esconder simulador" } else { "Mostrar simulador" }, "", true) {
                self.show_sim = !self.show_sim;
            }
            ui.separator();
            for (tab, label) in [(Bottom::Output, "Saída"), (Bottom::Problems, "Problemas"), (Bottom::Logcat, "Logcat"), (Bottom::Terminal, "Terminal")] {
                if item(ui, label, "", true) {
                    self.open_panel(tab);
                }
            }
        });
        let (can_build, can_run) = (self.can_build().is_ok(), self.can_run().is_ok());
        ui.menu_button("Navegar", |ui| {
            if item(ui, "Busca rápida", "Ctrl+K", true) {
                self.open_palette();
            }
            if item(ui, "Início", "", true) {
                self.go_home();
            }
        });
        ui.menu_button("Executar", |ui| {
            if item(ui, "Compilar", "", can_build) {
                self.compile(&ctx);
            }
            if item(ui, "Executar", "", can_run) {
                self.play(&ctx);
            }
            if item(ui, "Captura de tela", "", self.target().is_some() && self.run_rx.is_none()) {
                self.screenshot(&ctx);
            }
        });
        ui.menu_button("Ferramentas", |ui| {
            if item(ui, "Componentes…", "", true) {
                self.show_setup = true;
            }
            if item(ui, "Terminal", "", true) {
                self.open_panel(Bottom::Terminal);
            }
        });
        ui.menu_button("Ajuda", |ui| {
            ui.label(RichText::new(format!("{} {}", theme::APP_NAME, env!("CARGO_PKG_VERSION"))).color(STRONG));
            ui.label(RichText::new("Ctrl+K busca rápida\nCtrl+S salva\nCtrl+F busca no arquivo\nCtrl+Shift+F busca no projeto\nCtrl+Espaço pede sugestões").small().color(MUTED));
            ui.separator();
            ui.label(RichText::new("Android é uma marca da Google LLC.\nO EmptyIDE não é afiliado ao Google.").small().color(MUTED));
        });
    }

    pub(super) fn ask_new_project(&mut self) {
        self.new_project = Some(("Meu App".into(), "com.exemplo.meuapp".into()));
    }

    pub(super) fn ask_folder(&mut self) {
        self.pick(Pick::Folder);
    }

    pub(super) fn ask_file(&mut self) {
        self.pick(Pick::File);
    }

    pub(super) fn go_home(&mut self) {
        self.show_home = true;
        self.show_setup = false;
    }

    /// Sai da tela inicial e mostra uma das barras laterais.
    pub(super) fn go_to(&mut self, view: View) {
        self.show_home = false;
        self.show_setup = false;
        self.view = view;
    }

    pub(super) fn open_panel(&mut self, tab: Bottom) {
        if !self.show_setup {
            self.show_home = false;
        }
        self.bottom = tab;
        self.bottom_open = true;
    }

    /// A tela inicial está à vista (e não os Componentes por cima dela).
    pub(super) fn at_home(&self) -> bool {
        self.show_home && !self.show_setup
    }

    /// Na tela inicial e nos Componentes, um menu com nomes; no editor, uma coluna de ícones.
    pub(super) fn navigation(&mut self, ui: &mut egui::Ui) {
        if self.show_home || self.show_setup { self.wide_nav(ui) } else { self.rail(ui) }
    }

    fn wide_nav(&mut self, ui: &mut egui::Ui) {
        egui::Panel::left("nav").exact_size(208.0).resizable(false).frame(frame(SIDEBAR).inner_margin(10.0)).show(ui, |ui| {
            ui.add_space(8.0);
            ui.spacing_mut().item_spacing.y = 4.0;
            if nav_item(ui, Icon::Home, "Início", self.at_home()) {
                self.go_home();
            }
            if nav_item(ui, Icon::Folder, "Novo projeto", false) {
                self.ask_new_project();
            }
            if nav_item(ui, Icon::Files, "Abrir projeto", false) {
                self.ask_folder();
            }
            if nav_item(ui, Icon::Phone, "Dispositivos", false) {
                self.go_to(View::Devices);
            }
            ui.add_space(6.0);
            ui.separator();
            ui.add_space(6.0);
            if nav_item(ui, Icon::Components, "Componentes", self.show_setup) {
                self.show_setup = true;
            }
            ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                ui.add_space(6.0);
                ui.label(RichText::new(format!("{} v{}", theme::APP_NAME, env!("CARGO_PKG_VERSION"))).small().color(MUTED));
            });
        });
    }

    fn rail(&mut self, ui: &mut egui::Ui) {
        egui::Panel::left("activity").exact_size(52.0).resizable(false).frame(frame(SIDEBAR)).show(ui, |ui| {
            ui.add_space(6.0);
            ui.spacing_mut().item_spacing.y = 2.0;
            if rail_item(ui, Icon::Home, "Início", false) {
                self.go_home();
            }
            for (view, icon, tip) in [
                (View::Explorer, Icon::Files, "Explorador"),
                (View::Search, Icon::Search, "Busca nos arquivos (Ctrl+Shift+F)"),
                (View::Devices, Icon::Phone, "Dispositivos"),
            ] {
                if rail_item(ui, icon, tip, self.view == view) {
                    self.view = view;
                }
            }
            ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
                ui.add_space(6.0);
                if rail_item(ui, Icon::Components, "Componentes (o que instalar)", false) {
                    self.show_setup = true;
                }
            });
        });
    }

    /// As abas (início, componentes e arquivos) à esquerda e as ações do projeto à direita.
    pub(super) fn tab_bar(&mut self, ui: &mut egui::Ui) {
        let mut close = None;
        let bar = frame(SIDEBAR).inner_margin(egui::Margin { left: 0, right: 8, top: 0, bottom: 0 }).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.allocate_ui_with_layout(vec2(ui.available_width(), 38.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                self.toolbar(ui);
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    egui::ScrollArea::horizontal().id_salt("tabs").show(ui, |ui| {
                        ui.spacing_mut().item_spacing.x = 1.0;
                        if self.at_home() && file_tab(ui, Some(Icon::Home), NO_BADGE, "Bem-vindo", true) == (false, true) {
                            self.show_home = false;
                        }
                        if self.show_setup {
                            let (_, closed) = file_tab(ui, Some(Icon::Components), NO_BADGE, "Componentes", true);
                            if closed {
                                self.show_setup = false;
                            }
                        }
                        for (i, t) in self.tabs.iter().enumerate() {
                            let name = t.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                            let badge = file_badge(&t.path);
                            let title = if t.dirty { format!("• {name}") } else { name };
                            let on = i == self.active && !self.at_home() && !self.show_setup;
                            let (clicked, closed) = file_tab(ui, None, badge, &title, on);
                            if clicked {
                                self.active = i;
                                self.show_home = false;
                                self.show_setup = false;
                            }
                            if closed {
                                close = Some(i);
                            }
                        }
                    });
                });
            });
        });
        let r = bar.response.rect;
        ui.painter().hline(r.x_range(), r.bottom(), Stroke::new(1.0, BORDER));
        if let Some(i) = close {
            self.close_tab(i);
        }
    }

    /// Desenhada da direita para a esquerda.
    fn toolbar(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let more = icons::button(ui, Icon::More, "Mais ações", true, TEXT);
        egui::Popup::menu(&more).show(|ui| {
            if ui.button("Salvar arquivo").clicked() {
                self.save_active();
                ui.close();
            }
            if ui.button("Terminal").clicked() {
                self.open_panel(Bottom::Terminal);
                ui.close();
            }
        });
        if icons::button(ui, Icon::Gear, "Componentes", true, TEXT).clicked() {
            self.show_setup = !self.show_setup;
        }
        let sim_color = if self.show_sim { ACCENT } else { TEXT };
        if icons::button(ui, Icon::Phone, "Simulador (tela do emulador)", true, sim_color).clicked() {
            self.show_sim = !self.show_sim;
        }
        let shot = self.target().is_some() && self.run_rx.is_none();
        if icons::button(ui, Icon::Camera, "Captura de tela (salva na pasta do projeto)", shot, TEXT).clicked() {
            self.screenshot(&ctx);
        }
        let run = self.can_run();
        let tip = run.err().unwrap_or("Compilar e executar no aparelho");
        if icons::button(ui, Icon::Play, tip, run.is_ok(), SUCCESS).clicked() {
            self.play(&ctx);
        }
        let build = self.can_build();
        let tip = build.err().unwrap_or("Compilar");
        if self.build_rx.is_some() {
            ui.spinner().on_hover_text("Compilando…");
        } else if icons::button(ui, Icon::Hammer, tip, build.is_ok(), TEXT).clicked() {
            self.compile(&ctx);
        }
        ui.add_space(6.0);
        let targets = self.targets();
        let target = self.target();
        let current = targets.iter().find(|(s, _)| Some(s) == target.as_ref()).map_or("Sem aparelho", |(_, n)| n.as_str()).to_owned();
        egui::ComboBox::from_id_salt("target").selected_text(current).width(150.0).show_ui(ui, |ui| {
            for (serial, name) in &targets {
                if ui.selectable_label(Some(serial) == target.as_ref(), name).clicked() {
                    self.device = Some(serial.clone());
                }
            }
            if targets.is_empty() {
                ui.label(RichText::new("Ligue o celular por USB ou inicie um emulador.").small().color(MUTED));
            }
            if ui.button("Gerenciar dispositivos…").clicked() {
                self.go_to(View::Devices);
                ui.close();
            }
        });
    }

    /// Se dá para compilar; senão, o que falta.
    pub(super) fn can_build(&self) -> Result<(), &'static str> {
        if !self.folder.join("settings.gradle.kts").exists() {
            Err("Abra uma pasta com um projeto Android")
        } else if self.build_versions().is_none() {
            Err("Marque \"Compilar\" em Componentes e instale")
        } else if self.build_rx.is_some() {
            Err("Compilando…")
        } else {
            Ok(())
        }
    }

    /// Se dá para executar; senão, o que falta.
    pub(super) fn can_run(&self) -> Result<(), &'static str> {
        if self.target().is_none() {
            Err("Ligue o celular por USB ou inicie um emulador (aba Dispositivos)")
        } else if self.run_rx.is_some() {
            Err("Instalando…")
        } else {
            self.can_build()
        }
    }

    pub(super) fn status_bar(&mut self, ui: &mut egui::Ui, problems: &[(PathBuf, Problem)]) {
        let summary = self.setup_summary();
        egui::Panel::bottom("status").exact_size(26.0).frame(frame(SIDEBAR).inner_margin(egui::Margin::symmetric(12, 2))).show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 14.0;
                ui.spacing_mut().button_padding = vec2(0.0, 0.0);
                ui.spacing_mut().interact_size.y = 16.0;
                let small = |text: String| RichText::new(text).small().color(MUTED);
                let (state, color) = if self.paused() {
                    ("Pausado", WARNING)
                } else if self.build_rx.is_some() {
                    ("Compilando…", ACCENT)
                } else if self.run_rx.is_some() || self.job.is_some() {
                    ("Trabalhando…", ACCENT)
                } else {
                    ("Pronto", SUCCESS)
                };
                let (dot, _) = ui.allocate_exact_size(vec2(8.0, 8.0), egui::Sense::hover());
                ui.painter().circle_filled(dot.center(), 4.0, color);
                ui.label(small(state.into()));
                if ui.add(egui::Button::new(small(summary)).frame(false)).on_hover_text("Abrir Componentes").clicked() {
                    self.show_setup = true;
                }
                if let Some(job) = &self.job {
                    ui.label(small(format!("{}: {}", job.name, job.phase)));
                }
                let (errors, warnings) = problems::counts(problems.iter().map(|(_, p)| p));
                if errors + warnings > 0 && ui.add(egui::Button::new(small(format!("{errors} erro(s), {warnings} aviso(s)"))).frame(false)).clicked() {
                    self.open_panel(Bottom::Problems);
                }
                self.autocomplete_menu(ui);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if let Some(temp) = self.guard.as_ref().and_then(thermal::Guard::temperature) {
                        let text = match self.setup.limit() {
                            _ if self.paused() => RichText::new(format!("Pausado para esfriar: CPU {temp} °C")).small().color(WARNING),
                            Some(limit) => small(format!("CPU {temp} °C / máx. {limit} °C")),
                            None => small(format!("CPU {temp} °C (vigia desligado)")),
                        };
                        if ui.add(egui::Button::new(text).frame(false)).on_hover_text("Mudar o limite de temperatura").clicked() {
                            self.show_setup = true;
                        }
                    }
                    if self.setup.economy {
                        ui.label(small("Modo econômico".into()));
                    }
                    if !self.at_home()
                        && !self.show_setup
                        && let Some(t) = self.tabs.get(self.active)
                    {
                        let lang = match highlight::lang_for(&t.path) {
                            highlight::Lang::Kotlin => "Kotlin",
                            highlight::Lang::Java => "Java",
                            highlight::Lang::Xml => "XML",
                            _ => "Texto",
                        };
                        ui.label(small(lang.into()));
                        ui.label(small("UTF-8".into()));
                    }
                });
            });
        });
    }

    /// O interruptor do autocomplete, sempre à mão na barra de status, com o limite de memória.
    fn autocomplete_menu(&mut self, ui: &mut egui::Ui) {
        let active = self.tabs.get(self.active).map(|t| highlight::lang_for(&t.path));
        let lang = match active {
            Some(highlight::Lang::Kotlin) => highlight::Lang::Kotlin,
            Some(highlight::Lang::Java) => highlight::Lang::Java,
            _ if self.setup.language == Language::Java => highlight::Lang::Java,
            _ => highlight::Lang::Kotlin,
        };
        let name = if lang == highlight::Lang::Java { "Java" } else { "Kotlin" };
        let on = self.setup.suggesting();
        let mode = match (on, self.setup.full_autocomplete) {
            (false, _) => "desligado",
            (true, false) => "leve",
            (true, true) => "completo",
        };
        let title = RichText::new(format!("Autocomplete {name}: {mode}"))
            .small()
            .color(if on { TEXT } else { MUTED });
        ui.menu_button(title, |ui| {
            let mut wanted = on;
            if ui.checkbox(&mut wanted, "Sugestões enquanto digita").changed() {
                self.toggle_autocomplete();
            }
            ui.separator();
            let before = self.setup.clone();
            self.memory_choices(ui);
            self.apply_choices(&before);
        });
        // O que o servidor está fazendo, só enquanto há o que dizer.
        if on
            && self.setup.full_autocomplete
            && active == Some(lang)
            && let Some(status) = self.ac.status(&self.sdk_root, lang)
        {
            ui.label(RichText::new(status).small().color(MUTED));
        }
    }

    pub(super) fn bottom_panel(&mut self, ui: &mut egui::Ui, problems: &[(PathBuf, Problem)]) {
        egui::Panel::bottom("output").resizable(true).default_size(180.0).frame(frame(SIDEBAR).inner_margin(8.0)).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 18.0;
                let (errors, warnings) = problems::counts(problems.iter().map(|(_, p)| p));
                let problems_label = if errors + warnings > 0 { format!("Problemas ({errors}/{warnings})") } else { "Problemas".to_owned() };
                for (tab, label) in [
                    (Bottom::Output, "Saída".to_owned()),
                    (Bottom::Problems, problems_label),
                    (Bottom::Logcat, "Logcat".to_owned()),
                    (Bottom::Terminal, "Terminal".to_owned()),
                ] {
                    let on = self.bottom == tab;
                    let text = RichText::new(label).font(theme::bold(13.0)).color(if on { STRONG } else { MUTED });
                    let r = ui.add(egui::Button::new(text).frame(false));
                    if on {
                        ui.painter().hline(r.rect.x_range(), r.rect.bottom() + 3.0, Stroke::new(2.0, ACCENT));
                    }
                    if r.clicked() {
                        self.bottom = tab;
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if icons::button(ui, Icon::Close, "Esconder o painel (reabra em Exibir)", true, MUTED).clicked() {
                        self.bottom_open = false;
                    }
                });
            });
            ui.add_space(4.0);
            match self.bottom {
                Bottom::Output => self.output_view(ui),
                Bottom::Logcat => {
                    let serial = self.target();
                    self.logcat.ui(ui, &self.sdk_root, serial.as_deref());
                }
                Bottom::Problems => self.problems_view(ui, problems),
                Bottom::Terminal => {
                    let ctx = ui.ctx().clone();
                    self.terminal.ui(ui, &self.sdk_root, &ctx);
                }
            }
        });
    }
}

const NO_BADGE: (&str, Color32) = ("", MUTED);

/// A letra colorida que identifica o tipo do arquivo.
pub(super) fn file_badge(path: &std::path::Path) -> (&'static str, Color32) {
    match highlight::lang_for(path) {
        highlight::Lang::Kotlin => ("K", Color32::from_rgb(0xb1, 0x7b, 0xff)),
        highlight::Lang::Java => ("J", Color32::from_rgb(0xff, 0xa2, 0x57)),
        highlight::Lang::Xml => ("<>", SUCCESS),
        _ => ("•", MUTED),
    }
}

/// Uma linha do menu lateral.
fn nav_item(ui: &mut egui::Ui, icon: Icon, text: &str, on: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 42.0), egui::Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, text));
    if on || resp.hovered() {
        ui.painter().rect_filled(rect, 8.0, if on { SELECTED } else { HOVER });
    }
    if on {
        let mark = egui::Rect::from_min_size(rect.left_top() + vec2(-10.0, 0.0), vec2(3.0, rect.height()));
        ui.painter().with_clip_rect(ui.clip_rect().expand(10.0)).rect_filled(mark, 2.0, ACCENT);
    }
    let color = if on { STRONG } else { TEXT };
    let icon_rect = egui::Rect::from_center_size(rect.left_center() + vec2(24.0, 0.0), vec2(19.0, 19.0));
    icons::draw(ui.painter(), icon_rect, icon, if on { ACCENT } else { MUTED });
    ui.painter().text(rect.left_center() + vec2(46.0, 0.0), egui::Align2::LEFT_CENTER, text, egui::FontId::proportional(14.5), color);
    resp.clicked()
}

/// Um botão da coluna de ícones.
fn rail_item(ui: &mut egui::Ui, icon: Icon, tip: &str, on: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(52.0, 46.0), egui::Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, tip));
    let back = rect.shrink2(vec2(7.0, 4.0));
    if on || resp.hovered() {
        ui.painter().rect_filled(back, 8.0, if on { SELECTED } else { HOVER });
    }
    if on {
        ui.painter().rect_filled(egui::Rect::from_min_size(rect.min, vec2(3.0, rect.height())), 2.0, ACCENT);
    }
    let color = if on || resp.hovered() { STRONG } else { MUTED };
    icons::draw(ui.painter(), egui::Rect::from_center_size(rect.center(), vec2(21.0, 21.0)), icon, color);
    resp.on_hover_text(tip).clicked()
}

/// Uma aba do topo. Devolve `(clicada, fechada)`.
fn file_tab(ui: &mut egui::Ui, icon: Option<Icon>, badge: (&str, Color32), title: &str, on: bool) -> (bool, bool) {
    let (mut clicked, mut closed) = (false, false);
    let tab = frame(if on { BG } else { SIDEBAR }).inner_margin(egui::Margin::symmetric(12, 0)).show(ui, |ui| {
        ui.set_height(38.0);
        ui.spacing_mut().item_spacing.x = 8.0;
        match icon {
            Some(icon) => {
                icons::show(ui, icon, 16.0, ACCENT);
            }
            None => {
                ui.label(RichText::new(badge.0).font(theme::bold(12.0)).color(badge.1));
            }
        }
        let color = if on { STRONG } else { MUTED };
        clicked = ui.add(egui::Label::new(RichText::new(title).color(color)).selectable(false).sense(egui::Sense::click())).clicked();
        let (rect, resp) = ui.allocate_exact_size(vec2(14.0, 14.0), egui::Sense::click());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Fechar {title}")));
        icons::draw(ui.painter(), rect, Icon::Close, if resp.hovered() { STRONG } else { MUTED });
        closed = resp.on_hover_text("Fechar").clicked();
    });
    if on {
        let r = tab.response.rect;
        ui.painter().rect_filled(egui::Rect::from_min_size(r.min, vec2(r.width(), 2.0)), 0.0, ACCENT);
    }
    (clicked, closed)
}
