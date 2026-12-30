//! A tela "Componentes": a pessoa diz o que vai usar, vê o que será baixado e remove o que sobra.

use super::{App, flavor};
use crate::android::catalog::{self, Kind};
use crate::android::components::{self, Language};
use crate::editor::highlight;
use crate::android::components::Setup;
use crate::android::sdk;
use crate::ui::theme::{self, ERROR, MUTED, STRONG, SUCCESS, WARNING};
use crate::system::thermal;
use eframe::egui::{self, RichText};
use std::collections::BTreeMap;
use std::sync::mpsc::{self, Receiver};

/// Nome, na lista de instalados, do cache de dependências baixado pelo Gradle (não é um pacote).
const GRADLE_CACHE: &str = "gradle-home";
/// A partir desta largura, a tela de Componentes usa duas colunas.
const TWO_COLUMNS: f32 = 900.0;

/// Espaço em disco de cada item instalado, medido numa thread (o NDK tem milhares de arquivos).
#[derive(Default)]
pub struct DiskUsage {
    sizes: BTreeMap<String, u64>,
    rx: Option<Receiver<BTreeMap<String, u64>>>,
    /// Há o que medir de novo (instalou, removeu ou compilou).
    stale: bool,
}

impl DiskUsage {
    pub fn new() -> Self {
        Self { stale: true, ..Self::default() }
    }

    pub fn invalidate(&mut self) {
        self.stale = true;
    }

    fn update(&mut self, root: &std::path::Path, installed: &BTreeMap<String, String>, ctx: &egui::Context) {
        if let Some(rx) = &self.rx
            && let Ok(sizes) = rx.try_recv()
        {
            self.sizes = sizes;
            self.rx = None;
        }
        if !self.stale || self.rx.is_some() {
            return;
        }
        self.stale = false;
        let (tx, rx) = mpsc::channel();
        let (root, ctx) = (root.to_owned(), ctx.clone());
        let paths: Vec<String> = installed.keys().cloned().collect();
        std::thread::spawn(move || {
            let mut sizes: BTreeMap<String, u64> =
                paths.into_iter().map(|p| (p.clone(), sdk::dir_size(&root.join(sdk::package_dir(&p))))).collect();
            sizes.insert(GRADLE_CACHE.to_owned(), sdk::dir_size(&root.join(GRADLE_CACHE)));
            let _ = tx.send(sizes);
            ctx.request_repaint();
        });
        self.rx = Some(rx);
    }

    pub fn total(&self) -> u64 {
        self.sizes.values().sum()
    }
}

