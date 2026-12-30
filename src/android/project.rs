//! Modelo de projeto Android (Kotlin, sem dependências do AndroidX, para o primeiro build
//! baixar o mínimo) e a compilação dele com o Gradle e o JDK do SDK do app.

use crate::android::catalog::MIN_APP_API;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;

/// Versão do plugin do Android para Gradle usada pelo modelo (compatível com o Gradle 9.6+).
pub const AGP_VERSION: &str = "9.4.1";

pub struct NewProject<'a> {
    pub name: &'a str,
    pub package: &'a str,
    pub compile_sdk: u32,
    pub build_tools: &'a str,
    pub sdk_root: &'a Path,
    /// Modelo em Java em vez de Kotlin.
    pub java: bool,
}

pub fn valid_package(p: &str) -> bool {
    let parts: Vec<&str> = p.split('.').collect();
    parts.len() >= 2
        && parts.iter().all(|s| {
            let mut c = s.chars();
            c.next().is_some_and(|f| f.is_ascii_lowercase()) && c.all(|x| x.is_ascii_lowercase() || x.is_ascii_digit() || x == '_')
        })
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn kt_escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"").replace('$', "\\$")
}

fn java_escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

fn write(path: &Path, body: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::write(path, body).map_err(|e| format!("{}: {e}", path.display()))
}

/// Cria o projeto em `dir`, que precisa estar vazio ou não existir.
pub fn create(dir: &Path, p: &NewProject) -> Result<(), String> {
    if !valid_package(p.package) {
        return Err(format!("pacote inválido: {} (use algo como com.exemplo.app)", p.package));
    }
    if p.name.trim().is_empty() {
        return Err("o nome do app está vazio".into());
    }
    if dir.exists() && fs::read_dir(dir).map_err(|e| e.to_string())?.next().is_some() {
        return Err(format!("{} não está vazia", dir.display()));
    }
    let (pkg, cs) = (p.package, p.compile_sdk);
    let sdk_dir = p.sdk_root.display().to_string().replace('\\', "/");

    write(&dir.join("settings.gradle.kts"), &format!(
        "pluginManagement {{\n    repositories {{\n        google()\n        mavenCentral()\n        gradlePluginPortal()\n    }}\n}}\n\
         dependencyResolutionManagement {{\n    repositories {{\n        google()\n        mavenCentral()\n    }}\n}}\n\
         rootProject.name = \"{}\"\ninclude(\":app\")\n",
        kt_escape(p.name)
    ))?;
    write(&dir.join("build.gradle.kts"), &format!(
        "plugins {{\n    id(\"com.android.application\") version \"{AGP_VERSION}\" apply false\n}}\n"
    ))?;
    write(&dir.join("gradle.properties"), "org.gradle.jvmargs=-Xmx1g -Dfile.encoding=UTF-8\nandroid.useAndroidX=false\n")?;
    write(&dir.join("local.properties"), &format!("sdk.dir={sdk_dir}\n"))?;
    write(&dir.join(".gitignore"), "/build\n/app/build\n/.gradle\nlocal.properties\n")?;
    write(&dir.join("app/build.gradle.kts"), &format!(
        "plugins {{\n    id(\"com.android.application\")\n}}\n\n\
         android {{\n    namespace = \"{pkg}\"\n    compileSdk = {cs}\n    buildToolsVersion = \"{}\"\n\n\
         \x20   defaultConfig {{\n        applicationId = \"{pkg}\"\n        minSdk = {MIN_APP_API}\n        targetSdk = {cs}\n        versionCode = 1\n        versionName = \"1.0\"\n    }}\n}}\n",
        p.build_tools
    ))?;
    write(&dir.join("app/src/main/AndroidManifest.xml"), &format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
         <manifest xmlns:android=\"http://schemas.android.com/apk/res/android\">\n\
         \x20   <application\n        android:label=\"{}\"\n        android:theme=\"@android:style/Theme.Material.Light.NoActionBar\">\n\
         \x20       <activity android:name=\".MainActivity\" android:exported=\"true\">\n\
         \x20           <intent-filter>\n\
         \x20               <action android:name=\"android.intent.action.MAIN\" />\n\
         \x20               <category android:name=\"android.intent.category.LAUNCHER\" />\n\
         \x20           </intent-filter>\n\
         \x20       </activity>\n\
         \x20   </application>\n</manifest>\n",
        xml_escape(p.name)
    ))?;
    let src: PathBuf = pkg.split('.').collect();
    let (file, template, name) = if p.java {
        ("MainActivity.java", JAVA_TEMPLATE, java_escape(p.name))
    } else {
        ("MainActivity.kt", ACTIVITY_TEMPLATE, kt_escape(p.name))
    };
    let activity = template.replace("__PKG__", pkg).replace("__NAME__", &name);
    write(&dir.join("app/src/main/java").join(src).join(file), &activity)
}

