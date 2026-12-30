//! A busca rápida (Ctrl+K): comandos, projetos recentes e arquivos do projeto aberto, numa lista só.

use super::{App, Bottom};
use crate::ui::icons::{self, Icon};
use crate::ui::theme::{self, ACCENT, MUTED, STRONG};
use eframe::egui::{self, Key, Modifiers, RichText};
use std::path::{Path, PathBuf};

const MAX_FILES: usize = 4000;
const MAX_SHOWN: usize = 9;
const SKIP: [&str; 6] = [".git", ".gradle", ".idea", "build", "target", "node_modules"];

pub struct Palette {
    query: String,
    selected: usize,
    files: Vec<PathBuf>,
}

#[derive(Clone)]
enum Act {
    NewProject,
    OpenFolder,
    OpenFile,
    Home,
    Components,
    Autocomplete,
    Terminal,
    Build,
    Run,
    Project(PathBuf),
    File(PathBuf),
}

struct Entry {
    icon: Icon,
    title: String,
    detail: String,
    act: Act,
}

/// Todas as palavras digitadas aparecem em `text`, sem diferenciar maiúsculas.
fn matches(query: &str, text: &str) -> bool {
    let text = text.to_lowercase();
    query.to_lowercase().split_whitespace().all(|word| text.contains(word))
}

/// Os arquivos do projeto, sem as pastas geradas.
fn list_files(root: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut dirs = vec![root.to_owned()];
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            // `file_type` não segue links: um link para cima não prende a varredura num ciclo.
            let Ok(kind) = entry.file_type() else { continue };
            if kind.is_dir() {
                if !SKIP.iter().any(|s| entry.file_name() == *s) {
                    dirs.push(path);
                }
            } else if kind.is_file() {
                files.push(path);
                if files.len() == MAX_FILES {
                    return files;
                }
            }
        }
    }
    files.sort();
    files
}

impl App {
    pub(super) fn open_palette(&mut self) {
        // Só varre pastas de projeto: a pasta inicial pode ser a pasta pessoal inteira.
        let project = ["settings.gradle.kts", "settings.gradle"].iter().any(|f| self.folder.join(f).exists());
        let files = if project { list_files(&self.folder) } else { Vec::new() };
        self.palette = Some(Palette { query: String::new(), selected: 0, files });
    }

    fn palette_entries(&self, palette: &Palette) -> Vec<Entry> {
        let entry = |icon, title: &str, detail: &str, act| Entry { icon, title: title.into(), detail: detail.into(), act };
        let mut all = vec![
            entry(Icon::Folder, "Novo projeto", "comando", Act::NewProject),
            entry(Icon::Files, "Abrir projeto", "comando", Act::OpenFolder),
            entry(Icon::Files, "Abrir arquivo", "comando", Act::OpenFile),
            entry(Icon::Home, "Início", "comando", Act::Home),
            entry(Icon::Components, "Componentes", "comando", Act::Components),
            entry(Icon::Terminal, "Terminal", "comando", Act::Terminal),
        ];
        let toggle = if self.setup.suggesting() { "Desligar autocomplete" } else { "Ligar autocomplete" };
        all.push(entry(Icon::Components, toggle, "comando", Act::Autocomplete));
        if self.can_build().is_ok() {
            all.push(entry(Icon::Hammer, "Compilar", "comando", Act::Build));
        }
        if self.can_run().is_ok() {
            all.push(entry(Icon::Play, "Executar", "comando", Act::Run));
        }
        let name = |p: &Path| p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        all.extend(self.recent.iter().map(|r| entry(Icon::Folder, &name(&r.path), &r.path.display().to_string(), Act::Project(r.path.clone()))));
        all.extend(palette.files.iter().map(|f| {
            let rel = f.strip_prefix(&self.folder).unwrap_or(f).display().to_string();
            entry(Icon::Files, &name(f), &rel, Act::File(f.clone()))
        }));
        all.retain(|e| matches(&palette.query, &format!("{} {}", e.title, e.detail)));
        // Quem tem o que foi digitado no nome vem antes de quem só tem no caminho.
        all.sort_by_key(|e| !matches(&palette.query, &e.title));
        all.truncate(MAX_SHOWN);
        all
    }