impl App {
    pub(super) fn setup_page(&mut self, ui: &mut egui::Ui) {
        self.disk.update(&self.sdk_root, &self.installed, ui.ctx());
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            // Numa janela larga, as escolhas ficam à esquerda e o resultado delas à direita.
            let two = ui.available_width() >= TWO_COLUMNS;
            let width = ui.available_width().min(if two { 1180.0 } else { 760.0 });
            let side = ((ui.available_width() - width) / 2.0).max(0.0);
            ui.horizontal(|ui| {
                ui.add_space(side);
                ui.vertical(|ui| {
                    ui.set_width(width - 16.0);
                    ui.add_space(16.0);
                    ui.label(RichText::new("O que você vai usar?").heading().color(STRONG));
                    ui.label(RichText::new("O app baixa só o que estiver marcado. Dá para mudar quando quiser.").color(MUTED));
                    ui.add_space(14.0);
                    let before = self.setup.clone();
                    if two {
                        ui.columns(2, |columns| {
                            self.choice_cards(&mut columns[0]);
                            self.temperature_card(&mut columns[0]);
                            self.apply_choices(&before);
                            self.download_card(&mut columns[1]);
                            self.installed_card(&mut columns[1]);
                        });
                    } else {
                        self.choice_cards(ui);
                        self.temperature_card(ui);
                        self.apply_choices(&before);
                        self.download_card(ui);
                        self.installed_card(ui);
                    }
                });
            });
        });
    }

    /// Liga ou desliga as sugestões. Ligar quando o autocomplete nem foi escolhido também o marca para
    /// instalar.
    pub(super) fn toggle_autocomplete(&mut self) {
        let before = self.setup.clone();
        let on = !self.setup.suggesting();
        self.setup.suggest = on;
        self.setup.autocomplete |= on;
        self.apply_choices(&before);
    }

    pub(super) fn memory_choices(&mut self, ui: &mut egui::Ui) {
        ui.radio_value(&mut self.setup.full_autocomplete, false, "Leve: em Rust, quase sem memória");
        ui.radio_value(&mut self.setup.full_autocomplete, true, "Completo: com erros enquanto digita, em Java");
        if !self.setup.full_autocomplete {
            note(ui, "Sugere nomes do projeto, classes do Android e métodos. Os erros aparecem ao compilar.");
            return;
        }
        ui.label("Memória máxima do autocomplete");
        ui.horizontal_wrapped(|ui| {
            for (mb, label) in components::LSP_MEMORY {
                ui.radio_value(&mut self.setup.lsp_memory, mb, label);
            }
        });
        note(ui, "Vale para cada servidor, e o processo passa um pouco disso. Se as sugestões pararem, aumente.");
    }

    pub(super) fn apply_choices(&mut self, before: &Setup) {
        if self.setup != *before {
            self.setup_changed(before);
        }
    }

    fn choice_cards(&mut self, ui: &mut egui::Ui) {
        theme::card(ui, "Linguagem do app", |ui| {
            ui.horizontal(|ui| {
                ui.radio_value(&mut self.setup.language, Language::Kotlin, "Kotlin");
                ui.radio_value(&mut self.setup.language, Language::Java, "Java");
            });
            ui.checkbox(&mut self.setup.build, "Compilar neste computador")
                .on_hover_text("JDK, Gradle, plataforma do Android e build-tools");
            if ui.checkbox(&mut self.setup.autocomplete, "Autocomplete").changed() {
                self.setup.suggest = true;
            }
            note(ui, "Dá para desligar e trocar de modo na barra de baixo.");
            if self.setup.autocomplete {
                self.memory_choices(ui);
            }
        });
        theme::card(ui, "Onde você vai testar", |ui| {
            ui.checkbox(&mut self.setup.phone, "No meu celular, por cabo USB");
            note(ui, "O mais leve: só o adb. Ative a \"Depuração USB\" nas opções do desenvolvedor do celular.");
            ui.checkbox(&mut self.setup.emulator, "Num emulador, neste computador");
            note(ui, "Pesado: baixa centenas de MB, usa mais de 1,5 GB de memória e esquenta a máquina.");
            if self.setup.emulator {
                self.image_picker(ui);
            }
        });
        theme::card(ui, "Extras", |ui| {
            ui.checkbox(&mut self.setup.native, "Código C/C++ (NDK e CMake)");
            note(ui, "Só se o seu app tiver código nativo. O NDK ocupa vários GB.");
            ui.checkbox(&mut self.setup.sources, "Código-fonte do Android");
            ui.checkbox(&mut self.setup.cmdline, "Ferramentas de linha de comando (sdkmanager, lint)");
        });
        theme::card(ui, "Desempenho", |ui| {
            ui.checkbox(&mut self.setup.economy, "Modo econômico: menos calor e memória");
            note(
                ui,
                "Compila com 2 trabalhadores em prioridade baixa e limita o emulador a 2 núcleos. Compilar fica mais lento. Não é um limite de temperatura.",
            );
            ui.add_space(8.0);
            ui.checkbox(&mut self.setup.light_build, "Compilação leve, sem Gradle");
            note(ui, "Vale para projetos simples, sem bibliotecas externas; os outros continuam no Gradle. Em Kotlin usa o compilador que vem com o autocomplete.");
            ui.add_space(8.0);
            ui.label("Fechar o Gradle");
            ui.horizontal_wrapped(|ui| {
                for (minutes, label) in components::GRADLE_IDLE {
                    ui.radio_value(&mut self.setup.gradle_idle, minutes, label);
                }
            });
            note(ui, "Aberto, ele ocupa mais de 1 GB e a próxima compilação começa mais rápido. Fechar não apaga nada.");
        });
    }

    fn temperature_card(&mut self, ui: &mut egui::Ui) {
        let now = self.guard.as_ref().and_then(thermal::Guard::temperature);
        theme::card(ui, "Temperatura máxima", |ui| {
            if !cfg!(target_os = "linux") {
                note(ui, "O vigia de temperatura por enquanto só funciona no Linux.");
                return;
            }
            ui.checkbox(&mut self.setup.temp_guard, "Pausar quando o computador esquentar demais");
            ui.add_enabled(
                self.setup.temp_guard,
                egui::Slider::new(&mut self.setup.temp_limit, thermal::MIN_LIMIT..=thermal::MAX_LIMIT).text("°C, no máximo"),
            );
            match now {
                Some(t) => {
                    ui.label(format!("CPU agora: {t} °C"));
                    if self.setup.temp_guard && t >= thermal::pause_at(self.setup.temp_limit) {
                        ui.colored_label(WARNING, "Seu computador já está nessa temperatura: tudo ficará pausado até esfriar.");
                    }
                }
                None => {
                    ui.colored_label(WARNING, "Não achei um sensor de CPU neste computador: o vigia não tem o que ler.");
                }
            }
            note(
                ui,
                &format!(
                    "Pausa a {} °C o que o app iniciou (compilação, emulador, autocomplete e terminal) e continua ao esfriar. \
                     Outros programas não são controlados, e a temperatura ainda pode passar do limite por um instante.",
                    thermal::pause_at(self.setup.temp_limit)
                ),
            );
        });
    }

    fn image_picker(&mut self, ui: &mut egui::Ui) {
        let recommended = self.catalog.recommended_image().map(|p| p.path.clone());
        let describe = |p: &catalog::Package, installed: bool| {
            let mut text = format!(
                "API {} · {} · {} · {}",
                p.api.as_deref().unwrap_or("?"),
                flavor(p),
                p.abi.as_deref().unwrap_or("?"),
                catalog::human_size(p.size)
            );
            if recommended.as_deref() == Some(p.path.as_str()) {
                text += " · recomendada";
            }
            if installed {
                text += " · instalada";
            }
            text
        };
        let images = self.catalog.images();
        let current = self
            .selected_image
            .as_ref()
            .and_then(|path| images.iter().find(|p| &p.path == path))
            .map_or_else(|| "Escolha a versão do Android".to_owned(), |p| describe(p, self.installed.contains_key(&p.path)));
        let mut chosen = None;
        ui.horizontal(|ui| {
            ui.label("Imagem:");
            egui::ComboBox::from_id_salt("setup-image").selected_text(current).width((ui.available_width() - 8.0).min(420.0)).show_ui(ui, |ui| {
                for p in images {
                    let on = self.selected_image.as_deref() == Some(p.path.as_str());
                    if ui.selectable_label(on, describe(p, self.installed.contains_key(&p.path))).clicked() {
                        chosen = Some(p.path.clone());
                    }
                }
            });
        });
        if chosen.is_some() {
            self.selected_image = chosen;
        }
    }

    /// O que as escolhas ainda pedem, com o tamanho, e o botão de instalar.
    fn download_card(&mut self, ui: &mut egui::Ui) {
        theme::card(ui, "A baixar", |ui| {
            if let Some(job) = &self.job {
                ui.label(format!("{}: {}", job.name, job.phase));
                let frac = if job.total > 0 { job.done as f32 / job.total as f32 } else { 0.0 };
                ui.add(egui::ProgressBar::new(frac.min(1.0)).show_percentage());
                if !self.queue.is_empty() {
                    note(ui, &format!("Na fila: {}", self.queue.len()));
                }
                return;
            }
            if self.catalog_rx.is_some() {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Lendo o catálogo oficial do Google…");
                });
                return;
            }
            if self.catalog.packages.is_empty() {
                ui.colored_label(ERROR, "Sem catálogo. Verifique a conexão e reabra o app.");
                return;
            }
            let plan = self.plan();
            // Um tipo pedido que o catálogo não trouxe (falha de rede) não pode passar por "instalado".
            let missing: Vec<String> = self
                .setup
                .kinds()
                .into_iter()
                .filter(|k| self.catalog.latest(*k).is_none())
                .map(|k| format!("{k:?}"))
                .collect();
            if !missing.is_empty() {
                ui.colored_label(WARNING, format!("Não encontrei no catálogo: {}. Veja os avisos na aba Saída.", missing.join(", ")));
            }
            if plan.is_empty() {
                if self.setup.kinds().is_empty() {
                    note(ui, "Nada marcado.");
                } else if missing.is_empty() {
                    ui.colored_label(SUCCESS, "Tudo o que você marcou está instalado.");
                }
                return;
            }
            egui::Grid::new("setup-plan").num_columns(2).spacing([24.0, 4.0]).show(ui, |ui| {
                for p in &plan {
                    let name = if p.kind == Kind::SystemImage { components::label(&p.path) } else { p.name.clone() };
                    ui.label(name);
                    ui.label(RichText::new(catalog::human_size(p.size)).color(MUTED));
                    ui.end_row();
                }
            });
            ui.add_space(8.0);
            let total: u64 = plan.iter().map(|p| p.size).sum();
            let waiting = self.pending_license.is_some();
            if ui.add_enabled(!waiting, theme::primary(format!("Instalar ({} de download)", catalog::human_size(total)))).clicked() {
                self.request_install(plan);
            }
        });
    }

    fn installed_card(&mut self, ui: &mut egui::Ui) {
        let mut remove = None;
        let busy = self.job.is_some() || self.build_rx.is_some() || self.run_rx.is_some() || !self.running.is_empty();
        theme::card(ui, "Instalado", |ui| {
            if self.installed.is_empty() {
                note(ui, "Nada ainda.");
                return;
            }
            note(ui, &format!("{} em disco, em {}", catalog::human_size(self.disk.total()), self.sdk_root.display()));
            let cache = self.disk.sizes.get(GRADLE_CACHE).copied().unwrap_or(0);
            let rows: Vec<(String, String, Option<&'static str>)> = self
                .installed
                .keys()
                .map(|p| (p.clone(), components::label(p), self.setup.removable_reason(p, &self.catalog)))
                .chain((cache > 0).then(|| (GRADLE_CACHE.to_owned(), "Cache do Gradle (dependências baixadas)".to_owned(), None)))
                .collect();
            egui::Grid::new("setup-installed").num_columns(3).spacing([16.0, 8.0]).show(ui, |ui| {
                for (path, label, reason) in rows {
                    ui.vertical(|ui| {
                        ui.set_max_width(300.0);
                        ui.label(label);
                        if let Some(reason) = reason {
                            ui.label(RichText::new(reason).small().color(WARNING));
                        }
                    });
                    let size = self.disk.sizes.get(&path).map_or_else(|| "…".to_owned(), |s| catalog::human_size(*s));
                    ui.label(RichText::new(size).color(MUTED));
                    let confirming = self.confirm_remove.as_deref() == Some(path.as_str());
                    let text = if confirming { RichText::new("Confirmar").color(ERROR) } else { RichText::new("Remover") };
                    let button = ui
                        .add_enabled(!busy, egui::Button::new(text).small())
                        .on_disabled_hover_text("Espere a tarefa terminar e feche o emulador");
                    if button.clicked() {
                        if confirming {
                            remove = Some(path);
                        } else {
                            self.confirm_remove = Some(path);
                        }
                    }
                    ui.end_row();
                }
            });
        });
        if let Some(path) = remove {
            self.remove_installed(&path);
        }
    }

    fn remove_installed(&mut self, path: &str) {
        self.confirm_remove = None;
        // O servidor de linguagem pode estar usando os arquivos que vão sair.
        self.stop_language_servers();
        let result = if path == GRADLE_CACHE {
            std::fs::remove_dir_all(self.sdk_root.join(GRADLE_CACHE)).map_err(|e| e.to_string())
        } else {
            sdk::uninstall(&self.sdk_root, path)
        };
        match result {
            Ok(()) => self.log.push(format!("{} removido.", components::label(path))),
            Err(e) => self.log.push(format!("Não removi {}: {e}", components::label(path))),
        }
        self.installed = sdk::installed(&self.sdk_root);
        self.disk.invalidate();
    }

    pub(super) fn stop_language_servers(&mut self) {
        // Um servidor pausado não responderia ao pedido de encerrar.
        if [highlight::Lang::Java, highlight::Lang::Kotlin].into_iter().any(|l| self.ac.client(l).is_some()) {
            self.release_guard();
        }
        self.ac.stop();
        for t in &mut self.tabs {
            t.lsp_version = 0;
        }
        self.popup = None;
        self.pending = None;
    }

    /// Grava as escolhas e aplica o que vale na hora.
    fn setup_changed(&mut self, before: &Setup) {
        if let Err(e) = self.setup.save(&self.sdk_root) {
            self.log.push(format!("Não gravei suas escolhas: {e}"));
        }
        if let Some(guard) = &self.guard {
            guard.set_limit(self.setup.limit());
        }
        if let Some(daemons) = &self.daemons {
            daemons.set_minutes(self.setup.gradle_idle);
        }
        // Mexer no limite de temperatura ou no Gradle não reinicia o autocomplete.
        if !self.setup.same_tools(before) {
            self.stop_language_servers();
            self.confirm_remove = None;
        }
    }

    /// Uma frase sobre o que ainda falta, para a barra de status e a tela inicial.
    pub(super) fn setup_summary(&self) -> String {
        if self.catalog_rx.is_some() || self.catalog.packages.is_empty() {
            return format!("{} componente(s) instalado(s)", self.installed.len());
        }
        match self.plan().len() {
            0 => "Componentes em dia".to_owned(),
            n => format!("Faltam {n} componente(s)"),
        }
    }
}

