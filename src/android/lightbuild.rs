//! Compilação leve: gera o APK de teste chamando as ferramentas do Android uma a uma (aapt2, kotlinc ou
//! javac, d8, zipalign, apksigner), sem Gradle e sem deixar nada aberto depois.
//!
//! Só vale para projeto simples: um módulo, sem bibliotecas externas e sem recursos que só o plugin do
//! Android sabe fazer. [`check`] diz por que um projeto precisa do Gradle.

use crate::android::project::jdk_home;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Debug, PartialEq, Eq)]
pub struct Config {
    pub namespace: String,
    pub application_id: String,
    pub min_sdk: u32,
    pub target_sdk: u32,
    pub version_code: u32,
    pub version_name: String,
}

/// Palavras no `build.gradle` de coisas que só o Gradle faz.
const GRADLE_ONLY: [&str; 13] = [
    "dependencies", "compose", "viewBinding", "dataBinding", "buildConfig", "productFlavors", "flavorDimensions",
    "externalNativeBuild", "manifestPlaceholders", "resValue", "sourceSets", "applicationIdSuffix", "alias(",
];

/// Tira os comentários `//` e `/* */`, sem confundir com o `//` de um endereço dentro de aspas.
fn without_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    let mut quote = None;
    while let Some(c) = chars.next() {
        match (quote, c) {
            (None, '/') if chars.peek() == Some(&'/') => {
                while chars.peek().is_some_and(|c| *c != '\n') {
                    chars.next();
                }
                continue;
            }
            (None, '/') if chars.peek() == Some(&'*') => {
                chars.next();
                let mut last = ' ';
                for c in chars.by_ref() {
                    if last == '*' && c == '/' {
                        break;
                    }
                    last = c;
                }
                continue;
            }
            (None, '"' | '\'') => quote = Some(c),
            (Some(q), _) if c == q => quote = None,
            (Some(_), '\\') => {
                out.push(c);
                out.extend(chars.next());
                continue;
            }
            _ => {}
        }
        out.push(c);
    }
    out
}

/// O valor de `chave = valor` (ou `chave valor`, no Groovy) no começo de uma linha.
fn value<'a>(gradle: &'a str, key: &str) -> Option<&'a str> {
    gradle.lines().find_map(|l| {
        let rest = l.trim().strip_prefix(key)?;
        rest.starts_with([' ', '=', '(']).then(|| rest.trim_matches([' ', '=', '(', ')', '"', '\'']))
    })
}

fn has_files(dir: &Path) -> bool {
    fs::read_dir(dir).is_ok_and(|mut d| d.next().is_some())
}

/// Os arquivos de código, ordenados.
fn sources(project: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut dirs = vec![project.join("app/src/main/java"), project.join("app/src/main/kotlin")];
    while let Some(dir) = dirs.pop() {
        for e in fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = e.path();
            if path.is_dir() {
                dirs.push(path);
            } else if path.extension().is_some_and(|x| x == "kt" || x == "java") {
                out.push(path);
            }
        }
    }
    out.sort();
    out
}

fn kotlin_lib(root: &Path) -> Option<PathBuf> {
    let lib = root.join("lsp").join("kotlin").join("lib");
    let has_compiler = fs::read_dir(&lib).ok()?.flatten().any(|e| e.file_name().to_string_lossy().starts_with("kotlin-compiler"));
    has_compiler.then_some(lib)
}

