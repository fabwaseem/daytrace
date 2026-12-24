// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! The printed timesheet, made to be sent to a client: letterhead, headline
//! figures, totals by project, then every day. A4.

use krilla::Document;
use krilla::color::rgb;
use krilla::metadata::Metadata;
use krilla::geom::{PathBuilder, Point, Rect};
use krilla::num::NormalizedF32;
use krilla::page::PageSettings;
use krilla::paint::{Fill, FillRule};
use krilla::surface::Surface;
use krilla::text::{Font, TextDirection};

use super::{Heading, SheetOptions, by_project, grouped};
use crate::core::reports::{Line, Report, format_hm};
use crate::error::{AppError, Result};

const W: f32 = 595.28;
const H: f32 = 841.89;
const LEFT: f32 = 48.0;
const RIGHT: f32 = W - 48.0;
const BOTTOM: f32 = H - 56.0;
const INK: (u8, u8, u8) = (0x14, 0x2C, 0x36);
const SOFT: (u8, u8, u8) = (0x52, 0x68, 0x72);
const RULE: (u8, u8, u8) = (0xC2, 0xD0, 0xD5);

#[derive(Clone)]
struct Face {
    font: Font,
    widths: ttf_parser::Face<'static>,
}

impl Face {
    fn advance(&self, c: char, size: f32) -> Option<f32> {
        let f = &self.widths;
        let g = f.glyph_index(c)?;
        Some(f32::from(f.glyph_hor_advance(g)?) / f32::from(f.units_per_em()) * size)
    }
}

/// A style tries its fonts in order for each character, so names outside the
/// Latin alphabet still print.
struct Style(Vec<Face>);

impl Style {
    fn pick(&self, c: char, size: f32) -> (usize, f32) {
        self.0
            .iter()
            .enumerate()
            .find_map(|(i, f)| f.advance(c, size).map(|w| (i, w)))
            .unwrap_or((0, size * 0.5))
    }

    fn width(&self, text: &str, size: f32) -> f32 {
        text.chars().map(|c| self.pick(c, size).1).sum()
    }

    fn draw(&self, s: &mut Surface<'_>, x: f32, y: f32, size: f32, text: &str) {
        let mut run = String::new();
        let mut run_font = 0;
        let (mut at, mut run_x) = (x, x);
        let flush = |s: &mut Surface<'_>, run: &str, font: usize, x: f32| {
            if !run.is_empty() {
                s.draw_text(
                    Point::from_xy(x, y),
                    self.0[font].font.clone(),
                    size,
                    run,
                    false,
                    TextDirection::LeftToRight,
                );
            }
        };
        for c in text.chars() {
            let (f, w) = self.pick(c, size);
            if f != run_font {
                flush(s, &run, run_font, run_x);
                run.clear();
                run_font = f;
                run_x = at;
            }
            run.push(c);
            at += w;
        }
        flush(s, &run, run_font, run_x);
    }

    fn draw_right(&self, s: &mut Surface<'_>, right: f32, y: f32, size: f32, text: &str) {
        self.draw(s, right - self.width(text, size), y, size, text);
    }

    fn wrap(&self, text: &str, size: f32, width: f32) -> Vec<String> {
        let space = self.width(" ", size);
        let mut lines = vec![String::new()];
        let mut used = 0.0;
        for word in text.split_whitespace() {
            let w = self.width(word, size);
            let gap = if used > 0.0 { space } else { 0.0 };
            if used + gap + w > width && used > 0.0 {
                lines.push(String::new());
                used = 0.0;
            } else if used > 0.0 {
                push(&mut lines, ' ');
                used += space;
            }
            if w <= width {
                word.chars().for_each(|c| push(&mut lines, c));
                used += w;
                continue;
            }
            // A single word wider than the column is broken where it must be.
            for c in word.chars() {
                let w = self.pick(c, size).1;
                if used + w > width && used > 0.0 {
                    lines.push(String::new());
                    used = 0.0;
                }
                push(&mut lines, c);
                used += w;
            }
        }
        lines
    }
}

