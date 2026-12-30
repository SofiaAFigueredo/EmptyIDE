//! O estado do app e o que cada painel mostra. A moldura da janela (menu, navegação, abas, painel
//! inferior e status) fica em `shell.rs`.

use crate::editor::autocomplete::{self, Manager as AutoComplete, Popup};
use crate::android::avd;
use crate::editor::diagnostics;
use crate::ui::dialog::{self, Pick};
use crate::android::catalog::{self, Catalog, Kind, Package};
use crate::android::components::{Language, Setup};
use crate::system::daemons;
use crate::android::lightbuild;
use crate::editor::highlight;
use crate::ui::icons::{self, Icon};
use crate::android::logcat::LogcatView;
use crate::ui::brand;
use crate::system::terminal::Terminal;
use crate::editor::lsp;
use crate::editor::preview;
use crate::editor::quick;
use crate::editor::problems::{self, Problem};
use crate::android::project;
use crate::system::recent;
use crate::editor::files;
use crate::editor::search::{self, Hit};
use crate::editor::servers;
use crate::android::simulator::SimulatorView;
use crate::android::toolchain;
use crate::android::sdk::{self, Event};
use crate::system::thermal;
use crate::ui::theme::{self, ACCENT, BG, ERROR, MUTED, SIDEBAR, STRONG, SUCCESS, WARNING};
use eframe::egui::{self, Color32, RichText};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant};

mod setup_view;
mod shell;
mod home;
mod palette;
mod tree;

const MAX_OPEN_BYTES: u64 = 2 * 1024 * 1024;
/// Acima disso o realce é desligado, porque o texto é re-analisado a cada quadro.
const MAX_HIGHLIGHT_BYTES: usize = 300_000;

#[derive(PartialEq, Clone, Copy)]
enum Bottom {
    Output,
    Problems,
    Logcat,
    Terminal,
}

#[derive(PartialEq, Clone, Copy, Debug)]
enum View {
    Explorer,
    Search,
    Devices,
}

struct Tab {
    path: PathBuf,
    text: String,
    dirty: bool,
    /// Linha para onde rolar na próxima vez que o editor for desenhado.
    goto: Option<u32>,
    /// Versão do documento no servidor de linguagem; 0 enquanto não foi aberto lá.
    lsp_version: i32,
}

/// A barra de busca do editor (Ctrl+F) e a de substituição (Ctrl+H).
#[derive(Default)]
struct Find {
    open: bool,
    show_replace: bool,
    query: String,
    replace: String,
    case_sensitive: bool,
    /// Pedir o foco para a caixa de busca no próximo quadro.
    focus: bool,
    /// Índice da ocorrência selecionada e o trecho dela, em bytes.
    current: Option<usize>,
    selected: Option<(usize, usize)>,
}

enum SearchMsg {
    File(Vec<Hit>),
    Done(search::Stats),
}

/// A busca em todos os arquivos do projeto (Ctrl+Shift+F).
#[derive(Default)]
struct SearchState {
    query: String,
    case_sensitive: bool,
    /// Resultados agrupados por arquivo, na ordem em que chegam.
    results: Vec<(PathBuf, Vec<Hit>)>,
    rx: Option<Receiver<SearchMsg>>,
    cancel: Option<Arc<AtomicBool>>,
    stats: Option<search::Stats>,
    focus: bool,
}

/// O formulário de arquivo ou pasta novos, no Explorador.
struct NewEntry {
    folder: bool,
    name: String,
    error: Option<String>,
    focus: bool,
}

/// Pedido de completion em andamento.
struct Pending {
    rx: Receiver<Result<serde_json::Value, String>>,
    tab: usize,
    origin: usize,
    /// Pedido feito com Ctrl+Espaço (e não ao digitar): vale avisar se vier vazio.
    explicit: bool,
}

enum BuildMsg {
    Line(String),
    Done(Result<Option<PathBuf>, String>),
}

enum RunMsg {
    Line(String),
    Done(Result<(), String>),
}

struct Job {
    name: String,
    rx: Receiver<Event>,
    phase: String,
    done: u64,
    total: u64,
}

