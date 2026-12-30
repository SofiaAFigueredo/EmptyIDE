//! Vigia de temperatura: pausa o que o app iniciou (compilação, emulador, autocomplete, terminal) quando
//! a CPU chega perto do limite que a pessoa escolheu, e continua quando esfria. Só no Linux: é onde o app
//! consegue ler o sensor e pausar processos sem bibliotecas extras.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

pub const MIN_LIMIT: u32 = 65;
pub const MAX_LIMIT: u32 = 95;
pub const DEFAULT_LIMIT: u32 = 75;

/// Pausa esta margem antes do limite, porque a temperatura ainda sobe um pouco depois da pausa.
const MARGIN: u32 = 5;
/// Continua quando esfria mais este tanto abaixo do ponto de pausa.
const HYSTERESIS: u32 = 4;
/// Abaixo do ponto de pausa há este tempo, continua mesmo sem esfriar tudo: num computador que já é
/// quente em repouso, a compilação nunca andaria.
const PATIENCE: Duration = Duration::from_secs(20);
const EVERY: Duration = Duration::from_millis(500);

/// Vale para o trabalho que roda dentro do próprio app (extração de pacotes), que não dá para pausar
/// por sinal sem congelar a janela.
static HOT: AtomicBool = AtomicBool::new(false);

/// Espera enquanto o vigia estiver segurando o trabalho. Chame em laços pesados, fora da thread da janela.
pub fn wait_while_hot() {
    while HOT.load(Relaxed) {
        std::thread::sleep(Duration::from_millis(200));
    }
}

pub fn pause_at(limit: u32) -> u32 {
    limit - MARGIN
}

/// Deve estar pausado? `below_for` é há quanto tempo a temperatura está abaixo do ponto de pausa.
pub fn should_pause(paused: bool, temp: u32, limit: u32, below_for: Duration) -> bool {
    if temp >= pause_at(limit) {
        true
    } else {
        paused && temp > pause_at(limit) - HYSTERESIS && below_for < PATIENCE
    }
}

pub const HWMON: &str = "/sys/class/hwmon";

/// A temperatura do núcleo mais quente da CPU, em °C; `None` se não há sensor de CPU.
///
/// Os sensores da placa (Dell, ThinkPad…) e o do "pacote" podem ficar parados bem acima dos núcleos,
/// mesmo com o computador ocioso, e aí o vigia pausava sem motivo. Eles só valem quando não há coisa
/// melhor: primeiro os núcleos, depois o sensor do próprio processador e por último o da placa.
pub fn read_temperature(hwmon: &Path) -> Option<u32> {
    let text = |p: PathBuf| fs::read_to_string(p).unwrap_or_default().trim().to_owned();
    let (mut core, mut chip, mut board) = (None, None, None);
    for dir in fs::read_dir(hwmon).ok()?.flatten().map(|e| e.path()) {
        let driver = text(dir.join("name"));
        let cpu_driver = matches!(driver.as_str(), "coretemp" | "k10temp" | "zenpower" | "cpu_thermal");
        for file in fs::read_dir(&dir).into_iter().flatten().flatten() {
            let name = file.file_name().to_string_lossy().into_owned();
            let Some(sensor) = name.strip_suffix("_input").filter(|s| s.starts_with("temp")) else { continue };
            let label = text(dir.join(format!("{sensor}_label")));
            let slot = if cpu_driver && label.starts_with("Core ") {
                &mut core
            } else if cpu_driver {
                &mut chip
            } else if label.starts_with("CPU") || label == "Tctl" || label == "Tdie" {
                &mut board
            } else {
                continue;
            };
            if let Ok(milli) = text(file.path()).parse::<u32>()
                && (1..150_000).contains(&milli)
            {
                *slot = (*slot).max(Some(milli / 1000));
            }
        }
    }
    core.or(chip).or(board)
}