/// A tela do app gerado: título, um botão que conta toques e um campo de texto. Serve para ver (e provar)
/// que o simulador toca e digita no app de verdade.
const ACTIVITY_TEMPLATE: &str = r#"package __PKG__

import android.app.Activity
import android.os.Bundle
import android.widget.Button
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.TextView

class MainActivity : Activity() {
    private var cliques = 0

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val raiz = LinearLayout(this)
        raiz.orientation = LinearLayout.VERTICAL
        raiz.setPadding(32, 48, 32, 32)

        val titulo = TextView(this)
        titulo.text = "Olá, __NAME__!"
        titulo.textSize = 24f

        val contador = TextView(this)
        contador.text = "Cliques: 0"
        contador.textSize = 20f

        val botao = Button(this)
        botao.text = "Toque aqui"
        botao.setOnClickListener {
            cliques++
            contador.text = "Cliques: $cliques"
        }

        val campo = EditText(this)
        campo.hint = "Digite aqui"

        raiz.addView(titulo)
        raiz.addView(contador)
        raiz.addView(botao)
        raiz.addView(campo)
        setContentView(raiz)
    }
}
"#;

/// A mesma tela em Java.
const JAVA_TEMPLATE: &str = r#"package __PKG__;

import android.app.Activity;
import android.os.Bundle;
import android.widget.Button;
import android.widget.EditText;
import android.widget.LinearLayout;
import android.widget.TextView;

public class MainActivity extends Activity {
    private int cliques = 0;

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        LinearLayout raiz = new LinearLayout(this);
        raiz.setOrientation(LinearLayout.VERTICAL);
        raiz.setPadding(32, 48, 32, 32);

        TextView titulo = new TextView(this);
        titulo.setText("Olá, __NAME__!");
        titulo.setTextSize(24f);

        TextView contador = new TextView(this);
        contador.setText("Cliques: 0");
        contador.setTextSize(20f);

        Button botao = new Button(this);
        botao.setText("Toque aqui");
        botao.setOnClickListener(v -> {
            cliques++;
            contador.setText("Cliques: " + cliques);
        });

        EditText campo = new EditText(this);
        campo.setHint("Digite aqui");

        raiz.addView(titulo);
        raiz.addView(contador);
        raiz.addView(botao);
        raiz.addView(campo);
        setContentView(raiz);
    }
}
"#;

pub fn jdk_home(root: &Path) -> PathBuf {
    root.join("jdk").join(crate::android::toolchain::JDK_MAJOR.to_string())
}

pub fn gradle_bin(root: &Path) -> PathBuf {
    root.join("gradle")
        .join(crate::android::toolchain::GRADLE_VERSION)
        .join("bin")
        .join(if cfg!(windows) { "gradle.bat" } else { "gradle" })
}

/// Ambiente do Gradle do app: JDK, SDK e cache próprios, sem tocar no do usuário.
fn gradle_env(cmd: &mut Command, root: &Path) {
    cmd.env("JAVA_HOME", jdk_home(root))
        .env("ANDROID_HOME", root)
        .env("ANDROID_SDK_ROOT", root)
        .env("ANDROID_USER_HOME", root.join("user"))
        .env("GRADLE_USER_HOME", root.join("gradle-home"));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
}

