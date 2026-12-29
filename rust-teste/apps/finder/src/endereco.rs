//! Barra de endereço do Finder: mostra o caminho da pasta aberta no topo e deixa digitar outro caminho,
//! como a barra de endereço do Explorador do Windows.
#![allow(dead_code)]

use std::path::Path;

use comum::windows::Win32::Graphics::Direct2D::*;
use comum::windows::Win32::Graphics::DirectWrite::*;
use comum::windows::Win32::Storage::FileSystem::*;
use comum::windows::Win32::System::Diagnostics::Debug::MessageBeep;
use comum::windows::Win32::UI::Input::KeyboardAndMouse::SetCapture;
use comum::windows::Win32::UI::WindowsAndMessaging::MB_ICONWARNING;
use comum::*;

use crate::base::*;
use crate::desenho::*;
use crate::estado::*;
use crate::pasta::*;

/// altura da faixa da barra de endereço, entre a barra de ferramentas e o conteúdo
pub const ADDR_H: f32 = 36.0;
const FIELD_PAD: f32 = 4.0;
const SUGG_ROW_H: f32 = 24.0;
const MAX_SUGG: usize = 6;

/// a barra de endereço aparece quando a opção está ligada, nas janelas normais (no Abrir/Salvar, não)
pub fn bar_h() -> f32 {
    if s().pick.on || !s().addr_bar {
        0.0
    } else {
        ADDR_H
    }
}
/// liga ou desliga a barra de endereço e grava a opção
pub fn toggle() {
    s().addr_bar = !s().addr_bar;
    if !s().addr_bar {
        close();
    }
    crate::opcoes::save_options();
    crate::invalidate();
}
/// início do conteúdo abaixo da barra de ferramentas e da barra de endereço
pub fn top() -> f32 {
    s().lay.toolbar_h + bar_h()
}
fn row_rect() -> RectF {
    let (w_, _) = client_dip();
    let y = s().lay.toolbar_h;
    rf(s().lay.sidebar_w, y, w_, y + bar_h())
}
pub fn field_rect() -> RectF {
    let r = row_rect();
    rf(r.left + 12.0, r.top + FIELD_PAD, r.right - 12.0, r.bottom - FIELD_PAD)
}
fn sugg_rect() -> RectF {
    let f = field_rect();
    let n = s().addr_sugg.len() as f32;
    rf(f.left, f.bottom + 4.0, f.right, f.bottom + 4.0 + n * SUGG_ROW_H + 8.0)
}
pub fn is_open() -> bool {
    s().addr_open
}
/// o caminho mostrado quando não está editando
fn shown_path() -> String {
    if s().searching && !s().search_home.is_empty() {
        s().search_home.clone()
    } else if !s().folder.is_empty() {
        s().folder.clone()
    } else {
        current_title()
    }
}
/// texto que começa na pasta atual
fn edit_text() -> String {
    if s().searching && !s().search_home.is_empty() {
        s().search_home.clone()
    } else {
        s().folder.clone()
    }
}
/// se o caminho não cabe, guarda o começo e as últimas partes: "…\Users\giuli\Downloads"
fn fit_path(t: &str, max_w: f32, tf: &IDWriteTextFormat) -> String {
    if text_width(t, tf) <= max_w {
        return t.to_string();
    }
    let parts: Vec<&str> = t.split('\\').filter(|p| !p.is_empty()).collect();
    let mut out = String::new();
    for part in parts.iter().rev() {
        let cand = if out.is_empty() { (*part).to_string() } else { format!("{part}\\{out}") };
        let full = format!("…\\{cand}");
        if !out.is_empty() && text_width(&full, tf) > max_w {
            break;
        }
        out = cand;
        if text_width(&full, tf) > max_w {
            break;
        }
    }
    format!("…\\{out}")
}
/// abre o campo com o caminho atual selecionado (clique na barra ou Ctrl+L)
pub fn open() {
    if bar_h() == 0.0 {
        return;
    }
    if s().go_open {
        crate::painel::go_open(false);
    }
    if s().rename_idx >= 0 {
        crate::vistas::end_rename(true);
    }
    if s().search_focus {
        crate::acoes::focus_search(false);
    }
    s().view_opts = false;
    let cur = edit_text();
    s().addr_open = true;
    s().addr.set_text(&cur, true);
    s().addr_sugg.clear();
    s().addr_sel = -1;
    s().caret_on = true;
    crate::set_timer(crate::T_CARET, 530);
    crate::invalidate();
}
pub fn close() {
    if !s().addr_open {
        return;
    }
    s().addr_open = false;
    s().addr_sugg.clear();
    s().addr_sel = -1;
    crate::invalidate();
}
/// pastas que completam o que está digitado
fn refresh() {
    s().addr_sugg.clear();
    s().addr_sel = -1;
    let full = crate::painel::go_expand(&s().addr.string());
    if full.is_empty() {
        return;
    }
    let (mut dir, pre) = match full.rfind('\\') {
        Some(c) => (full[..=c].to_string(), full[c + 1..].to_lowercase()),
        None => (full.clone(), String::new()),
    };
    if dir.len() == 2 && dir.ends_with(':') {
        dir.push('\\');
    }
    let Ok(rd) = std::fs::read_dir(&dir) else { return };
    let mut names: Vec<String> = Vec::new();
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        let Ok(md) = e.metadata() else { continue };
        use std::os::windows::fs::MetadataExt;
        if !md.is_dir() || name.starts_with('.') || md.file_attributes() & FILE_ATTRIBUTE_HIDDEN.0 != 0 {
            continue;
        }
        if !name.to_lowercase().starts_with(&pre) {
            continue;
        }
        names.push(format!("{dir}{name}"));
    }
    names.sort_by_key(|n| n.to_lowercase());
    names.truncate(MAX_SUGG);
    s().addr_sugg = names;
}
fn accept() {
    let sel = s().addr_sel;
    let raw = if sel >= 0 && (sel as usize) < s().addr_sugg.len() {
        s().addr_sugg[sel as usize].clone()
    } else {
        let t = s().addr.string();
        let t = t.trim().trim_matches('"');
        crate::painel::go_expand(t)
    };
    let mut target = raw;
    while target.chars().count() > 3 && target.ends_with('\\') {
        target.pop();
    }
    let p = Path::new(&target);
    if target.is_empty() || !p.exists() {
        unsafe {
            let _ = MessageBeep(MB_ICONWARNING);
        }
        return;
    }
    close();
    if p.is_dir() {
        let mut dir = target;
        if dir.len() == 2 && dir.ends_with(':') {
            dir.push('\\');
        }
        navigate(&dir, true, "", false);
    } else {
        let k = target.rfind('\\').unwrap_or(0);
        let mut dir = target[..k].to_string();
        if dir.len() == 2 && dir.ends_with(':') {
            dir.push('\\');
        }
        navigate(&dir, true, &target[k + 1..], false);
    }
}
/// teclas com a barra em edição: true quando foram tratadas
pub fn key(vk: u16, shift: bool, ctrl: bool) -> bool {
    if !s().addr_open {
        return false;
    }
    match vk {
        0x1B => close(),
        0x0D => accept(),
        0x28 => {
            if !s().addr_sugg.is_empty() {
                let n = s().addr_sugg.len() as i32;
                s().addr_sel = if s().addr_sel < 0 { 0 } else { (s().addr_sel + 1).min(n - 1) };
                crate::invalidate();
            }
        }
        0x26 => {
            if s().addr_sel > 0 {
                s().addr_sel -= 1;
            } else if s().addr_sel == 0 {
                s().addr_sel = -1;
            }
            crate::invalidate();
        }
        0x09 => {
            if s().addr_sugg.is_empty() {
                refresh();
            }
            if !s().addr_sugg.is_empty() {
                let i = (if s().addr_sel >= 0 { s().addr_sel as usize } else { 0 }).min(s().addr_sugg.len() - 1);
                let t = format!("{}\\", s().addr_sugg[i]);
                s().addr.set_text(&t, false);
                let n = t.encode_utf16().count() as i32;
                s().addr.select(n, n);
                s().addr_sugg.clear();
                s().addr_sel = -1;
                refresh();
                crate::invalidate();
            }
        }
        _ => {
            if s().addr.on_key(vk, shift, ctrl) {
                s().addr_sugg.clear();
                s().addr_sel = -1;
                refresh();
                crate::invalidate();
            }
        }
    }
    true
}
pub fn char(c: u16) {
    if !s().addr_open {
        return;
    }
    s().addr.on_char(c);
    s().addr_sugg.clear();
    s().addr_sel = -1;
    refresh();
    crate::invalidate();
}
/// clique: true quando a barra de endereço tratou o clique
pub fn click(p: Ponto) -> bool {
    if bar_h() == 0.0 {
        return false;
    }
    if !s().addr_open {
        if r_in(&field_rect(), p) {
            open();
            return true;
        }
        return false;
    }
    let fr = field_rect();
    if r_in(&fr, p) {
        let tf = s().f.search.clone();
        s().addr.click(app2d::dw(), &tf, p, false);
        unsafe {
            let _ = SetCapture(s().hwnd);
        }
        crate::invalidate();
        return true;
    }
    if !s().addr_sugg.is_empty() {
        let sr = sugg_rect();
        if r_in(&sr, p) {
            let i = ((p.y - sr.top - 4.0) / SUGG_ROW_H).floor() as i32;
            if i >= 0 && (i as usize) < s().addr_sugg.len() {
                s().addr_sel = i;
                accept();
            }
            return true;
        }
    }
    close();
    false
}
fn r_in(r: &RectF, p: Ponto) -> bool {
    p.x >= r.left && p.x <= r.right && p.y >= r.top && p.y <= r.bottom
}
pub fn over_field(p: Ponto) -> bool {
    bar_h() > 0.0 && r_in(&field_rect(), p)
}
/// arrastar dentro do campo com o botão apertado estende a seleção do texto
pub fn drag(p: Ponto) {
    if !s().addr_open {
        return;
    }
    let tf = s().f.search.clone();
    s().addr.click(app2d::dw(), &tf, p, true);
    crate::invalidate();
}
pub unsafe fn draw(rt: &ID2D1RenderTarget, pal: &Palette, b: &ID2D1SolidColorBrush) {
    if bar_h() == 0.0 {
        return;
    }
    let row = row_rect();
    let dark = s().dark;
    let tahoe = s().tahoe;
    let leo = !tahoe && crate::leopard_theme();
    let s1 = !tahoe && crate::system1_theme();
    // fundo da faixa
    if leo || s1 {
        b.SetColor(&if dark { col(0.16, 0.16, 0.17, 1.0) } else if leo { col(0.86, 0.87, 0.88, 1.0) } else { col(1.0, 1.0, 1.0, 1.0) });
    } else {
        b.SetColor(&pal.content);
    }
    rt.FillRectangle(&row, b);
    if !tahoe && !s1 {
        b.SetColor(&if dark { col(1.0, 1.0, 1.0, 0.08) } else { col(0.0, 0.0, 0.0, 0.08) });
        rt.FillRectangle(&rf(row.left, row.bottom - 1.0, row.right, row.bottom), b);
    }
    let f = field_rect();
    let fg = if leo { col(0.1, 0.1, 0.1, 1.0) } else { pal.text };
    if tahoe {
        capsule(rt, b, f, dark);
    } else if leo {
        let rd = (f.bottom - f.top) / 2.0;
        if s().addr_open {
            stroke_rr(rt, b, inflate(f, 1.5), rd + 1.5, col(0.36, 0.6, 0.95, 0.75), 3.0);
        }
        fill_rr(rt, b, f, rd, col(1.0, 1.0, 1.0, 1.0));
        stroke_rr(rt, b, inflate(f, -0.5), rd - 0.5, col(0.0, 0.0, 0.0, 0.40), 1.0);
    } else if s1 {
        b.SetColor(&pal.text);
        rt.DrawRectangle(&f, b, 1.0, None);
    } else {
        let rd = 8.0;
        let fill = if s().addr_open { if dark { col(1.0, 1.0, 1.0, 0.11) } else { col(0.0, 0.0, 0.0, 0.06) } } else { pal.field };
        fill_rr(rt, b, f, rd, fill);
        stroke_rr(rt, b, inflate(f, -0.5), rd - 0.5, pal.line, 1.0);
    }
    if s().addr_open && !leo && !s1 {
        let rd = if tahoe { (f.bottom - f.top) / 2.0 } else { 8.0 };
        stroke_rr(rt, b, inflate(f, 1.5), rd + 1.5, col(pal.accent.r, pal.accent.g, pal.accent.b, 0.55), 3.0);
    }
    let bb = br(b);
    if s().addr_open {
        let tr = rf(f.left + 10.0, f.top, f.right - 10.0, f.bottom);
        let (sel_c, txt_c) = (col(pal.accent.r, pal.accent.g, pal.accent.b, 0.3), fg);
        if let (Ok(sel), Ok(txt)) = (rt.CreateSolidColorBrush(&sel_c, None), rt.CreateSolidColorBrush(&txt_c, None)) {
            let (sb, tb): (ID2D1Brush, ID2D1Brush) = (br(&sel), br(&txt));
            let tf = s().f.search.clone();
            let caret = s().caret_on;
            s().addr.draw(rt, app2d::dw(), &tf, tr, &tb, &sb, &tb, caret, false);
        }
    } else {
        let ir = rf(f.left + 9.0, f.top + 6.0, f.left + 25.0, f.bottom - 6.0);
        draw_folder(rt, ir, 0, b);
        let tr = rf(ir.right + 6.0, f.top, f.right - 10.0, f.bottom);
        let tf = s().f.search.clone();
        let cur = shown_path();
        let shown = fit_path(&cur, tr.right - tr.left, &tf);
        b.SetColor(&fg);
        text(rt, &shown, &tf, tr, &bb);
    }
    if s().addr_open && !s().addr_sugg.is_empty() {
        let sr = sugg_rect();
        let rad = if tahoe { 12.0 } else { 8.0 };
        fill_rr(rt, b, sr, rad, if dark { col(0.135, 0.14, 0.145, 0.98) } else { col(0.985, 0.985, 0.99, 0.99) });
        stroke_rr(rt, b, inflate(sr, -0.5), rad - 0.5, if dark { col(1.0, 1.0, 1.0, 0.12) } else { col(0.0, 0.0, 0.0, 0.14) }, 1.0);
        let (tf, tfb) = (s().f.addr_row.clone(), s().f.addr_row_b.clone());
        for (i, p) in s().addr_sugg.clone().iter().enumerate() {
            let y = sr.top + 4.0 + i as f32 * SUGG_ROW_H;
            let r = rf(sr.left + 4.0, y, sr.right - 4.0, y + SUGG_ROW_H);
            let on = i as i32 == s().addr_sel;
            if on {
                fill_rr(rt, b, r, 6.0, pal.accent);
            }
            let cut = p.rfind('\\').map(|k| k + 1).unwrap_or(0);
            let (head, tail) = p.split_at(cut);
            let x0 = r.left + 10.0;
            let maxw = r.right - 10.0 - x0;
            let (c_head, c_tail) = if on { (col(1.0, 1.0, 1.0, 0.82), col(1.0, 1.0, 1.0, 1.0)) } else { (pal.text2, pal.text) };
            let hw = text_width(head, &tf);
            if head.is_empty() || hw + text_width(tail, &tfb) > maxw {
                // caminho comprido: mostra a última parte (a pasta) e corta o resto pelo fim
                b.SetColor(&c_tail);
                text(rt, tail, &tfb, rf(x0, y, r.right - 10.0, y + SUGG_ROW_H), &bb);
            } else {
                b.SetColor(&c_head);
                text(rt, head, &tf, rf(x0, y, x0 + hw + 2.0, y + SUGG_ROW_H), &bb);
                b.SetColor(&c_tail);
                text(rt, tail, &tfb, rf(x0 + hw, y, r.right - 10.0, y + SUGG_ROW_H), &bb);
            }
        }
    }
}