/// Os processos que o vigia pode pausar: os que descendem do app (`me`) e os que rodam de dentro do SDK
/// dele, porque o daemon do Gradle se solta do pai. O adb e o `kill` ficam de fora: a janela espera por eles.
pub fn targets(me: u32, sdk: &Path) -> Vec<u32> {
    let sdk = fs::canonicalize(sdk).unwrap_or_else(|_| sdk.to_owned());
    let mut parents = HashMap::new();
    for e in fs::read_dir("/proc").into_iter().flatten().flatten() {
        let Some(pid) = e.file_name().to_str().and_then(|n| n.parse::<u32>().ok()) else { continue };
        let Ok(stat) = fs::read_to_string(e.path().join("stat")) else { continue };
        // `pid (nome) estado ppid …`: o nome pode ter espaços e parênteses, então conta do último `)`.
        let ppid = stat.rsplit_once(')').and_then(|(_, rest)| rest.split_whitespace().nth(1)?.parse::<u32>().ok());
        if let Some(ppid) = ppid {
            parents.insert(pid, ppid);
        }
    }
    let descends = |mut pid: u32| {
        for _ in 0..64 {
            match parents.get(&pid) {
                Some(&p) if p == me => return true,
                Some(&p) if p > 1 => pid = p,
                _ => return false,
            }
        }
        false
    };
    parents
        .keys()
        .copied()
        .filter(|&pid| pid != me)
        .filter(|&pid| {
            let exe = fs::read_link(format!("/proc/{pid}/exe")).unwrap_or_default();
            exe.file_name().is_none_or(|n| n != "adb" && n != "kill") && (exe.starts_with(&sdk) || descends(pid))
        })
        .collect()
}

/// Pede que o processo termine (SIGTERM). Fora do Linux não faz nada.
pub fn terminate(pid: u32) {
    #[cfg(target_os = "linux")]
    {
        unsafe extern "C" {
            fn kill(pid: i32, signal: i32) -> i32;
        }
        if let Ok(pid @ 2..) = i32::try_from(pid) {
            // SAFETY: `kill` só recebe dois inteiros; um pid que já morreu devolve erro, ignorado.
            unsafe { kill(pid, 15) };
        }
    }
    #[cfg(not(target_os = "linux"))]
    let _ = pid;
}

#[cfg(target_os = "linux")]
fn signal(pid: u32, stop: bool) {
    unsafe extern "C" {
        fn kill(pid: i32, signal: i32) -> i32;
    }
    const SIGCONT: i32 = 18;
    const SIGSTOP: i32 = 19;
    // 0 e negativos atingiriam grupos inteiros.
    if let Ok(pid @ 2..) = i32::try_from(pid) {
        unsafe {
            kill(pid, if stop { SIGSTOP } else { SIGCONT });
        }
    }
}

#[cfg(not(target_os = "linux"))]
fn signal(_: u32, _: bool) {}

struct Shared {
    /// 0 = desligado.
    limit: AtomicU32,
    /// 0 = sem leitura.
    temp: AtomicU32,
    paused: AtomicBool,
    quit: AtomicBool,
    /// Até quando não pausar (o app precisa que os processos respondam, por exemplo para encerrá-los).
    released_until: Mutex<Option<Instant>>,
    /// Os processos que o vigia parou e ainda não continuou.
    stopped: Mutex<Vec<u32>>,
}

impl Shared {
    fn resume(&self) {
        HOT.store(false, Relaxed);
        self.paused.store(false, Relaxed);
        if let Ok(mut stopped) = self.stopped.lock() {
            stopped.drain(..).for_each(|pid| signal(pid, false));
        }
    }
}

