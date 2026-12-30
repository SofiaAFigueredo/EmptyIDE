//! Autocomplete leve, escrito em Rust: sem servidor de linguagem e sem Java. Sugere palavras-chave, os
//! nomes que já existem no projeto, as classes do Android (com o `import`) e os métodos de uma variável
//! cujo tipo dá para ler no próprio arquivo, direto do `android.jar`.
//!
//! Não entende o código como um compilador: os erros aparecem ao compilar. Para isso há o autocomplete
//! completo.

use crate::editor::autocomplete::{is_ident, prefix_start};
use crate::editor::highlight::Lang;
use crate::editor::lsp::Item;
use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const MAX_ITEMS: usize = 100;
const MAX_WORD_FILES: usize = 200;
const RESCAN: Duration = Duration::from_secs(20);

const METHOD: u32 = 2;
const FIELD: u32 = 5;
const WORD: u32 = 6;
pub const CLASS: u32 = 7;
const PROPERTY: u32 = 10;
const KEYWORD: u32 = 14;

const KOTLIN: &str = "abstract as break by catch class companion const continue data do else enum false final finally for fun \
    if import in init interface internal is lateinit null object open override package private protected public return \
    sealed super suspend this throw true try typealias val var when while";
const JAVA: &str = "abstract boolean break byte case catch char class continue default do double else enum extends false \
    final finally float for if implements import instanceof int interface long new null package private protected public \
    return short static super switch synchronized this throw throws true try void volatile while";

#[derive(Clone, Debug, PartialEq, Eq)]
struct Member {
    name: String,
    /// Tipos dos parâmetros; `None` é um campo.
    params: Option<Vec<String>>,
    is_static: bool,
}

/// O que se aproveita de um `.class`: a superclasse e os membros que dá para chamar.
struct Class {
    parent: Option<String>,
    members: Vec<Member>,
}

#[derive(Default)]
pub struct Quick {
    jar: Option<PathBuf>,
    /// Nome simples → caminho no jar, sem `.class` (`Button` → `android/widget/Button`).
    index: HashMap<String, String>,
    classes: HashMap<String, Option<Class>>,
    words: BTreeSet<String>,
    words_at: Option<(PathBuf, Instant)>,
}

fn words_of(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c| !is_ident(c)).filter(|w| w.len() > 2 && !w.starts_with(|c: char| c.is_ascii_digit()))
}

/// De dois pacotes com o mesmo nome de classe, o que um app Android mais usa.
fn rank(path: &str) -> u8 {
    match path {
        p if p.starts_with("android/widget/") || p.starts_with("android/view/") || p.starts_with("android/app/") => 0,
        p if p.starts_with("android/os/") || p.starts_with("android/content/") || p.starts_with("java/util/") => 1,
        p if p.starts_with("android/") || p.starts_with("java/lang/") => 2,
        _ => 3,
    }
}

impl Quick {
    fn load_index(&mut self, jar: Option<PathBuf>) {
        if self.jar == jar {
            return;
        }
        self.jar = jar;
        self.index.clear();
        self.classes.clear();
        let Some(archive) = self.jar.as_ref().and_then(|j| fs::File::open(j).ok()).and_then(|f| zip::ZipArchive::new(f).ok()) else {
            return;
        };
        for name in archive.file_names().filter_map(Result::ok) {
            let Some(path) = name.strip_suffix(".class").filter(|p| !p.contains('$')) else { continue };
            let simple = path.rsplit('/').next().unwrap_or(path);
            let best = self.index.entry(simple.to_owned()).or_insert_with(|| path.to_owned());
            if (rank(path), path) < (rank(best), best.as_str()) {
                *best = path.to_owned();
            }
        }
    }

    fn class(&mut self, path: &str) -> Option<&Class> {
        if !self.classes.contains_key(path) {
            let read = || {
                let mut archive = zip::ZipArchive::new(fs::File::open(self.jar.as_ref()?).ok()?).ok()?;
                let mut bytes = Vec::new();
                archive.by_name(&format!("{path}.class")).ok()?.read_to_end(&mut bytes).ok()?;
                parse_class(&bytes)
            };
            let class = read();
            self.classes.insert(path.to_owned(), class);
        }
        self.classes.get(path)?.as_ref()
    }