/// As configurações do projeto, ou o motivo de ele precisar do Gradle.
pub fn check(root: &Path, project: &Path) -> Result<Config, String> {
    let app = project.join("app");
    let gradle = ["build.gradle.kts", "build.gradle"]
        .iter()
        .find_map(|f| fs::read_to_string(app.join(f)).ok())
        .ok_or("não achei app/build.gradle")?;
    let gradle = without_comments(&gradle);
    if let Some(word) = GRADLE_ONLY.iter().find(|w| gradle.contains(*w)) {
        return Err(format!("o app/build.gradle usa \"{}\"", word.trim_end_matches('(')));
    }
    for line in gradle.lines().map(str::trim) {
        let plugin = (line.starts_with("id(") || line.starts_with("id ") || line.starts_with("kotlin(")) && !line.contains("jvmTarget");
        if plugin && !line.contains("com.android.application") && !line.contains("org.jetbrains.kotlin.android") && !line.contains("kotlin(\"android\")") {
            return Err(format!("usa o plugin {line}"));
        }
    }
    let settings = ["settings.gradle.kts", "settings.gradle"].iter().find_map(|f| fs::read_to_string(project.join(f)).ok()).unwrap_or_default();
    let modules = without_comments(&settings);
    if modules.lines().map(str::trim).filter(|l| l.starts_with("include")).any(|l| l.matches(':').count() != 1 || !l.contains(":app")) {
        return Err("tem mais de um módulo".into());
    }
    for dir in ["libs", "src/main/jniLibs", "src/main/cpp", "src/main/aidl", "src/debug"] {
        if has_files(&app.join(dir)) {
            return Err(format!("tem a pasta app/{dir}"));
        }
    }
    let manifest = fs::read_to_string(app.join("src/main/AndroidManifest.xml")).map_err(|_| "não achei o AndroidManifest.xml")?;
    if manifest.contains("${") {
        return Err("o AndroidManifest.xml usa variáveis do Gradle".into());
    }
    let namespace = value(&gradle, "namespace").ok_or("o app/build.gradle não diz o namespace")?.to_owned();
    let number = |key: &str, default: u32| match value(&gradle, key) {
        Some(v) => v.parse::<u32>().map_err(|_| format!("não entendi {key} = {v}")),
        None => Ok(default),
    };
    let min_sdk = number("minSdk", crate::android::catalog::MIN_APP_API)?;
    let config = Config {
        application_id: value(&gradle, "applicationId").unwrap_or(&namespace).to_owned(),
        namespace,
        min_sdk,
        target_sdk: number("targetSdk", min_sdk)?,
        version_code: number("versionCode", 1)?,
        version_name: value(&gradle, "versionName").unwrap_or("1.0").to_owned(),
    };
    if sources(project).iter().any(|s| s.extension().is_some_and(|x| x == "kt")) && kotlin_lib(root).is_none() {
        return Err("falta o compilador do Kotlin (instale o autocomplete de Kotlin em Componentes)".into());
    }
    Ok(config)
}

/// Roda uma ferramenta e manda o que ela escrever para `on_line`.
fn run(name: &str, program: &Path, args: &[String], economy: bool, on_line: &mut dyn FnMut(&str)) -> Result<(), String> {
    let mut cmd = if cfg!(unix) && economy {
        let mut nice = Command::new("nice");
        nice.args(["-n", "10"]).arg(program);
        nice
    } else {
        Command::new(program)
    };
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    on_line(&format!("> {name}"));
    let out = cmd.args(args).stdin(Stdio::null()).output().map_err(|e| format!("{name}: {e}"))?;
    for text in [&out.stdout, &out.stderr] {
        String::from_utf8_lossy(text).lines().for_each(&mut *on_line);
    }
    if out.status.success() { Ok(()) } else { Err(format!("{name} falhou")) }
}

fn text(p: &Path) -> String {
    p.display().to_string()
}

fn files_with(dir: &Path, extension: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut dirs = vec![dir.to_owned()];
    while let Some(dir) = dirs.pop() {
        for e in fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = e.path();
            if path.is_dir() {
                dirs.push(path);
            } else if path.extension().is_some_and(|x| x == extension) {
                out.push(path);
            }
        }
    }
    out.sort();
    out
}

