//! O que a pessoa vai usar decide o que é baixado: as respostas ficam em `setup.txt`, na pasta do SDK,
//! e daqui saem os tipos de pacote necessários.

use crate::android::catalog::{Catalog, Kind};
use crate::system::thermal;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Language {
    Kotlin,
    Java,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Setup {
    pub language: Language,
    /// Compilar o app neste computador (JDK, Gradle, plataforma e build-tools).
    pub build: bool,
    /// Testar num celular ligado por USB (só o adb: nada de emulador).
    pub phone: bool,
    /// Testar no emulador (emulador, adb e uma imagem de sistema).
    pub emulator: bool,
    pub autocomplete: bool,
    /// Liga e desliga as sugestões sem tirar o servidor de linguagem do que está instalado.
    pub suggest: bool,
    /// Autocomplete completo (servidor de linguagem em Java) no lugar do leve.
    pub full_autocomplete: bool,
    /// Memória máxima (MB) de cada servidor de linguagem.
    pub lsp_memory: u32,
    /// Compilar sem Gradle os projetos simples.
    pub light_build: bool,
    /// Minutos que o Gradle pode ficar parado antes de ser fechado; 0 deixa aberto.
    pub gradle_idle: u32,
    /// Código C/C++ no app (NDK e CMake).
    pub native: bool,
    /// Código-fonte do Android, para consulta.
    pub sources: bool,
    pub cmdline: bool,
    /// Menos memória e calor: Gradle e emulador com poucos núcleos e prioridade baixa.
    pub economy: bool,
    /// Pausar o que o app roda quando a CPU chega perto de `temp_limit`.
    pub temp_guard: bool,
    /// Até quantos °C a pessoa aceita que o computador esquente.
    pub temp_limit: u32,
}

impl Default for Setup {
    /// A instalação mais leve que ainda cria e testa um app: compilar e rodar no próprio celular.
    fn default() -> Self {
        Self {
            language: Language::Kotlin,
            build: true,
            phone: true,
            emulator: false,
            autocomplete: true,
            suggest: true,
            full_autocomplete: false,
            lsp_memory: 1024,
            gradle_idle: 2,
            light_build: true,
            native: false,
            sources: false,
            cmdline: false,
            economy: true,
            temp_guard: true,
            temp_limit: thermal::DEFAULT_LIMIT,
        }
    }
}

/// Limites de memória oferecidos para o autocomplete, em MB.
pub const LSP_MEMORY: [(u32, &str); 5] = [(512, "512 MB"), (1024, "1 GB"), (1536, "1,5 GB"), (2048, "2 GB"), (4096, "4 GB")];

/// Quando fechar o Gradle parado, em minutos.
pub const GRADLE_IDLE: [(u32, &str); 4] = [(2, "Parado há 2 min"), (10, "Parado há 10 min"), (30, "Parado há 30 min"), (0, "Deixar aberto")];

fn file(root: &Path) -> PathBuf {
    root.join("setup.txt")
}

impl Setup {
    /// O limite de temperatura em vigor; `None` com o vigia desligado.
    pub fn limit(&self) -> Option<u32> {
        self.temp_guard.then_some(self.temp_limit)
    }

    /// As sugestões devem aparecer agora.
    pub fn suggesting(&self) -> bool {
        self.autocomplete && self.suggest
    }

    /// `true` se as escolhas que mudam pacotes ou servidores são as mesmas de `other`.
    pub fn same_tools(&self, other: &Setup) -> bool {
        Setup { temp_guard: other.temp_guard, temp_limit: other.temp_limit, gradle_idle: other.gradle_idle, light_build: other.light_build, ..self.clone() } == *other
    }

    /// Os tipos de pacote que as escolhas pedem, sem repetição (a imagem do emulador é à parte).
    pub fn kinds(&self) -> Vec<Kind> {
        let autocomplete = |lang: Language| self.autocomplete && self.language == lang;
        let wanted = [
            (self.build, &[Kind::Jdk, Kind::Gradle, Kind::Platform, Kind::BuildTools][..]),
            (self.phone || self.emulator, &[Kind::PlatformTools]),
            (self.emulator, &[Kind::Emulator]),
            (autocomplete(Language::Java), &[Kind::Jdk, Kind::JavaLs]),
            (autocomplete(Language::Kotlin), &[Kind::Jdk, Kind::KotlinLs]),
            (self.native, &[Kind::Ndk, Kind::Cmake]),
            (self.sources, &[Kind::Sources]),
            (self.cmdline, &[Kind::CmdlineTools]),
        ];
        let mut out = Vec::new();
        for kind in wanted.into_iter().filter(|w| w.0).flat_map(|w| w.1) {
            if !out.contains(kind) {
                out.push(*kind);
            }
        }
        out
    }

    fn to_text(&self) -> String {
        let language = match self.language {
            Language::Kotlin => "kotlin",
            Language::Java => "java",
        };
        format!(
            "language={language}\nbuild={}\nphone={}\nemulator={}\nautocomplete={}\nnative={}\nsources={}\ncmdline={}\neconomy={}\ntemp_guard={}\ntemp_limit={}\nsuggest={}\nlsp_memory={}\ngradle_idle={}\nlight_build={}\nfull_autocomplete={}\n",
            self.build, self.phone, self.emulator, self.autocomplete, self.native, self.sources, self.cmdline, self.economy, self.temp_guard, self.temp_limit, self.suggest, self.lsp_memory, self.gradle_idle, self.light_build, self.full_autocomplete
        )
    }

    fn from_text(text: &str) -> Self {
        let mut s = Self::default();
        for (key, value) in text.lines().filter_map(|l| l.split_once('=')) {
            let on = value.trim() == "true";
            match key.trim() {
                "language" => s.language = if value.trim() == "java" { Language::Java } else { Language::Kotlin },
                "build" => s.build = on,
                "phone" => s.phone = on,
                "emulator" => s.emulator = on,
                "autocomplete" => s.autocomplete = on,
                "native" => s.native = on,
                "sources" => s.sources = on,
                "cmdline" => s.cmdline = on,
                "economy" => s.economy = on,
                "temp_guard" => s.temp_guard = on,
                "suggest" => s.suggest = on,
                "light_build" => s.light_build = on,
                "full_autocomplete" => s.full_autocomplete = on,
                "lsp_memory" => {
                    if let Ok(mb) = value.trim().parse::<u32>() {
                        s.lsp_memory = mb.clamp(LSP_MEMORY[0].0, LSP_MEMORY[LSP_MEMORY.len() - 1].0);
                    }
                }
                "gradle_idle" => s.gradle_idle = value.trim().parse().unwrap_or(s.gradle_idle),
                "temp_limit" => {
                    if let Ok(limit) = value.trim().parse::<u32>() {
                        s.temp_limit = limit.clamp(thermal::MIN_LIMIT, thermal::MAX_LIMIT);
                    }
                }
                _ => {}
            }
        }
        s
    }

    /// As escolhas gravadas. Sem arquivo (versão anterior do app), deduz do que já está instalado.
    pub fn load(root: &Path, installed: &BTreeMap<String, String>) -> Self {
        if let Ok(text) = fs::read_to_string(file(root)) {
            return Self::from_text(&text);
        }
        let mut s = Self::default();
        let has = |kind: Kind| installed.keys().any(|p| Kind::of_path(p) == Some(kind));
        if has(Kind::Emulator) {
            s.emulator = true;
            s.phone = false;
        }
        s.native = has(Kind::Ndk);
        s.sources = has(Kind::Sources);
        s.cmdline = has(Kind::CmdlineTools);
        s
    }

    pub fn save(&self, root: &Path) -> std::io::Result<()> {
        fs::create_dir_all(root)?;
        fs::write(file(root), self.to_text())
    }

    /// Por que um pacote instalado pode ser removido; `None` se as escolhas ainda precisam dele.
    pub fn removable_reason(&self, path: &str, catalog: &Catalog) -> Option<&'static str> {
        let kind = Kind::of_path(path)?;
        if kind == Kind::SystemImage {
            return (!self.emulator).then_some("não usado nas suas escolhas");
        }
        if !self.kinds().contains(&kind) {
            return Some("não usado nas suas escolhas");
        }
        match catalog.latest(kind) {
            Some(latest) if latest.path != path => Some("versão antiga"),
            _ => None,
        }
    }
}