    /// Os membros da classe e das que ela estende, um por nome: das sobrecargas, a mais simples.
    fn members(&mut self, path: &str) -> Vec<Member> {
        let mut out: Vec<Member> = Vec::new();
        let mut next = Some(path.to_owned());
        while let Some(path) = next.take() {
            let Some(class) = self.class(&path) else { break };
            out.extend(class.members.iter().cloned());
            next = class.parent.clone();
        }
        // Menos parâmetros primeiro e, no empate, o que recebe texto (`setText(CharSequence)`).
        out.sort_by_cached_key(|m| {
            let params = m.params.as_deref().unwrap_or_default();
            (m.name.clone(), m.params.is_some(), params.len(), !params.iter().any(|p| p == "CharSequence"))
        });
        out.dedup_by(|b, a| a.name == b.name && a.params.is_some() == b.params.is_some());
        out
    }

    /// Junta os nomes dos arquivos do projeto, de tempos em tempos.
    fn scan(&mut self, project: &Path) {
        if self.words_at.as_ref().is_some_and(|(p, at)| p == project && at.elapsed() < RESCAN) {
            return;
        }
        self.words_at = Some((project.to_owned(), Instant::now()));
        self.words.clear();
        let mut dirs = vec![project.join("app/src")];
        let mut files = 0;
        while let Some(dir) = dirs.pop() {
            for e in fs::read_dir(dir).into_iter().flatten().flatten() {
                let path = e.path();
                if e.file_type().is_ok_and(|t| t.is_dir()) {
                    dirs.push(path);
                } else if files < MAX_WORD_FILES && path.extension().is_some_and(|x| x == "kt" || x == "java") {
                    files += 1;
                    if let Ok(text) = fs::read_to_string(path) {
                        self.words.extend(words_of(&text).map(str::to_owned));
                    }
                }
            }
        }
    }

    /// As sugestões para o cursor (índice em caracteres).
    pub fn complete(&mut self, jar: Option<PathBuf>, project: &Path, lang: Lang, text: &str, cursor: usize) -> Vec<Item> {
        if !matches!(lang, Lang::Kotlin | Lang::Java) {
            return Vec::new();
        }
        self.load_index(jar);
        self.scan(project);
        let chars: Vec<char> = text.chars().collect();
        let cursor = cursor.min(chars.len());
        let start = prefix_start(text, cursor);
        let prefix: String = chars[start..cursor].iter().collect::<String>().to_lowercase();
        let wanted = |name: &str| {
            let name = name.to_lowercase();
            name.starts_with(&prefix) || (prefix.len() >= 2 && name.contains(&prefix))
        };
        let mut out = Vec::new();

        if start > 0 && chars[start - 1] == '.' {
            let receiver: String = chars[..start - 1].iter().rev().take_while(|c| is_ident(**c)).collect::<String>().chars().rev().collect();
            let class = self.type_of(text, &receiver);
            if let Some(path) = class {
                // `Toast.` mostra os estáticos; `aviso.`, o resto.
                let on_class = receiver.starts_with(|c: char| c.is_uppercase());
                for m in self.members(&path).into_iter().filter(|m| m.is_static == on_class) {
                    member_items(&m, lang, &mut out);
                }
                out.retain(|i| wanted(&i.filter));
                out.truncate(MAX_ITEMS * 3);
                return out;
            }
        }

        let own: String = chars[..start].iter().chain(&chars[cursor..]).collect();
        let mut names: BTreeSet<&str> = words_of(&own).collect();
        names.extend(self.words.iter().map(String::as_str));
        let keywords: Vec<&str> = if lang == Lang::Kotlin { KOTLIN } else { JAVA }.split_whitespace().collect();
        let after_dot = start > 0 && chars[start - 1] == '.';
        out.extend(names.iter().filter(|n| wanted(n) && !keywords.contains(n) && n.to_lowercase() != prefix).map(|n| item(n, WORD, None)));
        out.truncate(MAX_ITEMS);
        if !after_dot {
            out.extend(keywords.iter().filter(|k| wanted(k)).map(|k| item(k, KEYWORD, None)));
        }
        if !after_dot && prefix.len() >= 2 {
            // O que a classe herda (`findViewById` numa Activity) e as classes do Android.
            if let Some(parent) = parent_in(text).and_then(|p| self.index.get(&p).cloned()) {
                for m in self.members(&parent).into_iter().filter(|m| !m.is_static && m.name.to_lowercase().starts_with(&prefix)).take(30) {
                    member_items(&m, lang, &mut out);
                }
            }
            let mut classes: Vec<(&String, &String)> = self.index.iter().filter(|(n, _)| n.to_lowercase().starts_with(&prefix)).collect();
            classes.sort_by_key(|(n, p)| (rank(p), n.len(), n.as_str()));
            out.extend(classes.into_iter().take(MAX_ITEMS).map(|(name, path)| item(name, CLASS, Some(path.replace('/', ".")))));
        }
        out
    }

