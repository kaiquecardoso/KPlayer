//! Estado da aplicação, comandos e entrada do usuário.
use crate::gfx::{Display, Gpu, Painter, Rect};
use crate::menu::{Act, Page, Param, Row};
use crate::player::{Engine, Media, Seeker};
use crate::thumbs::Thumbs;
use crate::trim::{Export, Trim};
use kplayer_core::files;
use kplayer_core::playlist::Playlist;
use kplayer_core::settings::{History, Settings};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::HMONITOR;
use windows::Win32::System::Power::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::{KillTimer, SetCursor, SetTimer};

pub const T_HIDE: usize = 1;
pub const T_TIP: usize = 2;
pub const T_TOAST: usize = 3;
pub const T_STATS: usize = 4;
const T_UPSCALE: usize = 5;
const T_SUBMENU: usize = 6;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cmd {
    Open, OpenFolder, AddFiles, AddSub, PlayPause, Stop, Restart, Seek(f64), Frame(bool), Next, Previous, Volume(f64), Mute,
    Fullscreen, Escape, SubToggle, SubCycle, AudioCycle, SubDelay(f64), SubDelayReset, AudioDelay(f64), Faster(bool), SpeedReset,
    AbLoop, Screenshot, Pin, Pip, Playlist, HideUi, Stats, Chapter(bool), Minimize, Maximize, Close, Trim,
}
/// Operações de janela, executadas depois que o estado é liberado: várias enviam mensagens
/// síncronas de volta para a janela.
#[derive(Clone, Debug)]
pub enum Effect {
    Minimize, Maximize, Close, Drag, Fullscreen(bool), Pip(bool), Topmost(bool), Title(String), Fit(f64, f64), Dialog(Cmd), SaveCopy(PathBuf), Capture(bool), SystemMenu,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Hit {
    Title, Pin, Min, Max, Close, Bar, Play, Previous, Next, Back, Forward, Mute, Volume, Timeline, Subs, Audio, Settings, Pip, Full, More,
    MenuPanel(usize), MenuRow(usize), MenuMinus(usize), MenuPlus(usize), MenuValue(usize), OpenButton, RecentButton,
    ListPanel, ListRow(usize), ListRemove(usize), ListAdd, ListClear, ListClose, PipRestore,
    Trim, TrimStart, TrimEnd, TrimCancel, TrimSave, ExportCancel,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Drag { None, Pending(f32, f32), Timeline, Trim(bool), Volume, Item { from: usize, y: f32, moved: bool } }

/// Interpolação com desaceleração cúbica.
#[derive(Clone, Copy)]
pub struct Anim { from: f32, to: f32, start: Instant, ms: u32 }
impl Anim {
    pub fn at(v: f32) -> Self { Self { from: v, to: v, start: Instant::now(), ms: 0 } }
    pub fn get(&self) -> f32 {
        if self.done() { return self.to; }
        let t = 1.0 - self.start.elapsed().as_secs_f32() * 1000.0 / self.ms as f32;
        self.from + (self.to - self.from) * (1.0 - t * t * t)
    }
    pub fn done(&self) -> bool { self.start.elapsed().as_millis() >= self.ms as u128 }
    pub fn target(&self) -> f32 { self.to }
    pub fn go(&mut self, to: f32, ms: u32) {
        if self.to != to { *self = Self { from: self.get(), to, start: Instant::now(), ms }; }
    }
}

pub struct Dirs { pub data: PathBuf, pub pictures: PathBuf }
pub struct ViewState { pub zoom: i32, pub rotation: i32, pub aspect: usize, pub mirror: bool }
/// Um nível de menu. `from` é a linha do nível anterior que o abriu; `rect`, onde foi desenhado.
pub struct Menu { pub page: Page, pub rows: Vec<Row>, pub anchor: (f32, f32), pub from_bar: bool, pub scroll: f32, pub select: Option<usize>, pub open: Anim, pub from: usize, pub rect: Rect }
impl Menu {
    /// Distância do topo do conteúdo até a linha.
    pub fn row_top(&self, i: usize) -> f32 { self.rows.iter().take(i).map(Row::height).sum() }
    /// Rola até a linha escolhida pelo teclado ficar visível.
    fn reveal(&mut self, i: usize) {
        let (top, view) = (self.row_top(i), self.rect.h - 12.0);
        if view > 0.0 { self.scroll = self.scroll.clamp((top + self.rows[i].height() - view).max(0.0), top.max(0.0)); }
    }
}
pub const MENU_W: f32 = 288.0;
/// Nas áreas clicáveis, nível e linha do menu viajam juntos em um número.
pub fn menu_key_of(level: usize, row: usize) -> usize { level << 16 | row }
pub fn menu_slot(k: usize) -> (usize, usize) { (k >> 16, k & 0xffff) }

pub struct App {
    pub hwnd: HWND,
    pub monitor: HMONITOR,
    pub display: Display,
    pub gpu: Arc<Gpu>,
    pub painter: Option<Painter>,
    /// Fator da ampliação por IA em uso; zero, desligada.
    pub upscale: std::cell::Cell<f64>,
    pub engine: Option<Engine>,
    pub media: Option<Media>,
    pub seeker: Seeker,
    pub list: Playlist,
    pub settings: Settings,
    pub history: History,
    pub dirs: Dirs,
    pub dll: PathBuf,
    pub thumbs: Option<Thumbs>,
    pub trim: Option<Trim>,
    pub export: Option<Export>,
    pub devices: Vec<(String, String)>,
    pub errors: usize,
    pub ab: (Option<f64>, Option<f64>),
    pub view: ViewState,
    pub size_px: (u32, u32),
    pub scale: f32,
    pub maximized: bool,
    pub fullscreen: bool,
    pub pip: bool,
    pub pinned: bool,
    pub drop_hover: Anim,
    pub hits: Vec<(Rect, Hit)>,
    pub hot: Option<Hit>,
    pub pressed: Option<Hit>,
    pub glow: HashMap<Hit, Anim>,
    pub mouse: (f32, f32),
    pub drag: Drag,
    pub controls: Anim,
    pub cursor_hidden: bool,
    pub tip: Option<Hit>,
    pub toast_text: String,
    pub toast_anim: Anim,
    /// Menus abertos, do principal ao mais interno.
    pub menu: Vec<Menu>,
    /// Última linha apontada pelo mouse; vale mesmo que ele saia da janela.
    pub menu_hover: usize,
    pub edit: Option<(Param, String)>,
    pub list_open: Anim,
    pub list_scroll: f32,
    pub stats: Option<Vec<(&'static str, String)>>,
    /// Último `sub-pos` enviado ao mpv.
    pub sub_pos: std::cell::Cell<i32>,
    pub dirty: bool,
    pub motion: bool,
    pub effects: Vec<Effect>,
    pub log_file: Option<PathBuf>,
}

impl App {
    pub fn ms(&self, v: u32) -> u32 { if self.motion { v } else { 0 } }
    pub fn log(&self, s: &str) {
        use std::io::Write;
        if let Some(f) = self.log_file.as_ref().and_then(|p| std::fs::OpenOptions::new().create(true).append(true).open(p).ok()) {
            let _ = writeln!(&f, "{s}");
        }
    }
    pub fn log_memory(&self, stage: &str) {
        if self.log_file.is_some() { self.log(&format!("memória {:>4} MB  {stage}", crate::window::private_memory() >> 20)); }
    }
    fn timer(&self, id: usize, ms: u32) { unsafe { SetTimer(Some(self.hwnd), id, ms, None); } }
    fn stop_timer(&self, id: usize) { unsafe { let _ = KillTimer(Some(self.hwnd), id); } }

    /// Trocar o fator refaz o filtro: espera o tamanho da janela assentar.
    pub fn schedule_upscale(&self) { if self.settings.rtx_upscale { self.timer(T_UPSCALE, 250) } }

    pub fn toast(&mut self, s: &str) { self.toast_for(s, 1400) }
    pub fn toast_for(&mut self, s: &str, hold: u32) {
        self.toast_text = s.into();
        let ms = self.ms(180);
        self.toast_anim.go(1.0, ms);
        self.timer(T_TOAST, hold);
        self.dirty = true;
    }
    pub fn keep_awake(&self) {
        let on = self.media.as_ref().is_some_and(|m| m.playing());
        unsafe { SetThreadExecutionState(if on { ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED } else { ES_CONTINUOUS }); }
    }

    // ---- visibilidade --------------------------------------------------------------------
    pub fn show_controls(&mut self) {
        let ms = self.ms(160);
        if self.controls.target() != 1.0 { self.dirty = true; }
        self.controls.go(1.0, ms);
        self.cursor_hidden = false;
        self.timer(T_HIDE, 2000);
    }
    pub fn show_controls_if_paused(&mut self) {
        if self.media.as_ref().is_some_and(|m| !m.playing()) && !self.settings.hide_when_paused { self.show_controls(); }
    }
    pub fn hide_controls(&mut self) {
        let ms = self.ms(200);
        self.controls.go(0.0, ms);
        self.cursor_hidden = true;
        self.tip = None;
        self.dirty = true;
        unsafe { SetCursor(None); }
    }
    fn may_hide(&self) -> bool {
        let Some(m) = &self.media else { return false };
        let interacting = !self.menu.is_empty() || self.trim.is_some() || self.drag != Drag::None || self.list_open.target() > 0.0
            || matches!(self.hot, Some(h) if h != Hit::Title);
        (m.playing() || self.settings.hide_when_paused) && m.has_image() && !interacting
    }
    pub fn on_timer(&mut self, id: usize) {
        match id {
            T_HIDE => if self.may_hide() { self.stop_timer(T_HIDE); self.hide_controls(); } else if self.media.as_ref().is_none_or(|m| !m.playing()) && !self.settings.hide_when_paused { self.stop_timer(T_HIDE); }
            T_TIP => { self.stop_timer(T_TIP); if self.drag == Drag::None && self.menu.is_empty() { self.tip = self.hot; self.dirty = true; } }
            T_TOAST => { self.stop_timer(T_TOAST); let ms = self.ms(180); self.toast_anim.go(0.0, ms); self.dirty = true; }
            T_SUBMENU => { self.stop_timer(T_SUBMENU); self.hover_menu(); }
            T_UPSCALE => { self.stop_timer(T_UPSCALE); self.apply_upscale(); }
            T_STATS => { self.stats = Some(self.stats_lines()); self.dirty = true; }
            _ => {}
        }
    }

    // ---- comandos ------------------------------------------------------------------------
    pub fn set_volume(&mut self, v: f64) {
        let v = v.clamp(0.0, if self.settings.amplify { 200.0 } else { 100.0 }).round();
        self.settings.volume = v;
        self.set("volume", &v.to_string());
        if self.settings.muted && v > 0.0 { self.settings.muted = false; self.set("mute", "no"); }
        self.dirty = true;
    }
    pub fn set_speed(&mut self, v: f64) {
        let v = (v.clamp(0.1, 8.0) * 100.0).round() / 100.0;
        let Some(m) = &mut self.media else { return };
        m.speed = v;
        self.set("speed", &v.to_string());
        self.toast(&format!("Velocidade {}", kplayer_core::format::speed(v)));
    }
    pub fn recent_files(&self) -> Vec<PathBuf> { self.history.recent(12).into_iter().map(PathBuf::from).collect() }

    pub fn run(&mut self, c: Cmd) {
        self.dirty = true;
        match c {
            Cmd::Open | Cmd::OpenFolder | Cmd::AddFiles | Cmd::AddSub => { self.close_menu(); self.effects.push(Effect::Dialog(c)); }
            Cmd::PlayPause => if self.media.is_some() { self.play_pause() } else if self.list.current.is_some() { self.load_current(None) },
            Cmd::Stop => if self.media.is_some() { self.stop() },
            Cmd::Restart => self.seek_to(0.0, true),
            Cmd::Seek(d) => self.seek_by(d),
            Cmd::Frame(f) => {
                if let Some(m) = &mut self.media { m.paused = true; }
                self.command(0, &[if f { "frame-step" } else { "frame-back-step" }]);
            }
            Cmd::Next => self.advance(true, false),
            Cmd::Previous => if self.media.as_ref().is_some_and(|m| m.pos > 5.0) && self.list.current == Some(0) { self.seek_to(0.0, true) } else { self.advance(false, false) },
            Cmd::Volume(d) => {
                self.set_volume(self.settings.volume + d);
                let s = format!("Volume {:.0}%", self.settings.volume);
                self.toast(&s);
            }
            Cmd::Mute => {
                self.settings.muted = !self.settings.muted;
                let on = self.settings.muted;
                self.set("mute", if on { "yes" } else { "no" });
                self.toast(if on { "Sem som" } else { "Som ativado" });
            }
            Cmd::Fullscreen => if self.media.is_some() || self.fullscreen { self.effects.push(Effect::Fullscreen(!self.fullscreen)) },
            Cmd::Escape => {
                if self.edit.take().is_some() {} else if self.menu.len() > 1 { self.menu.pop(); self.dirty = true } else if !self.menu.is_empty() { self.close_menu() } else if self.list_open.target() > 0.0 { self.toggle_list() }
                else if self.pip { self.effects.push(Effect::Pip(false)) } else if self.fullscreen { self.effects.push(Effect::Fullscreen(false)) }
            }
            Cmd::SubToggle => self.toggle_sub(),
            Cmd::SubCycle => self.cycle_sub(),
            Cmd::AudioCycle => self.cycle_audio(),
            Cmd::SubDelay(d) => if let Some(v) = self.media.as_ref().map(|m| m.sub_delay) { self.set_sub_delay(v + d) },
            Cmd::SubDelayReset => self.set_sub_delay(0.0),
            Cmd::AudioDelay(d) => if let Some(v) = self.media.as_ref().map(|m| m.audio_delay) { self.set_audio_delay(v + d) },
            Cmd::Faster(up) => if let Some(v) = self.media.as_ref().map(|m| m.speed) {
                let s = crate::menu::SPEEDS;
                let next = if up { s.iter().find(|x| **x > v + 0.001) } else { s.iter().rev().find(|x| **x < v - 0.001) };
                self.set_speed(next.copied().unwrap_or(v));
            },
            Cmd::SpeedReset => self.set_speed(1.0),
            Cmd::AbLoop => {
                let Some(pos) = self.media.as_ref().map(|m| m.pos) else { return };
                let t = kplayer_core::format::time(pos);
                let msg = match self.ab {
                    (None, _) => { self.ab.0 = Some(pos); format!("Início do trecho: {t}") }
                    (Some(a), None) if pos > a + 0.1 => { self.ab.1 = Some(pos); format!("Repetindo até {t}") }
                    _ => { self.ab = (None, None); "Repetição de trecho desativada".into() }
                };
                let v = |x: Option<f64>| x.map_or("no".to_string(), |x| x.to_string());
                self.set("ab-loop-a", &v(self.ab.0));
                self.set("ab-loop-b", &v(self.ab.1));
                self.toast(&msg);
            }
            Cmd::Screenshot => self.screenshot(),
            Cmd::Pin => { self.pinned = !self.pinned; self.effects.push(Effect::Topmost(self.pinned)); }
            Cmd::Pip => if self.media.is_some() { self.close_menu(); self.effects.push(Effect::Pip(!self.pip)) },
            Cmd::Playlist => { self.close_menu(); self.toggle_list(); }
            Cmd::HideUi => if self.media.is_some() { self.close_menu(); self.hot = None; self.hide_controls() },
            Cmd::Stats => {
                self.close_menu();
                if self.stats.take().is_some() { self.stop_timer(T_STATS) } else { self.stats = Some(self.stats_lines()); self.timer(T_STATS, 1000) }
            }
            Cmd::Chapter(f) => if let Some(m) = &self.media {
                let p = m.pos;
                let target = if f { m.chapters.iter().find(|c| c.0 > p + 0.1) } else { m.chapters.iter().rev().find(|c| c.0 < p - 2.0) }.cloned();
                if let Some((t, name)) = target { self.seek_to(t, true); self.toast(&name); }
            },
            Cmd::Minimize => self.effects.push(Effect::Minimize),
            Cmd::Maximize => self.effects.push(if self.fullscreen { Effect::Fullscreen(false) } else { Effect::Maximize }),
            Cmd::Trim => self.trim_toggle(),
            Cmd::Close => self.effects.push(Effect::Close),
        }
    }
    pub fn toggle_list(&mut self) {
        let ms = self.ms(160);
        self.list_open.go(1.0 - self.list_open.target(), ms);
        self.show_controls();
        self.dirty = true;
    }

    // ---- menus ---------------------------------------------------------------------------
    /// Lado a lado só quando cabem dois menus; em janelas estreitas o submenu toma o lugar do principal.
    pub fn cascade(&self) -> bool { self.width() >= 2.0 * MENU_W + 24.0 }
    pub fn open_menu(&mut self, page: Page, anchor: (f32, f32), from_bar: bool) {
        let mut open = Anim::at(if self.menu.is_empty() { 0.0 } else { 1.0 });
        open.go(1.0, self.ms(140));
        self.menu.clear();
        self.push_menu(Menu { page, rows: vec![], anchor, from_bar, scroll: 0.0, select: None, open, from: 0, rect: Rect::default() });
    }
    fn open_submenu(&mut self, level: usize, row: usize, page: Page) {
        if self.menu.get(level + 1).is_some_and(|m| m.page == page && m.from == row) { return; }
        self.menu.truncate(level + 1);
        let Some(parent) = self.menu.last() else { return };
        let (anchor, from_bar) = (parent.anchor, parent.from_bar);
        let mut open = Anim::at(if self.cascade() { 0.0 } else { 1.0 });
        open.go(1.0, self.ms(110));
        self.push_menu(Menu { page, rows: vec![], anchor, from_bar, scroll: 0.0, select: None, open, from: row, rect: Rect::default() });
    }
    fn push_menu(&mut self, m: Menu) {
        if m.page == Page::Devices {
            self.devices = self.engine.as_ref().and_then(|e| e.mpv.get("audio-device-list").ok()).map(|n| n.array().iter().filter_map(|d| {
                let id = d.get("name").str()?.to_string();
                (id == "auto" || id.starts_with("wasapi/")).then(|| (id.clone(), if id == "auto" { "Padrão do sistema".into() } else { d.get("description").str().unwrap_or(&id).to_string() }))
            }).collect()).unwrap_or_else(|| vec![("auto".into(), "Padrão do sistema".into())]);
        }
        self.menu.push(m);
        self.refresh_menu();
        self.edit = None;
        self.tip = None;
        self.show_controls();
        self.dirty = true;
    }
    pub fn close_menu(&mut self) {
        self.edit = None;
        self.stop_timer(T_SUBMENU);
        if !self.menu.is_empty() { self.menu.clear(); self.dirty = true; self.show_controls(); }
    }
    /// Reconstrói as linhas abertas, mantendo rolagem e seleção.
    pub fn refresh_menu(&mut self) {
        let cascade = self.cascade();
        for level in 0..self.menu.len() {
            let mut rows = self.menu_rows(self.menu[level].page);
            // "Voltar" só faz falta quando o submenu cobre o principal; ao lado dele, o título também sobra.
            if matches!(rows.first(), Some(Row::Back(..))) && (level == 0 || cascade) || matches!(rows.first(), Some(Row::Header(_))) && level > 0 && cascade { rows.remove(0); }
            if level > 0 && !cascade && !matches!(rows.first(), Some(Row::Back(..))) { rows.insert(0, Row::Back("Voltar".into())); }
            self.menu[level].rows = rows;
        }
    }
    /// Com o ponteiro parado em uma linha: abre o submenu dela ou fecha os que ficaram abertos.
    fn hover_menu(&mut self) {
        if self.edit.is_some() || !self.cascade() { return; }
        let (level, i) = menu_slot(self.menu_hover);
        match self.menu.get(level).and_then(|m| m.rows.get(i)) {
            Some(Row::Item { act: Act::Page(p), .. }) => { let p = *p; self.open_submenu(level, i, p) }
            Some(_) if self.menu.len() > level + 1 => { self.menu.truncate(level + 1); self.dirty = true }
            _ => {}
        }
    }
    fn act(&mut self, a: Act) {
        match a {
            Act::Page(_) => {}
            Act::Cmd(c) => { self.close_menu_unless(matches!(c, Cmd::SubDelayReset | Cmd::AbLoop | Cmd::Frame(_))); self.run(c); }
            Act::Sub(id) => self.select_sub(id, true),
            Act::Audio(id) => self.select_audio(id),
            Act::Device(d) => { self.set("audio-device", &d); self.settings.audio_device = d; self.save_settings(); }
            Act::Chapter(t) => self.seek_to(t, true),
            Act::Recent(p) => { self.close_menu(); if p.exists() { self.open_paths(vec![p], false) } else { self.history.files.remove(&*p.to_string_lossy()); self.save_history(); self.toast("O arquivo não existe mais") } }
            Act::Speed(v) => self.set_speed(v),
            Act::Toggle(t) => self.toggle(t),
            Act::ClearRecent => { for f in self.history.files.values_mut() { f.opened = 0; } self.save_history(); }
            Act::ResetStyle => { self.settings.sub_style = Default::default(); self.apply_sub_style(); self.save_settings(); }
        }
        self.dirty = true;
    }
    fn close_menu_unless(&mut self, keep: bool) { if !keep { self.close_menu() } }
    fn menu_row(&mut self, k: usize) {
        self.edit = None;
        let (level, i) = menu_slot(k);
        match self.menu.get(level).and_then(|m| m.rows.get(i)).cloned() {
            Some(Row::Item { act: Act::Page(p), .. }) => self.open_submenu(level, i, p),
            Some(Row::Item { act, .. }) => self.act(act),
            Some(Row::Back(..)) => { self.menu.truncate(level); self.dirty = true }
            _ => {}
        }
    }
    fn menu_step(&mut self, k: usize, dir: i32) {
        self.edit = None;
        let (level, i) = menu_slot(k);
        if let Some(Row::Step { param, .. }) = self.menu.get(level).and_then(|m| m.rows.get(i)).cloned() { self.param_step(param, dir) }
    }
    /// O teclado age no menu mais interno.
    fn menu_key(&mut self, vk: VIRTUAL_KEY) -> bool {
        let level = self.menu.len().wrapping_sub(1);
        let Some(m) = self.menu.last_mut() else { return false };
        let usable = |r: &Row| matches!(r, Row::Item { .. } | Row::Step { .. } | Row::Back(..));
        let n = m.rows.len();
        self.dirty = true;
        let on_step = m.select.and_then(|i| m.rows.get(i)).is_some_and(|r| matches!(r, Row::Step { .. }));
        let on_page = m.select.and_then(|i| m.rows.get(i)).is_some_and(|r| matches!(r, Row::Item { act: Act::Page(_), .. }));
        let select = m.select;
        match vk {
            VK_DOWN | VK_UP => {
                let d = if vk == VK_DOWN { 1 } else { n - 1 };
                let mut i = m.select.unwrap_or(if vk == VK_DOWN { n - 1 } else { 0 });
                for _ in 0..n { i = (i + d) % n; if usable(&m.rows[i]) { break; } }
                m.select = Some(i);
                m.reveal(i);
            }
            VK_LEFT | VK_RIGHT if on_step => self.menu_step(menu_key_of(level, select.unwrap()), if vk == VK_RIGHT { 1 } else { -1 }),
            VK_LEFT => if level > 0 { self.menu.pop(); },
            VK_RETURN | VK_SPACE | VK_RIGHT => if let Some(i) = select.filter(|_| vk != VK_RIGHT || on_page) {
                self.menu_row(menu_key_of(level, i));
                if on_page { if let Some(m) = self.menu.last_mut() { m.select = m.rows.iter().position(usable); } }
            },
            _ => return false,
        }
        true
    }

    // ---- teclado -------------------------------------------------------------------------
    pub fn key(&mut self, vk: VIRTUAL_KEY) -> bool {
        let down = |k: VIRTUAL_KEY| unsafe { GetKeyState(k.0 as i32) < 0 };
        let (ctrl, shift, alt) = (down(VK_CONTROL), down(VK_SHIFT), down(VK_MENU));
        if self.edit.is_some() {
            match vk {
                VK_ESCAPE => self.edit = None,
                VK_RETURN => if let Some((p, t)) = self.edit.take() { self.param_enter(p, &t) },
                VK_BACK => if let Some((_, t)) = &mut self.edit { t.pop(); },
                _ => {}
            }
            self.dirty = true;
            return true;
        }
        if !ctrl && !alt && self.menu_key(vk) { return true; }
        if !ctrl && !alt && self.trim.is_some() && self.menu.is_empty() {
            let step = if shift { 1.0 } else { 0.1 };
            match vk {
                VK_LEFT => self.trim_nudge(-step),
                VK_RIGHT => self.trim_nudge(step),
                VK_I => self.trim_mark(false),
                VK_O => self.trim_mark(true),
                VK_RETURN => self.trim_save(),
                VK_ESCAPE => self.trim_cancel(),
                _ => return shortcut(ctrl, alt, shift, vk).is_some_and(|c| { self.run(c); true }),
            }
            return true;
        }
        let Some(c) = shortcut(ctrl, alt, shift, vk) else { return false };
        self.run(c);
        true
    }
    /// Pontuação depende do layout do teclado, por isso chega como caractere.
    pub fn char(&mut self, c: char) {
        if let Some((_, t)) = &mut self.edit {
            if (c.is_ascii_digit() || "+-.,ms".contains(c)) && t.len() < 12 { t.push(c); self.dirty = true; }
            return;
        }
        match c {
            '[' => self.run(Cmd::Faster(false)),
            ']' => self.run(Cmd::Faster(true)),
            ',' => self.run(Cmd::Frame(false)),
            '.' => self.run(Cmd::Frame(true)),
            _ => {}
        }
    }

    // ---- mouse ---------------------------------------------------------------------------
    pub fn hit(&self, x: f32, y: f32) -> Option<Hit> { self.hits.iter().rev().find(|h| h.0.contains(x, y)).map(|h| h.1) }
    pub fn rect_of(&self, h: Hit) -> Option<Rect> { self.hits.iter().rev().find(|x| x.1 == h).map(|x| x.0) }
    pub fn drag_timeline(&self) -> bool { self.drag == Drag::Timeline }
    fn set_hot(&mut self, h: Option<Hit>) {
        if self.hot == h { return; }
        let ms = self.ms(100);
        if let Some(o) = self.hot { self.glow.entry(o).or_insert(Anim::at(1.0)).go(0.0, ms); }
        if let Some(n) = h { self.glow.entry(n).or_insert(Anim::at(0.0)).go(1.0, ms); }
        self.hot = h;
        self.tip = None;
        if h.is_some() { self.timer(T_TIP, 550) } else { self.stop_timer(T_TIP) }
        self.dirty = true;
    }
    pub fn mouse_move(&mut self, x: f32, y: f32) {
        // O Windows reenvia a última posição quando a composição muda; isso não é interação.
        if (x, y) == self.mouse && self.hot.is_some() { return; }
        let moved = (x - self.mouse.0).abs() + (y - self.mouse.1).abs() >= 1.0;
        self.mouse = (x, y);
        if moved { self.show_controls(); }
        match self.drag {
            Drag::Pending(a, b) => if (x - a).abs() + (y - b).abs() > 5.0 { self.drag = Drag::None; self.effects.extend([Effect::Capture(false), Effect::Drag]); },
            Drag::Timeline => if let Some(t) = self.timeline_time(x) { self.scrub_to(t) },
            Drag::Trim(end) => if let Some(t) = self.timeline_time(x) { self.trim_set(end, t) },
            Drag::Volume => self.volume_at(x),
            Drag::Item { from, y: y0, moved } => { self.drag = Drag::Item { from, y: y0, moved: moved || (y - y0).abs() > 5.0 }; self.dirty = true; }
            Drag::None => {
                let h = self.hit(x, y);
                let changed = self.hot != h;
                self.set_hot(h);
                if h == Some(Hit::Timeline) { self.dirty = true; }
                if let Some(Hit::MenuRow(k) | Hit::MenuMinus(k) | Hit::MenuPlus(k) | Hit::MenuValue(k)) = h {
                    let (level, i) = menu_slot(k);
                    // O caminho até o submenu sob o ponteiro continua destacado.
                    for l in 1..=level.min(self.menu.len().saturating_sub(1)) { self.menu[l - 1].select = Some(self.menu[l].from); }
                    if let Some(m) = self.menu.get_mut(level).filter(|m| m.select != Some(i) || changed) {
                        m.select = Some(i);
                        self.menu_hover = k;
                        self.timer(T_SUBMENU, 160);
                    }
                }
            }
        }
    }
    pub fn mouse_leave(&mut self) {
        self.set_hot(None);
        self.mouse = (-1.0, -1.0);
    }
    pub fn timeline_time(&self, x: f32) -> Option<f64> {
        let r = self.rect_of(Hit::Timeline)?;
        let d = self.media.as_ref()?.duration;
        (d > 0.0).then(|| ((x - r.x) / r.w).clamp(0.0, 1.0) as f64 * d)
    }
    fn volume_at(&mut self, x: f32) {
        if let Some(r) = self.rect_of(Hit::Volume) {
            let max = if self.settings.amplify { 200.0 } else { 100.0 };
            self.set_volume(((x - r.x - 6.0) / (r.w - 12.0)).clamp(0.0, 1.0) as f64 * max);
        }
    }
    pub fn mouse_down(&mut self, x: f32, y: f32) {
        self.show_controls();
        let h = self.hit(x, y);
        self.tip = None;
        self.pressed = h;
        self.dirty = true;
        if !self.menu.is_empty() && !matches!(h, Some(Hit::MenuPanel(_) | Hit::MenuRow(_) | Hit::MenuMinus(_) | Hit::MenuPlus(_) | Hit::MenuValue(_))) {
            self.close_menu();
            // O clique fora apenas fecha o menu, salvo quando já aciona outro controle.
            if h.is_none() || matches!(h, Some(Hit::Subs | Hit::Audio | Hit::Settings | Hit::More)) { self.pressed = None; return; }
        }
        self.effects.push(Effect::Capture(true));
        match h {
            None | Some(Hit::Title) => self.drag = Drag::Pending(x, y),
            Some(Hit::Timeline) => { self.drag = Drag::Timeline; self.scrub_start(); if let Some(t) = self.timeline_time(x) { self.scrub_to(t) } }
            Some(Hit::TrimStart) => self.drag = Drag::Trim(false),
            Some(Hit::TrimEnd) => self.drag = Drag::Trim(true),
            Some(Hit::Volume) => { self.drag = Drag::Volume; self.volume_at(x) }
            Some(Hit::ListRow(i)) => self.drag = Drag::Item { from: i, y, moved: false },
            _ => {}
        }
    }
    pub fn mouse_up(&mut self, x: f32, y: f32) {
        self.effects.push(Effect::Capture(false));
        let (drag, pressed) = (std::mem::replace(&mut self.drag, Drag::None), self.pressed.take());
        self.dirty = true;
        match drag {
            Drag::Timeline => { let t = self.timeline_time(x); return self.scrub_end(t); }
            Drag::Trim(end) => { if let Some(t) = &mut self.trim { t.end = end; } return; }
            Drag::Volume => return self.save_settings(),
            Drag::Item { from, moved: true, .. } => { let to = self.list_index_at(y); return self.list.move_item(from, to); }
            _ => {}
        }
        let h = self.hit(x, y);
        if h.is_none() || h != pressed { return; }
        let anchor = self.rect_of(h.unwrap()).map_or((x, y), |r| (r.cx(), r.y));
        match h.unwrap() {
            Hit::Pin => self.run(Cmd::Pin),
            Hit::Min => self.run(Cmd::Minimize),
            Hit::Max => self.run(Cmd::Maximize),
            Hit::Close => self.run(Cmd::Close),
            Hit::Play => self.run(Cmd::PlayPause),
            Hit::Previous => self.run(Cmd::Previous),
            Hit::Next => self.run(Cmd::Next),
            Hit::Back => self.run(Cmd::Seek(-10.0)),
            Hit::Forward => self.run(Cmd::Seek(10.0)),
            Hit::Mute => self.run(Cmd::Mute),
            Hit::Pip | Hit::PipRestore => self.run(Cmd::Pip),
            Hit::Full => self.run(Cmd::Fullscreen),
            Hit::Subs => self.open_menu(Page::Subs, anchor, true),
            Hit::Audio => self.open_menu(Page::Audio, anchor, true),
            Hit::Settings => self.open_menu(Page::Settings, anchor, true),
            Hit::More => self.open_menu(Page::More, anchor, true),
            Hit::Trim => self.run(Cmd::Trim),
            Hit::TrimCancel => self.trim_cancel(),
            Hit::TrimSave => self.trim_save(),
            Hit::ExportCancel => self.export_cancel(),
            Hit::OpenButton => self.run(Cmd::Open),
            Hit::RecentButton => self.open_menu(Page::Recent, (anchor.0 - 140.0, anchor.1 + 32.0), false),
            Hit::MenuRow(i) => self.menu_row(i),
            Hit::MenuMinus(i) => self.menu_step(i, -1),
            Hit::MenuPlus(i) => self.menu_step(i, 1),
            Hit::MenuValue(k) => if let Some(Row::Step { param, .. }) = self.menu.get(menu_slot(k).0).and_then(|m| m.rows.get(menu_slot(k).1)) {
                if App::param_editable(*param) { self.edit = Some((*param, String::new())) }
            },
            Hit::ListRow(i) => { self.list.current = Some(i); self.load_current(None); }
            Hit::ListRemove(i) => if self.list.remove(i) { self.load_current(None) },
            Hit::ListAdd => self.run(Cmd::AddFiles),
            Hit::ListClear => { self.list.set(vec![], 0); if self.media.is_some() { self.stop() } }
            Hit::ListClose => self.toggle_list(),
            Hit::Title | Hit::Bar | Hit::Timeline | Hit::Volume | Hit::MenuPanel(_) | Hit::ListPanel | Hit::TrimStart | Hit::TrimEnd => {}
        }
    }
    pub fn double_click(&mut self, x: f32, y: f32) {
        match self.hit(x, y) {
            None if self.pip => self.run(Cmd::Pip),
            None => { self.drag = Drag::None; self.run(Cmd::Fullscreen) }
            // Cliques rápidos em sequência contam como cliques comuns.
            Some(_) => self.mouse_down(x, y),
        }
    }
    pub fn right_click(&mut self, x: f32, y: f32) {
        if self.pip { return; }
        match self.hit(x, y) {
            None | Some(Hit::Title | Hit::Bar) => self.open_menu(Page::Root, (x, y), false),
            _ => {}
        }
    }
    pub fn wheel(&mut self, x: f32, y: f32, notches: f32) {
        self.dirty = true;
        match self.hit(x, y) {
            Some(Hit::MenuPanel(k) | Hit::MenuRow(k) | Hit::MenuMinus(k) | Hit::MenuPlus(k) | Hit::MenuValue(k)) => if let Some(m) = self.menu.get_mut(menu_slot(k).0) { m.scroll = (m.scroll - notches * 64.0).max(0.0) },
            Some(Hit::ListPanel | Hit::ListRow(_) | Hit::ListRemove(_)) => self.list_scroll = (self.list_scroll - notches * 108.0).max(0.0),
            _ if self.media.is_some() => self.run(Cmd::Volume(5.0 * notches as f64)),
            _ => {}
        }
    }
    /// Miniatura sob o cursor, quando o recurso está ligado.
    pub fn thumbnail(&mut self, t: f64) -> Option<(u64, Arc<crate::gfx::Pixels>)> {
        if !self.settings.thumbnails { return None; }
        let step = (self.media.as_ref()?.duration / 150.0).max(2.0);
        self.frame_at(((t / step).floor() * step) as i64)
    }
    pub fn frame_at(&mut self, second: i64) -> Option<(u64, Arc<crate::gfx::Pixels>)> {
        let m = self.media.as_ref().filter(|m| m.size.0 > 0.0 && files::has_ext(&m.path, files::VIDEO))?;
        let key = crate::thumbs::Key { path: m.path.clone(), second };
        let aspect = m.size.0 / m.size.1;
        let hwnd = self.hwnd.0 as usize;
        let dll = &self.dll;
        self.thumbs.get_or_insert_with(|| Thumbs::new(dll.clone(), move || crate::window::post(hwnd, crate::window::WM_APP_REDRAW, 0))).get(key, aspect)
    }
    pub fn animating(&self) -> bool {
        !self.controls.done() || !self.toast_anim.done() || !self.list_open.done() || !self.drop_hover.done()
            || self.menu.iter().any(|m| !m.open.done()) || self.glow.values().any(|a| !a.done())
    }
    pub fn shutdown(&mut self) {
        if let Some(e) = self.engine.as_ref().filter(|_| self.log_file.is_some()) {
            let n = |k| e.mpv.get(k).ok().and_then(|v| v.i64()).unwrap_or(0);
            self.log(&format!("quadros descartados: {} saída, {} decodificação; {}", n("frame-drop-count"), n("decoder-frame-drop-count"), e.mpv.get("hwdec-current").ok().and_then(|v| v.str().map(str::to_string)).unwrap_or_default()));
        }
        self.export = None;
        self.save_position();
        self.save_settings();
        // Daqui em diante só há recursos a liberar. Se um driver travar, o processo não pode ficar para trás.
        std::thread::spawn(|| {
            std::thread::sleep(std::time::Duration::from_secs(4));
            unsafe { let _ = windows::Win32::System::Threading::TerminateProcess(windows::Win32::System::Threading::GetCurrentProcess(), 0); }
        });
        self.media = None;
        self.thumbs = None;
        // A thread de vídeo (e o contexto de renderização) termina antes do núcleo do mpv.
        self.engine = None;
        self.painter = None;
    }
}

fn shortcut(ctrl: bool, alt: bool, shift: bool, vk: VIRTUAL_KEY) -> Option<Cmd> {
    Some(match (ctrl, alt, shift, vk) {
        (true, true, _, VK_R) => Cmd::SubDelayReset,
        (_, true, ..) => return None,
        (true, _, true, VK_O) => Cmd::OpenFolder,
        (true, _, _, VK_O) => Cmd::Open,
        (true, _, _, VK_RIGHT) => Cmd::Seek(30.0),
        (true, _, _, VK_LEFT) => Cmd::Seek(-30.0),
        (true, _, _, VK_G) => Cmd::AudioDelay(-0.05),
        (true, _, _, VK_H) => Cmd::AudioDelay(0.05),
        (true, _, _, VK_S) => Cmd::Stop,
        (true, _, _, VK_I) => Cmd::Stats,
        (true, _, _, VK_T) => Cmd::Pin,
        (true, ..) => return None,
        (.., VK_SPACE | VK_K | VK_MEDIA_PLAY_PAUSE) => Cmd::PlayPause,
        (.., VK_F | VK_F11) => Cmd::Fullscreen,
        (.., VK_ESCAPE) => Cmd::Escape,
        (.., VK_RIGHT) => Cmd::Seek(5.0),
        (.., VK_LEFT) => Cmd::Seek(-5.0),
        (.., VK_J) => Cmd::Seek(-10.0),
        (.., VK_L) => Cmd::Seek(10.0),
        (.., VK_UP) => Cmd::Volume(5.0),
        (.., VK_DOWN) => Cmd::Volume(-5.0),
        (.., VK_M) => Cmd::Mute,
        (.., VK_V) => Cmd::SubToggle,
        (.., VK_B) => Cmd::AudioCycle,
        (.., VK_C) => Cmd::SubCycle,
        (.., s, VK_G) => Cmd::SubDelay(if s { -0.5 } else { -0.1 }),
        (.., s, VK_H) => Cmd::SubDelay(if s { 0.5 } else { 0.1 }),
        (.., VK_BACK) => Cmd::SpeedReset,
        (.., VK_HOME) => Cmd::Restart,
        (.., VK_N | VK_MEDIA_NEXT_TRACK) => Cmd::Next,
        (.., VK_Z | VK_MEDIA_PREV_TRACK) => Cmd::Previous,
        (.., VK_NEXT) => Cmd::Chapter(true),
        (.., VK_PRIOR) => Cmd::Chapter(false),
        (.., VK_P) => Cmd::Playlist,
        (.., VK_I) => Cmd::Pip,
        (.., VK_R) => Cmd::AbLoop,
        (.., VK_S) => Cmd::Screenshot,
        (.., VK_T) => Cmd::Trim,
        (.., VK_TAB) => Cmd::HideUi,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn specified_shortcuts() {
        let n = |vk| shortcut(false, false, false, vk);
        for (vk, c) in [(VK_SPACE, Cmd::PlayPause), (VK_K, Cmd::PlayPause), (VK_F, Cmd::Fullscreen), (VK_F11, Cmd::Fullscreen), (VK_ESCAPE, Cmd::Escape),
            (VK_RIGHT, Cmd::Seek(5.0)), (VK_LEFT, Cmd::Seek(-5.0)), (VK_J, Cmd::Seek(-10.0)), (VK_L, Cmd::Seek(10.0)), (VK_UP, Cmd::Volume(5.0)), (VK_DOWN, Cmd::Volume(-5.0)),
            (VK_M, Cmd::Mute), (VK_V, Cmd::SubToggle), (VK_B, Cmd::AudioCycle), (VK_C, Cmd::SubCycle), (VK_G, Cmd::SubDelay(-0.1)), (VK_H, Cmd::SubDelay(0.1)), (VK_BACK, Cmd::SpeedReset)] {
            assert_eq!(n(vk), Some(c), "{vk:?}");
        }
        assert_eq!(shortcut(true, false, false, VK_RIGHT), Some(Cmd::Seek(30.0)));
        assert_eq!(shortcut(true, false, false, VK_LEFT), Some(Cmd::Seek(-30.0)));
        assert_eq!(shortcut(false, false, true, VK_G), Some(Cmd::SubDelay(-0.5)));
        assert_eq!(shortcut(false, false, true, VK_H), Some(Cmd::SubDelay(0.5)));
        assert_eq!(shortcut(true, true, false, VK_R), Some(Cmd::SubDelayReset));
        // Alt+F4 e afins seguem para o Windows.
        assert_eq!(shortcut(false, true, false, VK_F4), None);
    }
    #[test]
    fn animation_eases_and_settles() {
        let mut a = Anim::at(0.0);
        a.go(1.0, 0);
        assert!(a.done() && a.get() == 1.0);
        a.go(0.0, 60_000);
        assert!(!a.done() && a.get() > 0.9);
    }
}