/// Nome curto de um pacote instalado, para a lista (o catálogo pode não ter mais a versão).
pub fn label(path: &str) -> String {
    let part = |n: usize| path.split(';').nth(n).unwrap_or("?");
    match Kind::of_path(path) {
        Some(Kind::Emulator) => "Emulador".into(),
        Some(Kind::PlatformTools) => "adb (platform-tools)".into(),
        Some(Kind::SystemImage) => format!("Imagem {} · {} · {}", part(1), part(2), part(3)),
        Some(Kind::Platform) => format!("Plataforma {}", part(1)),
        Some(Kind::BuildTools) => format!("Build-tools {}", part(1)),
        Some(Kind::CmdlineTools) => "Ferramentas de linha de comando".into(),
        Some(Kind::Sources) => format!("Código-fonte {}", part(1)),
        Some(Kind::Ndk) => format!("NDK {}", part(1)),
        Some(Kind::Cmake) => format!("CMake {}", part(1)),
        Some(Kind::Jdk) => format!("JDK {}", part(1)),
        Some(Kind::Gradle) => format!("Gradle {}", part(1)),
        Some(Kind::JavaLs) => "Autocomplete Java".into(),
        Some(Kind::KotlinLs) => "Autocomplete Kotlin".into(),
        None => path.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn only(f: impl FnOnce(&mut Setup)) -> Vec<Kind> {
        let mut s = Setup { build: false, phone: false, autocomplete: false, ..Setup::default() };
        f(&mut s);
        s.kinds()
    }

    #[test]
    fn autocomplete_and_gradle_options_survive_a_restart() {
        let mine = Setup { suggest: false, lsp_memory: 2048, gradle_idle: 0, light_build: false, full_autocomplete: true, ..Setup::default() };
        assert_eq!(Setup::from_text(&mine.to_text()), mine);
        assert!(!mine.suggesting());
        // Desligar não tira o servidor do que está instalado.
        assert_eq!(mine.kinds(), Setup::default().kinds());
        // Arquivo de uma versão anterior, sem essas chaves, e um limite fora da faixa.
        assert_eq!(Setup::from_text("autocomplete=true\n"), Setup::default());
        assert_eq!(Setup::from_text("lsp_memory=1\n").lsp_memory, 512);
    }

    #[test]
    fn each_choice_asks_only_for_what_it_needs() {
        assert!(only(|_| {}).is_empty());
        assert_eq!(only(|s| s.phone = true), [Kind::PlatformTools]);
        assert_eq!(only(|s| s.emulator = true), [Kind::PlatformTools, Kind::Emulator]);
        assert_eq!(only(|s| s.native = true), [Kind::Ndk, Kind::Cmake]);
        assert_eq!(only(|s| s.autocomplete = true), [Kind::Jdk, Kind::KotlinLs]);
        assert_eq!(
            only(|s| {
                s.autocomplete = true;
                s.language = Language::Java;
            }),
            [Kind::Jdk, Kind::JavaLs]
        );
    }

    #[test]
    fn the_default_has_no_emulator_and_no_native_tools() {
        let kinds = Setup::default().kinds();
        assert_eq!(kinds, [Kind::Jdk, Kind::Gradle, Kind::Platform, Kind::BuildTools, Kind::PlatformTools, Kind::KotlinLs]);
    }

    #[test]
    fn choices_survive_a_save_and_old_installs_are_recognized() {
        let root = std::env::temp_dir().join(format!("emptyide-setup-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let installed: BTreeMap<String, String> =
            [("emulator", "1.0.0"), ("ndk;28.0.1", "28.0.1")].into_iter().map(|(a, b)| (a.to_owned(), b.to_owned())).collect();
        let inferred = Setup::load(&root, &installed);
        assert!(inferred.emulator && inferred.native && !inferred.phone && !inferred.sources);
        let mine = Setup { language: Language::Java, emulator: true, economy: false, temp_limit: 88, ..Setup::default() };
        mine.save(&root).unwrap();
        assert_eq!(Setup::load(&root, &installed), mine);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn the_temperature_limit_is_the_persons_choice() {
        let s = Setup::from_text("temp_limit=82\n");
        assert_eq!(s.limit(), Some(82));
        assert_eq!(Setup::from_text("temp_guard=false\n").limit(), None);
        assert_eq!(Setup::from_text("temp_limit=20\n").temp_limit, thermal::MIN_LIMIT);
        assert_eq!(Setup::from_text("temp_limit=abc\n").temp_limit, thermal::DEFAULT_LIMIT);
        assert!(s.same_tools(&Setup::default()) && !s.same_tools(&Setup { native: true, ..Setup::default() }));
    }

    #[test]
    fn says_which_installed_packages_are_not_needed() {
        let s = Setup::default();
        let none = Catalog::default();
        assert_eq!(s.removable_reason("emulator", &none), Some("não usado nas suas escolhas"));
        assert_eq!(s.removable_reason("system-images;android-24;default;x86", &none), Some("não usado nas suas escolhas"));
        assert_eq!(s.removable_reason("platform-tools", &none), None);
        assert_eq!(label("system-images;android-24;default;x86"), "Imagem android-24 · default · x86");
    }
}