/// Encerra os daemons do Gradle, que ficariam horas ocupando memória, inclusive os de outras versões
/// (de projetos com o próprio wrapper). Não espera terminar.
pub fn stop_daemons(root: &Path) {
    if cfg!(target_os = "linux") {
        crate::system::daemons::stop_all(root);
        return;
    }
    // O `--stop` só alcança a própria versão: um para o Gradle do app e um para cada wrapper baixado.
    let script = if cfg!(windows) { "gradle.bat" } else { "gradle" };
    let dirs = |p: PathBuf| std::fs::read_dir(p).into_iter().flatten().flatten().map(|e| e.path());
    let wrappers = dirs(root.join("gradle-home").join("wrapper").join("dists"))
        .flat_map(dirs)
        .flat_map(dirs)
        .map(|dist| dist.join("bin").join(script));
    for gradle in std::iter::once(gradle_bin(root)).chain(wrappers).filter(|g| g.is_file()) {
        let mut cmd = Command::new(gradle);
        gradle_env(&mut cmd, root);
        let _ = cmd.arg("--stop").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
    }
}

/// Opções do modo econômico: dois trabalhadores, e o Kotlin compilando dentro do próprio Gradle em vez de
/// abrir um segundo processo Java (medido: uns 400 MB a menos).
pub const ECONOMY_ARGS: &[&str] = &["--max-workers=2", "-Pkotlin.compiler.execution.strategy=in-process"];

/// No modo econômico, junta o coletor de lixo simples às opções de Java que o projeto já pede no
/// `gradle.properties` (medido: uns 400 MB a menos). O limite de memória continua o do projeto. `None` se
/// ele não pede nada, se já escolheu um coletor ou se o valor usa `\`.
fn lean_jvm_args(properties: &str) -> Option<String> {
    let value = properties
        .lines()
        .filter_map(|l| l.trim().strip_prefix("org.gradle.jvmargs")?.trim_start().strip_prefix(['=', ':']).map(str::trim))
        .last()?;
    let chosen = value.contains("-XX:+Use") && value.contains("GC");
    (!value.is_empty() && !value.contains('\\') && !chosen).then(|| format!("-Dorg.gradle.jvmargs={value} -XX:+UseSerialGC"))
}

/// Roda `gradle <task>` com JDK, SDK e cache do Gradle do app, sem tocar no ambiente do usuário.
/// Cada linha de saída vai para `on_line`. Devolve o APK gerado, se houver.
pub fn build(root: &Path, project: &Path, task: &str, economy: bool, idle_minutes: u32, on_line: &mut dyn FnMut(&str)) -> Result<Option<PathBuf>, String> {
    let (jdk, gradle) = (jdk_home(root), gradle_bin(root));
    if !gradle.exists() || !jdk.exists() {
        return Err("JDK ou Gradle não instalados: marque \"Compilar\" em Componentes".into());
    }
    // Prioridade baixa no modo econômico; o daemon herda a do cliente que o inicia.
    let mut cmd = if cfg!(unix) && economy {
        let mut nice = Command::new("nice");
        nice.args(["-n", "10"]).arg(&gradle);
        nice
    } else {
        Command::new(&gradle)
    };
    gradle_env(&mut cmd, root);
    cmd.current_dir(project)
        .args([task, "--console=plain"])
        .args(if economy { ECONOMY_ARGS } else { &[] })
        .args(economy.then(|| fs::read_to_string(project.join("gradle.properties")).ok()).flatten().and_then(|p| lean_jvm_args(&p)))
        .args((idle_minutes > 0).then(|| format!("-Dorg.gradle.daemon.idletimeout={}", u64::from(idle_minutes) * 60_000)))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| format!("{}: {e}", gradle.display()))?;
    let (tx, rx) = mpsc::channel::<String>();
    let readers: Vec<_> = [
        child.stdout.take().map(|o| Box::new(o) as Box<dyn std::io::Read + Send>),
        child.stderr.take().map(|o| Box::new(o) as Box<dyn std::io::Read + Send>),
    ]
    .into_iter()
    .flatten()
    .map(|stream| {
        let tx = tx.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(stream).lines().map_while(Result::ok) {
                let _ = tx.send(line);
            }
        })
    })
    .collect();
    drop(tx);
    for line in rx {
        on_line(&line);
    }
    for r in readers {
        let _ = r.join();
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    if !status.success() {
        return Err(format!("o Gradle terminou com {status}"));
    }
    Ok(find_apk(project))
}