fn push(lines: &mut [String], c: char) {
    if let Some(l) = lines.last_mut() {
        l.push(c);
    }
}

struct Fonts {
    text: Style,
    strong: Style,
    title: Style,
}

fn face(data: &'static [u8]) -> Result<Face> {
    let damaged = || AppError::Export("a built-in font is damaged".into());
    Ok(Face {
        font: Font::new(data.into(), 0).ok_or_else(damaged)?,
        widths: ttf_parser::Face::parse(data, 0).map_err(|_| damaged())?,
    })
}

fn fonts() -> Result<Fonts> {
    macro_rules! font {
        ($n:literal) => {
            face(include_bytes!(concat!("../../fonts/", $n, ".ttf")))?
        };
    }
    let mut text = vec![font!("InstrumentSans-Regular"), font!("InstrumentSans-RegularExt")];
    let strong = vec![font!("InstrumentSans-SemiBold"), font!("InstrumentSans-SemiBoldExt")];
    let title = vec![font!("Spectral-Regular"), font!("Spectral-RegularExt")];
    // Greek, Cyrillic and others come from the font every Windows PC has.
    let system = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
    if let Ok(bytes) = std::fs::read(format!("{system}\\Fonts\\segoeui.ttf")) {
        // Kept for the rest of the program: exports are rare and the font is reused.
        static FALLBACK: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
        if let Ok(f) = face(FALLBACK.get_or_init(|| bytes)) {
            text.push(f);
        }
    }
    let mut strong = strong;
    strong.extend_from_slice(&text[2..]);
    let mut title = title;
    title.extend_from_slice(&text);
    Ok(Fonts {
        text: Style(text),
        strong: Style(strong),
        title: Style(title),
    })
}

fn ink(s: &mut Surface<'_>, c: (u8, u8, u8)) {
    s.set_fill(Some(Fill {
        paint: rgb::Color::new(c.0, c.1, c.2).into(),
        opacity: NormalizedF32::ONE,
        rule: FillRule::NonZero,
    }));
}

fn rule(s: &mut Surface<'_>, y: f32, thick: f32, c: (u8, u8, u8)) {
    ink(s, c);
    if let Some(r) = Rect::from_xywh(LEFT, y, RIGHT - LEFT, thick) {
        let mut p = PathBuilder::new();
        p.push_rect(r);
        if let Some(p) = p.finish() {
            s.draw_path(&p);
        }
    }
}

const SIZE: f32 = 8.5;
const LEADING: f32 = 11.5;
const X_FROM: f32 = RIGHT - 170.0;
const X_NOTES: f32 = LEFT + 156.0;

/// Where the figures end, which depends on what the client gets to see.
#[derive(Clone, Copy)]
struct Columns {
    hours: f32,
    rate: f32,
    money: bool,
}

impl Columns {
    fn new(money: bool) -> Self {
        Self {
            hours: if money { RIGHT - 124.0 } else { RIGHT },
            rate: RIGHT - 70.0,
            money,
        }
    }
}

/// Printed values of the light theme's project colours.
fn mineral(name: &str) -> (u8, u8, u8) {
    match name {
        "azurite" => (0x3F, 0x77, 0xD5),
        "malachite" => (0x06, 0x9E, 0x71),
        "ochre" => (0xB1, 0x7A, 0x0D),
        "rhodonite" => (0xA1, 0x2A, 0x4D),
        "lapis" => (0x3C, 0x4C, 0xAD),
        "carnelian" => (0xB4, 0x48, 0x05),
        "olivine" => (0x83, 0x87, 0x07),
        "amethyst" => (0x83, 0x53, 0xB6),
        "slate" => (0x04, 0x5E, 0x8C),
        _ => (0x07, 0x97, 0xAB),
    }
}

fn bar(s: &mut Surface<'_>, x: f32, y: f32, w: f32, h: f32, c: (u8, u8, u8)) {
    ink(s, c);
    if let Some(r) = Rect::from_xywh(x, y, w.max(0.6), h) {
        let mut p = PathBuilder::new();
        p.push_rect(r);
        if let Some(p) = p.finish() {
            s.draw_path(&p);
        }
    }
}

