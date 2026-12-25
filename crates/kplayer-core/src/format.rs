//! Textos de tempo, atrasos e entrada manual.

/// `1:02:03` ou `2:03`.
pub fn time(seconds: f64) -> String {
    let s = if seconds.is_finite() { seconds.max(0.0) as u64 } else { 0 };
    let (h, m, s) = (s / 3600, s / 60 % 60, s % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}
/// Tempo com décimos: `0:12,4`.
pub fn precise(seconds: f64) -> String {
    let d = if seconds.is_finite() { (seconds.max(0.0) * 10.0).round() as u64 } else { 0 };
    format!("{},{}", time((d / 10) as f64), d % 10)
}
/// Segundos com sinal e vírgula decimal: `+0,300 s`.
pub fn delay(seconds: f64) -> String {
    let ms = (seconds * 1000.0).round() as i64;
    format!("{}{},{:03} s", if ms < 0 { "-" } else { "+" }, ms.abs() / 1000, ms.abs() % 1000)
}
fn delay_feedback(noun: &str, gender: char, seconds: f64) -> String {
    let ms = (seconds * 1000.0).round() as i64;
    match ms {
        0 => "Sincronização restaurada".into(),
        _ => format!("{noun} {}{gender} em {},{:03} s", if ms < 0 { "adiantad" } else { "atrasad" }, ms.abs() / 1000, ms.abs() % 1000),
    }
}
pub fn subtitle_feedback(seconds: f64) -> String { delay_feedback("Legenda", 'a', seconds) }
pub fn audio_feedback(seconds: f64) -> String { delay_feedback("Áudio", 'o', seconds) }

/// Aceita `1,2`, `-0.35`, `1.2 s` e `300ms`. Limite de ±600 s.
pub fn parse_delay(input: &str) -> Option<f64> {
    let t = input.trim().to_lowercase().replace(',', ".");
    let (num, scale) = if let Some(n) = t.strip_suffix("ms") { (n, 0.001) } else { (t.strip_suffix('s').unwrap_or(&t), 1.0) };
    let v = num.trim().parse::<f64>().ok()? * scale;
    (v.is_finite() && v.abs() <= 600.0).then_some(v)
}
pub fn speed(v: f64) -> String {
    let s = format!("{v:.2}");
    format!("{}x", s.replace('.', ","))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tenths() {
        assert_eq!(precise(12.44), "0:12,4");
        assert_eq!(precise(59.96), "1:00,0");
        assert_eq!(precise(3723.5), "1:02:03,5");
    }
    #[test]
    fn times() {
        assert_eq!(time(63.9), "1:03");
        assert_eq!(time(3723.0), "1:02:03");
        assert_eq!(time(f64::NAN), "0:00");
    }
    #[test]
    fn feedback_follows_sign_convention() {
        assert_eq!(subtitle_feedback(-0.3), "Legenda adiantada em 0,300 s");
        assert_eq!(subtitle_feedback(1.2), "Legenda atrasada em 1,200 s");
        assert_eq!(subtitle_feedback(0.0), "Sincronização restaurada");
        assert_eq!(audio_feedback(0.05), "Áudio atrasado em 0,050 s");
        assert_eq!(delay(-0.1), "-0,100 s");
    }
    #[test]
    fn manual_delay() {
        assert_eq!(parse_delay("1,2"), Some(1.2));
        assert_eq!(parse_delay("-300ms"), Some(-0.3));
        assert_eq!(parse_delay("+2 s"), Some(2.0));
        assert_eq!(parse_delay("abc"), None);
        assert_eq!(parse_delay("1e9"), None);
    }
}