/// `applicationId` do módulo `app`, para saber qual pacote abrir depois de instalar.
pub fn application_id(project: &Path) -> Option<String> {
    let gradle = fs::read_to_string(project.join("app/build.gradle.kts")).ok()?;
    let rest = gradle.split("applicationId").nth(1)?;
    let start = rest.find('"')? + 1;
    let end = start + rest[start..].find('"')?;
    Some(rest[start..end].to_owned())
}

pub fn find_apk(project: &Path) -> Option<PathBuf> {
    let dir = project.join("app/build/outputs/apk/debug");
    fs::read_dir(dir)
        .ok()?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|e| e == "apk"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("emptyide-{name}-{}", std::process::id()))
    }

    #[test]
    fn package_names() {
        assert!(valid_package("com.exemplo.app"));
        assert!(valid_package("br.com.minha_app2"));
        assert!(!valid_package("app"));
        assert!(!valid_package("Com.Exemplo"));
        assert!(!valid_package("com.1abc"));
        assert!(!valid_package("com..app"));
    }

    #[test]
    fn creates_the_expected_files_and_escapes_the_name() {
        let dir = tmp("proj");
        let sdk = tmp("sdk");
        let p = NewProject { name: "Meu \"App\" & $x", package: "com.exemplo.app", compile_sdk: 37, build_tools: "37.0.0", sdk_root: &sdk, java: false };
        create(&dir, &p).unwrap();
        for f in [
            "settings.gradle.kts",
            "build.gradle.kts",
            "local.properties",
            "app/build.gradle.kts",
            "app/src/main/AndroidManifest.xml",
            "app/src/main/java/com/exemplo/app/MainActivity.kt",
        ] {
            assert!(dir.join(f).exists(), "falta {f}");
        }
        let manifest = fs::read_to_string(dir.join("app/src/main/AndroidManifest.xml")).unwrap();
        assert!(manifest.contains("Meu &quot;App&quot; &amp; $x"));
        let kt = fs::read_to_string(dir.join("app/src/main/java/com/exemplo/app/MainActivity.kt")).unwrap();
        assert!(kt.contains("Olá, Meu \\\"App\\\" & \\$x!"));
        let gradle = fs::read_to_string(dir.join("app/build.gradle.kts")).unwrap();
        assert!(gradle.contains("compileSdk = 37") && gradle.contains("buildToolsVersion = \"37.0.0\""));
        assert!(create(&dir, &p).is_err(), "não deve sobrescrever pasta com conteúdo");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn creates_a_java_project_when_asked() {
        let dir = tmp("proj-java");
        let sdk = tmp("sdk4");
        let p = NewProject { name: "A \"b\"", package: "com.exemplo.app", compile_sdk: 37, build_tools: "37.0.0", sdk_root: &sdk, java: true };
        create(&dir, &p).unwrap();
        let java = fs::read_to_string(dir.join("app/src/main/java/com/exemplo/app/MainActivity.java")).unwrap();
        assert!(java.starts_with("package com.exemplo.app;"));
        assert!(java.contains("Olá, A \\\"b\\\"!"), "{java}");
        assert!(!dir.join("app/src/main/java/com/exemplo/app/MainActivity.kt").exists());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn reads_the_application_id_back() {
        let dir = tmp("appid");
        let sdk = tmp("sdk3");
        let p = NewProject { name: "X", package: "com.exemplo.app", compile_sdk: 37, build_tools: "37.0.0", sdk_root: &sdk, java: false };
        create(&dir, &p).unwrap();
        assert_eq!(application_id(&dir).as_deref(), Some("com.exemplo.app"));
        assert_eq!(application_id(&tmp("nao-existe")), None);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn rejects_bad_input() {
        let sdk = tmp("sdk2");
        let bad = NewProject { name: "x", package: "Errado", compile_sdk: 37, build_tools: "37.0.0", sdk_root: &sdk, java: false };
        assert!(create(&tmp("p2"), &bad).is_err());
        let empty = NewProject { name: "  ", package: "com.a.b", compile_sdk: 37, build_tools: "37.0.0", sdk_root: &sdk, java: false };
        assert!(create(&tmp("p3"), &empty).is_err());
    }

    #[test]
    fn economy_adds_the_simple_collector_without_changing_the_memory_limit() {
        let got = lean_jvm_args("a=1\norg.gradle.jvmargs = -Xmx2g -Dfile.encoding=UTF-8\n");
        assert_eq!(got.as_deref(), Some("-Dorg.gradle.jvmargs=-Xmx2g -Dfile.encoding=UTF-8 -XX:+UseSerialGC"));
        for kept in ["", "# org.gradle.jvmargs=-Xmx1g", "org.gradle.jvmargs=-XX:+UseG1GC", "org.gradle.jvmargs=-Da\\=b"] {
            assert_eq!(lean_jvm_args(kept), None, "{kept}");
        }
    }

    /// Gera o projeto de exemplo numa pasta temporária, com as versões de `needed` (plataforma e build-tools).
    fn sample_project(root: &Path, needed: &[&crate::android::catalog::Package], tag: &str) -> PathBuf {
        let api = crate::android::catalog::platform_api(&needed[0].path).expect("API da plataforma");
        let bt = needed[1].path.split(';').nth(1).unwrap().to_owned();
        let dir = std::env::temp_dir().join(format!("{tag}-{}", std::process::id()));
        let p = NewProject { name: "Teste App", package: "com.exemplo.teste", compile_sdk: api, build_tools: &bt, sdk_root: root, java: false };
        create(&dir, &p).expect("create");
        dir
    }

    /// Compila um projeto novo de ponta a ponta no SDK do app: baixa plataforma, build-tools, JDK e
    /// Gradle (só o que falta), gera o modelo e roda `assembleDebug`. A licença do Android SDK precisa
    /// já ter sido aceita na interface. `cargo test builds_a_new_project -- --ignored --nocapture`
    #[test]
    #[ignore = "baixa centenas de MB e compila"]
    fn builds_a_new_project() {
        use crate::android::catalog::Kind;
        let root = crate::android::sdk::default_root();
        let (cat, warnings) = crate::android::catalog::fetch_all();
        assert!(warnings.is_empty(), "{warnings:?}");
        crate::android::sdk::ensure_metadata(&root, &cat);
        let needed: Vec<_> = [Kind::Platform, Kind::BuildTools, Kind::Jdk, Kind::Gradle]
            .iter()
            .map(|k| cat.latest(*k).unwrap_or_else(|| panic!("{k:?} fora do catálogo")))
            .collect();
        for pkg in &needed {
            if crate::android::sdk::installed(&root).contains_key(&pkg.path) {
                continue;
            }
            assert!(
                pkg.license.is_empty() || crate::android::sdk::accepted_licenses(&root).contains(&pkg.license),
                "licença {} não aceita; aceite pelo app",
                pkg.license
            );
            println!("baixando {} ({} MB)", pkg.name, pkg.size >> 20);
            crate::android::sdk::install(&root, pkg, &mut |_| {}).expect("install");
        }
        let dir = sample_project(&root, &needed, "emptyide-build");
        let mut lines = 0;
        let apk = build(&root, &dir, "assembleDebug", true, 2, &mut |l| {
            lines += 1;
            println!("gradle> {l}");
        })
        .expect("build");
        let apk = apk.expect("sem APK");
        let size = fs::metadata(&apk).unwrap().len();
        println!("APK: {} ({} KB), {lines} linhas de saída", apk.display(), size / 1024);
        assert!(size > 1000);
        let mut zip = zip::ZipArchive::new(fs::File::open(&apk).unwrap()).unwrap();
        assert!(zip.by_name("classes.dex").is_ok() && zip.by_name("AndroidManifest.xml").is_ok());
        println!("PROJETO: {}", dir.display());
    }

    /// Compila o projeto, sobe o emulador sem janela, instala o APK, abre o app, confere o processo
    /// e salva uma captura de tela em `EMPTYIDE_SHOT` (ou na pasta temporária). Exige a imagem
    /// `EMPTYIDE_IMAGE` (padrão: API 30 ATD x86_64) já instalada.
    #[test]
    #[ignore = "compila e sobe o emulador (alguns minutos)"]
    fn runs_the_app_on_the_emulator() {
        use crate::android::avd;
        use crate::android::catalog::Kind;
        let root = crate::android::sdk::default_root();
        let (cat, _) = crate::android::catalog::fetch_all();
        crate::android::sdk::ensure_metadata(&root, &cat);
        let image = std::env::var("EMPTYIDE_IMAGE").unwrap_or_else(|_| "system-images;android-30;google_atd;x86_64".into());
        assert!(crate::android::sdk::installed(&root).contains_key(&image), "{image} não instalada");
        let img = cat.packages.iter().find(|p| p.path == image).expect("imagem fora do catálogo");
        let needed = [cat.latest(Kind::Platform).unwrap(), cat.latest(Kind::BuildTools).unwrap()];
        let dir = sample_project(&root, &needed, "emptyide-run");
        let apk = build(&root, &dir, "assembleDebug", true, 2, &mut |_| {}).expect("build").expect("sem APK");
        let package = application_id(&dir).expect("applicationId");

        let name = format!("probe_run_{}", avd::default_name(img));
        avd::create(&root, &name, img).unwrap();
        let port = 5584;
        let mut child = avd::launch(&root, &name, &avd::Launch { gpu: std::env::var("EMPTYIDE_GPU").unwrap_or_else(|_| "swiftshader_indirect".into()), ..avd::Launch::new(true, port) }).unwrap();
        let result = (|| -> Result<(String, std::path::PathBuf), String> {
            let t = avd::wait_boot(&root, &mut child, port, std::time::Duration::from_secs(420))?;
            println!("boot em {}s", t.as_secs());
            avd::run_apk(&root, &avd::serial(port), &apk, &package, &mut |l| println!("run> {l}"))?;
            std::thread::sleep(std::time::Duration::from_secs(8));
            println!("foco: {}", avd::focused_window(&root, port));
            let pid = avd::app_pid(&root, port, &package).ok_or("o app não está em execução")?;
            let shot = std::env::var("EMPTYIDE_SHOT")
                .map(PathBuf::from)
                .unwrap_or_else(|_| std::env::temp_dir().join("emptyide-app.png"));
            avd::screenshot(&root, &avd::serial(port), &shot)?;
            Ok((pid, shot))
        })();
        avd::stop(&root, &mut child, port);
        let _ = avd::delete(&root, &name);
        let _ = fs::remove_dir_all(&dir);
        let (pid, shot) = result.expect("rodar o app");
        println!("RESULTADO: {package} em execução (pid {pid}); captura em {}", shot.display());
    }

    /// Estraga o Kotlin de propósito e confere que o analisador acha o arquivo e a linha certos na
    /// saída real do Gradle. `cargo test real_gradle_error_is_clickable -- --ignored --nocapture`
    #[test]
    #[ignore = "compila (cerca de 1 min)"]
    fn real_gradle_error_is_clickable() {
        use crate::android::catalog::Kind;
        let root = crate::android::sdk::default_root();
        let (cat, _) = crate::android::catalog::fetch_all();
        crate::android::sdk::ensure_metadata(&root, &cat);
        let needed = [cat.latest(Kind::Platform).unwrap(), cat.latest(Kind::BuildTools).unwrap()];
        let dir = sample_project(&root, &needed, "emptyide-err");
        let file = dir.join("app/src/main/java/com/exemplo/teste/MainActivity.kt");
        let mut src = fs::read_to_string(&file).unwrap();
        src = src.replace("titulo.textSize = 24f", "titulo.textSize = naoExiste");
        fs::write(&file, &src).unwrap();
        let bad_line = src.lines().position(|l| l.contains("naoExiste")).unwrap() as u32 + 1;

        let mut found = Vec::new();
        let r = build(&root, &dir, "assembleDebug", true, 2, &mut |l| {
            if let Some(d) = crate::editor::diagnostics::parse_line(l) {
                println!("diagnostico> {d:?}");
                found.push(d);
            }
        });
        assert!(r.is_err(), "o build deveria falhar");
        let d = found.iter().find(|d| d.error).expect("nenhum erro reconhecido na saída real do Gradle");
        assert!(d.path.ends_with("MainActivity.kt") || d.path.to_string_lossy().ends_with("MainActivity.kt"), "{d:?}");
        assert_eq!(d.line, bad_line, "{d:?}");
        assert!(d.path.is_file(), "o caminho precisa existir para o painel abrir: {d:?}");
        println!("OK: erro em {}:{} -> {}", d.path.display(), d.line, d.message);
        let _ = fs::remove_dir_all(&dir);
    }
}