pub struct App {
    view: View,
    sdk_root: PathBuf,
    catalog: Catalog,
    catalog_rx: Option<Receiver<(Catalog, Vec<String>)>>,
    installed: BTreeMap<String, String>,
    accepted: BTreeSet<String>,
    selected_image: Option<String>,
    /// O que a pessoa disse que vai usar; decide o que é baixado.
    setup: Setup,
    /// A tela Componentes está no lugar do editor.
    show_setup: bool,
    /// A tela inicial está no lugar do editor.
    show_home: bool,
    /// Projetos abertos por último, o mais recente primeiro.
    recent: Vec<recent::Recent>,
    /// A busca rápida (Ctrl+K), quando aberta.
    palette: Option<palette::Palette>,
    /// O painel inferior está aberto.
    bottom_open: bool,
    disk: setup_view::DiskUsage,
    /// Item instalado cujo botão Remover espera a confirmação.
    confirm_remove: Option<String>,
    /// Celulares que o adb enxerga.
    phones: Vec<avd::Device>,
    phones_rx: Option<Receiver<Vec<avd::Device>>>,
    phones_at: Option<Instant>,
    /// Aparelho escolhido para Executar, Logcat e Captura.
    device: Option<String>,
    /// Este app subiu o servidor adb ou o daemon do Gradle: encerrar ao sair.
    used_adb: bool,
    used_gradle: bool,
    /// Fecha o Gradle parado. `None` nos testes, para não mexer em processos.
    daemons: Option<daemons::Watcher>,
    /// Há uma compilação rodando: o Gradle não está parado.
    building: Arc<AtomicBool>,
    /// Pausa o que o app roda quando esquenta. `None` nos testes, para não mexer em processos.
    guard: Option<thermal::Guard>,
    was_paused: bool,
    focus_folder: bool,
    /// A janela do sistema aberta para escolher uma pasta ou um arquivo.
    picking: Option<(Pick, Receiver<dialog::Picked>)>,
    /// Sem janela do sistema, o Explorador mostra o campo para digitar o caminho.
    type_path: bool,
    /// Pasta do código do projeto: já aparece expandida na árvore.
    code_dir: PathBuf,
    /// Arquivo que a árvore precisa mostrar, e por quantos quadros ainda insistir.
    reveal: Option<(PathBuf, u8)>,
    /// Mostrar `.gradle`, `.idea`, `build` e afins na árvore.
    show_generated: bool,
    queue: VecDeque<Package>,
    job: Option<Job>,
    pending_license: Option<Vec<Package>>,
    folder: PathBuf,
    folder_input: String,
    tabs: Vec<Tab>,
    active: usize,
    avds: Vec<String>,
    running: Vec<(String, u16, std::process::Child)>,
    ac: AutoComplete,
    /// Prévia do layout XML aberto, à direita.
    preview: preview::Preview,
    show_preview: bool,
    /// O autocomplete leve, sem servidor.
    quick: quick::Quick,
    /// O catálogo do Google já foi pedido.
    catalog_asked: bool,
    /// A tela do dispositivo ao vivo, no painel da direita.
    sim: SimulatorView,
    find: Find,
    search: SearchState,
    new_entry: Option<NewEntry>,
    /// A pasta escolhida no Explorador (onde o arquivo novo é criado).
    explorer_sel: PathBuf,
    /// O que o Gradle reclamou na última compilação, por arquivo (chave: `lsp::uri_key`); é apagado do
    /// arquivo que o usuário edita, porque as posições deixam de valer.
    build_problems: HashMap<String, (PathBuf, Vec<Problem>)>,
    show_sim: bool,
    /// Abrir o emulador na janela dele, em vez de dentro do app.
    separate_window: bool,
    popup: Option<Popup>,
    pending: Option<Pending>,
    /// Cursor (índice de caractere) do editor no último quadro.
    cursor: usize,
    /// Posição em que o cursor deve ficar no próximo quadro (depois de aceitar uma sugestão).
    set_cursor: Option<(usize, usize)>,
    bottom: Bottom,
    logcat: LogcatView,
    terminal: Terminal,
    /// Pasta que o terminal seguiu da última vez; o `cd` do usuário não é desfeito a cada quadro.
    term_folder: PathBuf,
    new_project: Option<(String, String)>,
    build_rx: Option<Receiver<BuildMsg>>,
    build_started: Instant,
    /// Deu certo? Quanto demorou?
    last_build: Option<(bool, Duration)>,
    run_rx: Option<Receiver<RunMsg>>,
    last_apk: Option<PathBuf>,
    /// O projeto a instalar e abrir quando a compilação em andamento terminar (botão Executar).
    run_after: Option<PathBuf>,
    log: Vec<String>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        // `emptyide [pasta] [arquivo]` abre o projeto direto no Explorador.
        let mut app = Self::build(&cc.egui_ctx, std::env::args().skip(1).collect());
        app.start_guard(&cc.egui_ctx);
        app.daemons = Some(daemons::Watcher::start(&app.sdk_root, app.setup.gradle_idle, app.building.clone()));
        // Só o app de verdade grava os recentes: os testes abrem pastas temporárias.
        if !app.show_home {
            let folder = app.folder.clone();
            app.remember(&folder);
        }
        app
    }

    fn start_guard(&mut self, ctx: &egui::Context) {
        if !cfg!(target_os = "linux") {
            return;
        }
        let (me, sdk, ctx) = (std::process::id(), self.sdk_root.clone(), ctx.clone());
        self.guard = Some(thermal::Guard::start(
            PathBuf::from(thermal::HWMON),
            self.setup.limit(),
            move || thermal::targets(me, &sdk),
            move || ctx.request_repaint(),
        ));
    }

    /// Continua o que estiver pausado, por alguns segundos, para dar para encerrar sem travar.
    fn release_guard(&self) {
        if let Some(guard) = &self.guard {
            guard.release(Duration::from_secs(10));
        }
    }

    fn paused(&self) -> bool {
        self.guard.as_ref().is_some_and(thermal::Guard::paused)
    }

    /// Monta o app a partir de um contexto do egui (sem janela), para os testes poderem criá-lo.
    fn build(ctx: &egui::Context, args: Vec<String>) -> Self {
        theme::apply(ctx);
        let sdk_root = sdk::default_root();
        let folder = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let avds = avd::list(&sdk_root);
        let folder = args.first().map(PathBuf::from).filter(|p| p.is_dir()).unwrap_or(folder);
        let installed = sdk::installed(&sdk_root);
        let mut app = Self {
            view: View::Explorer,
            setup: Setup::load(&sdk_root, &installed),
            // Na primeira vez, a primeira pergunta é o que instalar.
            show_setup: args.is_empty() && installed.is_empty(),
            show_home: args.is_empty(),
            recent: recent::load(&sdk_root.join("recent.txt")),
            bottom_open: true,
            palette: None,
            disk: setup_view::DiskUsage::new(),
            confirm_remove: None,
            phones: Vec::new(),
            phones_rx: None,
            phones_at: None,
            device: None,
            used_adb: false,
            used_gradle: false,
            daemons: None,
            building: Arc::default(),
            guard: None,
            was_paused: false,
            focus_folder: false,
            picking: None,
            type_path: false,
            code_dir: tree::code_dir(&folder),
            reveal: None,
            show_generated: false,
            installed,
            accepted: sdk::accepted_licenses(&sdk_root),
            sdk_root,
            catalog: Catalog::default(),
            catalog_rx: None,
            selected_image: None,
            queue: VecDeque::new(),
            job: None,
            pending_license: None,
            ac: AutoComplete::default(),
            preview: preview::Preview::default(),
            show_preview: true,
            quick: quick::Quick::default(),
            catalog_asked: false,
            sim: SimulatorView::default(),
            find: Find::default(),
            search: SearchState::default(),
            new_entry: None,
            explorer_sel: folder.clone(),
            build_problems: HashMap::new(),
            show_sim: false,
            separate_window: false,
            popup: None,
            pending: None,
            cursor: 0,
            set_cursor: None,
            terminal: Terminal::new(folder.clone()),
            term_folder: folder.clone(),
            bottom: Bottom::Output,
            logcat: LogcatView::default(),
            folder_input: folder.display().to_string(),
            folder,
            tabs: Vec::new(),
            active: 0,
            avds,
            running: Vec::new(),
            new_project: None,
            build_rx: None,
            build_started: Instant::now(),
            last_build: None,
            run_rx: None,
            last_apk: None,
            run_after: None,
            log: Vec::new(),
        };
        if let Some(file) = args.get(1) {
            app.open_file(Path::new(file));
        }
        app
    }

    fn poll(&mut self, ctx: &egui::Context) {
        let paused = self.paused();
        if paused != self.was_paused {
            self.was_paused = paused;
            let temp = self.guard.as_ref().and_then(thermal::Guard::temperature).unwrap_or(0);
            self.log.push(if paused {
                format!("Pausado para esfriar: CPU a {temp} °C (seu limite é {} °C).", self.setup.temp_limit)
            } else {
                format!("Continuando: CPU a {temp} °C.")
            });
        }
        if let Some(rx) = &self.catalog_rx
            && let Ok((cat, warnings)) = rx.try_recv()
        {
            self.log.push(format!(
                "Catálogo carregado: {} pacotes ({} imagens de sistema).",
                cat.packages.len(),
                cat.images().len()
            ));
            self.log.extend(warnings.into_iter().map(|w| format!("Aviso: {w}")));
            sdk::ensure_metadata(&self.sdk_root, &cat);
            let images = cat.images();
            self.selected_image = images
                .iter()
                .find(|p| self.installed.contains_key(&p.path))
                .copied()
                .or_else(|| cat.recommended_image())
                .or_else(|| images.first().copied())
                .map(|p| p.path.clone());
            self.catalog = cat;
            self.catalog_rx = None;
        }

        let mut build_done = None;
        if let Some(rx) = &self.build_rx {
            while let Ok(m) = rx.try_recv() {
                match m {
                    BuildMsg::Line(l) => {
                        if let Some(d) = diagnostics::parse_line(&l) {
                            let key = lsp::uri_key(&lsp::path_to_uri(&d.path));
                            self.build_problems.entry(key).or_insert_with(|| (d.path.clone(), Vec::new())).1.push(problems::from_gradle(&d));
                        }
                        self.log.push(l);
                    }
                    BuildMsg::Done(r) => build_done = Some(r),
                }
            }
        }
        if let Some(r) = build_done {
            self.build_rx = None;
            self.last_build = Some((r.is_ok(), self.build_started.elapsed()));
            self.disk.invalidate();
            // Só abre se a compilação deu certo e o projeto aberto ainda é o mesmo.
            let run = self.run_after.take().is_some_and(|p| p == self.folder) && matches!(r, Ok(Some(_)));
            match r {
                Ok(Some(apk)) => {
                    self.log.push(format!("APK pronto: {}", apk.display()));
                    self.last_apk = Some(apk);
                }
                Ok(None) => self.log.push("Build concluído, mas não achei o APK.".into()),
                Err(e) => self.log.push(format!("Erro no build: {e}")),
            }
            if run {
                self.run_app(ctx);
            }
        }
        let mut run_done = None;
        if let Some(rx) = &self.run_rx {
            while let Ok(m) = rx.try_recv() {
                match m {
                    RunMsg::Line(l) => self.log.push(l),
                    RunMsg::Done(r) => run_done = Some(r),
                }
            }
        }
        if let Some(r) = run_done {
            self.run_rx = None;
            if let Err(e) = r {
                self.log.push(format!("Não consegui executar: {e}"));
            }
        }
        if self.log.len() > 5000 {
            self.log.drain(..self.log.len() - 5000);
        }
        let mut crashed = Vec::new();
        self.running.retain_mut(|(name, _, c)| match c.try_wait() {
            Ok(None) => true,
            Ok(Some(status)) => {
                if !status.success() {
                    crashed.push(name.clone());
                }
                false
            }
            Err(_) => false,
        });
        for name in crashed {
            if avd::gpu_failed(&self.sdk_root, &name) {
                self.log.push(format!("{name} não abriu com a placa de vídeo. Inicie de novo: vai sem ela."));
            }
        }
        let mut finished = None;
        if let Some(job) = &mut self.job {
            while let Ok(ev) = job.rx.try_recv() {
                match ev {
                    Event::Phase(p) => {
                        self.log.push(p.clone());
                        job.phase = p;
                    }
                    Event::Downloaded(n) => job.done = n,
                    Event::Finished(r) => finished = Some(r),
                }
            }
        }
        if let Some(result) = finished {
            let name = self.job.take().map(|j| j.name).unwrap_or_default();
            match result {
                Ok(()) => self.log.push(format!("OK: {name} instalado.")),
                Err(e) => {
                    self.log.push(format!("Erro em {name}: {e}"));
                    self.queue.clear();
                }
            }
            self.installed = sdk::installed(&self.sdk_root);
            self.disk.invalidate();
        }
        if self.job.is_none()
            && let Some(pkg) = self.queue.pop_front()
        {
            self.start_job(pkg, ctx);
        }
    }

    fn start_job(&mut self, pkg: Package, ctx: &egui::Context) {
        let (tx, rx) = mpsc::channel();
        let root = self.sdk_root.clone();
        let ctx = ctx.clone();
        self.job = Some(Job {
            name: pkg.name.clone(),
            rx,
            phase: "Iniciando".into(),
            done: 0,
            total: pkg.size,
        });
        std::thread::spawn(move || {
            let mut emit = |e: Event| {
                let _ = tx.send(e);
                ctx.request_repaint();
            };
            let r = sdk::install(&root, &pkg, &mut emit);
            emit(Event::Finished(r));
        });
    }

    /// Pacotes que as escolhas pedem e ainda faltam (ou estão desatualizados).
    fn plan(&self) -> Vec<Package> {
        let image = self.selected_image.as_deref().filter(|_| self.setup.emulator);
        self.catalog.plan(&self.setup.kinds(), image, &|p| self.installed.get(&p.path).is_some_and(|rev| *rev == p.revision_text()))
    }

    /// Com um layout XML aberto, o desenho da tela ao lado.
    fn preview_panel(&mut self, ui: &mut egui::Ui) {
        if !self.show_preview || self.show_home || self.show_setup {
            return;
        }
        let Some(tab) = self.tabs.get(self.active).filter(|t| preview::is_layout(&t.path)) else { return };
        egui::Panel::right("preview")
            .default_size(320.0)
            .size_range(240.0..=560.0)
            .frame(egui::Frame::new().fill(SIDEBAR).inner_margin(8.0))
            .show(ui, |ui| {
                theme::section(ui, "PRÉVIA DA TELA");
                self.preview.ui(ui, &tab.path, &tab.text);
            });
    }

    /// Baixa o catálogo do Google na primeira vez que Componentes ou Dispositivos aparece: quem só
    /// programa não gasta rede nem memória com ele.
    fn want_catalog(&mut self, ctx: &egui::Context) {
        if self.catalog_asked || !(self.show_setup || self.view == View::Devices) || !self.catalog.packages.is_empty() {
            return;
        }
        self.catalog_asked = true;
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(catalog::fetch_all());
            ctx.request_repaint();
        });
        self.catalog_rx = Some(rx);
        self.log.push("Lendo o catálogo oficial do Google…".into());
    }

    /// Atualiza a lista de celulares a cada poucos segundos, numa thread.
    fn poll_phones(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.phones_rx
            && let Ok(list) = rx.try_recv()
        {
            self.phones = list.into_iter().filter(avd::Device::is_phone).collect();
            self.phones_rx = None;
        }
        if !self.setup.phone || !self.installed.contains_key("platform-tools") {
            // Sem adb não há como falar com o aparelho: a lista antiga não vale mais.
            self.phones.clear();
            return;
        }
        const EVERY: Duration = Duration::from_secs(4);
        ctx.request_repaint_after(EVERY);
        if self.phones_rx.is_some() || self.phones_at.is_some_and(|t| t.elapsed() < EVERY) {
            return;
        }
        self.phones_at = Some(Instant::now());
        self.used_adb = true;
        let (tx, rx) = mpsc::channel();
        self.phones_rx = Some(rx);
        let (root, ctx) = (self.sdk_root.clone(), ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(avd::devices(&root).unwrap_or_default());
            ctx.request_repaint();
        });
    }

    /// Onde dá para rodar o app agora, `(serial, nome)`: os celulares prontos primeiro, depois os emuladores.
    fn targets(&self) -> Vec<(String, String)> {
        self.phones
            .iter()
            .filter(|d| d.ready())
            .map(|d| (d.serial.clone(), d.title().to_owned()))
            .chain(self.running.iter().map(|(name, port, _)| (avd::serial(*port), name.clone())))
            .collect()
    }

    /// O aparelho escolhido, ou o primeiro disponível.
    fn target(&self) -> Option<String> {
        let targets = self.targets();
        targets.iter().find(|(s, _)| Some(s) == self.device.as_ref()).or(targets.first()).map(|(s, _)| s.clone())
    }

    fn request_install(&mut self, pkgs: Vec<Package>) {
        if pkgs.iter().any(|p| !p.license.is_empty() && !self.accepted.contains(&p.license)) {
            self.pending_license = Some(pkgs);
        } else {
            self.queue.extend(pkgs);
        }
    }

    fn open_file_at(&mut self, path: &Path, line: u32) {
        self.open_file(path);
        if let Some(t) = self.tabs.iter_mut().find(|t| t.path == path) {
            t.goto = Some(line);
        }
    }

    fn open_file(&mut self, path: &Path) {
        self.show_setup = false;
        self.show_home = false;
        if let Some(i) = self.tabs.iter().position(|t| t.path == path) {
            self.active = i;
            return;
        }
        let too_big = std::fs::metadata(path).map(|m| m.len() > MAX_OPEN_BYTES).unwrap_or(false);
        if too_big {
            self.log.push(format!("{} é grande demais para o editor (limite 2 MB).", path.display()));
            return;
        }
        match std::fs::read_to_string(path) {
            Ok(text) => {
                self.tabs.push(Tab { path: path.to_owned(), text, dirty: false, goto: None, lsp_version: 0 });
                self.active = self.tabs.len() - 1;
            }
            Err(e) => {
                let why = if e.kind() == std::io::ErrorKind::InvalidData {
                    "não é um arquivo de texto (imagem ou outro binário)".to_owned()
                } else {
                    e.to_string()
                };
                self.log.push(format!("Não abri {}: {why}", path.display()));
                // Sem isto o clique parece não fazer nada.
                self.open_panel(Bottom::Output);
            }
        }
    }

    fn save_active(&mut self) {
        if let Some(t) = self.tabs.get_mut(self.active) {
            match std::fs::write(&t.path, &t.text) {
                Ok(()) => t.dirty = false,
                Err(e) => self.log.push(format!("Não salvei {}: {e}", t.path.display())),
            }
        }
    }

    /// Grava os arquivos abertos que mudaram, para compilar o que está na tela.
    fn save_changed(&mut self) {
        for t in self.tabs.iter_mut().filter(|t| t.dirty) {
            match std::fs::write(&t.path, &t.text) {
                Ok(()) => t.dirty = false,
                Err(e) => self.log.push(format!("Não salvei {}: {e}", t.path.display())),
            }
        }
    }

    fn sidebar(&mut self, ui: &mut egui::Ui) {
        egui::Panel::left("sidebar")
            .default_size(280.0)
            .size_range(220.0..=640.0)
            .frame(egui::Frame::new().fill(SIDEBAR).inner_margin(10.0))
            .show(ui, |ui| match self.view {
                View::Explorer => self.explorer(ui),
                View::Search => self.search_view(ui),
                View::Devices => self.devices(ui),
            });
    }

    fn explorer(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            theme::section(ui, "EXPLORADOR");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if icons::button(ui, Icon::FolderPlus, "Nova pasta", true, MUTED).clicked() {
                    self.new_entry = Some(NewEntry { folder: true, name: String::new(), error: None, focus: true });
                }
                if icons::button(ui, Icon::FilePlus, "Novo arquivo (na pasta escolhida na árvore)", true, MUTED).clicked() {
                    self.new_entry = Some(NewEntry { folder: false, name: String::new(), error: None, focus: true });
                }
            });
        });
        ui.horizontal(|ui| {
            if ui.button("Abrir projeto…").on_hover_text("Escolher a pasta na janela do sistema").clicked() {
                self.ask_folder();
            }
            if ui.button("Abrir arquivo…").on_hover_text("Ctrl+O").clicked() {
                self.ask_file();
            }
        });
        if self.type_path {
            ui.horizontal(|ui| {
                let r = ui.add(egui::TextEdit::singleline(&mut self.folder_input).hint_text("Pasta do projeto").desired_width(ui.available_width() - 48.0));
                if self.focus_folder {
                    r.request_focus();
                    self.focus_folder = false;
                }
                if (ui.button("Ir").clicked() || (r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))))
                    && Path::new(&self.folder_input).is_dir()
                {
                    let folder = PathBuf::from(&self.folder_input);
                    self.open_project(&folder);
                }
            });
        }
        ui.checkbox(&mut self.show_generated, "Mostrar pastas geradas").on_hover_text(".gradle, .idea, .kotlin e build");
        if self.new_entry.is_some() {
            self.new_entry_form(ui);
        }
        ui.separator();
        let mut to_open = None;
        let (mut select, mut new_in) = (None, None);
        // O arquivo aberto fica marcado na árvore.
        let open = self.tabs.get(self.active).map(|t| t.path.clone()).unwrap_or_default();
        egui::ScrollArea::both().auto_shrink(false).show(ui, |ui| {
            let folder = self.folder.clone();
            let root_name = folder.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| folder.display().to_string());
            if ui.selectable_label(self.explorer_sel == folder, format!("{root_name}  (pasta raiz)")).clicked() {
                select = Some(folder.clone());
            }
            let selected = if self.explorer_sel == folder { &open } else { &self.explorer_sel };
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.spacing_mut().interact_size.y = 22.0;
            let view = tree::TreeView {
                selected,
                code_dir: &self.code_dir,
                reveal: self.reveal.as_ref().map(|(p, _)| p.as_path()),
                show_generated: self.show_generated,
            };
            tree::show(ui, &folder, &view, &mut to_open, &mut select, &mut new_in);
        });
        if let Some((_, frames)) = &mut self.reveal {
            *frames -= 1;
            if *frames == 0 {
                self.reveal = None;
            }
            ui.ctx().request_repaint();
        }
        if let Some(p) = select {
            self.explorer_sel = p;
        }
        if let Some((p, is_folder)) = new_in {
            self.explorer_sel = p;
            self.new_entry = Some(NewEntry { folder: is_folder, name: String::new(), error: None, focus: true });
        }
        if let Some(p) = to_open {
            self.open_file(&p);
        }
    }

    fn devices(&mut self, ui: &mut egui::Ui) {
        theme::section(ui, "DISPOSITIVOS");
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            if self.setup.phone {
                self.phone_section(ui);
                ui.add_space(8.0);
            }
            if self.setup.emulator {
                self.avd_section(ui);
                ui.add_space(8.0);
            }
            if !self.setup.phone && !self.setup.emulator {
                ui.label("Você não marcou onde testar o app.");
            }
            if ui.button("Escolher componentes…").clicked() {
                self.show_setup = true;
            }
        });
    }

    fn phone_section(&mut self, ui: &mut egui::Ui) {
        ui.label(theme::title("Celular (USB)", 14.0));
        if !self.installed.contains_key("platform-tools") {
            ui.label(RichText::new("Instale o adb em Componentes.").small().color(MUTED));
            return;
        }
        if self.phones.is_empty() {
            ui.label(
                RichText::new("Nenhum celular encontrado. Ligue o cabo, ative a Depuração USB e feche outros programas que usem o adb.")
                    .small()
                    .color(MUTED),
            );
        }
        for d in &self.phones {
            let (text, color) = match d.state.as_str() {
                "device" => ("Pronto", SUCCESS),
                "unauthorized" => ("Aceite o aviso na tela do celular", WARNING),
                "no permissions" => ("Sem permissão de USB (faltam regras udev)", ERROR),
                other => (other, WARNING),
            };
            device_card(ui, d.title(), text, color, |_| {});
        }
    }

    fn avd_section(&mut self, ui: &mut egui::Ui) {
        ui.label(theme::title("Emuladores", 14.0));
        let ready = self.installed.contains_key("emulator") && self.installed.contains_key("platform-tools");
        // Um botão "Criar" para cada imagem instalada que ainda não tem dispositivo virtual.
        let missing: Vec<Package> = self
            .catalog
            .packages
            .iter()
            .filter(|p| p.kind == Kind::SystemImage && self.installed.contains_key(&p.path) && !self.avds.contains(&avd::default_name(p)))
            .cloned()
            .collect();
        for img in &missing {
            let name = avd::default_name(img);
            if ui.button(format!("Criar {name}")).clicked() {
                match avd::create(&self.sdk_root, &name, img) {
                    Ok(()) => self.log.push(format!("AVD {name} criado.")),
                    Err(e) => self.log.push(format!("Não criei {name}: {e}")),
                }
                self.avds = avd::list(&self.sdk_root);
            }
        }
        ui.checkbox(&mut self.separate_window, "Emulador em janela separada").on_hover_text("Por padrão o emulador roda sem janela e a tela aparece no painel do simulador");
        let mut start = None;
        let mut delete = None;
        let mut stop = None;
        for name in &self.avds {
            let running = self.running.iter().any(|(n, _, _)| n == name);
            let (state, color) = if running { ("Iniciado", SUCCESS) } else { ("Parado", MUTED) };
            device_card(ui, name, state, color, |ui| {
                if running {
                    if icons::button(ui, Icon::Stop, "Parar", true, ERROR).clicked() {
                        stop = Some(name.clone());
                    }
                } else {
                    if icons::button(ui, Icon::Play, "Iniciar", ready, SUCCESS).clicked() {
                        start = Some(name.clone());
                    }
                    if ui.small_button("excluir").clicked() {
                        delete = Some(name.clone());
                    }
                }
            });
        }
        if self.avds.is_empty() {
            ui.label(RichText::new("Nenhum dispositivo virtual. Instale uma imagem em Componentes e crie um.").small().color(MUTED));
        }
        if let Some(name) = start {
            let port = 5554 + 2 * self.running.len() as u16;
            let cores = self.setup.economy.then_some(2);
            let gpu = avd::headless_gpu(&self.sdk_root).into();
            match avd::launch(&self.sdk_root, &name, &avd::Launch { cores, gpu, ..avd::Launch::new(!self.separate_window, port) }) {
                Ok(child) => {
                    self.log.push(format!("Iniciando {name} (console {port})."));
                    self.running.push((name, port, child));
                    // Sem janela própria, a tela do emulador aparece no painel do simulador.
                    self.show_sim = !self.separate_window;
                }
                Err(e) => self.log.push(format!("Não iniciei {name}: {e}")),
            }
        }
        let idle = self.running.is_empty() && self.run_rx.is_none();
        if ui
            .add_enabled(idle, egui::Button::new("Compactar imagens"))
            .on_hover_text("Regrava as imagens instaladas como arquivos esparsos, sem os blocos de zeros (feche os emuladores antes)")
            .on_disabled_hover_text("Feche os emuladores e espere a tarefa atual terminar")
            .clicked()
        {
            self.compact(ui.ctx());
        }
        if let Some(name) = stop
            && let Some(i) = self.running.iter().position(|(n, _, _)| *n == name)
        {
            let (_, port, mut child) = self.running.remove(i);
            self.release_guard();
            avd::stop(&self.sdk_root, &mut child, port);
            self.log.push(format!("{name} parado."));
        }
        if let Some(name) = delete {
            match avd::delete(&self.sdk_root, &name) {
                Ok(()) => self.log.push(format!("AVD {name} excluído.")),
                Err(e) => self.log.push(format!("Não excluí {name}: {e}")),
            }
            self.avds = avd::list(&self.sdk_root);
        }
    }

    /// API da plataforma e build-tools mais novos instalados; `None` se faltar o que compilar exige.
    fn build_versions(&self) -> Option<(u32, String)> {
        let has = |p: &str| self.installed.contains_key(p);
        if !has(&format!("jdk;{}", toolchain::JDK_MAJOR)) || !has(&format!("gradle;{}", toolchain::GRADLE_VERSION)) {
            return None;
        }
        let api = self
            .installed
            .keys()
            .filter_map(|k| catalog::platform_api(k))
            .max()?;
        let version = |v: &str| v.split('.').filter_map(|n| n.parse::<u32>().ok()).collect::<Vec<_>>();
        let bt = self
            .installed
            .keys()
            .filter_map(|k| k.strip_prefix("build-tools;"))
            .filter(|v| v.chars().all(|c| c.is_ascii_digit() || c == '.'))
            .max_by_key(|v| version(v))?;
        Some((api, bt.to_owned()))
    }

    fn compile(&mut self, ctx: &egui::Context) {
        if self.build_rx.is_some() {
            return;
        }
        self.save_changed();
        let (tx, rx) = mpsc::channel();
        let (root, project, ctx) = (self.sdk_root.clone(), self.folder.clone(), ctx.clone());
        let (economy, idle) = (self.setup.economy, self.setup.gradle_idle);
        let light = self.setup.light_build.then(|| lightbuild::check(&self.sdk_root, &self.folder));
        if let Some(Err(why)) = &light {
            self.log.push(format!("Compilação leve não serve aqui: {why}. Usando o Gradle."));
        }
        let light = matches!(light, Some(Ok(_)));
        self.used_gradle |= !light;
        let building = self.building.clone();
        building.store(true, Ordering::Relaxed);
        self.build_problems.clear();
        self.build_started = Instant::now();
        self.bottom_open = true;
        self.bottom = Bottom::Output;
        let how = if light { " sem Gradle" } else { "" };
        self.log.push(format!("Compilando {}{how}…", project.display()));
        self.build_rx = Some(rx);
        std::thread::spawn(move || {
            let mut send = |l: &str| {
                let _ = tx.send(BuildMsg::Line(l.to_owned()));
                ctx.request_repaint();
            };
            let r = if light {
                lightbuild::build(&root, &project, economy, &mut send)
            } else {
                project::build(&root, &project, "assembleDebug", economy, idle, &mut send)
            };
            building.store(false, Ordering::Relaxed);
            let _ = tx.send(BuildMsg::Done(r));
            ctx.request_repaint();
        });
    }

    /// O botão Executar: compila e, dando certo, instala e abre.
    fn play(&mut self, ctx: &egui::Context) {
        if self.can_run().is_ok() {
            self.run_after = Some(self.folder.clone());
            self.compile(ctx);
        }
    }

    /// Instala o APK compilado no aparelho escolhido e abre o app.
    fn run_app(&mut self, ctx: &egui::Context) {
        let (Some(apk), Some(serial)) = (self.last_apk.clone(), self.target()) else { return };
        // O painel do simulador só mostra emuladores; no celular, a tela é a dele.
        if serial.starts_with("emulator-") {
            self.show_sim = !self.separate_window;
        }
        let Some(package) = project::application_id(&self.folder) else {
            self.log.push("Não achei o applicationId em app/build.gradle.kts.".into());
            return;
        };
        let (tx, rx) = mpsc::channel();
        let (root, ctx) = (self.sdk_root.clone(), ctx.clone());
        self.run_rx = Some(rx);
        std::thread::spawn(move || {
            let r = avd::run_apk(&root, &serial, &apk, &package, &mut |l| {
                let _ = tx.send(RunMsg::Line(l.to_owned()));
                ctx.request_repaint();
            });
            let _ = tx.send(RunMsg::Done(r));
            ctx.request_repaint();
        });
    }

    /// Saída do app (downloads, Gradle, emulador). Linhas de erro com arquivo e linha abrem o editor.
    fn output_view(&mut self, ui: &mut egui::Ui) {
        if let Some((ok, took)) = self.last_build.filter(|_| self.build_rx.is_none()) {
            build_banner(ui, ok, took);
        }
        let mut jump = None;
        let row = ui.text_style_height(&egui::TextStyle::Small) + 2.0;
        egui::ScrollArea::vertical().stick_to_bottom(true).auto_shrink(false).show_rows(ui, row, self.log.len(), |ui, range| {
            for l in &self.log[range] {
                match diagnostics::parse_line(l).filter(|d| d.path.is_file()) {
                    Some(d) => {
                        let color = if d.error { Color32::from_rgb(0xf4, 0x87, 0x71) } else { Color32::from_rgb(0xcc, 0xa7, 0x00) };
                        let r = ui.add(egui::Label::new(RichText::new(l).monospace().small().color(color).underline()).sense(egui::Sense::click()));
                        if r.on_hover_text("Abrir no editor").clicked() {
                            jump = Some(d);
                        }
                    }
                    None => {
                        ui.label(RichText::new(l).monospace().small());
                    }
                }
            }
        });
        if let Some(d) = jump {
            self.open_file_at(&d.path, d.line);
        }
    }

    /// Todos os problemas: dos arquivos abertos (servidor de linguagem + Gradle) e os da última compilação
    /// em arquivos que não estão abertos. Erros primeiro.
    fn all_problems(&self) -> Vec<(PathBuf, Problem)> {
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        for t in &self.tabs {
            let uri = lsp::path_to_uri(&t.path);
            for p in tab_problems(&self.ac, &self.build_problems, t, highlight::lang_for(&t.path), &uri) {
                out.push((t.path.clone(), p));
            }
            seen.insert(lsp::uri_key(&uri));
        }
        for (key, (path, list)) in &self.build_problems {
            if !seen.contains(key) {
                out.extend(list.iter().map(|p| (path.clone(), p.clone())));
            }
        }
        out.sort_by(|a, b| a.1.severity.cmp(&b.1.severity).then_with(|| a.0.cmp(&b.0)).then_with(|| a.1.line.cmp(&b.1.line)));
        out
    }

    /// A aba Problemas: clicar numa linha abre o arquivo no lugar.
    fn problems_view(&mut self, ui: &mut egui::Ui, list: &[(PathBuf, Problem)]) {
        if list.is_empty() {
            ui.label(RichText::new("Nenhum problema nos arquivos abertos nem na última compilação.").small().color(MUTED));
            return;
        }
        let row = ui.text_style_height(&egui::TextStyle::Small) + 2.0;
        let mut jump = None;
        egui::ScrollArea::vertical().auto_shrink(false).show_rows(ui, row, list.len(), |ui, range| {
            for (path, p) in &list[range] {
                let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let text = format!("{:<5} {name}:{}:{}  {}  [{}]", p.severity.label(), p.line + 1, p.col + 1, p.message, p.source);
                let label = egui::Label::new(RichText::new(text).monospace().small().color(p.severity.color())).sense(egui::Sense::click());
                if ui.add(label).on_hover_text("Abrir no editor").clicked() {
                    jump = Some((path.clone(), p.line + 1));
                }
            }
        });
        if let Some((path, line)) = jump {
            self.open_file_at(&path, line);
        }
    }

    /// Atalhos de busca: Ctrl+K (rápida), Ctrl+F (no arquivo), Ctrl+H (substituir), Ctrl+Shift+F (nos
    /// arquivos) e F3.
    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        use egui::{Key, Modifiers};
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::K)) {
            self.open_palette();
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::O)) {
            self.ask_file();
        }
        // As variantes com Shift primeiro: o egui deixa um Ctrl+Shift+F também casar com Ctrl+F.
        let (search_all, find, replace, prev, next) = ctx.input_mut(|i| {
            (
                i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::F),
                i.consume_key(Modifiers::COMMAND, Key::F),
                i.consume_key(Modifiers::COMMAND, Key::H),
                i.consume_key(Modifiers::SHIFT, Key::F3),
                i.consume_key(Modifiers::NONE, Key::F3),
            )
        });
        if search_all {
            self.open_search();
        }
        if (find || replace) && !self.tabs.is_empty() {
            self.open_find(replace);
        }
        if (prev || next) && !self.find.query.is_empty() && !self.tabs.is_empty() {
            self.find.open = true;
            self.find_jump(!prev);
        }
    }

    fn open_find(&mut self, replace: bool) {
        self.show_home = false;
        self.show_setup = false;
        self.find.open = true;
        self.find.focus = true;
        self.find.show_replace |= replace;
    }

    fn open_search(&mut self) {
        self.go_to(View::Search);
        self.search.focus = true;
    }

    /// Seleciona a ocorrência `idx` de `matches` no arquivo ativo e rola até ela.
    fn select_match(&mut self, idx: usize, matches: &[(usize, usize)]) {
        let Some(t) = self.tabs.get_mut(self.active) else { return };
        let Some(&(a, b)) = matches.get(idx) else { return };
        self.find.current = Some(idx);
        self.find.selected = Some((a, b));
        let (from, to) = (t.text[..a].chars().count(), t.text[..b].chars().count());
        self.set_cursor = Some((from, to));
        self.cursor = to;
        t.goto = Some(t.text[..a].matches('\n').count() as u32 + 1);
    }

    /// Vai para a próxima (ou anterior) ocorrência da busca, dando a volta no arquivo.
    fn find_jump(&mut self, forward: bool) {
        let Some(t) = self.tabs.get(self.active) else { return };
        let matches = search::find_all(&t.text, &self.find.query, self.find.case_sensitive);
        if matches.is_empty() {
            self.find.current = None;
            self.find.selected = None;
            return;
        }
        let cursor_byte = char_to_byte(&t.text, self.cursor);
        // Se a ocorrência selecionada ainda é a que a busca marcou, anda a partir dela.
        let idx = match self.find.current.filter(|c| self.find.selected == matches.get(*c).copied()) {
            Some(c) => search::step(c, matches.len(), forward),
            None if forward => search::pick_from(&matches, cursor_byte).unwrap_or(0),
            None => search::pick_before(&matches, cursor_byte),
        };
        self.select_match(idx, &matches);
    }

    /// A consulta mudou: seleciona a primeira ocorrência a partir de onde a anterior estava.
    fn find_refresh(&mut self) {
        let Some(t) = self.tabs.get(self.active) else { return };
        let matches = search::find_all(&t.text, &self.find.query, self.find.case_sensitive);
        let from = self.find.selected.map_or_else(|| char_to_byte(&t.text, self.cursor), |s| s.0);
        self.find.current = None;
        self.find.selected = None;
        if let Some(i) = search::pick_from(&matches, from) {
            self.select_match(i, &matches);
        }
    }

    /// Troca o texto do arquivo ativo (substituição) e avisa o servidor de linguagem.
    fn edit_active(&mut self, text: String) {
        let Some(t) = self.tabs.get_mut(self.active) else { return };
        t.text = text;
        t.dirty = true;
        let uri = lsp::path_to_uri(&t.path);
        self.build_problems.remove(&lsp::uri_key(&uri));
        if t.lsp_version > 0 {
            t.lsp_version += 1;
            if let Some(c) = self.ac.client(highlight::lang_for(&t.path)) {
                let _ = c.did_change(&uri, t.lsp_version, &t.text);
            }
        }
        self.popup = None;
    }

    fn replace_current(&mut self) {
        let Some(t) = self.tabs.get(self.active) else { return };
        let matches = search::find_all(&t.text, &self.find.query, self.find.case_sensitive);
        match self.find.selected.filter(|s| matches.contains(s)) {
            None => self.find_jump(true),
            Some(sel) => {
                let after = t.text[..sel.0].chars().count() + self.find.replace.chars().count();
                let new = search::replace_range(&t.text, sel, &self.find.replace);
                self.edit_active(new);
                self.cursor = after;
                self.find.current = None;
                self.find.selected = None;
                self.find_jump(true);
            }
        }
    }

    fn replace_all(&mut self) {
        let Some(t) = self.tabs.get(self.active) else { return };
        let (new, n) = search::replace_all(&t.text, &self.find.query, &self.find.replace, self.find.case_sensitive);
        if n > 0 {
            self.edit_active(new);
            self.find.current = None;
            self.find.selected = None;
            self.log.push(format!("{n} ocorrência(s) substituída(s)."));
        }
    }

    /// A barra de busca (e de substituição) acima do editor.
    fn find_bar(&mut self, ui: &mut egui::Ui) {
        let total = self.tabs.get(self.active).map_or(0, |t| search::find_all(&t.text, &self.find.query, self.find.case_sensitive).len());
        let (mut jump, mut close, mut refresh, mut replace_one, mut replace_every) = (None, false, false, false, false);
        ui.horizontal(|ui| {
            let r = ui.add(egui::TextEdit::singleline(&mut self.find.query).id(egui::Id::unique("find-query")).hint_text("Buscar").desired_width(220.0));
            if self.find.focus {
                r.request_focus();
                self.find.focus = false;
            }
            if r.changed() {
                refresh = true;
            }
            let (enter, shift, esc) = ui.input(|i| (i.key_pressed(egui::Key::Enter), i.modifiers.shift, i.key_pressed(egui::Key::Escape)));
            if r.lost_focus() && enter {
                jump = Some(!shift);
                r.request_focus();
            }
            if (r.has_focus() || r.lost_focus()) && esc {
                close = true;
            }
            if ui.selectable_label(self.find.case_sensitive, "Aa").on_hover_text("Diferenciar maiúsculas e minúsculas").clicked() {
                self.find.case_sensitive = !self.find.case_sensitive;
                refresh = true;
            }
            let count = if self.find.query.is_empty() {
                String::new()
            } else if total == 0 {
                "sem resultados".to_owned()
            } else {
                match self.find.current {
                    Some(c) => format!("{} de {total}", c + 1),
                    None => format!("{total} resultados"),
                }
            };
            ui.label(RichText::new(count).small().color(MUTED));
            if ui.small_button("<").on_hover_text("Anterior (Shift+F3)").clicked() {
                jump = Some(false);
            }
            if ui.small_button(">").on_hover_text("Próxima (F3)").clicked() {
                jump = Some(true);
            }
            if ui.small_button("Substituir…").on_hover_text("Mostrar ou esconder a substituição (Ctrl+H)").clicked() {
                self.find.show_replace = !self.find.show_replace;
            }
            if ui.small_button("×").on_hover_text("Fechar (Esc)").clicked() {
                close = true;
            }
        });
        if self.find.show_replace {
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.find.replace).hint_text("Substituir por").desired_width(220.0));
                if ui.small_button("Substituir").clicked() {
                    replace_one = true;
                }
                if ui.small_button("Todas").clicked() {
                    replace_every = true;
                }
            });
        }
        if refresh {
            self.find_refresh();
        }
        if let Some(forward) = jump {
            self.find_jump(forward);
        }
        if replace_one {
            self.replace_current();
        }
        if replace_every {
            self.replace_all();
        }
        if close {
            self.find.open = false;
        }
    }

    /// Começa a busca nos arquivos do projeto, numa thread; os resultados chegam aos poucos.
    fn start_search(&mut self, ctx: &egui::Context) {
        if let Some(c) = self.search.cancel.take() {
            c.store(true, Ordering::Relaxed);
        }
        self.search.results.clear();
        self.search.stats = None;
        self.search.rx = None;
        if self.search.query.is_empty() {
            return;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        self.search.cancel = Some(Arc::clone(&cancel));
        let (tx, rx) = mpsc::channel();
        self.search.rx = Some(rx);
        let (root, query, case, ctx) = (self.folder.clone(), self.search.query.clone(), self.search.case_sensitive, ctx.clone());
        std::thread::spawn(move || {
            let (files_tx, files_ctx) = (tx.clone(), ctx.clone());
            let stats = search::search_dir(&root, &query, case, &cancel, |hits| {
                let _ = files_tx.send(SearchMsg::File(hits));
                files_ctx.request_repaint();
            });
            let _ = tx.send(SearchMsg::Done(stats));
            ctx.request_repaint();
        });
    }

    fn poll_search(&mut self) {
        let Some(rx) = &self.search.rx else { return };
        let mut done = false;
        while let Ok(msg) = rx.try_recv() {
            match msg {
                SearchMsg::File(hits) => {
                    if let Some(first) = hits.first() {
                        let path = first.path.clone();
                        self.search.results.push((path, hits));
                    }
                }
                SearchMsg::Done(stats) => {
                    self.search.stats = Some(stats);
                    done = true;
                }
            }
        }
        if done {
            self.search.rx = None;
        }
    }

    /// Abre o arquivo do resultado e seleciona a ocorrência.
    fn open_hit(&mut self, hit: &Hit) {
        self.open_file_at(&hit.path, hit.line as u32);
        if let Some(t) = self.tabs.iter().find(|t| t.path == hit.path) {
            let from = search::char_offset(&t.text, hit.line, hit.col);
            self.set_cursor = Some((from, from + hit.len));
            self.cursor = from + hit.len;
        }
    }

    /// A aba de busca nos arquivos.
    fn search_view(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("BUSCA").small().color(MUTED));
        let mut run = false;
        ui.horizontal(|ui| {
            let r = ui.add(egui::TextEdit::singleline(&mut self.search.query).hint_text("Buscar nos arquivos").desired_width(ui.available_width() - 90.0));
            if self.search.focus {
                r.request_focus();
                self.search.focus = false;
            }
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                run = true;
                r.request_focus();
            }
            if ui.selectable_label(self.search.case_sensitive, "Aa").on_hover_text("Diferenciar maiúsculas e minúsculas").clicked() {
                self.search.case_sensitive = !self.search.case_sensitive;
                run = !self.search.query.is_empty();
            }
            if ui.button("Ir").clicked() {
                run = true;
            }
        });
        if run {
            self.start_search(&ui.ctx().clone());
        }
        let folder = self.folder.clone();
        ui.label(RichText::new(format!("em {} (arquivos salvos)", folder.display())).small().color(MUTED));
        if self.search.rx.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Buscando…");
            });
        } else if let Some(stats) = &self.search.stats {
            let more = if stats.truncated { " (limite de resultados atingido: refine a busca)" } else { "" };
            ui.label(RichText::new(format!("{} resultado(s) em {} arquivo(s){more}", stats.hits, self.search.results.len())).small());
        }
        ui.separator();
        let mut open = None;
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            for (path, hits) in &self.search.results {
                let rel = path.strip_prefix(&folder).unwrap_or(path).display().to_string();
                egui::CollapsingHeader::new(format!("{rel} ({})", hits.len())).id_salt(path).default_open(true).show(ui, |ui| {
                    for h in hits {
                        let line = RichText::new(format!("{:>4}: {}", h.line, h.preview)).monospace().small();
                        if ui.selectable_label(false, line).clicked() {
                            open = Some(h.clone());
                        }
                    }
                });
            }
        });
        if let Some(hit) = open {
            self.open_hit(&hit);
        }
    }

    /// A pasta onde o arquivo ou pasta novos serão criados: a escolhida na árvore, se for do projeto.
    fn new_entry_target(&self) -> PathBuf {
        if self.explorer_sel.is_dir() && self.explorer_sel.starts_with(&self.folder) { self.explorer_sel.clone() } else { self.folder.clone() }
    }

    fn create_entry(&mut self) {
        let Some(entry) = &self.new_entry else { return };
        let (is_folder, name) = (entry.folder, entry.name.clone());
        let base = self.new_entry_target();
        let result = if is_folder { files::create_dir(&base, &name) } else { files::create_file(&base, &name) };
        match result {
            Ok(path) => {
                self.log.push(format!("Criado {}.", path.display()));
                if is_folder {
                    self.explorer_sel = path;
                } else {
                    self.explorer_sel = path.parent().map(Path::to_path_buf).unwrap_or(base);
                    self.open_file(&path);
                }
                self.new_entry = None;
            }
            Err(e) => {
                if let Some(entry) = &mut self.new_entry {
                    entry.error = Some(e);
                }
            }
        }
    }

    fn new_entry_form(&mut self, ui: &mut egui::Ui) {
        let target = self.new_entry_target();
        let rel = target.strip_prefix(&self.folder).map(|p| p.display().to_string()).unwrap_or_default();
        let rel = if rel.is_empty() { ".".to_owned() } else { rel };
        let (mut create, mut cancel) = (false, false);
        let Some(entry) = &mut self.new_entry else { return };
        ui.label(RichText::new(format!("{} em {rel}", if entry.folder { "Nova pasta" } else { "Novo arquivo" })).small().color(MUTED));
        ui.horizontal(|ui| {
            let hint = if entry.folder { "nome ou caminho/da/pasta" } else { "Nome.kt ou pasta/Nome.kt" };
            let r = ui.add(egui::TextEdit::singleline(&mut entry.name).hint_text(hint).desired_width(ui.available_width() - 100.0));
            if entry.focus {
                r.request_focus();
                entry.focus = false;
            }
            if r.changed() {
                entry.error = None;
            }
            let (enter, esc) = ui.input(|i| (i.key_pressed(egui::Key::Enter), i.key_pressed(egui::Key::Escape)));
            if r.lost_focus() && enter {
                create = true;
            }
            if (r.has_focus() || r.lost_focus()) && esc {
                cancel = true;
            }
            if ui.button("Criar").clicked() {
                create = true;
            }
            if ui.button("×").clicked() {
                cancel = true;
            }
        });
        if let Some(e) = &entry.error {
            ui.colored_label(ERROR, e.clone());
        }
        if cancel {
            self.new_entry = None;
        } else if create {
            self.create_entry();
        }
    }

    fn compact(&mut self, ctx: &egui::Context) {
        let (tx, rx) = mpsc::channel();
        let (root, ctx) = (self.sdk_root.clone(), ctx.clone());
        self.log.push("Compactando as imagens instaladas…".into());
        self.run_rx = Some(rx);
        std::thread::spawn(move || {
            let saved = sdk::compact_installed(&root, &mut |l| {
                let _ = tx.send(RunMsg::Line(l.to_owned()));
                ctx.request_repaint();
            });
            let _ = tx.send(RunMsg::Line(format!("Compactação concluída: {} MB liberados.", saved >> 20)));
            let _ = tx.send(RunMsg::Done(Ok(())));
            ctx.request_repaint();
        });
    }

    fn screenshot(&mut self, ctx: &egui::Context) {
        let Some(serial) = self.target() else { return };
        let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let out = self.folder.join(format!("captura-{secs}.png"));
        let (tx, rx) = mpsc::channel();
        let (root, ctx) = (self.sdk_root.clone(), ctx.clone());
        self.run_rx = Some(rx);
        std::thread::spawn(move || {
            let r = avd::screenshot(&root, &serial, &out);
            if r.is_ok() {
                let _ = tx.send(RunMsg::Line(format!("Captura salva em {}", out.display())));
            }
            let _ = tx.send(RunMsg::Done(r));
            ctx.request_repaint();
        });
    }

    fn new_project_window(&mut self, ctx: &egui::Context) {
        let folder = self.folder.clone();
        let versions = self.build_versions();
        let Some((name, package)) = &mut self.new_project else { return };
        let slug: String = name
            .to_lowercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect::<String>()
            .trim_matches('-')
            .to_owned();
        let target = folder.join(&slug);
        let mut decision = None;
        egui::Window::new("Novo projeto Android")
            .collapsible(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.label("Nome do app");
                ui.text_edit_singleline(name);
                ui.label("Pacote");
                ui.text_edit_singleline(package);
                ui.label(RichText::new(format!("Será criado em {}", target.display())).small().color(MUTED));
                if versions.is_none() {
                    ui.colored_label(WARNING, "Para compilar, instale antes os componentes.");
                }
                ui.horizontal(|ui| {
                    if ui.add_enabled(!slug.is_empty(), theme::primary("Criar")).clicked() {
                        decision = Some(true);
                    }
                    if ui.button("Cancelar").clicked() {
                        decision = Some(false);
                    }
                });
            });
        let Some(create) = decision else { return };
        if create && let Some((name, package)) = self.new_project.clone() {
            let (api, bt) = versions.unwrap_or((catalog::MAX_PLATFORM_API as u32, "36.0.0".into()));
            let java = self.setup.language == Language::Java;
            let spec = project::NewProject { name: &name, package: &package, compile_sdk: api, build_tools: &bt, sdk_root: &self.sdk_root, java };
            match project::create(&target, &spec) {
                Ok(()) => {
                    self.log.push(format!("Projeto criado em {}.", target.display()));
                    let main: PathBuf = package.split('.').collect();
                    let file = if java { "MainActivity.java" } else { "MainActivity.kt" };
                    self.open_project(&target);
                    self.open_file(&target.join("app/src/main/java").join(main).join(file));
                }
                Err(e) => {
                    self.log.push(format!("Não criei o projeto: {e}"));
                    return;
                }
            }
        }
        self.new_project = None;
    }

    fn license_window(&mut self, ctx: &egui::Context) {
        let Some(pkgs) = &self.pending_license else { return };
        let mut ids: Vec<String> = pkgs
            .iter()
            .map(|p| p.license.clone())
            .filter(|l| !l.is_empty() && !self.accepted.contains(l))
            .collect();
        ids.sort();
        ids.dedup();
        let mut decision = None;
        egui::Window::new("Termos de licença do Android SDK")
            .collapsible(false)
            .resizable(true)
            .default_size([560.0, 420.0])
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.label("Os componentes são do Google e exigem que você leia e aceite estes termos.");
                egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                    for id in &ids {
                        let text = self.catalog.licenses.get(id).map(String::as_str).unwrap_or("(texto indisponível)");
                        ui.label(RichText::new(text).small());
                        ui.separator();
                    }
                });
                ui.horizontal(|ui| {
                    if ui.button("Aceitar e baixar").clicked() {
                        decision = Some(true);
                    }
                    if ui.button("Cancelar").clicked() {
                        decision = Some(false);
                    }
                });
            });
        match decision {
            Some(true) => {
                for id in &ids {
                    if let Err(e) = sdk::accept_license(&self.sdk_root, id) {
                        self.log.push(format!("Não gravei a licença {id}: {e}"));
                    }
                }
                self.accepted = sdk::accepted_licenses(&self.sdk_root);
                if let Some(p) = self.pending_license.take() {
                    self.queue.extend(p);
                }
            }
            Some(false) => self.pending_license = None,
            None => {}
        }
    }

    /// A área central: as abas e, embaixo, os Componentes, a tela inicial ou o código.
    fn editor(&mut self, ui: &mut egui::Ui) {
        ui.spacing_mut().item_spacing.y = 0.0;
        self.tab_bar(ui);
        egui::Frame::new().inner_margin(egui::Margin::symmetric(10, 8)).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 7.0;
            if self.show_setup {
                self.setup_page(ui);
            } else if self.show_home {
                self.home_page(ui);
            } else if self.tabs.is_empty() {
                self.empty_editor(ui);
            } else {
                self.code_editor(ui);
            }
        });
    }

    fn close_tab(&mut self, i: usize) {
        if i >= self.tabs.len() {
            return;
        }
        let t = self.tabs.remove(i);
        if t.lsp_version > 0
            && let Some(c) = self.ac.client(highlight::lang_for(&t.path))
        {
            let _ = c.did_close(&lsp::path_to_uri(&t.path));
        }
        self.popup = None;
        self.pending = None;
        if i < self.active {
            self.active -= 1;
        }
        self.active = self.active.min(self.tabs.len().saturating_sub(1));
    }

    fn code_editor(&mut self, ui: &mut egui::Ui) {
        if self.find.open {
            self.find_bar(ui);
        }
        if let Some(t) = self.tabs.get_mut(self.active) {
            let lang = if t.text.len() > MAX_HIGHLIGHT_BYTES { highlight::Lang::Plain } else { highlight::lang_for(&t.path) };
            let font = egui::FontId::monospace(14.0);
            let lines = t.text.split('\n').count();
            let width = lines.to_string().len();
            let gutter = (1..=lines).map(|n| format!("{n:>width$}")).collect::<Vec<_>>().join("\n");
            let rows = (ui.available_height() / 18.0) as usize;
            let row = ui.painter().layout_no_wrap("A".into(), font.clone(), Color32::WHITE).size().y;
            let mut area = egui::ScrollArea::both().auto_shrink(false);
            if let Some(line) = t.goto.take() {
                area = area.vertical_scroll_offset((line.saturating_sub(1) as f32 * row - 120.0).max(0.0));
            }
            let (path_lang, uri) = (highlight::lang_for(&t.path), lsp::path_to_uri(&t.path));
            let ctx = ui.ctx().clone();
            let id = egui::Id::unique(("editor", &t.path));
            let supported = servers::language_id(path_lang).is_some() && t.text.len() <= MAX_HIGHLIGHT_BYTES;
            let mut changed_text = false;

            // Problemas deste arquivo (LSP + Gradle): viram o sublinhado e o tooltip.
            let tab_problems = tab_problems(&self.ac, &self.build_problems, t, path_lang, &uri);
            let mut marks = problems::marks(&t.text, &tab_problems);
            if self.find.open && !self.find.query.is_empty() {
                let found = search::find_all(&t.text, &self.find.query, self.find.case_sensitive);
                marks.extend(find_marks(&found, self.find.selected));
            }

            // Resposta do servidor a um pedido de completion.
            if let Some(p) = &self.pending {
                match p.rx.try_recv() {
                    Ok(result) => {
                        let (tab, origin, explicit) = (p.tab, p.origin, p.explicit);
                        self.pending = None;
                        match result {
                            Ok(v) if tab == self.active => {
                                let items = lsp::parse_completion(&v);
                                if items.is_empty() && explicit {
                                    self.log.push("Autocomplete: nenhuma sugestão (o servidor pode ainda estar analisando o projeto; tente de novo).".into());
                                }
                                self.popup = (!items.is_empty()).then(|| Popup { items, incomplete: lsp::is_incomplete(&v), selected: 0, origin });
                            }
                            Ok(_) => {}
                            Err(e) => self.log.push(format!("Autocomplete: {e}")),
                        }
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => {}
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => self.pending = None,
                }
            }

            // O cursor pedido no quadro anterior (depois de aceitar uma sugestão).
            if let Some((from, to)) = self.set_cursor.take() {
                let mut state = egui::TextEdit::load_state(&ctx, id).unwrap_or_default();
                state.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(from), egui::text::CCursor::new(to))));
                state.store(&ctx, id);
            }

            // Teclas do popup, tomadas antes de o editor vê-las (senão Enter viraria quebra de linha).
            let start = autocomplete::prefix_start(&t.text, self.cursor);
            let prefix = autocomplete::prefix_text(&t.text, start, self.cursor);
            let visible_len = self.popup.as_ref().map_or(0, |p| autocomplete::matching(&p.items, &prefix).len());
            let mut accept = None;
            let mut trigger = false;
            let mut explicit = false;
            let mut accepted = false;
            if visible_len > 0
                && let Some(p) = &mut self.popup
            {
                ui.input_mut(|i| {
                    if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown) {
                        p.selected = (p.selected + 1) % visible_len;
                    }
                    if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp) {
                        p.selected = (p.selected + visible_len - 1) % visible_len;
                    }
                    if i.consume_key(egui::Modifiers::NONE, egui::Key::Enter) || i.consume_key(egui::Modifiers::NONE, egui::Key::Tab) {
                        accept = Some(p.selected.min(visible_len - 1));
                    }
                });
                if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
                    self.popup = None;
                }
            }
            if supported {
                explicit = ui.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::Space));
                trigger = explicit;
            }
            if let Some(n) = accept.take()
                && let Some(p) = self.popup.take()
                && let Some(item) = autocomplete::matching(&p.items, &prefix).get(n).copied().cloned()
            {
                let (mut text, (mut from, mut to)) = autocomplete::apply(&t.text, self.cursor, start, &item);
                if !self.setup.full_autocomplete
                    && item.kind == Some(quick::CLASS)
                    && let Some(class) = &item.detail
                {
                    let added = quick::add_import(&mut text, class, path_lang);
                    (from, to) = (from + added, to + added);
                }
                t.text = text;
                accepted = true;
                self.cursor = to;
                let mut state = egui::TextEdit::load_state(&ctx, id).unwrap_or_default();
                state.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(from), egui::text::CCursor::new(to))));
                state.store(&ctx, id);
                changed_text = true;
            }

            area.show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    ui.add(egui::Label::new(RichText::new(gutter).font(font.clone()).color(MUTED)).selectable(false));
                    let mut layouter = |ui: &egui::Ui, text: &dyn egui::TextBuffer, _wrap: f32| {
                        ui.painter().layout_job(highlight::layout_job(text.as_str(), lang, font.clone(), &marks))
                    };
                    let out = egui::TextEdit::multiline(&mut t.text)
                        .id(id)
                        .font(font.clone())
                        .lock_focus(true)
                        .desired_width(f32::INFINITY)
                        .desired_rows(rows)
                        .layouter(&mut layouter)
                        .frame(egui::Frame::NONE)
                        .show(ui);
                    if let Some(range) = out.cursor_range {
                        self.cursor = range.primary.index.0;
                    }
                    changed_text |= out.response.changed();

                    // Passar o mouse sobre um trecho sublinhado mostra a mensagem do problema.
                    if out.response.hovered()
                        && !tab_problems.is_empty()
                        && let Some(pos) = ui.input(|i| i.pointer.hover_pos())
                    {
                        let idx = out.galley.cursor_from_pos(pos - out.galley_pos).index.0;
                        if let Some(message) = problems::message_at(&t.text, &tab_problems, idx) {
                            out.response.show_tooltip_text(message);
                        }
                    }

                    // Onde desenhar o popup: logo abaixo do cursor.
                    let caret = out.galley.pos_from_cursor(egui::text::CCursor::new(self.cursor));
                    let anchor = out.galley_pos + caret.left_bottom().to_vec2();

                    if changed_text {
                        t.dirty = true;
                        self.build_problems.remove(&lsp::uri_key(&uri));
                        if t.lsp_version > 0 {
                            t.lsp_version += 1;
                            if let Some(c) = self.ac.client(path_lang) {
                                let _ = c.did_change(&uri, t.lsp_version, &t.text);
                            }
                        }
                        // `.` abre as sugestões; digitar dentro de uma lista cortada pelo servidor pede de novo.
                        let before = t.text.chars().nth(self.cursor.saturating_sub(1));
                        if before == Some('.') {
                            trigger = true;
                        } else if let Some(p) = &self.popup {
                            if before.is_some_and(autocomplete::is_ident) {
                                trigger = p.incomplete;
                            } else {
                                self.popup = None;
                            }
                        } else if !self.setup.full_autocomplete && !accepted && before.is_some_and(autocomplete::is_ident) {
                            // O leve é instantâneo: abre sozinho no começo de uma palavra.
                            let typed = self.cursor.saturating_sub(autocomplete::prefix_start(&t.text, self.cursor));
                            trigger = (2..=3).contains(&typed);
                        }
                    }
                    // O cursor saiu da palavra (setas, clique): fecha.
                    if let Some(p) = &self.popup
                        && (self.cursor < p.origin || autocomplete::prefix_start(&t.text, self.cursor) < p.origin)
                    {
                        self.popup = None;
                    }

                    if !self.setup.suggesting() {
                        trigger = false;
                    } else if trigger && !self.setup.full_autocomplete {
                        trigger = false;
                        let jar = servers::android_jar(&self.sdk_root);
                        let items = self.quick.complete(jar, &self.folder, path_lang, &t.text, self.cursor);
                        let origin = autocomplete::prefix_start(&t.text, self.cursor);
                        let selected = 0;
                        self.popup = (!items.is_empty()).then(|| Popup { items, incomplete: true, selected, origin });
                    }
                    if trigger
                        && t.lsp_version > 0
                        && let Some(c) = self.ac.client(path_lang)
                    {
                        let (line, col) = lsp::position_of(&t.text, self.cursor);
                        self.pending = Some(Pending {
                            rx: c.completion(&uri, line, col),
                            tab: self.active,
                            origin: autocomplete::prefix_start(&t.text, self.cursor),
                            explicit,
                        });
                    } else if trigger {
                        self.log.push("Autocomplete indisponível: o servidor desta linguagem ainda não está pronto.".into());
                    }

                    // Lista de sugestões.
                    if let Some(p) = &mut self.popup {
                        let prefix = autocomplete::prefix_text(&t.text, autocomplete::prefix_start(&t.text, self.cursor), self.cursor);
                        let visible = autocomplete::matching(&p.items, &prefix);
                        if visible.is_empty() {
                            self.popup = None;
                        } else {
                            let selected = p.selected.min(visible.len() - 1);
                            let mut clicked = None;
                            egui::Area::new(egui::Id::unique("completion-popup"))
                                .order(egui::Order::Foreground)
                                .fixed_pos(anchor)
                                .show(&ctx, |ui| {
                                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                                        ui.set_max_width(560.0);
                                        for (i, it) in visible.iter().enumerate().skip(selected.saturating_sub(11)).take(12) {
                                            let text = format!("{} {}", it.kind_letter(), it.label);
                                            if ui.selectable_label(i == selected, RichText::new(text).monospace().small()).clicked() {
                                                clicked = Some(i);
                                            }
                                        }
                                    });
                                });
                            if let Some(n) = clicked {
                                let item = visible[n].clone();
                                let start = autocomplete::prefix_start(&t.text, self.cursor);
                                let (mut text, (mut from, mut to)) = autocomplete::apply(&t.text, self.cursor, start, &item);
                                if !self.setup.full_autocomplete
                                    && item.kind == Some(quick::CLASS)
                                    && let Some(class) = &item.detail
                                {
                                    let added = quick::add_import(&mut text, class, path_lang);
                                    (from, to) = (from + added, to + added);
                                }
                                t.text = text;
                                self.cursor = to;
                                self.set_cursor = Some((from, to));
                                self.popup = None;
                                t.dirty = true;
                                if t.lsp_version > 0 {
                                    t.lsp_version += 1;
                                    if let Some(c) = self.ac.client(path_lang) {
                                        let _ = c.did_change(&uri, t.lsp_version, &t.text);
                                    }
                                }
                            }
                        }
                    }
                });
            });
        }
    }

    /// O que aparece no editor sem nenhum arquivo aberto.
    fn empty_editor(&mut self, ui: &mut egui::Ui) {
        ui.vertical_centered(|ui| {
            ui.add_space((ui.available_height() / 2.0 - 210.0).max(16.0));
            brand::pilot(ui, brand::Pose::Thinking, 320.0);
            ui.add_space(8.0);
            ui.label(RichText::new("Escolha um arquivo no Explorador").color(MUTED));
            ui.label(RichText::new("Ctrl+S salva · Ctrl+F busca no arquivo · Ctrl+Shift+F busca no projeto").small().color(MUTED));
        });
    }

    /// Abre a pasta `path` como projeto, no Explorador.
    fn open_project(&mut self, path: &Path) {
        self.folder = path.to_owned();
        self.folder_input = path.display().to_string();
        self.explorer_sel = path.to_owned();
        self.code_dir = tree::code_dir(path);
        self.reveal = None;
        self.go_to(View::Explorer);
        self.remember(path);
    }

    /// Onde a janela de escolha começa: ao lado do projeto aberto ou do último, para os outros projetos
    /// ficarem à vista.
    fn picker_start(&self, what: Pick) -> PathBuf {
        let current = tree::is_project(&self.folder).then_some(&self.folder);
        if what == Pick::File
            && let Some(project) = current
        {
            return project.clone();
        }
        let studio = dirs::home_dir().map(|h| h.join("AndroidStudioProjects")).filter(|p| p.is_dir());
        current
            .or(self.recent.first().map(|r| &r.path))
            .and_then(|p| p.parent().map(Path::to_path_buf))
            .or(studio)
            .or_else(dirs::home_dir)
            .unwrap_or_else(|| self.folder.clone())
    }

    fn pick(&mut self, what: Pick) {
        // Uma janela de cada vez.
        if self.picking.is_none() {
            self.picking = Some((what, dialog::pick(what, &self.picker_start(what))));
        }
    }

    fn poll_picker(&mut self, ctx: &egui::Context) {
        let Some((what, rx)) = &self.picking else { return };
        let what = *what;
        match rx.try_recv() {
            Ok(picked) => {
                self.picking = None;
                self.picked(what, picked);
            }
            Err(mpsc::TryRecvError::Empty) => ctx.request_repaint_after(Duration::from_millis(200)),
            Err(mpsc::TryRecvError::Disconnected) => self.picking = None,
        }
    }

    /// O que a pessoa escolheu na janela do sistema.
    fn picked(&mut self, what: Pick, picked: dialog::Picked) {
        match (what, picked) {
            (Pick::Folder, Ok(Some(path))) => self.open_project(&path),
            (Pick::File, Ok(Some(path))) => {
                // Um arquivo de outro projeto abre o projeto dele junto.
                if !path.starts_with(&self.folder) || !tree::is_project(&self.folder) {
                    if let Some(root) = path.ancestors().skip(1).find(|p| tree::is_project(p)) {
                        self.open_project(root);
                    }
                }
                self.go_to(View::Explorer);
                self.open_file(&path);
                self.explorer_sel = path.clone();
                self.reveal = Some((path, 30));
            }
            (_, Ok(None)) => {}
            (_, Err(e)) => {
                self.log.push(format!("Não abri a janela de arquivos ({e}). Digite o caminho no Explorador."));
                self.go_to(View::Explorer);
                self.open_panel(Bottom::Output);
                self.type_path = true;
                self.focus_folder = true;
            }
        }
    }

    /// Põe o projeto nos recentes (pastas que não são projetos Android não entram).
    fn remember(&mut self, path: &Path) {
        if !tree::is_project(path) {
            return;
        }
        let Ok(path) = std::fs::canonicalize(path) else { return };
        recent::touch(&mut self.recent, &path, recent::now());
        self.save_recent();
    }

    fn forget_project(&mut self, path: &Path) {
        self.recent.retain(|r| r.path != path);
        self.save_recent();
    }

    fn save_recent(&mut self) {
        if let Err(e) = recent::save(&self.sdk_root.join("recent.txt"), &self.recent) {
            self.log.push(format!("Não gravei os projetos recentes: {e}"));
        }
    }

    /// Mantém os servidores de linguagem em dia com os documentos abertos: inicia o da linguagem do
    /// arquivo ativo e abre nele os documentos que ainda não foram.
    fn sync_language_servers(&mut self, ctx: &egui::Context) {
        if self.ac.set_project(&self.folder) {
            for t in &mut self.tabs {
                t.lsp_version = 0;
            }
            self.popup = None;
            self.pending = None;
        }
        if let Some(t) = self.tabs.get(self.active)
            && self.setup.suggesting()
            && self.setup.full_autocomplete
        {
            let (root, ctx) = (self.sdk_root.clone(), ctx.clone());
            self.ac.ensure(&root, highlight::lang_for(&t.path), self.setup.lsp_memory, move || ctx.request_repaint());
        }
        self.ac.poll();
        for t in &mut self.tabs {
            if t.lsp_version > 0 || t.text.len() > MAX_HIGHLIGHT_BYTES {
                continue;
            }
            let lang = highlight::lang_for(&t.path);
            let (Some(id), Some(c)) = (servers::language_id(lang), self.ac.client(lang)) else { continue };
            if c.did_open(&lsp::path_to_uri(&t.path), id, 1, &t.text).is_ok() {
                t.lsp_version = 1;
            }
        }
    }
}