/// Junta o APK só com recursos aos arquivos `.dex`, sem recomprimir o que já estava lá.
fn add_dex(base: &Path, dex: &[PathBuf], out: &Path) -> Result<(), String> {
    let fail = |e: &dyn std::fmt::Display| format!("não montei o APK: {e}");
    let mut input = zip::ZipArchive::new(fs::File::open(base).map_err(|e| fail(&e))?).map_err(|e| fail(&e))?;
    let mut output = zip::ZipWriter::new(fs::File::create(out).map_err(|e| fail(&e))?);
    for i in 0..input.len() {
        output.raw_copy_file(input.by_index_raw(i).map_err(|e| fail(&e))?).map_err(|e| fail(&e))?;
    }
    let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for file in dex {
        let name = file.file_name().ok_or("dex sem nome")?.to_string_lossy();
        output.start_file(name.as_ref(), options).map_err(|e| fail(&e))?;
        output.write_all(&fs::read(file).map_err(|e| fail(&e))?).map_err(|e| fail(&e))?;
    }
    output.finish().map_err(|e| fail(&e))?;
    Ok(())
}

/// Compila e assina o APK de teste, no mesmo lugar em que o Gradle o deixaria.
pub fn build(root: &Path, project: &Path, economy: bool, on_line: &mut dyn FnMut(&str)) -> Result<Option<PathBuf>, String> {
    let config = check(root, project)?;
    let exe = |name: &str| if cfg!(windows) { format!("{name}.exe") } else { name.to_owned() };
    let java = jdk_home(root).join("bin").join(exe("java"));
    let javac = jdk_home(root).join("bin").join(exe("javac"));
    let keytool = jdk_home(root).join("bin").join(exe("keytool"));
    let android = crate::editor::servers::android_jar(root).ok_or("instale uma plataforma do Android em Componentes")?;
    let tools = fs::read_dir(root.join("build-tools"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.join("lib/d8.jar").is_file())
        .max()
        .ok_or("instale as build-tools em Componentes")?;
    let sep = if cfg!(windows) { ";" } else { ":" };

    let main = project.join("app/src/main");
    let work = project.join("app/build/leve");
    let _ = fs::remove_dir_all(&work);
    let (gen_dir, classes, dex) = (work.join("gen"), work.join("classes"), work.join("dex"));
    for dir in [&gen_dir, &classes, &dex] {
        fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }

    // Recursos e manifest. O `package` do manifest vem do namespace, como o plugin do Android faz.
    let manifest = fs::read_to_string(main.join("AndroidManifest.xml")).map_err(|e| e.to_string())?;
    let manifest = if manifest.contains("package=") {
        manifest
    } else {
        manifest.replacen("<manifest", &format!("<manifest package=\"{}\"", config.namespace), 1)
    };
    let manifest_file = work.join("AndroidManifest.xml");
    fs::write(&manifest_file, manifest).map_err(|e| e.to_string())?;
    let aapt2 = tools.join(exe("aapt2"));
    let base = work.join("base.apk");
    let mut link: Vec<String> = [
        "link", "-o", &text(&base), "-I", &text(&android), "--manifest", &text(&manifest_file), "--java", &text(&gen_dir),
        "--min-sdk-version", &config.min_sdk.to_string(), "--target-sdk-version", &config.target_sdk.to_string(),
        "--version-code", &config.version_code.to_string(), "--version-name", &config.version_name, "--debug-mode",
    ]
    .map(String::from)
    .to_vec();
    if config.application_id != config.namespace {
        link.extend(["--rename-manifest-package".into(), config.application_id.clone()]);
    }
    if main.join("assets").is_dir() {
        link.extend(["-A".into(), text(&main.join("assets"))]);
    }
    if has_files(&main.join("res")) {
        let compiled = work.join("res.zip");
        let args = ["compile", "--dir", &text(&main.join("res")), "-o", &text(&compiled)].map(String::from);
        run("recursos", &aapt2, &args, economy, on_line)?;
        link.push(text(&compiled));
    }
    run("manifest e recursos", &aapt2, &link, economy, on_line)?;

    // Código. O kotlinc também lê os .java, para o Kotlin enxergar as classes Java; o javac os compila depois.
    let code = sources(project);
    let generated = files_with(&gen_dir, "java");
    let (kotlin, java_code): (Vec<_>, Vec<_>) = code.iter().partition(|p| p.extension().is_some_and(|x| x == "kt"));
    let java_code: Vec<&PathBuf> = java_code.into_iter().chain(&generated).collect();
    let mut stdlib = None;
    if !kotlin.is_empty() {
        let lib = kotlin_lib(root).ok_or("falta o compilador do Kotlin")?;
        let jar = fs::read_dir(&lib)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .find(|p| {
                let name = p.file_name().unwrap_or_default().to_string_lossy();
                name.starts_with("kotlin-stdlib-") && !name.contains("jdk")
            })
            .ok_or("não achei o kotlin-stdlib")?;
        let mut args: Vec<String> = [
            "-Xmx1G", "-XX:+UseSerialGC", "-XX:TieredStopAtLevel=1", "-cp", &text(&lib.join("*")), "org.jetbrains.kotlin.cli.jvm.K2JVMCompiler", "-no-stdlib", "-no-reflect",
            "-jvm-target", "11", "-module-name", "app", "-classpath", &[text(&android), text(&jar)].join(sep), "-d", &text(&classes),
        ]
        .map(String::from)
        .to_vec();
        args.extend(kotlin.iter().copied().chain(java_code.iter().copied()).map(|p| text(p)));
        run("compilando Kotlin", &java, &args, economy, on_line)?;
        stdlib = Some(jar);
    }
    if !java_code.is_empty() {
        let mut path = vec![text(&android), text(&classes)];
        path.extend(stdlib.iter().map(|p| text(p)));
        let mut args: Vec<String> =
            ["-source", "11", "-target", "11", "-Xlint:-options", "-encoding", "utf-8", "-classpath", &path.join(sep), "-d", &text(&classes)]
                .map(String::from)
                .to_vec();
        args.extend(java_code.iter().map(|p| text(p)));
        run("compilando Java", &javac, &args, economy, on_line)?;
    }

    // Para o formato do Android. A biblioteca do Kotlin é convertida uma vez só e reaproveitada.
    let d8 = |out: &Path, inputs: Vec<String>| {
        let mut args: Vec<String> = [
            "-Xmx1G", "-XX:+UseSerialGC", "-cp", &text(&tools.join("lib/d8.jar")), "com.android.tools.r8.D8", "--min-api", &config.min_sdk.to_string(),
            "--lib", &text(&android), "--output", &text(out),
        ]
        .map(String::from)
        .to_vec();
        args.extend(inputs);
        args
    };
    let mut inputs: Vec<String> = files_with(&classes, "class").iter().map(|p| text(p)).collect();
    if let Some(jar) = &stdlib {
        let cache = root.join("cache/leve");
        fs::create_dir_all(&cache).map_err(|e| e.to_string())?;
        let ready = cache.join(format!("{}-api{}.zip", jar.file_stem().unwrap_or_default().to_string_lossy(), config.min_sdk));
        if !ready.is_file() {
            let part = ready.with_extension("parte.zip");
            run("preparando a biblioteca do Kotlin (só na primeira vez)", &java, &d8(&part, vec![text(jar)]), economy, on_line)?;
            fs::rename(&part, &ready).map_err(|e| e.to_string())?;
        }
        inputs.push(text(&ready));
    }
    run("convertendo para o Android", &java, &d8(&dex, inputs), economy, on_line)?;

    // Empacota, alinha e assina com a mesma chave de teste que o Gradle do app usa.
    let (unsigned, aligned) = (work.join("sem-assinatura.apk"), work.join("alinhado.apk"));
    add_dex(&base, &files_with(&dex, "dex"), &unsigned)?;
    let args = ["-f", "-p", "4", &text(&unsigned), &text(&aligned)].map(String::from);
    run("alinhando", &tools.join(exe("zipalign")), &args, economy, on_line)?;
    let keystore = root.join("user/debug.keystore");
    if !keystore.is_file() {
        fs::create_dir_all(root.join("user")).map_err(|e| e.to_string())?;
        let args = [
            "-genkeypair", "-keystore", &text(&keystore), "-alias", "androiddebugkey", "-storepass", "android", "-keypass", "android",
            "-keyalg", "RSA", "-keysize", "2048", "-validity", "10950", "-dname", "CN=Android Debug,O=Android,C=US",
        ]
        .map(String::from);
        run("criando a chave de teste", &keytool, &args, economy, on_line)?;
    }
    let out = project.join("app/build/outputs/apk/debug");
    fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let apk = out.join("app-debug.apk");
    let args = [
        "-jar", &text(&tools.join("lib/apksigner.jar")), "sign", "--ks", &text(&keystore), "--ks-pass", "pass:android",
        "--key-pass", "pass:android", "--ks-key-alias", "androiddebugkey", "--out", &text(&apk), &text(&aligned),
    ]
    .map(String::from);
    run("assinando", &java, &args, economy, on_line)?;
    Ok(Some(apk))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::android::project::{NewProject, create};

    fn tmp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("emptyide-leve-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    fn template(dir: &Path, sdk: &Path, java: bool) {
        let p = NewProject { name: "Leve", package: "com.exemplo.leve", compile_sdk: 37, build_tools: "37.0.0", sdk_root: sdk, java };
        create(dir, &p).unwrap();
    }

    #[test]
    fn the_new_project_template_needs_no_gradle_but_libraries_do() {
        let dir = tmp("check");
        template(&dir, &dir, true);
        let config = check(&dir, &dir).expect("o modelo é simples");
        assert_eq!((config.namespace.as_str(), config.application_id.as_str()), ("com.exemplo.leve", "com.exemplo.leve"));
        assert_eq!((config.min_sdk, config.target_sdk), (crate::android::catalog::MIN_APP_API, 37));

        let gradle = dir.join("app/build.gradle.kts");
        let original = fs::read_to_string(&gradle).unwrap();
        fs::write(&gradle, format!("{original}\n// dependencies {{ }}\n/* compose */\n")).unwrap();
        assert!(check(&dir, &dir).is_ok(), "comentário não conta");
        fs::write(&gradle, format!("{original}\ndependencies {{\n    implementation(\"a:b:1\")\n}}\n")).unwrap();
        assert!(check(&dir, &dir).unwrap_err().contains("dependencies"));
        fs::write(&gradle, original.replace("plugins {", "plugins {\n    id(\"com.google.gms.google-services\")")).unwrap();
        assert!(check(&dir, &dir).unwrap_err().contains("google-services"));
        let _ = fs::remove_dir_all(dir);
    }

    /// Com o SDK instalado de verdade: gera o APK do modelo em Kotlin e em Java.
    #[test]
    #[ignore = "precisa do JDK, da plataforma, das build-tools e do autocomplete de Kotlin instalados pelo app"]
    fn builds_the_template_with_the_real_tools() {
        let root = crate::android::sdk::default_root();
        for java in [false, true] {
            let dir = std::env::var("EMPTYIDE_LEVE_DIR").map(PathBuf::from).unwrap_or_else(|_| tmp("real")).join(if java { "java" } else { "kotlin" });
            let _ = fs::remove_dir_all(&dir);
            template(&dir, &root, java);
            for round in 1..=2 {
                let start = std::time::Instant::now();
                let apk = build(&root, &dir, false, &mut |l| println!("{l}")).expect("compilar").expect("sem APK");
                println!("MEDIDA java={java} vez={round} tempo={:.1}s bytes={}", start.elapsed().as_secs_f32(), fs::metadata(&apk).unwrap().len());
            }
        }
    }
}