#[allow(clippy::cast_precision_loss)]
fn lines_high(n: usize) -> f32 {
    n as f32 * LEADING
}

struct Row {
    work: Vec<(bool, String)>,
    notes: Vec<String>,
    hours: String,
    rate: String,
    amount: String,
}

impl Row {
    fn new(l: &Line, f: &Fonts, o: &SheetOptions, cols: Columns, one_client: bool, code: bool) -> Self {
        let work_width = X_NOTES - LEFT - 14.0;
        let mut work: Vec<(bool, String)> = f
            .text
            .wrap(&l.project, SIZE, work_width)
            .into_iter()
            .map(|t| (true, t))
            .collect();
        let client = if one_client { "" } else { l.client.as_str() };
        let sub = [client, l.task.as_str()]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(", ");
        if !sub.is_empty() {
            work.extend(f.text.wrap(&sub, SIZE, work_width).into_iter().map(|t| (false, t)));
        }
        let notes = if o.notes && !l.notes.is_empty() {
            f.text.wrap(&l.notes, SIZE, cols.hours - X_NOTES - 38.0)
        } else {
            Vec::new()
        };
        Self {
            work,
            notes,
            hours: format_hm(l.ms),
            rate: if l.billable { format!("at {}", grouped(l.rate_minor, &l.currency)) } else { String::new() },
            amount: match (l.billable, code) {
                (false, _) => "Not billed".into(),
                (true, false) => grouped(l.amount_minor, &l.currency),
                (true, true) => format!("{} {}", grouped(l.amount_minor, &l.currency), l.currency),
            },
        }
    }
}

/// One block that must not be split across pages.
enum Item {
    Section(&'static str),
    ProjectHead,
    Project {
        name: Vec<String>,
        color: (u8, u8, u8),
        share: f32,
        hours: String,
        amount: String,
    },
    Totals,
    Day { name: String, hours: String },
    Line(Row),
}

impl Item {
    fn height(&self, r: &Report) -> f32 {
        match self {
            Self::Section(_) => 34.0,
            Self::ProjectHead => 17.0,
            Self::Project { name, .. } => lines_high(name.len()) + 14.0,
            Self::Totals => 26.0 + 14.0 * lines_high(r.amounts.len().saturating_sub(1)) / LEADING,
            Self::Day { .. } => 25.0,
            Self::Line(row) => lines_high(row.work.len().max(row.notes.len()).max(1)) + 6.0,
        }
    }

