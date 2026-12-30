//! Os projetos abertos por último, para a tela inicial. Uma linha por projeto: `segundos<TAB>pasta`,
//! o mais recente primeiro.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX: usize = 8;

#[derive(Clone, Debug, PartialEq)]
pub struct Recent {
    pub path: PathBuf,
    /// Quando foi aberto, em segundos desde 1970.
    pub opened: u64,
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// A lista gravada, sem as pastas que não existem mais.
pub fn load(file: &Path) -> Vec<Recent> {
    fs::read_to_string(file)
        .unwrap_or_default()
        .lines()
        .filter_map(|line| {
            let (opened, path) = line.split_once('\t')?;
            Some(Recent { path: PathBuf::from(path), opened: opened.parse().ok()? })
        })
        .filter(|r| r.path.is_dir())
        .take(MAX)
        .collect()
}

pub fn save(file: &Path, list: &[Recent]) -> std::io::Result<()> {
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?;
    }
    let text: String = list.iter().map(|r| format!("{}\t{}\n", r.opened, r.path.display())).collect();
    fs::write(file, text)
}

/// Põe `path` no começo da lista.
pub fn touch(list: &mut Vec<Recent>, path: &Path, opened: u64) {
    list.retain(|r| r.path != path);
    list.insert(0, Recent { path: path.to_owned(), opened });
    list.truncate(MAX);
}

/// Há quanto tempo foi, sem depender de fuso horário.
pub fn ago(opened: u64, now: u64) -> String {
    let secs = now.saturating_sub(opened);
    match (secs / 60, secs / 3600, secs / 86400) {
        (0, _, _) => "agora".into(),
        (m, 0, _) => format!("há {m} min"),
        (_, h, 0) => format!("há {h} h"),
        (_, _, 1) => "ontem".into(),
        (_, _, d) => format!("há {d} dias"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_opened_project_comes_first_and_missing_folders_are_dropped() {
        let dir = std::env::temp_dir().join(format!("emptyide-recent-{}", std::process::id()));
        let (a, b) = (dir.join("a"), dir.join("b"));
        fs::create_dir_all(&a).unwrap();
        fs::create_dir_all(&b).unwrap();
        let file = dir.join("recent.txt");
        let mut list = load(&file);
        assert!(list.is_empty());
        touch(&mut list, &a, 10);
        touch(&mut list, &b, 20);
        touch(&mut list, &a, 30);
        save(&file, &list).unwrap();
        assert_eq!(load(&file), [Recent { path: a.clone(), opened: 30 }, Recent { path: b.clone(), opened: 20 }]);
        fs::remove_dir_all(&b).unwrap();
        assert_eq!(load(&file), [Recent { path: a, opened: 30 }]);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn says_how_long_ago() {
        let day = 86400;
        for (secs, text) in [(5, "agora"), (90, "há 1 min"), (7200, "há 2 h"), (day + 5, "ontem"), (3 * day, "há 3 dias")] {
            assert_eq!(ago(1000, 1000 + secs), text);
        }
    }
}
