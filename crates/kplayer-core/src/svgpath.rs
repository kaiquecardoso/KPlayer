//! Leitor mínimo do atributo `d` de SVG (M L H V A C Z), usado pelos ícones.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Seg {
    Move(f32, f32),
    Line(f32, f32),
    Cubic([f32; 6]),
    Arc { r: f32, large: bool, sweep: bool, x: f32, y: f32 },
    Close,
}

struct Lex<'a> { s: &'a [u8], i: usize }
impl Lex<'_> {
    fn skip(&mut self) { while self.i < self.s.len() && matches!(self.s[self.i], b' ' | b',') { self.i += 1; } }
    fn command(&mut self) -> Option<u8> {
        self.skip();
        let c = *self.s.get(self.i)?;
        c.is_ascii_alphabetic().then(|| { self.i += 1; c })
    }
    fn more(&mut self) -> bool { self.skip(); self.i < self.s.len() && !self.s[self.i].is_ascii_alphabetic() }
    fn num(&mut self) -> f32 {
        self.skip();
        let start = self.i;
        let mut dot = false;
        while let Some(&c) = self.s.get(self.i) {
            match c {
                b'-' | b'+' if self.i == start => {}
                b'.' if !dot => dot = true,
                b'0'..=b'9' => {}
                _ => break,
            }
            self.i += 1;
        }
        std::str::from_utf8(&self.s[start..self.i]).unwrap().parse().unwrap_or(0.0)
    }
    /// Marcadores de arco podem vir colados: `0 01.5`.
    fn flag(&mut self) -> bool { self.skip(); self.i += 1; self.s.get(self.i - 1) == Some(&b'1') }
}

pub fn parse(d: &str) -> Vec<Seg> {
    let mut l = Lex { s: d.as_bytes(), i: 0 };
    let (mut x, mut y, mut sx, mut sy) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    let mut out = vec![];
    while let Some(c) = l.command() {
        let rel = c.is_ascii_lowercase();
        let mut op = c.to_ascii_uppercase();
        if op == b'Z' {
            out.push(Seg::Close);
            (x, y) = (sx, sy);
            continue;
        }
        while l.more() {
            let (ox, oy) = if rel { (x, y) } else { (0.0, 0.0) };
            match op {
                b'M' => {
                    (x, y) = (ox + l.num(), oy + l.num());
                    (sx, sy) = (x, y);
                    out.push(Seg::Move(x, y));
                    op = b'L';
                }
                b'L' => { (x, y) = (ox + l.num(), oy + l.num()); out.push(Seg::Line(x, y)) }
                b'H' => { x = ox + l.num(); out.push(Seg::Line(x, y)) }
                b'V' => { y = oy + l.num(); out.push(Seg::Line(x, y)) }
                b'C' => {
                    let p = [ox + l.num(), oy + l.num(), ox + l.num(), oy + l.num(), ox + l.num(), oy + l.num()];
                    (x, y) = (p[4], p[5]);
                    out.push(Seg::Cubic(p));
                }
                b'A' => {
                    let r = l.num();
                    l.num();
                    l.num();
                    let (large, sweep) = (l.flag(), l.flag());
                    (x, y) = (ox + l.num(), oy + l.num());
                    out.push(Seg::Arc { r, large, sweep, x, y });
                }
                _ => return out,
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn compact_numbers_and_relative_close() {
        assert_eq!(parse("M1 2l.5-.5zm1 1h2"), [Seg::Move(1.0, 2.0), Seg::Line(1.5, 1.5), Seg::Close, Seg::Move(2.0, 3.0), Seg::Line(4.0, 3.0)]);
        assert_eq!(parse("M0 0a2 2 0 0 1 2 2"), [Seg::Move(0.0, 0.0), Seg::Arc { r: 2.0, large: false, sweep: true, x: 2.0, y: 2.0 }]);
    }
}