    pub(super) fn palette_window(&mut self, ctx: &egui::Context) {
        let Some(mut palette) = self.palette.take() else { return };
        // As setas e o Enter são da lista, não da caixa de texto.
        let (up, down, enter) = ctx.input_mut(|i| {
            (i.consume_key(Modifiers::NONE, Key::ArrowUp), i.consume_key(Modifiers::NONE, Key::ArrowDown), i.consume_key(Modifiers::NONE, Key::Enter))
        });
        let count = self.palette_entries(&palette).len();
        if count > 0 {
            palette.selected = (palette.selected.min(count - 1) + usize::from(down) + if up { count - 1 } else { 0 }) % count;
        }
        let mut chosen = None;
        let area = egui::Modal::default_area(egui::Id::unique("palette")).anchor(egui::Align2::CENTER_TOP, [0.0, 90.0]);
        let modal = egui::Modal::new(egui::Id::unique("palette")).area(area).show(ctx, |ui| {
            ui.set_width(560.0);
            let input = ui.add(egui::TextEdit::singleline(&mut palette.query).hint_text("Buscar projetos, arquivos ou comandos…").desired_width(f32::INFINITY));
            input.request_focus();
            if input.changed() {
                palette.selected = 0;
            }
            ui.add_space(6.0);
            let entries = self.palette_entries(&palette);
            if entries.is_empty() {
                ui.label(RichText::new("Nada encontrado.").color(MUTED));
            }
            for (i, e) in entries.iter().enumerate() {
                let on = i == palette.selected;
                let row = egui::Frame::new().fill(if on { theme::SELECTED } else { egui::Color32::TRANSPARENT }).corner_radius(7.0).inner_margin(egui::Margin::symmetric(10, 6));
                let response = row
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            icons::show(ui, e.icon, 16.0, if on { ACCENT } else { MUTED });
                            ui.add(egui::Label::new(RichText::new(&e.title).color(STRONG)).selectable(false));
                            ui.add(egui::Label::new(RichText::new(&e.detail).small().color(MUTED)).selectable(false).truncate());
                        });
                    })
                    .response
                    .interact(egui::Sense::click());
                if response.clicked() || (on && enter) {
                    chosen = Some(e.act.clone());
                }
            }
        });
        match chosen {
            Some(act) => self.run_act(act, ctx),
            None if modal.should_close() => {}
            None => self.palette = Some(palette),
        }
    }

    fn run_act(&mut self, act: Act, ctx: &egui::Context) {
        match act {
            Act::NewProject => self.ask_new_project(),
            Act::OpenFolder => self.ask_folder(),
            Act::OpenFile => self.ask_file(),
            Act::Home => self.go_home(),
            Act::Components => self.show_setup = true,
            Act::Autocomplete => self.toggle_autocomplete(),
            Act::Terminal => {
                self.show_home = false;
                self.show_setup = false;
                self.open_panel(Bottom::Terminal);
            }
            Act::Build => self.compile(ctx),
            Act::Run => self.play(ctx),
            Act::Project(path) => self.open_project(&path),
            Act::File(path) => self.open_file(&path),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(ctx: &egui::Context, app: &mut App, events: Vec<egui::Event>) {
        let mut input = egui::RawInput::default();
        input.screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 800.0)));
        input.events = events;
        let mut out = ctx.run_ui(input, |ui| app.draw(ui));
        out.textures_delta.clear();
    }

    fn press(ctx: &egui::Context, app: &mut App, key: Key, modifiers: Modifiers) {
        let event = egui::Event::Key { key, physical_key: Some(key), pressed: true, repeat: false, modifiers };
        frame(ctx, app, vec![egui::Event::ModifiersChanged(modifiers), event]);
        frame(ctx, app, vec![egui::Event::ModifiersChanged(Modifiers::NONE)]);
    }

    #[test]
    fn words_match_in_any_order_and_case() {
        assert!(matches("main kt", "MainActivity.kt app/src"));
        assert!(matches("", "qualquer coisa"));
        assert!(!matches("main java", "MainActivity.kt"));
    }

    /// Ctrl+K, digitar parte do nome e Enter abre o arquivo do projeto; as pastas geradas ficam de fora.
    #[test]
    fn ctrl_k_opens_a_project_file_by_name() {
        let dir = std::env::temp_dir().join(format!("emptyide-palette-{}", std::process::id()));
        for folder in ["app/src", "app/build"] {
            std::fs::create_dir_all(dir.join(folder)).unwrap();
        }
        std::fs::write(dir.join("settings.gradle.kts"), "").unwrap();
        std::fs::write(dir.join("app/src/Placar.kt"), "class Placar").unwrap();
        std::fs::write(dir.join("app/build/Placar.class"), "").unwrap();
        assert_eq!(list_files(&dir).len(), 2);

        let ctx = egui::Context::default();
        let mut app = App::build(&ctx, vec![dir.display().to_string()]);
        app.setup.autocomplete = false;
        app.show_setup = false;
        frame(&ctx, &mut app, vec![]);
        press(&ctx, &mut app, Key::K, Modifiers::COMMAND);
        assert!(app.palette.is_some(), "Ctrl+K abre a busca");
        frame(&ctx, &mut app, vec![egui::Event::Text("placar".into())]);
        press(&ctx, &mut app, Key::Enter, Modifiers::NONE);
        assert!(app.palette.is_none());
        assert_eq!(app.tabs.first().map(|t| t.path.clone()), Some(dir.join("app/src/Placar.kt")));
        let _ = std::fs::remove_dir_all(dir);
    }
}