    /// A classe do Android de `receiver`: o próprio nome, ou o tipo com que foi declarado neste arquivo.
    fn type_of(&self, text: &str, receiver: &str) -> Option<String> {
        let name = if receiver == "this" {
            parent_in(text)?
        } else if receiver.starts_with(|c: char| c.is_uppercase()) {
            receiver.to_owned()
        } else {
            declared_type(text, receiver)?
        };
        self.index.get(&name).cloned()
    }
}

/// A superclasse escrita no arquivo (`class X : Activity()` ou `extends Activity`).
fn parent_in(text: &str) -> Option<String> {
    let after = text.lines().find_map(|l| {
        let l = l.trim();
        let declaration = &l[l.find("class ")?..];
        declaration.split_once(" extends ").or_else(|| declaration.split_once(':')).map(|(_, rest)| rest)
    })?;
    let name: String = after.trim().chars().take_while(|c| is_ident(*c)).collect();
    (!name.is_empty()).then_some(name)
}

/// O tipo de `name`, lido da declaração: `val name = Tipo(`, `name: Tipo`, `Tipo name`, `name = new Tipo(`.
fn declared_type(text: &str, name: &str) -> Option<String> {
    let capitalized = |s: &str| -> Option<String> {
        let word: String = s.chars().take_while(|c| is_ident(*c)).collect();
        word.starts_with(|c: char| c.is_uppercase()).then_some(word)
    };
    for (at, _) in text.match_indices(name) {
        let (before, after) = (&text[..at], &text[at + name.len()..]);
        if before.chars().next_back().is_some_and(is_ident) || after.chars().next().is_some_and(is_ident) {
            continue;
        }
        let after = after.trim_start();
        if let Some(found) = after.strip_prefix(':').and_then(|a| capitalized(a.trim_start())) {
            return Some(found);
        }
        // `Tipo name` ou `Tipo<…> name`.
        let head = before.trim_end();
        if head.len() < before.len() {
            let head = match head.strip_suffix('>') {
                Some(h) => h.rfind('<').map_or(head, |i| &h[..i]),
                None => head,
            };
            let word: String = head.chars().rev().take_while(|c| is_ident(*c)).collect::<String>().chars().rev().collect();
            if let Some(found) = capitalized(&word) {
                return Some(found);
            }
        }
        if let Some(value) = after.strip_prefix('=').filter(|v| !v.starts_with('=')) {
            let value = value.trim_start();
            let value = value.strip_prefix("new ").unwrap_or(value).trim_start();
            if let Some(found) = capitalized(value).filter(|t| value[t.len()..].starts_with(['(', '.', '<'])) {
                return Some(found);
            }
        }
    }
    None
}

fn item(name: &str, kind: u32, detail: Option<String>) -> Item {
    Item { label: name.to_owned(), kind: Some(kind), detail, sort: String::new(), filter: name.to_owned(), insert: name.to_owned(), snippet: false, range: None }
}

/// Um membro como sugestão. No Kotlin, `getText`/`setText` aparecem também como a propriedade `text`.
fn member_items(m: &Member, lang: Lang, out: &mut Vec<Item>) {
    let Some(params) = &m.params else {
        out.push(item(&m.name, FIELD, None));
        return;
    };
    if lang == Lang::Kotlin
        && params.is_empty()
        && let Some(rest) = m.name.strip_prefix("get").filter(|r| r.starts_with(|c: char| c.is_uppercase()))
    {
        let mut chars = rest.chars();
        let property: String = chars.next().map(|c| c.to_ascii_lowercase()).into_iter().chain(chars).collect();
        out.push(item(&property, PROPERTY, None));
    }
    let insert = if params.is_empty() { format!("{}()", m.name) } else { format!("{}($0)", m.name) };
    out.push(Item { label: format!("{}({})", m.name, params.join(", ")), insert, snippet: true, ..item(&m.name, METHOD, None) });
}

