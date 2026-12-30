//! A árvore de arquivos do Explorador. Esconde o que o Gradle e a IDE geram, junta numa linha as
//! pastas que só têm outra pasta dentro (`com/example/app`) e já abre no código do projeto.

use super::shell;
use crate::ui::theme::{self, ACCENT};
use eframe::egui::{self, RichText};
use std::fs;
use std::path::{Path, PathBuf};

/// Sempre escondida.
const GIT: &str = ".git";
const GENERATED: [&str; 3] = [".gradle", ".idea", ".kotlin"];
const MAX_ENTRIES: usize = 500;

pub(super) struct TreeView<'a> {
    pub selected: &'a Path,
    /// Aparece expandida na primeira vez, junto com as pastas acima dela.
    pub code_dir: &'a Path,
    /// Arquivo a mostrar agora: abre as pastas acima dele e rola até ele.
    pub reveal: Option<&'a Path>,
    pub show_generated: bool,
}

pub(super) fn is_project(path: &Path) -> bool {
    ["settings.gradle.kts", "settings.gradle"].iter().any(|f| path.join(f).is_file())
}

/// `build` só é saída do Gradle ao lado de um `build.gradle`; dentro do código pode ser um pacote.
fn is_generated(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else { return false };
    if !path.is_dir() {
        return false;
    }
    GENERATED.contains(&name)
        || (name == "build" && path.parent().is_some_and(|p| ["build.gradle.kts", "build.gradle"].iter().any(|f| p.join(f).is_file())))
}

/// O que a árvore mostra em `dir`: pastas primeiro, em ordem alfabética.
fn entries(dir: &Path, show_generated: bool) -> Vec<(PathBuf, bool)> {
    let Ok(read) = fs::read_dir(dir) else { return Vec::new() };
    let mut list: Vec<(PathBuf, bool)> = read
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.file_name().is_some_and(|n| n != GIT) && (show_generated || !is_generated(p)))
        .map(|p| {
            let is_dir = p.is_dir();
            (p, is_dir)
        })
        .collect();
    list.sort_by_cached_key(|(p, is_dir)| (!is_dir, p.file_name().map(|n| n.to_string_lossy().to_lowercase())));
    list.truncate(MAX_ENTRIES);
    list
}

/// Desce enquanto a pasta só tiver outra pasta dentro. Devolve a última e o nome composto.
fn compact(dir: &Path, show_generated: bool) -> (PathBuf, String) {
    let name_of = |p: &Path| p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let (mut end, mut label) = (dir.to_owned(), name_of(dir));
    // O limite evita um ciclo de links.
    for _ in 0..32 {
        match entries(&end, show_generated).as_slice() {
            [(only, true)] => {
                end = only.clone();
                label = format!("{label}/{}", name_of(only));
            }
            _ => break,
        }
    }
    (end, label)
}

/// Onde está o código do app (`app/src/main/java/com/…`); vazio se o projeto não segue esse formato.
pub(super) fn code_dir(project: &Path) -> PathBuf {
    ["java", "kotlin"]
        .iter()
        .map(|lang| project.join("app/src/main").join(lang))
        .find(|p| p.is_dir())
        .map(|p| compact(&p, false).0)
        .unwrap_or_default()
}

pub(super) fn show(
    ui: &mut egui::Ui,
    dir: &Path,
    view: &TreeView,
    to_open: &mut Option<PathBuf>,
    on_select: &mut Option<PathBuf>,
    on_new: &mut Option<(PathBuf, bool)>,
) {
    for (path, is_dir) in entries(dir, view.show_generated) {
        if is_dir {
            let (end, name) = compact(&path, view.show_generated);
            let on = view.selected.starts_with(&path) && end.starts_with(view.selected);
            let label = if on { RichText::new(name).color(ACCENT) } else { RichText::new(name) };
            let force = view.reveal.is_some_and(|f| f.starts_with(&path)).then_some(true);
            let r = egui::CollapsingHeader::new(label)
                .id_salt(&path)
                .default_open(view.code_dir.starts_with(&path))
                .open(force)
                .show(ui, |ui| show(ui, &end, view, to_open, on_select, on_new));
            if r.header_response.clicked() {
                *on_select = Some(end.clone());
            }
            r.header_response.context_menu(|ui| {
                if ui.button("Novo arquivo aqui").clicked() {
                    *on_new = Some((end.clone(), false));
                    ui.close();
                }
                if ui.button("Nova pasta aqui").clicked() {
                    *on_new = Some((end.clone(), true));
                    ui.close();
                }
            });
        } else {
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let (badge, color) = shell::file_badge(&path);
            let mut job = egui::text::LayoutJob::default();
            job.append(badge, 2.0, egui::TextFormat::simple(theme::bold(11.0), color));
            job.append(&name, 7.0, egui::TextFormat::simple(egui::FontId::proportional(13.5), theme::TEXT));
            let r = ui.selectable_label(path == view.selected, job);
            if view.reveal == Some(path.as_path()) {
                r.scroll_to_me(None);
            }
            if r.clicked() {
                *to_open = Some(path);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("emptyide-tree-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for dir in [".git", ".gradle", ".idea", "build", "app/build", "app/src/main/java/com/exemplo/app/build"] {
            fs::create_dir_all(root.join(dir)).unwrap();
        }
        for file in ["settings.gradle.kts", "build.gradle.kts", "app/build.gradle.kts", "app/src/main/java/com/exemplo/app/Main.kt"] {
            fs::write(root.join(file), "").unwrap();
        }
        root
    }

    fn names(dir: &Path, show_generated: bool) -> Vec<String> {
        entries(dir, show_generated).into_iter().map(|(p, _)| p.file_name().unwrap().to_string_lossy().into_owned()).collect()
    }

    #[test]
    fn hides_what_is_generated_but_not_a_package_called_build() {
        let root = project("hide");
        assert_eq!(names(&root, false), ["app", "build.gradle.kts", "settings.gradle.kts"]);
        assert_eq!(names(&root, true), [".gradle", ".idea", "app", "build", "build.gradle.kts", "settings.gradle.kts"], ".git continua de fora");
        assert_eq!(names(&root.join("app/src/main/java/com/exemplo/app"), false), ["build", "Main.kt"]);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn joins_folders_that_only_hold_a_folder_and_finds_the_code() {
        let root = project("compact");
        let code = root.join("app/src/main/java/com/exemplo/app");
        assert_eq!(compact(&root.join("app/src/main/java"), false), (code.clone(), "java/com/exemplo/app".to_owned()));
        assert_eq!(code_dir(&root), code);
        assert_eq!(code_dir(&root.join("app")), PathBuf::new());
        let _ = fs::remove_dir_all(root);
    }
}
