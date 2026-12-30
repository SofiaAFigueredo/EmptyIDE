//! Fecha os daemons do Gradle do app que ficaram parados. Cada um ocupa mais de 1 GB, e o `gradle --stop`
//! só alcança os da própria versão: um projeto com outro wrapper deixava o dele para trás.
//!
//! No Linux o app olha o `/proc`: um daemon sem gastar CPU pelo tempo escolhido é encerrado. Nos outros
//! sistemas vale o `idletimeout` passado ao Gradle e o `--stop` ao sair.

use crate::system::thermal;
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

const EVERY: Duration = Duration::from_secs(15);
/// Quanta CPU (em centésimos de segundo) um daemon parado ainda gasta, no máximo, entre duas olhadas.
const IDLE_TICKS: u64 = 20;

#[derive(Clone, Copy)]
struct Sample {
    pid: u32,
    /// CPU gasta desde que o processo nasceu, em centésimos de segundo.
    cpu: u64,
    /// Pausado (pelo vigia de temperatura, por exemplo): não dá para dizer que está ocioso.
    paused: bool,
}

/// Os daemons do Gradle (e do compilador Kotlin) que pertencem ao SDK do app. Os do usuário ficam de fora.
fn find(sdk: &Path) -> Vec<Sample> {
    let sdk = fs::canonicalize(sdk).unwrap_or_else(|_| sdk.to_owned());
    let home = sdk.join("gradle-home");
    let mut out = Vec::new();
    for e in fs::read_dir("/proc").into_iter().flatten().flatten() {
        let Some(pid) = e.file_name().to_str().and_then(|n| n.parse::<u32>().ok()) else { continue };
        let Ok(cmdline) = fs::read(e.path().join("cmdline")) else { continue };
        let cmdline = String::from_utf8_lossy(&cmdline);
        let gradle = cmdline.contains("GradleDaemon") && fs::read_link(e.path().join("cwd")).is_ok_and(|d| d.starts_with(&home));
        let kotlin = cmdline.contains("KotlinCompileDaemon") && cmdline.contains(&*sdk.to_string_lossy());
        if !gradle && !kotlin {
            continue;
        }
        let Ok(stat) = fs::read_to_string(e.path().join("stat")) else { continue };
        // Depois do último `)`: estado, ppid, …, utime (12º) e stime (13º).
        let Some((_, rest)) = stat.rsplit_once(')') else { continue };
        let fields: Vec<&str> = rest.split_whitespace().collect();
        let number = |i: usize| fields.get(i).and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
        out.push(Sample { pid, cpu: number(11) + number(12), paused: fields.first() == Some(&"T") });
    }
    out
}

/// Encerra todos os daemons do app, ocupados ou não.
pub fn stop_all(sdk: &Path) {
    for s in find(sdk) {
        thermal::terminate(s.pid);
    }
}

/// Última vez que cada daemon trabalhou: a CPU que tinha gasto e quando.
type Seen = HashMap<u32, (u64, Instant)>;

/// Os daemons parados há `limit` ou mais. `busy` (compilação em andamento) zera a contagem de todos.
fn due(seen: &mut Seen, samples: &[Sample], now: Instant, limit: Duration, busy: bool) -> Vec<u32> {
    seen.retain(|pid, _| samples.iter().any(|s| s.pid == *pid));
    let mut out = Vec::new();
    for s in samples {
        let (cpu, since) = seen.entry(s.pid).or_insert((s.cpu, now));
        if busy || s.paused || s.cpu.saturating_sub(*cpu) > IDLE_TICKS {
            *since = now;
        } else if now.duration_since(*since) >= limit {
            out.push(s.pid);
        }
        *cpu = s.cpu;
    }
    out
}

/// A thread que olha os daemons. Roda fora da janela, que não redesenha minimizada; para ao ser descartada.
pub struct Watcher {
    minutes: Arc<AtomicU32>,
    _alive: Sender<()>,
}