/// Acrescenta o `import` de `class` (nome completo) se faltar. Devolve quantos caracteres entraram antes
/// do ponto em que o código começa, para o cursor andar junto.
pub fn add_import(text: &mut String, class: &str, lang: Lang) -> usize {
    let line = format!("import {class}{}", if lang == Lang::Java { ";" } else { "" });
    if class.starts_with("java.lang.") || !class.contains('.') || text.lines().any(|l| l.trim() == line) {
        return 0;
    }
    // Depois do último import; sem nenhum, depois do package.
    let mut at = 0;
    let mut offset = 0;
    for l in text.split_inclusive('\n') {
        offset += l.len();
        if l.starts_with("import ") || l.starts_with("package ") {
            at = offset;
        }
    }
    let added = format!("{line}\n");
    text.insert_str(at, &added);
    added.chars().count()
}

/// Lê um `.class`: constantes, superclasse, campos e métodos públicos ou protegidos.
fn parse_class(bytes: &[u8]) -> Option<Class> {
    struct Reader<'a>(&'a [u8]);
    impl<'a> Reader<'a> {
        fn take(&mut self, n: usize) -> Option<&'a [u8]> {
            let (head, rest) = self.0.split_at_checked(n)?;
            self.0 = rest;
            Some(head)
        }
        fn u8(&mut self) -> Option<u8> {
            Some(self.take(1)?[0])
        }
        fn u16(&mut self) -> Option<u16> {
            Some(u16::from_be_bytes(self.take(2)?.try_into().ok()?))
        }
        fn u32(&mut self) -> Option<u32> {
            Some(u32::from_be_bytes(self.take(4)?.try_into().ok()?))
        }
    }
    let mut r = Reader(bytes);
    if r.u32()? != 0xCAFE_BABE {
        return None;
    }
    r.u32()?;
    let count = usize::from(r.u16()?);
    let mut texts: HashMap<usize, String> = HashMap::new();
    let mut names: HashMap<usize, usize> = HashMap::new();
    let mut i = 1;
    while i < count {
        match r.u8()? {
            1 => {
                let len = usize::from(r.u16()?);
                texts.insert(i, String::from_utf8_lossy(r.take(len)?).into_owned());
            }
            7 => {
                names.insert(i, usize::from(r.u16()?));
            }
            8 | 16 | 19 | 20 => {
                r.take(2)?;
            }
            15 => {
                r.take(3)?;
            }
            3 | 4 | 9 | 10 | 11 | 12 | 17 | 18 => {
                r.take(4)?;
            }
            // `long` e `double` ocupam duas posições.
            5 | 6 => {
                r.take(8)?;
                i += 1;
            }
            _ => return None,
        }
        i += 1;
    }
    r.take(4)?;
    let parent = usize::from(r.u16()?);
    let parent = names.get(&parent).and_then(|n| texts.get(n)).cloned();
    let interfaces = usize::from(r.u16()?);
    r.take(interfaces * 2)?;
    let mut members = Vec::new();
    for methods in [false, true] {
        for _ in 0..r.u16()? {
            let access = r.u16()?;
            let name = texts.get(&usize::from(r.u16()?))?;
            let descriptor = texts.get(&usize::from(r.u16()?))?;
            for _ in 0..r.u16()? {
                r.u16()?;
                let len = r.u32()? as usize;
                r.take(len)?;
            }
            // Público ou protegido; nada de construtor nem do que o compilador criou.
            if access & 0x0005 != 0 && access & 0x1040 == 0 && !name.starts_with('<') {
                members.push(Member { name: name.clone(), params: methods.then(|| parameter_types(descriptor)), is_static: access & 0x0008 != 0 });
            }
        }
    }
    Some(Class { parent, members })
}