fn flavor(p: &Package) -> &str {
    match p.path.split(';').nth(2) {
        Some("default") => "AOSP",
        Some("google_apis") => "Google APIs",
        Some("google_apis_playstore") => "Google Play",
        Some("google_atd") => "ATD (sem tela)",
        Some(other) => other,
        None => "?",
    }
}

fn source_name(lang: highlight::Lang) -> &'static str {
    match lang {
        highlight::Lang::Java => "Java",
        highlight::Lang::Kotlin => "Kotlin",
        _ => "Editor",
    }
}

/// A faixa com o resultado da última compilação.
fn build_banner(ui: &mut egui::Ui, ok: bool, took: Duration) {
    let (icon, color, text) = if ok {
        (Icon::Check, SUCCESS, "Build concluído com sucesso!")
    } else {
        (Icon::Close, ERROR, "A compilação falhou")
    };
    ui.horizontal(|ui| {
        icons::show(ui, icon, 20.0, color);
        ui.label(theme::title(text, 14.0));
        ui.label(RichText::new(format!("Tempo: {:.1} s", took.as_secs_f32()).replace('.', ",")).small().color(MUTED));
    });
}

/// Um aparelho na barra Dispositivos: nome, estado e, à direita, as ações.
fn device_card(ui: &mut egui::Ui, name: &str, state: &str, color: Color32, actions: impl FnOnce(&mut egui::Ui)) {
    theme::card_frame().inner_margin(10.0).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            icons::show(ui, Icon::Phone, 22.0, ACCENT);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.label(RichText::new(name).color(STRONG));
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    let (dot, _) = ui.allocate_exact_size(egui::vec2(7.0, 12.0), egui::Sense::hover());
                    ui.painter().circle_filled(dot.center(), 3.5, color);
                    ui.label(RichText::new(state).small().color(color));
                });
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), actions);
        });
    });
}