fn note(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).small().color(MUTED));
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui;

    fn pkg(path: &str, kind: Kind) -> catalog::Package {
        catalog::Package {
            path: path.into(),
            name: path.into(),
            kind,
            api: None,
            abi: None,
            revision: (1, 0, 0),
            size: 1 << 20,
            url: String::new(),
            checksum: String::new(),
            license: String::new(),
            package_xml: String::new(),
        }
    }

    /// Desenha a tela sem janela, com um SDK temporário: o plano segue as escolhas e Remover apaga só o item.
    #[test]
    fn setup_page_lists_what_is_missing_and_removes_what_is_left_over() {
        let root = std::env::temp_dir().join(format!("emptyide-page-{}", std::process::id()));
        std::fs::create_dir_all(root.join("emulator")).unwrap();
        std::fs::write(root.join("emulator/bin"), vec![1u8; 4096]).unwrap();
        std::fs::write(root.join("installed.txt"), "emulator\t1.0.0\n").unwrap();

        let ctx = egui::Context::default();
        let mut app = App::build(&ctx, vec![]);
        app.sdk_root = root.clone();
        app.installed = sdk::installed(&root);
        app.catalog_rx = None;
        app.catalog.packages = vec![pkg("platform-tools", Kind::PlatformTools), pkg("emulator", Kind::Emulator)];
        app.setup = Setup { build: false, autocomplete: false, ..Setup::default() };
        app.disk.invalidate();

        let paths = |app: &App| app.plan().into_iter().map(|p| p.path).collect::<Vec<_>>();
        assert_eq!(paths(&app), ["platform-tools"], "só o celular: nada de emulador");

        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while app.disk.total() == 0 {
            let out = ctx.run_ui(egui::RawInput::default(), |ui| app.setup_page(ui));
            out.drop_without_applying_deltas();
            assert!(std::time::Instant::now() < deadline, "o tamanho em disco não foi medido");
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert_eq!(app.setup.removable_reason("emulator", &app.catalog), Some("não usado nas suas escolhas"));

        app.remove_installed("emulator");
        assert!(!root.join("emulator").exists() && app.installed.is_empty());
        let _ = std::fs::remove_dir_all(root);
    }
}