/// `(ILjava/lang/CharSequence;[F)V` → `int`, `CharSequence`, `float[]`.
fn parameter_types(descriptor: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut chars = descriptor.chars().skip(1);
    let mut arrays = 0;
    while let Some(c) = chars.next() {
        let name = match c {
            ')' => break,
            '[' => {
                arrays += 1;
                continue;
            }
            'L' => {
                let full: String = chars.by_ref().take_while(|c| *c != ';').collect();
                full.rsplit(['/', '$']).next().unwrap_or_default().to_owned()
            }
            'Z' => "boolean".into(),
            'B' => "byte".into(),
            'C' => "char".into(),
            'S' => "short".into(),
            'I' => "int".into(),
            'J' => "long".into(),
            'F' => "float".into(),
            _ => "double".into(),
        };
        out.push(name + &"[]".repeat(arrays));
        arrays = 0;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn types_are_read_from_the_declarations_in_the_file() {
        let kotlin = "class Tela : Activity() {\n  val botao = Button(this)\n  lateinit var titulo: TextView\n  fun a(b: Bundle?) { if (x == y) {} }\n}";
        assert_eq!(declared_type(kotlin, "botao").as_deref(), Some("Button"));
        assert_eq!(declared_type(kotlin, "titulo").as_deref(), Some("TextView"));
        assert_eq!(declared_type(kotlin, "b").as_deref(), Some("Bundle"));
        assert_eq!(declared_type(kotlin, "x"), None);
        assert_eq!(parent_in(kotlin).as_deref(), Some("Activity"));
        let java = "public class Tela extends Activity {\n  private EditText campo;\n  List<String> nomes = new ArrayList<>();\n}";
        assert_eq!(declared_type(java, "campo").as_deref(), Some("EditText"));
        assert_eq!(declared_type(java, "nomes").as_deref(), Some("List"));
        assert_eq!(parent_in(java).as_deref(), Some("Activity"));
        assert_eq!(parameter_types("(ILjava/lang/CharSequence;[F)V"), ["int", "CharSequence", "float[]"]);
    }

    #[test]
    fn the_import_goes_after_the_others_and_only_once() {
        let mut text = "package a.b\n\nimport android.os.Bundle\n\nclass X\n".to_owned();
        assert!(add_import(&mut text, "android.widget.Button", Lang::Kotlin) > 0);
        assert_eq!(text, "package a.b\n\nimport android.os.Bundle\nimport android.widget.Button\n\nclass X\n");
        assert_eq!(add_import(&mut text, "android.widget.Button", Lang::Kotlin), 0);
        assert_eq!(add_import(&mut text, "java.lang.String", Lang::Java), 0);
    }

    #[test]
    fn without_android_it_still_suggests_keywords_and_names_from_the_file() {
        let text = "val contador = 0\nco";
        let items = Quick::default().complete(None, Path::new("/nao/existe"), Lang::Kotlin, text, text.chars().count());
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        assert!(labels.contains(&"contador") && labels.contains(&"const") && !labels.contains(&"co"), "{labels:?}");
    }

    /// Com o `android.jar` de verdade: métodos herdados, propriedade do Kotlin e classe com o pacote.
    #[test]
    #[ignore = "precisa de uma plataforma do Android instalada pelo app"]
    fn completes_from_the_real_android_jar() {
        let jar = crate::editor::servers::android_jar(&crate::android::sdk::default_root()).expect("android.jar");
        let mut quick = Quick::default();
        let mut ask = |text: &str| quick.complete(Some(jar.clone()), Path::new("/nao/existe"), Lang::Kotlin, text, text.chars().count());
        let start = Instant::now();
        let items = ask("val botao = Button(this)\nbotao.set");
        println!("primeira vez: {:?}", start.elapsed());
        assert!(items.iter().any(|i| i.label == "setText(CharSequence)"), "a sobrecarga mais usada");
        for wanted in ["setOnClickListener", "setText", "setPadding"] {
            assert!(items.iter().any(|i| i.filter == wanted), "faltou {wanted}");
        }
        assert!(ask("val botao = Button(this)\nbotao.tex").iter().any(|i| i.label == "text" && i.kind == Some(PROPERTY)));
        assert!(ask("class A : Activity() { fun f() { findV").iter().any(|i| i.filter == "findViewById"));
        let class = ask("LinearLay").into_iter().find(|i| i.label == "LinearLayout").expect("classe");
        assert_eq!(class.detail.as_deref(), Some("android.widget.LinearLayout"));
        assert!(ask("Toast.make").iter().any(|i| i.filter == "makeText"));
        let resident = || fs::read_to_string("/proc/self/statm").ok().and_then(|s| s.split(' ').nth(1)?.parse::<u64>().ok()).unwrap_or(0) * 4096;
        let before = resident();
        let mut fresh = Quick::default();
        let text = "val botao = Button(this)\nbotao.set";
        fresh.complete(Some(jar.clone()), Path::new("/nao/existe"), Lang::Kotlin, text, text.len());
        println!("memória do índice e de um Button: {:.1} MB", resident().saturating_sub(before) as f64 / 1048576.0);
        let again = Instant::now();
        ask("val botao = Button(this)\nbotao.set");
        println!("com o que já foi lido: {:?}", again.elapsed());
    }
}
