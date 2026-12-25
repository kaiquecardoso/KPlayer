//! Associação de legendas externas ao vídeo e escolha da faixa inicial.
use crate::files::{is_subtitle, name};
use std::path::{Path, PathBuf};

const LANGS: &[(&str, &[&str], &str)] = &[
    ("pt-br", &["pt-br", "ptbr", "pt_br", "pob", "pb", "brazilian"], "Português (Brasil)"),
    ("pt", &["pt", "por", "pt-pt", "portuguese"], "Português"),
    ("en", &["en", "eng", "en-us", "en-gb", "english"], "English"),
    ("es", &["es", "spa", "es-419", "es-es", "spanish"], "Español"),
    ("fr", &["fr", "fra", "fre", "french"], "Français"),
    ("de", &["de", "deu", "ger", "german"], "Deutsch"),
    ("it", &["it", "ita", "italian"], "Italiano"),
    ("ja", &["ja", "jpn", "jp", "japanese"], "日本語"),
    ("ko", &["ko", "kor", "korean"], "한국어"),
    ("zh", &["zh", "zho", "chi", "chs", "cht", "zh-cn", "zh-tw", "chinese"], "中文"),
    ("ru", &["ru", "rus", "russian"], "Русский"),
    ("ar", &["ar", "ara", "arabic"], "العربية"),
    ("nl", &["nl", "nld", "dut"], "Nederlands"),
    ("pl", &["pl", "pol"], "Polski"),
    ("tr", &["tr", "tur"], "Türkçe"),
    ("sv", &["sv", "swe"], "Svenska"),
];
const FLAGS: &[&str] = &["forced", "sdh", "cc", "hi", "default", "full"];

/// Código canônico (`pob` → `pt-br`).
pub fn canonical(tag: &str) -> Option<&'static str> {
    let t = tag.to_lowercase();
    LANGS.iter().find(|l| l.1.contains(&t.as_str())).map(|l| l.0)
}
pub fn language_name(tag: &str) -> String {
    canonical(tag).and_then(|c| LANGS.iter().find(|l| l.0 == c)).map_or_else(|| tag.to_uppercase(), |l| l.2.to_string())
}

#[derive(Debug, Clone, PartialEq)]
pub struct External { pub path: PathBuf, pub lang: Option<&'static str>, pub forced: bool }

/// Aceita somente `<vídeo>.ext` ou `<vídeo>.<idioma/marcador>….ext`. Qualquer outro sufixo é
/// outro filme ou episódio, portanto é recusado.
pub fn match_external(video: &Path, sub: &Path) -> Option<External> {
    if !is_subtitle(sub) { return None; }
    let stem = video.file_stem()?.to_string_lossy().to_lowercase();
    let sub_stem = sub.file_stem()?.to_string_lossy().to_lowercase();
    let rest = sub_stem.strip_prefix(&stem)?;
    let mut out = External { path: sub.into(), lang: None, forced: false };
    if rest.is_empty() { return Some(out); }
    for token in rest.strip_prefix(['.', '_', ' '])?.split('.') {
        if FLAGS.contains(&token) { out.forced |= token == "forced" } else { out.lang = Some(canonical(token)?) }
    }
    Some(out)
}
pub fn find_external(video: &Path) -> Vec<External> {
    let Some(dir) = video.parent() else { return vec![] };
    let mut v: Vec<External> = std::fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|e| match_external(video, &e.path())).collect();
    // Em pares VobSub o .idx já carrega o .sub.
    let idx: Vec<PathBuf> = v.iter().filter(|e| e.path.extension().is_some_and(|x| x.eq_ignore_ascii_case("idx"))).map(|e| e.path.with_extension("")).collect();
    v.retain(|e| !(e.path.extension().is_some_and(|x| x.eq_ignore_ascii_case("sub")) && idx.contains(&e.path.with_extension(""))));
    v.sort_by(|a, b| crate::files::natural_cmp(&name(&a.path), &name(&b.path)));
    v
}

#[derive(Debug, Clone, Default)]
pub struct Candidate { pub id: i64, pub lang: Option<String>, pub forced: bool, pub external: bool, pub default: bool }

/// Escolhe a faixa inicial. `prefs` está em ordem de preferência (códigos canônicos).
/// Um arquivo externo sem idioma foi posto ali pelo usuário: vence quando nenhuma faixa
/// está no idioma mais desejado.
pub fn pick(tracks: &[Candidate], prefs: &[String]) -> Option<i64> {
    let score = |t: &Candidate| {
        let lang = t.lang.as_deref().map(|l| canonical(l).map_or_else(|| l.to_lowercase(), str::to_string));
        let rank = match lang {
            Some(l) => 10 * prefs.iter().position(|p| *p == l)?,
            None if t.external => 5,
            None => return None,
        };
        Some((t.forced, rank, !t.external, !t.default, t.id))
    };
    tracks.iter().filter_map(score).min().map(|s| s.4)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn m(sub: &str) -> Option<(Option<&'static str>, bool)> {
        match_external(Path::new("d/Filme.mkv"), Path::new(&format!("d/{sub}"))).map(|e| (e.lang, e.forced))
    }
    #[test]
    fn matches_spec_examples() {
        assert_eq!(m("Filme.srt"), Some((None, false)));
        assert_eq!(m("Filme.pt-BR.srt"), Some((Some("pt-br"), false)));
        assert_eq!(m("Filme.pt.srt"), Some((Some("pt"), false)));
        assert_eq!(m("filme.EN.srt"), Some((Some("en"), false)));
        assert_eq!(m("Filme.forced.srt"), Some((None, true)));
        assert_eq!(m("Filme.en.forced.ass"), Some((Some("en"), true)));
    }
    #[test]
    fn rejects_other_titles() {
        for s in ["Filme 2.srt", "Filme2.srt", "Filme.Parte 2.srt", "Outro.srt", "Filme.pt.mkv"] { assert_eq!(m(s), None, "{s}"); }
        assert!(match_external(Path::new("Serie S01E01.mkv"), Path::new("Serie S01E010.srt")).is_none());
    }
    #[test]
    fn picks_brazilian_portuguese_first() {
        let t = |id, lang: Option<&str>, external, forced| Candidate { id, lang: lang.map(Into::into), forced, external, default: false };
        let p: Vec<String> = ["pt-br", "pt", "en"].map(String::from).into();
        assert_eq!(pick(&[t(1, Some("eng"), false, false), t(2, Some("por"), false, false), t(3, Some("pob"), false, false)], &p), Some(3));
        assert_eq!(pick(&[t(1, Some("eng"), false, false), t(2, None, true, false)], &p), Some(2));
        assert_eq!(pick(&[t(1, Some("pt-br"), true, true), t(2, Some("en"), true, false)], &p), Some(2));
        assert_eq!(pick(&[t(1, Some("jpn"), false, false)], &p), None);
    }
}
