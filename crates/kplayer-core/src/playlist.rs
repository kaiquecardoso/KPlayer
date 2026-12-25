//! Fila de reprodução com repetição, ordem aleatória e reorganização.
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum Repeat { #[default] Off, One, All }

#[derive(Debug, Clone)]
pub struct Item { pub path: PathBuf, pub name: String, pub duration: Option<f64> }

#[derive(Default)]
pub struct Playlist {
    pub items: Vec<Item>,
    pub current: Option<usize>,
    pub repeat: Repeat,
    shuffle: bool,
    history: Vec<PathBuf>,
    pending: Vec<PathBuf>,
    seed: u64,
}
impl Playlist {
    pub fn set(&mut self, paths: Vec<PathBuf>, current: usize) {
        self.items.clear();
        self.current = None;
        self.add(paths);
        self.current = (!self.items.is_empty()).then(|| current.min(self.items.len() - 1));
        self.set_shuffle(self.shuffle);
    }
    pub fn add(&mut self, paths: Vec<PathBuf>) {
        if self.shuffle { self.pending.extend(paths.iter().cloned()); }
        self.items.extend(paths.into_iter().map(|path| Item { name: crate::files::name(&path), path, duration: None }));
    }
    pub fn shuffle(&self) -> bool { self.shuffle }
    pub fn set_shuffle(&mut self, on: bool) {
        self.shuffle = on;
        self.history.clear();
        self.pending = if on { self.others() } else { vec![] };
    }
    fn others(&self) -> Vec<PathBuf> {
        self.items.iter().enumerate().filter(|(i, _)| Some(*i) != self.current).map(|(_, x)| x.path.clone()).collect()
    }
    fn random(&mut self, n: usize) -> usize {
        if self.seed == 0 {
            self.seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64) | 1;
        }
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        (self.seed % n as u64) as usize
    }
    fn index_of(&self, p: &PathBuf) -> Option<usize> { self.items.iter().position(|i| i.path == *p) }
    /// `auto`: o arquivo terminou sozinho (considera repetir o vídeo).
    pub fn next(&mut self, auto: bool) -> Option<usize> {
        let cur = self.current?;
        if auto && self.repeat == Repeat::One { return Some(cur); }
        if self.shuffle {
            if self.pending.is_empty() && self.repeat == Repeat::All { self.pending = self.others(); }
            while !self.pending.is_empty() {
                let n = self.random(self.pending.len());
                let p = self.pending.swap_remove(n);
                if let Some(i) = self.index_of(&p) {
                    self.history.push(self.items[cur].path.clone());
                    self.current = Some(i);
                    return self.current;
                }
            }
            return (self.repeat == Repeat::All).then_some(cur);
        }
        let n = if cur + 1 < self.items.len() { cur + 1 } else if self.repeat == Repeat::All { 0 } else { return None };
        self.current = Some(n);
        self.current
    }
    pub fn previous(&mut self) -> Option<usize> {
        let cur = self.current?;
        if self.shuffle {
            let p = self.history.pop()?;
            self.pending.push(self.items[cur].path.clone());
            self.current = self.index_of(&p);
        } else {
            self.current = Some(if cur > 0 { cur - 1 } else if self.repeat == Repeat::All { self.items.len() - 1 } else { return None });
        }
        self.current
    }
    /// Devolve verdadeiro se o item removido era o atual.
    pub fn remove(&mut self, i: usize) -> bool {
        if i >= self.items.len() { return false; }
        self.items.remove(i);
        let was = self.current == Some(i);
        self.current = match self.current {
            _ if self.items.is_empty() => None,
            Some(c) if c > i => Some(c - 1),
            Some(c) => Some(c.min(self.items.len() - 1)),
            None => None,
        };
        was
    }
    /// Move `from` para que ocupe a posição `to` na lista resultante.
    pub fn move_item(&mut self, from: usize, to: usize) {
        if from >= self.items.len() || from == to { return; }
        let to = to.min(self.items.len() - 1);
        let item = self.items.remove(from);
        self.items.insert(to, item);
        self.current = self.current.map(|c| {
            if c == from { to } else if from < c && c <= to { c - 1 } else if to <= c && c < from { c + 1 } else { c }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn list(n: usize) -> Playlist {
        let mut p = Playlist::default();
        p.set((0..n).map(|i| PathBuf::from(format!("{i}"))).collect(), 0);
        p
    }
    #[test]
    fn repeat_modes() {
        let mut p = list(2);
        assert_eq!((p.next(true), p.next(true)), (Some(1), None));
        p.repeat = Repeat::One;
        assert_eq!(p.next(true), Some(1));
        p.repeat = Repeat::All;
        assert_eq!((p.next(true), p.previous()), (Some(0), Some(1)));
    }
    #[test]
    fn shuffle_visits_each_once() {
        let mut p = list(20);
        p.set_shuffle(true);
        let mut seen = vec![0];
        while let Some(i) = p.next(true) { seen.push(i); }
        let last = *seen.last().unwrap();
        assert_eq!(p.previous(), Some(seen[18]));
        assert_ne!(last, seen[18]);
        seen.sort();
        assert_eq!(seen, (0..20).collect::<Vec<_>>());
    }
    #[test]
    fn move_and_remove_track_current() {
        let mut p = list(4);
        p.current = Some(2);
        p.move_item(0, 3);
        assert_eq!((p.items[p.current.unwrap()].name.as_str(), p.items[3].name.as_str()), ("2", "0"));
        p.move_item(3, 0);
        assert_eq!(p.items[p.current.unwrap()].name, "2");
        assert!(!p.remove(0));
        assert_eq!(p.items[p.current.unwrap()].name, "2");
        assert!(p.remove(1));
    }
}
