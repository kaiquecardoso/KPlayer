//! Desenho da interface e registro das áreas clicáveis.
use crate::app::{menu_key_of, Anim, App, Drag, Hit, Menu, MENU_W};
use crate::gfx::{Align, Color, Painter, Rect, Weight};
use crate::icons::Icon;
use crate::menu::{Act, Row};
use kplayer_core::format;

const TEXT: Color = Color::hex(0xF5F5F7);
const DIM: Color = Color::hex(0xCECED3);
const OFF: Color = Color::hex(0xA8A8AE);
const FLOAT: Color = Color(22.0 / 255.0, 22.0 / 255.0, 24.0 / 255.0, 0.66);
const MENU: Color = Color(24.0 / 255.0, 24.0 / 255.0, 26.0 / 255.0, 0.72);
const LIST: Color = Color(16.0 / 255.0, 16.0 / 255.0, 16.0 / 255.0, 0.72);
const ACCENT: Color = Color::hex(0x0A84FF);
/// Seleção de corte.
const CUT: Color = Color::hex(0xFFD60A);
const LIST_W: f32 = 320.0;
const LIST_ROW: f32 = 36.0;
const LIST_TOP: f32 = 92.0;

impl App {
    pub fn width(&self) -> f32 { self.size_px.0 as f32 / self.scale }
    pub fn height(&self) -> f32 { self.size_px.1 as f32 / self.scale }