/// O vigia em execução. Ao ser descartado, continua tudo o que tiver pausado.
pub struct Guard {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl Guard {
    /// `find` devolve os processos a pausar; `wake` é chamado quando a leitura ou o estado mudam.
    pub fn start(
        hwmon: PathBuf,
        limit: Option<u32>,
        find: impl Fn() -> Vec<u32> + Send + 'static,
        wake: impl Fn() + Send + 'static,
    ) -> Guard {
        let shared = Arc::new(Shared {
            limit: AtomicU32::new(0),
            temp: AtomicU32::new(read_temperature(&hwmon).unwrap_or(0)),
            paused: AtomicBool::new(false),
            quit: AtomicBool::new(false),
            released_until: Mutex::new(None),
            stopped: Mutex::new(Vec::new()),
        });
        let guard_shared = Arc::clone(&shared);
        let thread = std::thread::spawn(move || {
            let s = guard_shared;
            // Se o app morreu com processos pausados, eles continuam agora.
            find().into_iter().for_each(|pid| signal(pid, false));
            let mut below_since = Instant::now();
            while !s.quit.load(Relaxed) {
                let temp = read_temperature(&hwmon).unwrap_or(0);
                let changed = s.temp.swap(temp, Relaxed) != temp;
                let limit = s.limit.load(Relaxed);
                let released = s.released_until.lock().ok().and_then(|r| *r).is_some_and(|t| Instant::now() < t);
                let was = s.paused.load(Relaxed);
                if limit == 0 || temp >= pause_at(limit.max(MIN_LIMIT)) {
                    below_since = Instant::now();
                }
                let pause = limit != 0 && temp != 0 && !released && should_pause(was, temp, limit, below_since.elapsed());
                if pause {
                    HOT.store(true, Relaxed);
                    s.paused.store(true, Relaxed);
                    // Varre de novo a cada volta: um processo novo pode ter nascido.
                    let found = find();
                    if let Ok(mut stopped) = s.stopped.lock()
                        // Quem pediu para soltar enquanto a varredura corria tem a preferência.
                        && !s.released_until.lock().ok().and_then(|r| *r).is_some_and(|t| Instant::now() < t)
                    {
                        for pid in found {
                            signal(pid, true);
                            if !stopped.contains(&pid) {
                                stopped.push(pid);
                            }
                        }
                    }
                } else if was {
                    s.resume();
                }
                if changed || pause != was {
                    wake();
                }
                std::thread::park_timeout(EVERY);
            }
            s.resume();
        });
        let guard = Guard { shared, thread: Some(thread) };
        guard.set_limit(limit);
        guard
    }

    /// `None` desliga o vigia.
    pub fn set_limit(&self, limit: Option<u32>) {
        self.shared.limit.store(limit.map_or(0, |l| l.clamp(MIN_LIMIT, MAX_LIMIT)), Relaxed);
        self.poke();
    }

    pub fn temperature(&self) -> Option<u32> {
        Some(self.shared.temp.load(Relaxed)).filter(|t| *t > 0)
    }

    pub fn paused(&self) -> bool {
        self.shared.paused.load(Relaxed)
    }

    /// Continua tudo já e não volta a pausar durante `time`: para encerrar processos sem travar a janela.
    pub fn release(&self, time: Duration) {
        if let Ok(mut until) = self.shared.released_until.lock() {
            *until = Some(Instant::now() + time);
        }
        self.shared.resume();
    }

