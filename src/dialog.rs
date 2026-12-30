//! A janela do sistema para escolher uma pasta ou um arquivo. Usa o que o sistema já tem (zenity ou
//! kdialog no Linux, PowerShell no Windows) para o app não crescer com uma biblioteca.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{self, Receiver};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Pick {
    Folder,
    File,
}

/// `Ok(None)` é a pessoa que cancelou; `Err` é não haver janela para mostrar.
pub type Picked = Result<Option<PathBuf>, String>;

/// Abre a janela em `start` sem travar o app; a resposta chega pelo canal.
pub fn pick(what: Pick, start: &Path) -> Receiver<Picked> {
    let (tx, rx) = mpsc::channel();
    let start = start.to_owned();
    std::thread::spawn(move || {
        let _ = tx.send(run(what, &start));
    });
    rx
}

fn title(what: Pick) -> &'static str {
    match what {
        Pick::Folder => "Abrir projeto (escolha a pasta)",
        Pick::File => "Abrir arquivo",
    }
}

#[cfg(not(windows))]
fn commands(what: Pick, start: &Path) -> Vec<Command> {
    let mut zenity = Command::new("zenity");
    zenity.arg("--file-selection").arg(format!("--title={}", title(what)));
    // A barra no fim faz a janela abrir dentro da pasta, e não com ela marcada.
    zenity.arg(format!("--filename={}/", start.display()));
    let mut kdialog = Command::new("kdialog");
    kdialog.arg("--title").arg(title(what));
    match what {
        Pick::Folder => {
            zenity.arg("--directory");
            kdialog.arg("--getexistingdirectory");
        }
        Pick::File => {
            kdialog.arg("--getopenfilename");
        }
    }
    kdialog.arg(start);
    vec![zenity, kdialog]
}

#[cfg(windows)]
fn commands(what: Pick, start: &Path) -> Vec<Command> {
    use std::os::windows::process::CommandExt;
    // O título e a pasta vão por variável de ambiente, para um nome com aspas não virar comando.
    let script = match what {
        Pick::Folder => "$d = New-Object System.Windows.Forms.FolderBrowserDialog; $d.Description = $env:EMPTY_TITLE; $d.SelectedPath = $env:EMPTY_START; if ($d.ShowDialog() -eq 'OK') { $d.SelectedPath } else { exit 1 }",
        Pick::File => "$d = New-Object System.Windows.Forms.OpenFileDialog; $d.Title = $env:EMPTY_TITLE; $d.InitialDirectory = $env:EMPTY_START; if ($d.ShowDialog() -eq 'OK') { $d.FileName } else { exit 1 }",
    };
    let mut c = Command::new("powershell");
    c.args(["-NoProfile", "-STA", "-Command"])
        .arg(format!("[Console]::OutputEncoding = [Text.Encoding]::UTF8; Add-Type -AssemblyName System.Windows.Forms; {script}"))
        .env("EMPTY_TITLE", title(what))
        .env("EMPTY_START", start)
        .creation_flags(0x0800_0000); // CREATE_NO_WINDOW: sem console preto atrás
    vec![c]
}

fn run(what: Pick, start: &Path) -> Picked {
    for mut command in commands(what, start) {
        match command.output() {
            Ok(out) => return answer(out.status.code(), &out.stdout, &out.stderr),
            // Não está instalado: tenta o próximo.
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.to_string()),
        }
    }
    Err("não achei o zenity nem o kdialog".into())
}

/// Saída 0 traz o caminho; saída 1 é cancelar (nas três ferramentas).
fn answer(code: Option<i32>, stdout: &[u8], stderr: &[u8]) -> Picked {
    let text = String::from_utf8_lossy(stdout);
    let path = text.trim_end_matches(['\r', '\n']);
    match code {
        Some(0) if !path.is_empty() => Ok(Some(PathBuf::from(path))),
        Some(0 | 1) => Ok(None),
        _ => Err(String::from_utf8_lossy(stderr).trim().to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_answer_of_the_window() {
        assert_eq!(answer(Some(0), "/home/a/Meu Projeto ç\n".as_bytes(), b""), Ok(Some(PathBuf::from("/home/a/Meu Projeto ç"))));
        assert_eq!(answer(Some(1), b"", b""), Ok(None), "cancelar não é erro");
        assert_eq!(answer(Some(255), b"", b"sem tela\n"), Err("sem tela".into()));
    }
}