/// Problemas de um arquivo aberto: o que o servidor de linguagem publicou mais o que o Gradle reclamou.
fn tab_problems(ac: &AutoComplete, build: &HashMap<String, (PathBuf, Vec<Problem>)>, t: &Tab, lang: highlight::Lang, uri: &str) -> Vec<Problem> {
    let mut out = Vec::new();
    if t.lsp_version > 0
        && let Some(c) = ac.client(lang)
    {
        out.extend(c.diagnostics(uri).iter().map(|d| problems::from_lsp(d, source_name(lang))));
    }
    if let Some((_, list)) = build.get(&lsp::uri_key(uri)) {
        out.extend(list.iter().cloned());
    }
    out
}

/// As ocorrências da busca como fundo colorido: a selecionada mais forte, e primeiro, para valer sobre as outras.
fn find_marks(matches: &[(usize, usize)], selected: Option<(usize, usize)>) -> Vec<highlight::Mark> {
    let all = Color32::from_rgba_unmultiplied(0xea, 0xc5, 0x4f, 90);
    let current = Color32::from_rgba_unmultiplied(0xf2, 0x8b, 0x30, 190);
    let mut out: Vec<highlight::Mark> = matches.iter().filter(|m| Some(**m) == selected).map(|(a, b)| highlight::Mark::fill(*a, *b, current)).collect();
    out.extend(matches.iter().filter(|m| Some(**m) != selected).take(5000).map(|(a, b)| highlight::Mark::fill(*a, *b, all)));
    out
}