    /// Headings stay with what follows them.
    fn needs_next(&self) -> bool {
        matches!(self, Self::Section(_) | Self::ProjectHead | Self::Day { .. })
    }
}

fn day_name(iso: &str) -> String {
    iso.parse::<jiff::civil::Date>()
        .map_or_else(|_| iso.to_string(), |d| d.strftime("%A %-d %B %Y").to_string())
}

#[allow(clippy::cast_precision_loss)]
fn items(r: &Report, f: &Fonts, o: &SheetOptions, cols: Columns) -> Vec<Item> {
    let one_client = r.lines.iter().all(|l| l.client_id == r.lines[0].client_id);
    let code = r.amounts.len() > 1;
    let mut out = vec![Item::ProjectHead];
    for p in by_project(r) {
        let name = if one_client || p.client.is_empty() {
            p.project.clone()
        } else {
            format!("{}, {}", p.project, p.client)
        };
        out.push(Item::Project {
            name: f.text.wrap(&name, 9.5, 220.0),
            color: mineral(&p.color),
            share: if r.total_ms > 0 { p.ms as f32 / r.total_ms as f32 } else { 0.0 },
            hours: format_hm(p.ms),
            amount: if p.amounts.is_empty() {
                "Not billed".into()
            } else {
                p.amounts
                    .iter()
                    .map(|m| {
                        let n = grouped(m.minor, &m.currency);
                        if code { format!("{n} {}", m.currency) } else { n }
                    })
                    .collect::<Vec<_>>()
                    .join(" + ")
            },
        });
    }
    out.push(Item::Totals);
    if !o.days || r.lines.is_empty() {
        return out;
    }
    out.push(Item::Section("Day by day"));
    for day in r.lines.chunk_by(|a, b| a.date == b.date) {
        out.push(Item::Day {
            name: day_name(&day[0].date),
            hours: format_hm(day.iter().map(|l| l.ms).sum()),
        });
        out.extend(day.iter().map(|l| Item::Line(Row::new(l, f, o, cols, one_client, code))));
    }
    out
}

/// The letterhead and the headline figures. Returns where the table starts.
/// With no surface it only measures.
fn header(mut s: Option<&mut Surface<'_>>, f: &Fonts, r: &Report, h: &Heading, o: &SheetOptions) -> f32 {
    let mut put = |style: &Style, x: f32, y: f32, size: f32, c: (u8, u8, u8), text: &str| {
        if let Some(s) = s.as_deref_mut() {
            ink(s, c);
            style.draw(s, x, y, size, text);
        }
    };
    put(&f.title, LEFT, 74.0, 32.0, INK, "Timesheet");
    let mut right = 58.0;
    for l in f.strong.wrap(&h.business, 10.0, 170.0).iter().filter(|l| !l.is_empty()) {
        put(&f.strong, X_FROM, right, 10.0, INK, l);
        right += 13.0;
    }
    for l in h.details.lines().flat_map(|l| f.text.wrap(l, SIZE, 170.0)) {
        put(&f.text, X_FROM, right, SIZE, SOFT, &l);
        right += LEADING;
    }

    let top = right.max(84.0) + 26.0;
    let mut low = top + 14.0;
    if !h.client.is_empty() {
        put(&f.text, LEFT, top, SIZE, SOFT, "Prepared for");
        let mut y = top + 14.0;
        for l in f.strong.wrap(&h.client, 10.0, 180.0) {
            put(&f.strong, LEFT, y, 10.0, INK, &l);
            y += 13.0;
        }
        for l in h.client_details.lines().flat_map(|l| f.text.wrap(l, SIZE, 180.0)) {
            put(&f.text, LEFT, y, SIZE, SOFT, &l);
            y += LEADING;
        }
        low = low.max(y);
    }
    let x_period = if h.client.is_empty() { LEFT } else { LEFT + 196.0 };
    put(&f.text, x_period, top, SIZE, SOFT, "Period");
    let mut y = top + 14.0;
    for l in f.text.wrap(&h.period, 10.0, 125.0) {
        put(&f.text, x_period, y, 10.0, INK, &l);
        y += 13.0;
    }
    low = low.max(y);
    if !o.reference.trim().is_empty() {
        put(&f.text, X_FROM, top, SIZE, SOFT, "Reference");
        let mut y = top + 14.0;
        for l in f.text.wrap(&o.reference, 10.0, 170.0) {
            put(&f.text, X_FROM, y, 10.0, INK, &l);
            y += 13.0;
        }
        low = low.max(y);
    }

    let mut y = low + 34.0;
    let mut x = LEFT;
    let mut figures = vec![(format_hm(r.total_ms), "hours".to_string())];
    if o.rates {
        figures.extend(r.amounts.iter().map(|m| (grouped(m.minor, &m.currency), m.currency.clone())));
    }
    for (value, unit) in figures {
        let w = f.title.width(&value, 26.0);
        let all = w + 6.0 + f.text.width(&unit, 10.0) + 30.0;
        if x > LEFT && x + all > RIGHT {
            x = LEFT;
            y += 32.0;
        }
        put(&f.title, x, y, 26.0, INK, &value);
        put(&f.text, x + w + 6.0, y, 10.0, SOFT, &unit);
        x += all;
    }
    y += 12.0;
    for l in o.message.lines().take(12).flat_map(|l| f.text.wrap(l, 9.5, 420.0)) {
        y += 13.0;
        put(&f.text, LEFT, y, 9.5, INK, &l);
    }
    y + 22.0
}

fn draw(item: &Item, s: &mut Surface<'_>, y: f32, f: &Fonts, r: &Report, cols: Columns) {
    match item {
        Item::Section(name) => {
            ink(s, INK);
            f.title.draw(s, LEFT, y + 24.0, 15.0, name);
        }
        Item::ProjectHead => {
            ink(s, SOFT);
            f.text.draw(s, LEFT, y + 8.0, SIZE, "Project");
            f.text.draw_right(s, cols.hours, y + 8.0, SIZE, "Hours");
            if cols.money {
                let one = r.amounts.first().filter(|_| r.amounts.len() == 1);
                let head = one.map_or_else(|| "Amount".into(), |m| format!("Amount, {}", m.currency));
                f.text.draw_right(s, RIGHT, y + 8.0, SIZE, &head);
            }
            rule(s, y + 14.0, 0.9, INK);
        }
        Item::Project { name, color, share, hours, amount } => {
            let base = y + 13.0;
            bar(s, LEFT, base - 7.0, 7.0, 7.0, *color);
            ink(s, INK);
            for (i, l) in name.iter().enumerate() {
                f.text.draw(s, LEFT + 14.0, base + lines_high(i), 9.5, l);
            }
            f.text.draw_right(s, cols.hours, base, 9.5, hours);
            if cols.money {
                f.text.draw_right(s, RIGHT, base, 9.5, amount);
            }
            // The share of the whole, drawn to one scale.
            let from = LEFT + 250.0;
            if *share < 0.999 {
                bar(s, from, base - 5.5, (cols.hours - 50.0 - from) * share, 5.0, *color);
            }
            rule(s, y + item.height(r) - 6.0 + 4.0, 0.4, RULE);
        }
        Item::Totals => {
            rule(s, y - 2.0, 0.9, INK);
            ink(s, INK);
            let mut line = y + 13.0;
            f.strong.draw(s, LEFT, line, 10.0, "Total");
            f.strong.draw_right(s, cols.hours, line, 10.0, &format_hm(r.total_ms));
            if r.billable_ms != r.total_ms {
                let x = LEFT + f.strong.width("Total", 10.0) + 10.0;
                ink(s, SOFT);
                f.text.draw(s, x, line, SIZE, &format!("{} of it billable", format_hm(r.billable_ms)));
                ink(s, INK);
            }
            if cols.money {
                for m in &r.amounts {
                    let text = format!("{} {}", grouped(m.minor, &m.currency), m.currency);
                    f.strong.draw_right(s, RIGHT, line, 10.0, &text);
                    line += 14.0;
                }
            }
        }
        Item::Day { name, hours } => {
            ink(s, INK);
            f.strong.draw(s, LEFT, y + 15.0, 9.0, name);
            f.strong.draw_right(s, cols.hours, y + 15.0, 9.0, hours);
            rule(s, y + 20.0, 0.4, RULE);
        }
        Item::Line(row) => {
            let base = y + 9.0;
            for (i, (name, t)) in row.work.iter().enumerate() {
                ink(s, if *name { INK } else { SOFT });
                f.text.draw(s, LEFT, base + lines_high(i), SIZE, t);
            }
            ink(s, INK);
            for (i, t) in row.notes.iter().enumerate() {
                f.text.draw(s, X_NOTES, base + lines_high(i), SIZE, t);
            }
            f.text.draw_right(s, cols.hours, base, SIZE, &row.hours);
            if cols.money {
                ink(s, SOFT);
                f.text.draw_right(s, cols.rate, base, SIZE, &row.rate);
                ink(s, INK);
                f.text.draw_right(s, RIGHT, base, SIZE, &row.amount);
            }
        }
    }
}

pub fn to_pdf(r: &Report, h: &Heading, o: &SheetOptions) -> Result<Vec<u8>> {
    const NEXT_TOP: f32 = 62.0;
    if r.lines.is_empty() {
        return Err(AppError::invalid("There is no time in this report to print."));
    }
    let f = fonts()?;
    let cols = Columns::new(o.rates);
    let list = items(r, &f, o, cols);

    // Lay out first, so that every page can say how many there are.
    let first_top = header(None, &f, r, h, o);
    let mut pages: Vec<Vec<(f32, &Item)>> = vec![Vec::new()];
    let mut y = first_top;
    for (i, item) in list.iter().enumerate() {
        let mut need = item.height(r);
        let mut j = i;
        while list[j].needs_next() && j + 1 < list.len() {
            j += 1;
            need += list[j].height(r);
        }
        if y + need > BOTTOM && pages.last().is_some_and(|p| !p.is_empty()) {
            pages.push(Vec::new());
            y = NEXT_TOP;
        }
        if let Some(p) = pages.last_mut() {
            p.push((y, item));
        }
        y += item.height(r);
    }

    let mut doc = Document::new();
    let who = if h.client.is_empty() { &h.business } else { &h.client };
    let about = [who.as_str(), h.period.as_str()]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(", ");
    let mut meta = Metadata::new().title(format!("Timesheet, {about}")).creator("Daytrace".into());
    if !h.business.is_empty() {
        meta = meta.authors(vec![h.business.clone()]);
    }
    doc.set_metadata(meta);
    let count = pages.len();
    for (n, page_items) in pages.iter().enumerate() {
        let settings = PageSettings::from_wh(W, H)
            .ok_or_else(|| AppError::Export("bad page size".into()))?;
        let mut page = doc.start_page_with(settings);
        let mut s = page.surface();
        if n == 0 {
            header(Some(&mut s), &f, r, h, o);
        }
        for (y, item) in page_items {
            draw(item, &mut s, *y, &f, r, cols);
        }
        ink(&mut s, SOFT);
        if let Some(left) = f.text.wrap(&about, SIZE, 380.0).first() {
            f.text.draw(&mut s, LEFT, H - 32.0, SIZE, left);
        }
        f.text
            .draw_right(&mut s, RIGHT, H - 32.0, SIZE, &format!("Page {} of {count}", n + 1));
        s.finish();
        page.finish();
    }
    doc.finish().map_err(|e| AppError::Export(format!("{e:?}")))
}

#[cfg(test)]
mod tests {
    use super::super::tests::{heading, options, sample};
    use super::*;

