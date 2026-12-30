//! Em computadores com duas placas, o EGL carrega o driver das duas só para desenhar uma janela. Quando a
//! tela está ligada na placa integrada (Intel ou AMD), o app usa só o Mesa e economiza memória.
//!
//! `EMPTYIDE_GPU=todas` desliga a escolha.

use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};

const VAR: &str = "__EGL_VENDOR_LIBRARY_FILENAMES";
const MESA: &str = "/usr/share/glvnd/egl_vendor.d/50_mesa.json";
const NVIDIA: &str = "/usr/share/glvnd/egl_vendor.d/10_nvidia.json";

static CHOSEN: AtomicBool = AtomicBool::new(false);

/// Há uma tela ligada numa placa Intel ou AMD? (`drm` é `/sys/class/drm`.)
fn integrated_display(drm: &Path) -> bool {
    let connected = |card: &str| {
        fs::read_dir(drm).into_iter().flatten().flatten().any(|e| {
            e.file_name().to_string_lossy().starts_with(&format!("{card}-"))
                && fs::read_to_string(e.path().join("status")).is_ok_and(|s| s.trim() == "connected")
        })
    };
    fs::read_dir(drm).into_iter().flatten().flatten().any(|e| {
        let name = e.file_name().to_string_lossy().into_owned();
        let vendor = fs::read_to_string(e.path().join("device/vendor")).unwrap_or_default();
        name.starts_with("card") && !name.contains('-') && matches!(vendor.trim(), "0x8086" | "0x1002") && connected(&name)
    })
}

/// Chame antes de criar a janela e antes de qualquer thread.
pub fn prefer_integrated() {
    if !cfg!(target_os = "linux")
        || std::env::var_os(VAR).is_some()
        || std::env::var("EMPTYIDE_GPU").is_ok_and(|v| v == "todas")
        || !(Path::new(MESA).is_file() && Path::new(NVIDIA).is_file())
        || !integrated_display(Path::new("/sys/class/drm"))
    {
        return;
    }
    // SAFETY: é a primeira coisa que o `main` faz; não há outra thread lendo o ambiente.
    unsafe { std::env::set_var(VAR, MESA) };
    CHOSEN.store(true, Ordering::Relaxed);
}

/// Devolve a um programa filho (emulador, terminal) o ambiente gráfico que o usuário tinha.
pub fn restore(cmd: &mut Command) {
    if CHOSEN.load(Ordering::Relaxed) {
        cmd.env_remove(VAR);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_integrated_card_with_a_screen_counts() {
        let drm = std::env::temp_dir().join(format!("emptyide-drm-{}", std::process::id()));
        let write = |path: &str, text: &str| {
            let path = drm.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        };
        write("card0/device/vendor", "0x10de\n");
        write("card0-HDMI-A-1/status", "connected\n");
        write("card1/device/vendor", "0x8086\n");
        write("card1-eDP-1/status", "disconnected\n");
        assert!(!integrated_display(&drm), "a tela está só na NVIDIA");
        write("card1-eDP-1/status", "connected\n");
        assert!(integrated_display(&drm));
        let _ = fs::remove_dir_all(drm);
    }
}