fn char_to_byte(text: &str, char_idx: usize) -> usize {
    text.char_indices().nth(char_idx).map_or(text.len(), |(b, _)| b)
}

impl eframe::App for App {
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        // Primeiro o vigia: descartá-lo continua tudo o que estiver pausado.
        self.guard = None;
        // Desliga os servidores de linguagem e o logcat com educação; o `Drop` mata o que sobrar.
        self.ac.shutdown();
        self.logcat.disconnect();
        self.sim.stop();
        // Nada fica ocupando memória depois de fechar (um emulador aberto continua, e precisa do adb).
        // No Linux é só olhar o `/proc`; nos outros sistemas o `--stop` só vale a pena se compilamos.
        if self.setup.gradle_idle > 0 && (cfg!(target_os = "linux") || self.used_gradle) {
            project::stop_daemons(&self.sdk_root);
        }
        if self.used_adb && self.running.is_empty() {
            let _ = avd::adb(&self.sdk_root, &["kill-server"]);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.draw(ui);
    }
}

impl App {
    /// Um quadro inteiro, sem depender da janela (os testes também o desenham).
    fn draw(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let ctx = &ctx;
        self.want_catalog(ctx);
        self.poll(ctx);
        self.poll_phones(ctx);
        self.poll_picker(ctx);
        self.sync_language_servers(ctx);
        self.handle_shortcuts(ctx);
        self.poll_search();
        let problems = self.all_problems();
        self.logcat.poll();
        self.terminal.poll();
        if self.folder != self.term_folder {
            self.term_folder = self.folder.clone();
            self.terminal.set_cwd(self.folder.clone());
        }
        if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::S)) {
            self.save_active();
        }

        self.menu_bar(ui);
        self.status_bar(ui, &problems);
        if self.bottom_open && !self.at_home() {
            self.bottom_panel(ui, &problems);
        }
        self.navigation(ui);
        if !self.show_home && !self.show_setup {
            self.sidebar(ui);
        }
        if self.show_sim {
            egui::Panel::right("simulator")
                .default_size(360.0)
                .size_range(260.0..=720.0)
                .frame(egui::Frame::new().fill(SIDEBAR).inner_margin(8.0))
                .show(ui, |ui| {
                    let port = self.running.first().map(|(_, p, _)| *p);
                    // Com o emulador pausado, um toque ficaria na fila e travaria a janela.
                    if port.is_some() && self.paused() {
                        theme::section(ui, "SIMULADOR");
                        ui.colored_label(WARNING, "Pausado para o computador esfriar.");
                    } else {
                        self.sim.ui(ui, &self.sdk_root, port);
                    }
                });
        } else {
            self.sim.stop();
        }
        self.preview_panel(ui);
        egui::CentralPanel::default().frame(egui::Frame::new().fill(BG)).show(ui, |ui| self.editor(ui));
        self.license_window(ctx);
        self.new_project_window(ctx);
        self.palette_window(ctx);

        if self.logcat.connected() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        if self.job.is_some() || self.build_rx.is_some() || self.run_rx.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod find_tests;
