//! Extensões conhecidas e ordenação natural.
use std::cmp::Ordering;
use std::path::{Path, PathBuf};

pub const VIDEO: &[&str] = &["mp4", "mkv", "avi", "mov", "webm", "flv", "wmv", "m4v", "mpeg", "mpg", "ts", "m2ts", "mts", "3gp", "ogv", "vob", "mxf", "asf"];
pub const AUDIO: &[&str] = &["mp3", "flac", "opus", "ogg", "wav", "m4a", "aac", "ac3", "eac3", "dts", "wma", "mka"];
pub const SUBTITLE: &[&str] = &["srt", "ass", "ssa", "vtt", "sub", "idx", "sup", "smi"];
pub const PLAYLIST: &[&str] = &["m3u", "m3u8"];

pub fn has_ext(p: &Path, list: &[&str]) -> bool {
    p.extension().and_then(|e| e.to_str()).is_some_and(|e| list.iter().any(|x| x.eq_ignore_ascii_case(e)))
}
pub fn is_media(p: &Path) -> bool { has_ext(p, VIDEO) || has_ext(p, AUDIO) }
pub fn is_subtitle(p: &Path) -> bool { has_ext(p, SUBTITLE) }
pub fn is_playlist(p: &Path) -> bool { has_ext(p, PLAYLIST) }

/// Compara sequências de dígitos pelo valor: `Episódio 2` vem antes de `Episódio 10`.
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let (la, lb) = (a.to_lowercase(), b.to_lowercase());
    let (mut x, mut y) = (la.as_str(), lb.as_str());
    let digits = |s: &str| s.bytes().take_while(u8::is_ascii_digit).count();
    loop {
        let (dx, dy) = (digits(x), digits(y));
        if dx > 0 && dy > 0 {
            let (nx, ny) = (x[..dx].trim_start_matches('0'), y[..dy].trim_start_matches('0'));
            let o = nx.len().cmp(&ny.len()).then_with(|| nx.cmp(ny));
            if o != Ordering::Equal { return o; }
            (x, y) = (&x[dx..], &y[dy..]);
            continue;
        }
        match (x.chars().next(), y.chars().next()) {
            (None, None) => return a.cmp(b),
            (None, _) => return Ordering::Less,
            (_, None) => return Ordering::Greater,
            (Some(cx), Some(cy)) if cx == cy => (x, y) = (&x[cx.len_utf8()..], &y[cy.len_utf8()..]),
            (Some(cx), Some(cy)) => return cx.cmp(&cy),
        }
    }
}
pub fn name(p: &Path) -> String { p.file_name().unwrap_or(p.as_os_str()).to_string_lossy().into_owned() }

pub fn media_in(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| is_media(p) && p.is_file()).collect();
    v.sort_by_cached_key(|p| NaturalKey(name(p)));
    v
}
#[derive(PartialEq, Eq)]
struct NaturalKey(String);
impl PartialOrd for NaturalKey { fn partial_cmp(&self, o: &Self) -> Option<Ordering> { Some(self.cmp(o)) } }
impl Ord for NaturalKey { fn cmp(&self, o: &Self) -> Ordering { natural_cmp(&self.0, &o.0) } }

/// Lê entradas locais de uma playlist M3U/M3U8. URLs são ignoradas: o KPlayer é offline.
pub fn read_m3u(path: &Path) -> Vec<PathBuf> {
    let Ok(bytes) = std::fs::read(path) else { return vec![] };
    let text = String::from_utf8(bytes).unwrap_or_else(|e| e.into_bytes().iter().map(|&b| b as char).collect());
    let base = path.parent().unwrap_or(Path::new(""));
    text.trim_start_matches('\u{feff}').lines().map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#') && !l.contains("://"))
        .map(|l| base.join(l)).collect()
}

/// Expande arquivos, pastas e playlists em uma lista de mídias.
pub fn expand(paths: &[PathBuf]) -> Vec<PathBuf> {
    paths.iter().flat_map(|p| {
        if p.is_dir() { media_in(p) } else if is_playlist(p) { read_m3u(p) } else if is_subtitle(p) { vec![] } else { vec![p.clone()] }
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn natural_order() {
        let mut v = vec!["Episódio 10", "episódio 2", "Episódio 1", "Episódio 02b", "Abertura"];
        v.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(v, ["Abertura", "Episódio 1", "episódio 2", "Episódio 02b", "Episódio 10"]);
    }
    #[test]
    fn huge_numbers_do_not_overflow() {
        assert_eq!(natural_cmp("a99999999999999999999999", "a100000000000000000000000"), Ordering::Less);
    }
    #[test]
    fn m3u_keeps_local_entries_only() {
        let f = std::env::temp_dir().join(format!("kplayer-{}.m3u8", std::process::id()));
        std::fs::write(&f, "\u{feff}#EXTM3U\n#EXTINF:1,x\nvideo a.mkv\nhttp://x/y.mp4\n").unwrap();
        assert_eq!(read_m3u(&f), [std::env::temp_dir().join("video a.mkv")]);
        std::fs::remove_file(f).unwrap();
    }
}