    pub fn draw(&mut self) {
        self.dirty = false;
        self.refresh_menu();
        self.lift_subtitles();
        let Some(mut p) = self.painter.take() else { return };
        self.hits.clear();
        let video = self.media.as_ref().is_some_and(|m| m.has_image());
        let c = self.controls.get();
        let nothing = video && c <= 0.0 && self.toast_anim.get() <= 0.0 && self.menu.is_empty() && self.list_open.get() <= 0.0 && self.stats.is_none() && self.drop_hover.get() <= 0.0;
        if nothing {
            p.hide();
        } else if let Err(e) = p.frame(video, |p| self.paint(p, video, c)) {
            self.log(&format!("interface: {e}"));
            if unsafe { self.gpu.device.GetDeviceRemovedReason() }.is_err() { crate::window::post(self.hwnd.0 as usize, crate::window::WM_APP_LOST, 0) }
        }
        self.glow.retain(|_, a| !(a.done() && a.target() == 0.0));
        self.painter = Some(p);
    }
    fn bar_top(&self) -> f32 { self.height() - 92.0 - if self.height() < 360.0 { 12.0 } else { 28.0 } }
    /// Com a barra visível, a legenda sobe para não ficar atrás dela.
    fn lift_subtitles(&mut self) {
        if self.media.is_none() { return; }
        let free = if self.controls.target() > 0.0 && !self.pip { ((self.bar_top() - 4.0) / self.height() * 100.0) as i32 } else { 100 };
        let pos = self.settings.sub_style.position.min(free);
        if self.sub_pos.replace(pos) != pos { self.set("sub-pos", &pos.to_string()); }
    }
    fn paint(&mut self, p: &mut Painter, video: bool, c: f32) {
        let (w, h) = (self.width(), self.height());
        if !video {
            p.fill(Rect::new(0.0, 0.0, w, h), 0.0, Color::hex(0));
            if self.media.as_ref().is_some_and(|m| m.sound_only) {
                let s = (h * 0.16).clamp(36.0, 72.0);
                p.icon(Icon::Audio, Rect::new((w - s) / 2.0, h * 0.42 - s / 2.0, s, s), s, Color::white(0.32));
            }
        }
        if self.pip {
            self.paint_pip(p, w, h, c);
        } else {
            if self.media.is_none() { self.paint_home(p, w, h); }
            let c = if video { c } else { 1.0 };
            if c > 0.0 {
                p.alpha = c;
                if video { p.shade(Rect::new(0.0, 0.0, w, 84.0), 0.42, 0.0); }
                if self.trim.is_some() { self.paint_trim(p, w); } else if self.media.is_some() { self.paint_bar(p, w); }
                if self.export.is_some() { self.paint_export(p); }
                p.alpha = 1.0;
            }
            if self.stats.is_some() { self.paint_stats(p); }
            let l = self.list_open.get();
            if l > 0.0 { self.paint_list(p, w, h, l); }
            // Os botões da janela ficam acima de tudo, inclusive da playlist.
            if c > 0.0 {
                p.alpha = c;
                self.paint_top(p, w);
                p.alpha = 1.0;
            }
        }
        self.paint_toast(p, w);
        if !self.menu.is_empty() { self.paint_menu(p, w, h); }
        self.paint_tip(p, w, h);
        let d = self.drop_hover.get();
        if d > 0.0 {
            p.alpha = d;
            p.fill(Rect::new(0.0, 0.0, w, h), 0.0, Color::white(0.05));
            p.stroke(Rect::new(8.0, 8.0, w - 16.0, h - 16.0), 12.0, Color::white(0.45), 1.5);
            p.alpha = 1.0;
        }
    }
    fn glow(&self, h: Hit) -> f32 { self.glow.get(&h).map_or(0.0, Anim::get) }
    /// Botão de ícone: transparente em repouso, 10% ao passar, 16% pressionado.
    fn button(&mut self, p: &mut Painter, h: Hit, r: Rect, icon: Icon, size: f32, color: Color) {
        let g = self.glow(h);
        let press = self.pressed == Some(h) && self.hot == Some(h);
        if press { p.fill(r, 8.0, Color::white(0.16)); } else if g > 0.0 { p.fill(r, 8.0, Color::white(0.10 * g)); }
        p.icon(icon, r, size, color);
        self.hits.push((r, h));
    }
    fn paint_top(&mut self, p: &mut Painter, w: f32) {
        let y = 8.0;
        let mut x = w - 8.0 - 36.0;
        let g = self.glow(Hit::Close);
        let r = Rect::new(x, y, 36.0, 32.0);
        if g > 0.0 { p.fill(r, 8.0, Color(0.86, 0.22, 0.20, if self.pressed == Some(Hit::Close) { 1.0 } else { 0.85 } * g)); }
        p.icon(Icon::Close, r, 16.0, TEXT);
        self.hits.push((r, Hit::Close));
        for (hit, icon, size, color) in [
            (Hit::Max, if self.maximized || self.fullscreen { Icon::Restore } else { Icon::Maximize }, 15.0, TEXT),
            (Hit::Min, Icon::Minimize, 16.0, TEXT),
            (Hit::Pin, Icon::Pin, 15.0, if self.pinned { ACCENT } else { TEXT }),
        ] {
            x -= 38.0;
            self.button(p, hit, Rect::new(x, y, 36.0, 32.0), icon, size, color);
        }
        if let Some(m) = &self.media {
            let name = kplayer_core::files::name(&m.path);
            let full = p.measure(&name, 13.0, Weight::Medium);
            let r = Rect::new(20.0, y, full.min(x - 36.0).max(0.0), 32.0);
            p.text(&name, r, 13.0, Weight::Medium, Align::Left, TEXT.alpha(0.92));
            self.hits.push((r, Hit::Title));
        }
    }
    fn paint_home(&mut self, p: &mut Painter, w: f32, h: f32) {
        let (cx, cy) = (w / 2.0, h / 2.0);
        let small = h < 300.0;
        if !small {
            let r = Rect::new(cx - 32.0, cy - 116.0, 64.0, 64.0);
            p.icon(Icon::Mark, r, 56.0, Color::white(1.0));
        }
        let label = "Abrir vídeo";
        let bw = p.measure(label, 14.0, Weight::Semibold) + 44.0;
        let r = Rect::new(cx - bw / 2.0, if small { cy - 28.0 } else { cy - 16.0 }, bw, 38.0);
        let g = self.glow(Hit::OpenButton);
        let press = self.pressed == Some(Hit::OpenButton);
        p.fill(r, 19.0, Color::white(if press { 0.78 } else { 0.92 + 0.08 * g }));
        p.text(label, r, 14.0, Weight::Semibold, Align::Center, Color::hex(0x101010));
        self.hits.push((r, Hit::OpenButton));
        p.text("ou arraste um arquivo aqui", Rect::new(0.0, r.bottom() + 12.0, w, 20.0), 13.0, Weight::Regular, Align::Center, DIM);
        if !self.recent_files().is_empty() && !small {
            let r = Rect::new(cx - 44.0, h - 56.0, 88.0, 32.0);
            let g = self.glow(Hit::RecentButton);
            if g > 0.0 { p.fill(r, 8.0, Color::white(0.10 * g)); }
            p.text("Recentes", r, 13.0, Weight::Regular, Align::Center, DIM);
            self.hits.push((r, Hit::RecentButton));
        }
    }
    fn bar_panel(&mut self, p: &mut Painter, w: f32) -> Rect {
        let list = LIST_W * self.list_open.get();
        let area = if w - list > 420.0 { w - list } else { w };
        let bw = (area - 32.0).min(760.0);
        let bar = Rect::new(((area - bw) / 2.0).round(), self.bar_top(), bw, 92.0);
        p.panel(bar, 20.0, FLOAT);
        self.hits.push((bar, Hit::Bar));
        bar
    }
    /// Barra de corte: faixa de quadros com alças nas pontas do trecho.
    fn paint_trim(&mut self, p: &mut Painter, w: f32) {
        const GRIP: f32 = 14.0;
        let bar = self.bar_panel(p, w);
        let (Some(t), Some(m)) = (self.trim, &self.media) else { return };
        let (dur, pos, aspect, playing) = (m.duration.max(0.001), m.pos, (m.size.0 / m.size.1.max(1.0)) as f32, m.playing());
        let line = Rect::new(bar.x + 14.0 + GRIP, bar.y + 10.0, bar.w - 2.0 * (14.0 + GRIP), 36.0);
        let at = |t: f64| line.x + (t / dur).clamp(0.0, 1.0) as f32 * line.w;

        p.fill(line, 0.0, Color::white(0.10));
        let n = (line.w / (line.h * aspect.clamp(0.4, 2.4))).round().clamp(1.0, 24.0) as usize;
        let slot = line.w / n as f32;
        let mut waiting = false;
        for i in 0..n {
            // Uma miniatura por vez: a próxima é pedida quando esta chega.
            if waiting { break; }
            let second = ((i as f64 + 0.5) / n as f64 * dur) as i64;
            let Some((id, img)) = self.frame_at(second) else { waiting = true; continue };
            let r = Rect::new(line.x + i as f32 * slot, line.y, slot, line.h);
            // Preenche o espaço sem distorcer.
            let k = (r.w / img.w as f32).max(r.h / img.h as f32);
            let (iw, ih) = (img.w as f32 * k, img.h as f32 * k);
            p.push_clip(r);
            p.image(id, &img, Rect::new(r.cx() - iw / 2.0, r.cy() - ih / 2.0, iw, ih));
            p.pop_clip();
        }
        let (a, b) = (at(t.a), at(t.b));
        for (x0, x1) in [(line.x, a), (b, line.right())] { if x1 > x0 { p.fill(Rect::new(x0, line.y, x1 - x0, line.h), 0.0, Color(0.0, 0.0, 0.0, 0.62)); } }

        let changed = self.trim_changed();
        let color = if changed { CUT } else { Color::hex(0xE5E5EA) };
        for y in [line.y - 2.0, line.bottom() - 1.0] { p.fill(Rect::new(a - 1.0, y, b - a + 2.0, 3.0), 0.0, color); }
        self.hits.push((line, Hit::Timeline));
        for (hit, x, icon) in [(Hit::TrimStart, a - GRIP, Icon::ChevronLeft), (Hit::TrimEnd, b, Icon::ChevronRight)] {
            let r = Rect::new(x, line.y - 2.0, GRIP, line.h + 4.0);
            // Só o lado de fora é arredondado.
            p.push_clip(r);
            p.fill(Rect::new(if hit == Hit::TrimStart { r.x } else { r.x - GRIP }, r.y, 2.0 * GRIP, r.h), 6.0, color);
            p.pop_clip();
            p.icon(icon, r, 13.0 + self.glow(hit), Color::hex(0x161618));
            self.hits.push((Rect::new(if hit == Hit::TrimStart { r.x - 6.0 } else { r.x }, r.y - 4.0, GRIP + 6.0, r.h + 8.0), hit));
        }
        if !matches!(self.drag, Drag::Trim(_)) { p.fill(Rect::new(at(pos.clamp(t.a, t.b)) - 1.5, line.y - 4.0, 3.0, line.h + 8.0), 1.5, Color::white(1.0)); }

        let y = bar.y + 54.0;
        let r = Rect::new(bar.x + 14.0, y, p.measure("Cancelar", 13.0, Weight::Medium) + 24.0, 30.0);
        let g = self.glow(Hit::TrimCancel);
        p.fill(r, 8.0, Color::white(if self.pressed == Some(Hit::TrimCancel) { 0.20 } else { 0.08 + 0.06 * g }));
        p.text("Cancelar", r, 13.0, Weight::Medium, Align::Center, TEXT);
        self.hits.push((r, Hit::TrimCancel));
        let sw = p.measure("Salvar cópia…", 13.0, Weight::Semibold) + 24.0;
        let r = Rect::new(bar.right() - 14.0 - sw, y, sw, 30.0);
        let g = self.glow(Hit::TrimSave);
        p.fill(r, 8.0, if changed { CUT.alpha(if self.pressed == Some(Hit::TrimSave) { 0.75 } else { 0.90 + 0.10 * g }) } else { Color::white(0.08) });
        p.text("Salvar cópia…", r, 13.0, Weight::Semibold, Align::Center, if changed { Color::hex(0x161618) } else { OFF });
        self.hits.push((r, Hit::TrimSave));
        self.button(p, Hit::Play, Rect::new(bar.cx() - 16.0, y - 1.0, 32.0, 32.0), if playing { Icon::Pause } else { Icon::Play }, 18.0, TEXT);

        let label = self.trim_label();
        let lw = p.measure(&label, 12.0, Weight::Medium) + 20.0;
        let r = Rect::new(bar.cx() - lw / 2.0, bar.y - 34.0, lw, 26.0);
        p.panel(r, 8.0, MENU);
        p.text(&label, r, 12.0, Weight::Medium, Align::Center, TEXT);
    }
    /// Andamento da cópia, no lugar do aviso temporário.
    fn paint_export(&mut self, p: &mut Painter) {
        let Some(e) = &self.export else { return };
        let k = e.percent();
        let t = format!("Salvando cópia… {k}%");
        let tw = p.measure("Salvando cópia… 100%", 13.0, Weight::Medium);
        let r = Rect::new(16.0, 48.0, tw + 48.0, 34.0);
        p.panel(r, 8.0, FLOAT);
        p.text(&t, Rect::new(r.x + 12.0, r.y, tw, 32.0), 13.0, Weight::Medium, Align::Left, TEXT);
        p.fill(Rect::new(r.x + 12.0, r.bottom() - 5.0, tw * k as f32 / 100.0, 2.0), 1.0, CUT);
        self.button(p, Hit::ExportCancel, Rect::new(r.right() - 30.0, r.y + 5.0, 24.0, 24.0), Icon::Close, 13.0, DIM);
    }
    fn paint_bar(&mut self, p: &mut Painter, w: f32) {
        let bar = self.bar_panel(p, w);
        let bw = bar.w;
        let Some(m) = &self.media else { return };
        let (dur, sub_on, has_chapters) = (m.duration, m.sub().is_some(), !m.chapters.is_empty());
        let pos = m.pos.min(dur.max(m.pos));
        let marks: Vec<f64> = m.chapters.iter().map(|c| c.0).collect();
        let icon = if m.playing() || !m.loaded { Icon::Pause } else { Icon::Play };

        // Timeline.
        let y = bar.y + 10.0;
        let tw = if dur >= 3600.0 { 58.0 } else { 44.0 };
        p.text(&format::time(pos), Rect::new(bar.x + 16.0, y, tw, 24.0), 12.0, Weight::Medium, Align::Left, TEXT);
        let right = if self.settings.show_remaining { format!("-{}", format::time(dur - pos)) } else { format::time(dur) };
        p.text(&right, Rect::new(bar.right() - 16.0 - tw, y, tw, 24.0), 12.0, Weight::Medium, Align::Right, DIM);
        let line = Rect::new(bar.x + 16.0 + tw + 8.0, y, bw - 32.0 - 2.0 * tw - 16.0, 24.0);
        let grow = if self.drag == Drag::Timeline { 1.0 } else { self.glow(Hit::Timeline) };
        let th = 4.0 + 2.0 * grow;
        let track = Rect::new(line.x, line.cy() - th / 2.0, line.w, th);
        let at = |t: f64| if dur > 0.0 { (t / dur).clamp(0.0, 1.0) as f32 * line.w } else { 0.0 };
        p.fill(track, th / 2.0, Color::white(0.22));
        if let (Some(a), b) = self.ab {
            let (x0, x1) = (at(a), at(b.unwrap_or(pos).max(a)));
            p.fill(Rect::new(line.x + x0, track.y, x1 - x0, th), 0.0, ACCENT.alpha(0.55));
        }
        p.fill(Rect::new(track.x, track.y, at(pos).max(if pos > 0.0 { th } else { 0.0 }), th), th / 2.0, Color::white(1.0));
        if has_chapters { for t in marks.iter().filter(|t| **t > 0.5) { p.fill(Rect::new(line.x + at(*t) - 1.0, track.y, 2.0, th), 0.0, Color::hex(0x161618)); } }
        if grow > 0.0 { p.circle(line.x + at(pos), line.cy(), 7.0 * grow, Color::white(1.0)); }
        self.hits.push((line, Hit::Timeline));

        // Grupo central: posição calculada a partir do centro da barra, nunca dos grupos laterais.
        let by = bar.y + 60.0;
        let cx = bar.cx();
        let b = |x: f32| Rect::new(x, by - 16.0, 32.0, 32.0);
        let play = Rect::new(cx - 21.0, by - 21.0, 42.0, 42.0);
        let g = self.glow(Hit::Play);
        p.circle(play.cx(), play.cy(), 21.0, Color::white(if self.pressed == Some(Hit::Play) { 0.24 } else { 0.10 + 0.06 * g }));
        p.icon(icon, play, 20.0, TEXT);
        self.hits.push((play, Hit::Play));
        let (skip, files) = (bw >= 340.0, bw >= 416.0);
        if skip {
            for (hit, x, i) in [(Hit::Back, cx - 21.0 - 38.0, Icon::Back), (Hit::Forward, cx + 21.0 + 6.0, Icon::Forward)] {
                self.button(p, hit, b(x), i, 21.0, TEXT);
                let r = b(x);
                p.text("10", Rect::new(r.x, r.y + 0.5, r.w, r.h), 7.5, Weight::Semibold, Align::Center, TEXT);
            }
        }
        if files {
            self.button(p, Hit::Previous, b(cx - 21.0 - 74.0), Icon::Previous, 17.0, TEXT);
            self.button(p, Hit::Next, b(cx + 21.0 + 42.0), Icon::Next, 17.0, TEXT);
        }
        // Esquerda.
        let v = self.settings.volume;
        let vi = if self.settings.muted || v == 0.0 { Icon::VolumeOff } else if v < 50.0 { Icon::VolumeLow } else { Icon::Volume };
        self.button(p, Hit::Mute, b(bar.x + 12.0), vi, 18.0, TEXT);
        if bw >= 560.0 {
            let r = Rect::new(bar.x + 46.0, by - 12.0, 92.0, 24.0);
            let t = Rect::new(r.x + 6.0, r.cy() - 1.5, r.w - 12.0, 3.0);
            let max = if self.settings.amplify { 200.0 } else { 100.0 };
            let f = if self.settings.muted { 0.0 } else { (v / max).clamp(0.0, 1.0) as f32 } * t.w;
            p.fill(t, 1.5, Color::white(0.22));
            p.fill(Rect::new(t.x, t.y, f, 3.0), 1.5, Color::white(0.95));
            p.circle(t.x + f, r.cy(), 4.5 + 1.0 * self.glow(Hit::Volume), Color::white(1.0));
            self.hits.push((r, Hit::Volume));
        }
        // Direita.
        let mut x = bar.right() - 12.0 - 32.0;
        let full = (Hit::Full, if self.fullscreen { Icon::ExitFullscreen } else { Icon::Fullscreen }, 17.0);
        let sub = (Hit::Subs, Icon::Subtitles, 19.0);
        let all = [full, (Hit::Pip, Icon::Pip, 18.0), (Hit::Settings, Icon::Settings, 18.0), (Hit::Audio, Icon::Audio, 18.0), sub];
        let wide = [full, all[1], all[2], (Hit::Trim, Icon::Scissors, 17.0), all[3], sub];
        let few = [full, (Hit::More, Icon::More, 18.0), sub];
        for (hit, icon, size) in if bw >= 640.0 { &wide[..] } else if bw >= 544.0 { &all[..] } else { &few[..] } {
            let c = if *hit == Hit::Subs && !sub_on { DIM } else { TEXT };
            self.button(p, *hit, b(x), *icon, *size, c);
            x -= 34.0;
        }

        // Posição sob o cursor.
        if self.hot == Some(Hit::Timeline) || self.drag == Drag::Timeline {
            if let Some(t) = self.timeline_time(self.mouse.0) {
                let mx = self.mouse.0.clamp(line.x, line.right());
                let chapter = self.media.as_ref().and_then(|m| m.chapters.iter().rev().find(|c| c.0 <= t)).map(|c| c.1.clone());
                let label = chapter.map_or(format::time(t), |c| format!("{}  {c}", format::time(t)));
                let lw = (p.measure(&label, 12.0, Weight::Medium) + 16.0).min(240.0);
                let mut bottom = bar.y - 8.0;
                let r = Rect::new((mx - lw / 2.0).clamp(8.0, (w - lw - 8.0).max(8.0)), bottom - 24.0, lw, 24.0);
                p.panel(r, 8.0, MENU);
                p.text(&label, r.inset(4.0), 12.0, Weight::Medium, Align::Center, TEXT);
                bottom -= 30.0;
                if let Some((id, img)) = self.thumbnail(t) {
                    let (iw, ih) = (img.w as f32, img.h as f32);
                    let r = Rect::new((mx - iw / 2.0).clamp(8.0, (w - iw - 8.0).max(8.0)), bottom - ih, iw, ih);
                    if r.y > 48.0 {
                        p.panel(r.inset(-1.0), 2.0, MENU);
                        p.image(id, &img, r);
                    }
                }
            }
        } else if let Some(t) = &mut self.thumbs { t.forget_request() }
    }
    fn paint_pip(&mut self, p: &mut Painter, w: f32, h: f32, c: f32) {
        if c <= 0.0 { return; }
        p.alpha = c;
        p.fill(Rect::new(0.0, 0.0, w, h), 0.0, Color(0.0, 0.0, 0.0, 0.28));
        self.button(p, Hit::PipRestore, Rect::new(6.0, 6.0, 32.0, 32.0), Icon::Pip, 17.0, TEXT);
        self.button(p, Hit::Close, Rect::new(w - 38.0, 6.0, 32.0, 32.0), Icon::Close, 16.0, TEXT);
        let r = Rect::new(w / 2.0 - 24.0, h / 2.0 - 24.0, 48.0, 48.0);
        p.glass(r, 24.0, FLOAT);
        p.circle(r.cx(), r.cy(), 24.0, Color::white(0.12 * self.glow(Hit::Play)));
        p.icon(if self.media.as_ref().is_some_and(|m| m.playing()) { Icon::Pause } else { Icon::Play }, r, 20.0, TEXT);
        self.hits.push((r, Hit::Play));
        if let Some(m) = self.media.as_ref().filter(|m| m.duration > 0.0) {
            p.fill(Rect::new(0.0, h - 3.0, w, 3.0), 0.0, Color::white(0.22));
            p.fill(Rect::new(0.0, h - 3.0, w * (m.pos / m.duration) as f32, 3.0), 0.0, Color::white(0.95));
        }
        p.alpha = 1.0;
    }
    fn paint_toast(&mut self, p: &mut Painter, w: f32) {
        let a = self.toast_anim.get();
        if a <= 0.0 { return; }
        p.alpha = a;
        let t = self.toast_text.clone();
        let tw = p.measure(&t, 13.0, Weight::Medium).min(w - 64.0);
        let r = Rect::new(16.0, if self.pip { 44.0 } else if self.export.is_some() { 90.0 } else { 48.0 }, tw + 24.0, 32.0);
        p.panel(r, 8.0, FLOAT);
        p.text(&t, Rect::new(r.x + 12.0, r.y, tw, r.h), 13.0, Weight::Medium, Align::Left, TEXT);
        p.alpha = 1.0;
    }
    fn paint_stats(&mut self, p: &mut Painter) {
        let lines = self.stats.clone().unwrap_or_default();
        let r = Rect::new(16.0, 88.0, 360.0, lines.len() as f32 * 19.0 + 20.0);
        p.panel(r, 12.0, FLOAT);
        for (i, (k, v)) in lines.iter().enumerate() {
            let y = r.y + 10.0 + i as f32 * 19.0;
            p.text(k, Rect::new(r.x + 14.0, y, 90.0, 19.0), 11.0, Weight::Regular, Align::Left, DIM);
            p.text(v, Rect::new(r.x + 104.0, y, r.w - 118.0, 19.0), 11.0, Weight::Medium, Align::Left, TEXT);
        }
    }
    fn paint_menu(&mut self, p: &mut Painter, w: f32, h: f32) {
        let mut all = std::mem::take(&mut self.menu);
        let first = if self.cascade() { 0 } else { all.len() - 1 };
        for level in first..all.len() {
            let (outer, m) = all.split_at_mut(level);
            let parent = if level > first { outer.last() } else { None };
            self.paint_menu_level(p, w, h, level, parent, &mut m[0]);
        }
        self.menu = all;
    }
    fn paint_menu_level(&mut self, p: &mut Painter, w: f32, h: f32, level: usize, parent: Option<&Menu>, m: &mut Menu) {
        let mw = MENU_W.min(w - 16.0);
        let content: f32 = m.rows.iter().map(Row::height).sum::<f32>() + 12.0;
        let bar = self.rect_of(Hit::Bar);
        let (x, y, mh) = if let Some(q) = parent {
            // Ao lado da linha que o abriu; sem espaço à direita, passa para a esquerda.
            let mh = content.min(h - 16.0);
            let (right, left) = (q.rect.right() + 2.0, q.rect.x - mw - 2.0);
            let x = if right + mw <= w - 8.0 { right } else if left >= 8.0 { left } else { w - mw - 8.0 };
            (x, (q.rect.y + q.row_top(m.from) - q.scroll).min(h - mh - 8.0), mh)
        } else if m.from_bar {
            let bottom = bar.map_or(h - 120.0, |b| b.y) - 8.0;
            // Em janelas baixas o menu pode cobrir a barra.
            let (bottom, space) = if bottom - 48.0 < 180.0 { (h - 8.0, h - 16.0) } else { (bottom, bottom - 48.0) };
            let mh = content.min(space);
            (m.anchor.0 - mw / 2.0, bottom - mh, mh)
        } else {
            let mh = content.min(h - 16.0);
            (m.anchor.0, m.anchor.1.min(h - mh - 8.0), mh)
        };
        let r = Rect::new(x.clamp(8.0, (w - mw - 8.0).max(8.0)).round(), y.max(8.0).round(), mw, mh);
        m.scroll = m.scroll.clamp(0.0, (content - mh).max(0.0));
        m.rect = r;
        let key = |i| menu_key_of(level, i);
        let a = m.open.get();
        let r = Rect::new(r.x, r.y + (1.0 - a) * 6.0, r.w, r.h);
        p.alpha = a;
        p.panel(r, 12.0, MENU);
        self.hits.push((r, Hit::MenuPanel(key(0))));
        let mut hits = vec![];
        let mut cy = r.y + 6.0 - m.scroll;
        let inner = Rect::new(r.x, r.y + 5.0, r.w, r.h - 10.0);
        let rows = std::mem::take(&mut m.rows);
        p.push_clip(inner);
        for (i, row) in rows.iter().enumerate() {
            let rh = row.height();
            let rr = Rect::new(r.x + 6.0, cy, r.w - 12.0, rh);
            cy += rh;
            if rr.bottom() < inner.y || rr.y > inner.bottom() { continue; }
            let clipped = |q: Rect| { let y0 = q.y.max(inner.y); Rect::new(q.x, y0, q.w, q.bottom().min(inner.bottom()) - y0) };
            let sel = m.select == Some(i);
            let label = |w: f32, x: f32| Rect::new(rr.x + x, rr.y, w, rh);
            match row {
                Row::Sep => p.fill(Rect::new(rr.x + 8.0, rr.y + 4.0, rr.w - 16.0, 1.0), 0.0, Color::white(0.08)),
                Row::Header(t) => p.text(t, label(rr.w - 20.0, 10.0), 11.0, Weight::Semibold, Align::Left, OFF.alpha(1.0)),
                Row::Note(t) => p.text(t, label(rr.w - 20.0, 10.0), 11.0, Weight::Regular, Align::Left, DIM),
                Row::Back(t) => {
                    if sel { p.fill(rr, 7.0, Color::white(0.08)); }
                    p.icon(Icon::ChevronLeft, Rect::new(rr.x + 4.0, rr.y, 20.0, rh), 15.0, DIM);
                    p.text(t, label(rr.w - 40.0, 28.0), 13.0, Weight::Semibold, Align::Left, TEXT);
                    hits.push((clipped(rr), Hit::MenuRow(key(i))));
                }
                Row::Item { label: t, act, checked, detail } => {
                    if sel { p.fill(rr, 7.0, Color::white(if self.pressed == Some(Hit::MenuRow(key(i))) { 0.16 } else { 0.10 })); }
                    // Escolhas marcam à esquerda, como uma lista; opções liga/desliga marcam à direita.
                    let option = matches!(act, Act::Toggle(_));
                    let left = if checked.is_some() && !option { 30.0 } else { 10.0 };
                    if *checked == Some(true) { p.icon(Icon::Check, Rect::new(if option { rr.right() - 25.0 } else { rr.x + 6.0 }, rr.y, 18.0, rh), 14.0, ACCENT); }
                    let nav = matches!(act, Act::Page(_));
                    let dw = if detail.is_empty() { 0.0 } else { p.measure(detail, 11.0, Weight::Regular) + 8.0 };
                    let tail = dw + if nav { 22.0 } else { 0.0 };
                    p.text(t, label(rr.w - left - tail - 10.0, left), 13.0, Weight::Regular, Align::Left, TEXT);
                    if nav { p.icon(Icon::ChevronRight, Rect::new(rr.right() - 24.0, rr.y, 20.0, rh), 14.0, OFF); }
                    if dw > 0.0 { p.text(detail, Rect::new(rr.right() - tail - 4.0, rr.y, dw, rh), 11.0, Weight::Regular, Align::Right, DIM); }
                    hits.push((clipped(rr), Hit::MenuRow(key(i))));
                }
                Row::Step { label: t, param } => {
                    if sel { p.fill(rr, 7.0, Color::white(0.06)); }
                    p.text(t, label(rr.w - 152.0, 10.0), 13.0, Weight::Regular, Align::Left, TEXT);
                    let plus = Rect::new(rr.right() - 28.0, rr.y + 4.0, 24.0, 24.0);
                    let val = Rect::new(plus.x - 90.0, rr.y + 4.0, 88.0, 24.0);
                    let minus = Rect::new(val.x - 26.0, rr.y + 4.0, 24.0, 24.0);
                    for (q, hit, icon) in [(minus, Hit::MenuMinus(key(i)), Icon::Minus), (plus, Hit::MenuPlus(key(i)), Icon::Plus)] {
                        let on = self.pressed == Some(hit);
                        p.fill(q, 7.0, Color::white(if on { 0.20 } else { 0.06 + 0.08 * self.glow(hit) }));
                        p.icon(icon, q, 13.0, TEXT);
                        hits.push((clipped(q), hit));
                    }
                    match &self.edit {
                        Some((e, s)) if e == param => {
                            p.stroke(val, 6.0, ACCENT, 1.0);
                            p.text(&format!("{s}|"), val, 12.0, Weight::Medium, Align::Center, TEXT);
                        }
                        _ => {
                            if App::param_editable(*param) && self.glow(Hit::MenuValue(key(i))) > 0.0 { p.fill(val, 6.0, Color::white(0.06 * self.glow(Hit::MenuValue(key(i))))); }
                            p.text(&self.param_value(*param), val, 12.0, Weight::Medium, Align::Center, TEXT);
                        }
                    }
                    hits.push((clipped(val), Hit::MenuValue(key(i))));
                }
            }
        }
        p.pop_clip();
        if content > mh {
            let k = mh / content;
            p.fill(Rect::new(r.right() - 5.0, r.y + 6.0 + m.scroll * k, 3.0, (mh - 12.0) * k), 1.5, Color::white(0.25));
        }
        p.alpha = 1.0;
        self.hits.extend(hits);
        m.rows = rows;
    }
    /// Índice da linha sob `y` na playlist.
    pub fn list_index_at(&self, y: f32) -> usize { (((y - LIST_TOP + self.list_scroll) / LIST_ROW).max(0.0) as usize).min(self.list.items.len().saturating_sub(1)) }
    fn paint_list(&mut self, p: &mut Painter, w: f32, h: f32, open: f32) {
        let lw = LIST_W.min(w);
        let r = Rect::new(w - lw * open, 0.0, lw, h);
        p.alpha = 1.0;
        p.glass(r, 0.0, LIST);
        p.fill(Rect::new(r.x, 0.0, 1.0, h), 0.0, Color::white(0.08));
        self.hits.push((r, Hit::ListPanel));
        p.text("Playlist", Rect::new(r.x + 16.0, 48.0, 140.0, 36.0), 16.0, Weight::Semibold, Align::Left, TEXT);
        let mut x = r.right() - 44.0;
        for (hit, icon) in [(Hit::ListClose, Icon::Close), (Hit::ListClear, Icon::Trash), (Hit::ListAdd, Icon::Plus)] {
            self.button(p, hit, Rect::new(x, 50.0, 32.0, 32.0), icon, 16.0, TEXT);
            x -= 34.0;
        }
        let view = Rect::new(r.x, LIST_TOP, lw, h - LIST_TOP - 8.0);
        let n = self.list.items.len();
        self.list_scroll = self.list_scroll.clamp(0.0, (n as f32 * LIST_ROW - view.h).max(0.0));
        if n == 0 { p.text("Nenhum arquivo", Rect::new(r.x, view.y, lw, 40.0), 13.0, Weight::Regular, Align::Center, DIM); }
        // Só as linhas visíveis são medidas e desenhadas.
        let first = (self.list_scroll / LIST_ROW) as usize;
        let last = (first + (view.h / LIST_ROW) as usize + 2).min(n);
        p.push_clip(view);
        let mut hits = vec![];
        for i in first..last {
            let y = view.y + i as f32 * LIST_ROW - self.list_scroll;
            let rr = Rect::new(r.x + 8.0, y, lw - 16.0, LIST_ROW - 2.0);
            let (name, dur) = (self.list.items[i].name.clone(), self.list.items[i].duration);
            let cur = self.list.current == Some(i);
            let over = self.hot == Some(Hit::ListRow(i)) || self.hot == Some(Hit::ListRemove(i));
            let dragged = matches!(self.drag, Drag::Item { from, moved: true, .. } if from == i);
            if cur { p.fill(rr, 8.0, Color::white(0.10)); } else if over { p.fill(rr, 8.0, Color::white(0.05)); }
            let a = if dragged { 0.4 } else { 1.0 };
            if cur { p.icon(Icon::Play, Rect::new(rr.x + 6.0, rr.y, 16.0, rr.h), 10.0, TEXT.alpha(a)); }
            p.text(&name, Rect::new(rr.x + 28.0, rr.y, rr.w - 92.0, rr.h), 13.0, if cur { Weight::Medium } else { Weight::Regular }, Align::Left, if cur { TEXT } else { DIM }.alpha(a));
            let full = Rect::new(rr.x, rr.y.max(view.y), rr.w, rr.bottom().min(view.bottom()) - rr.y.max(view.y));
            hits.push((full, Hit::ListRow(i)));
            if over {
                let q = Rect::new(rr.right() - 30.0, rr.y + 4.0, 26.0, 26.0);
                p.icon(Icon::Close, q, 14.0, if self.hot == Some(Hit::ListRemove(i)) { TEXT } else { DIM });
                hits.push((q, Hit::ListRemove(i)));
            } else if let Some(d) = dur {
                p.text(&format::time(d), Rect::new(rr.right() - 62.0, rr.y, 54.0, rr.h), 11.0, Weight::Regular, Align::Right, OFF);
            }
        }
        if let Drag::Item { from, moved: true, .. } = self.drag {
            let to = self.list_index_at(self.mouse.1);
            let y = view.y + (to + (to > from) as usize) as f32 * LIST_ROW - self.list_scroll - 1.0;
            p.fill(Rect::new(r.x + 12.0, y - 1.0, lw - 24.0, 2.0), 1.0, ACCENT);
        }
        p.pop_clip();
        self.hits.extend(hits);
    }
    fn paint_tip(&mut self, p: &mut Painter, w: f32, h: f32) {
        let Some(hit) = self.tip else { return };
        let Some(r) = self.rect_of(hit) else { return };
        let name;
        let t = match hit {
            Hit::Title => { name = self.media.as_ref().map(|m| kplayer_core::files::name(&m.path)).unwrap_or_default(); &name }
            Hit::ListRow(i) => { name = self.list.items.get(i).map(|i| i.name.clone()).unwrap_or_default(); &name }
            Hit::Pin => "Sempre no topo  Ctrl+T",
            Hit::Min => "Minimizar",
            Hit::Max => if self.maximized { "Restaurar" } else { "Maximizar" },
            Hit::Close => "Fechar  Alt+F4",
            Hit::Play => "Reproduzir ou pausar  Espaço",
            Hit::Previous => "Anterior  Z",
            Hit::Next => "Próximo  N",
            Hit::Back => "Voltar 10 s  J",
            Hit::Forward => "Avançar 10 s  L",
            Hit::Mute => "Sem som  M",
            Hit::Subs => "Legendas  V",
            Hit::Audio => "Áudio  B",
            Hit::Settings => "Configurações",
            Hit::Pip => "Picture-in-Picture  I",
            Hit::PipRestore => "Restaurar janela  I",
            Hit::Full => "Tela cheia  F",
            Hit::More => "Mais",
            Hit::Trim => "Cortar vídeo  T",
            Hit::TrimStart => "Início  ← →  I",
            Hit::TrimEnd => "Fim  ← →  O",
            Hit::TrimCancel => "Cancelar  Esc",
            Hit::TrimSave => "Escolher onde salvar  Enter",
            Hit::ExportCancel => "Cancelar cópia",
            Hit::ListAdd => "Adicionar arquivos",
            Hit::ListClear => "Limpar playlist",
            Hit::ListClose => "Fechar playlist  P",
            _ => return,
        }.to_string();
        let tw = (p.measure(&t, 11.0, Weight::Medium) + 16.0).min(w - 16.0);
        let above = r.y > h / 2.0;
        let x = if hit == Hit::Title { r.x - 8.0 } else { r.cx() - tw / 2.0 };
        // Sobre a barra, a dica fica acima dela para não cobrir a timeline.
        let top = self.rect_of(Hit::Bar).filter(|b| b.contains(r.cx(), r.cy())).map_or(r.y, |b| b.y);
        let q = Rect::new(x.clamp(8.0, (w - tw - 8.0).max(8.0)), if above { top - 32.0 } else { r.bottom() + 6.0 }, tw, 24.0);
        p.panel(q, 7.0, MENU);
        p.text(&t, q.inset(4.0), 11.0, Weight::Medium, Align::Center, TEXT);
    }
}