    fn poke(&self) {
        if let Some(t) = &self.thread {
            t.thread().unpark();
        }
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        self.shared.quit.store(true, Relaxed);
        self.poke();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sensor(dir: &Path, hwmon: &str, driver: &str, file: &str, label: Option<&str>, celsius: u32) {
        let d = dir.join(hwmon);
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join("name"), format!("{driver}\n")).unwrap();
        fs::write(d.join(format!("{file}_input")), format!("{}\n", celsius * 1000)).unwrap();
        if let Some(label) = label {
            fs::write(d.join(format!("{file}_label")), format!("{label}\n")).unwrap();
        }
    }

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("emptyide-thermal-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn reads_the_hottest_core_before_the_package_and_the_board() {
        let d = tmp("read");
        sensor(&d, "hwmon2", "nvme", "temp1", Some("Composite"), 90);
        sensor(&d, "hwmon3", "dell_ddv", "temp1", Some("Video"), 91);
        assert_eq!(read_temperature(&d), None, "disco e vídeo não são a CPU");
        sensor(&d, "hwmon1", "dell_ddv", "temp2", Some("CPU"), 75);
        assert_eq!(read_temperature(&d), Some(75), "sem o sensor do processador, vale o da placa");
        sensor(&d, "hwmon0", "coretemp", "temp1", Some("Package id 0"), 66);
        assert_eq!(read_temperature(&d), Some(66));
        sensor(&d, "hwmon0", "coretemp", "temp2", Some("Core 0"), 54);
        sensor(&d, "hwmon0", "coretemp", "temp3", Some("Core 4"), 57);
        assert_eq!(read_temperature(&d), Some(57));
        assert_eq!(read_temperature(&d.join("nao-existe")), None);
        let _ = fs::remove_dir_all(d);
    }

    #[test]
    fn pauses_before_the_limit_and_resumes_after_cooling() {
        let now = Duration::ZERO;
        assert!(!should_pause(false, 69, 75, now));
        assert!(should_pause(false, 70, 75, now));
        assert!(should_pause(true, 68, 75, now), "ainda não esfriou o bastante");
        assert!(!should_pause(true, 66, 75, now));
        assert!(!should_pause(true, 68, 75, PATIENCE), "não pode ficar parado para sempre");
        assert!(should_pause(true, 70, 75, PATIENCE), "perto do limite continua parado");
        assert!(!should_pause(false, 80, 90, now), "o limite é o que a pessoa escolheu");
    }

    /// Lê o sensor de verdade deste computador. `cargo test reads_this_computer -- --ignored --nocapture`
    #[test]
    #[ignore = "depende do hardware"]
    fn reads_this_computer() {
        let t = read_temperature(Path::new(HWMON)).expect("sem sensor de CPU");
        println!("CPU: {t} °C");
        assert!((10..120).contains(&t));
    }

    #[cfg(target_os = "linux")]
    fn state(pid: u32) -> char {
        let stat = fs::read_to_string(format!("/proc/{pid}/stat")).unwrap();
        stat.rsplit_once(')').unwrap().1.trim_start().chars().next().unwrap()
    }

    #[cfg(target_os = "linux")]
    fn wait_until(what: &str, mut ok: impl FnMut() -> bool) {
        let start = Instant::now();
        while !ok() {
            assert!(start.elapsed() < Duration::from_secs(10), "tempo esgotado: {what}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Com um sensor de mentira: o processo vigiado para quando "esquenta", continua quando "esfria",
    /// quando o app pede e quando o vigia é descartado.
    #[cfg(target_os = "linux")]
    #[test]
    fn stops_and_continues_the_watched_process() {
        let d = tmp("guard");
        let set = |c| sensor(&d, "hwmon0", "coretemp", "temp1", None, c);
        set(50);
        let mut child = std::process::Command::new("sleep").arg("60").spawn().unwrap();
        let pid = child.id();
        assert!(targets(std::process::id(), Path::new("/nao-existe")).contains(&pid), "o filho do app entra na varredura");
        let guard = Guard::start(d.clone(), Some(75), move || vec![pid], || {});
        set(80);
        wait_until("pausar", || state(pid) == 'T' && guard.paused());
        set(50);
        wait_until("continuar ao esfriar", || state(pid) != 'T' && !guard.paused());
        set(80);
        wait_until("pausar de novo", || state(pid) == 'T');
        guard.release(Duration::from_secs(30));
        wait_until("soltar quando o app pede", || state(pid) != 'T');
        guard.release(Duration::ZERO);
        wait_until("voltar a pausar", || state(pid) == 'T');
        drop(guard);
        wait_until("continuar ao descartar o vigia", || state(pid) != 'T');
        let _ = child.kill();
        let _ = child.wait();
        let _ = fs::remove_dir_all(d);
    }
}