    #[test]
    fn writes_one_and_many_pages() {
        assert!(to_pdf(&sample(0), &heading(), &options()).is_err());
        for n in [1, 12, 120] {
            let pdf = to_pdf(&sample(n), &heading(), &options()).unwrap();
            assert!(pdf.starts_with(b"%PDF-"));
            if let Ok(dir) = std::env::var("DAYTRACE_KEEP_PDF") {
                std::fs::write(format!("{dir}/timesheet-{n}.pdf"), &pdf).unwrap();
            }
        }
    }

    #[test]
    fn hours_only_and_very_long_texts_still_print() {
        let long = "Donaudampfschifffahrtsgesellschaftskapitän ".repeat(9);
        let h = Heading {
            business: long.clone(),
            details: "One\nTwo\nThree".into(),
            client: long.clone(),
            client_details: long.clone(),
            ..heading()
        };
        let o = SheetOptions {
            reference: long.clone(),
            message: long.repeat(4),
            rates: false,
            ..options()
        };
        let pdf = to_pdf(&sample(30), &h, &o).unwrap();
        assert!(pdf.len() > 1000);
        let o = SheetOptions { days: false, ..options() };
        assert!(to_pdf(&sample(30), &h, &o).unwrap().len() < pdf.len());
    }

    #[test]
    fn long_words_and_other_alphabets_fit_their_column() {
        let f = fonts().unwrap();
        for text in ["Donaudampfschifffahrtsgesellschaftskapitän".repeat(3), "Привет мир ".repeat(20)] {
            for line in f.text.wrap(&text, SIZE, 100.0) {
                assert!(f.text.width(&line, SIZE) <= 100.5, "{line}");
            }
        }
    }
}