impl Watcher {
    /// `minutes` é o tempo parado até fechar; 0 deixa os daemons abertos.
    pub fn start(sdk: &Path, minutes: u32, busy: Arc<AtomicBool>) -> Self {
        let minutes = Arc::new(AtomicU32::new(minutes));
        let (alive, stop) = mpsc::channel::<()>();
        let (sdk, limit) = (sdk.to_owned(), minutes.clone());
        std::thread::spawn(move || {
            let mut seen = Seen::new();
            while matches!(stop.recv_timeout(EVERY), Err(RecvTimeoutError::Timeout)) {
                let minutes = limit.load(Ordering::Relaxed);
                if minutes == 0 {
                    seen.clear();
                    continue;
                }
                let limit = Duration::from_secs(u64::from(minutes) * 60);
                for pid in due(&mut seen, &find(&sdk), Instant::now(), limit, busy.load(Ordering::Relaxed)) {
                    thermal::terminate(pid);
                }
            }
        });
        Self { minutes, _alive: alive }
    }

    pub fn set_minutes(&self, minutes: u32) {
        self.minutes.store(minutes, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(pid: u32, cpu: u64, paused: bool) -> Sample {
        Sample { pid, cpu, paused }
    }

    #[test]
    fn only_a_daemon_idle_for_the_whole_limit_is_stopped() {
        let (mut seen, start, limit) = (Seen::new(), Instant::now(), Duration::from_secs(120));
        let at = |secs| start + Duration::from_secs(secs);
        assert!(due(&mut seen, &[s(1, 500, false), s(2, 500, false)], at(0), limit, false).is_empty());
        // O 2 trabalhou no meio do caminho; o 1 só gastou o de um daemon parado.
        assert!(due(&mut seen, &[s(1, 502, false), s(2, 900, false)], at(60), limit, false).is_empty());
        assert_eq!(due(&mut seen, &[s(1, 504, false), s(2, 902, false)], at(120), limit, false), [1]);
        assert_eq!(due(&mut seen, &[s(2, 904, false)], at(180), limit, false), [2]);
    }

    #[test]
    fn a_build_or_a_thermal_pause_restarts_the_count() {
        let (mut seen, start, limit) = (Seen::new(), Instant::now(), Duration::from_secs(120));
        let at = |secs| start + Duration::from_secs(secs);
        due(&mut seen, &[s(1, 0, false)], at(0), limit, false);
        assert!(due(&mut seen, &[s(1, 0, true)], at(200), limit, false).is_empty());
        assert!(due(&mut seen, &[s(1, 0, false)], at(300), limit, true).is_empty());
        assert!(due(&mut seen, &[s(1, 0, false)], at(419), limit, false).is_empty());
        assert_eq!(due(&mut seen, &[s(1, 0, false)], at(420), limit, false), [1]);
    }

    /// Com processos de verdade: só o daemon de dentro do SDK é achado e encerrado.
    #[cfg(target_os = "linux")]
    #[test]
    fn stops_the_apps_daemon_and_leaves_the_others_alone() {
        use std::process::Command;
        let tmp = std::env::temp_dir().join(format!("emptyide-daemons-{}", std::process::id()));
        let (sdk, other) = (tmp.join("sdk"), tmp.join("outro"));
        let fake = |dir: std::path::PathBuf| {
            fs::create_dir_all(&dir).unwrap();
            Command::new("sh").args(["-c", "sleep 30; :", "GradleDaemon"]).current_dir(dir).spawn().unwrap()
        };
        let mut mine = fake(sdk.join("gradle-home/daemon/9.6.0"));
        let mut theirs = fake(other.join("gradle-home/daemon/9.6.0"));
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(find(&sdk).iter().map(|s| s.pid).collect::<Vec<_>>(), [mine.id()]);
        stop_all(&sdk);
        assert!(!mine.wait().unwrap().success());
        assert!(theirs.try_wait().unwrap().is_none(), "o daemon de fora do SDK não é nosso");
        let _ = theirs.kill();
        let _ = theirs.wait();
        let _ = fs::remove_dir_all(tmp);
    }
}
