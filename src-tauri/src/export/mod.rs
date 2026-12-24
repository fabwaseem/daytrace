// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Timesheet files. Every format is built from the same `Report`, so the totals
//! always agree with the screen.

mod pdf;

use rust_xlsxwriter::{Color, Format, FormatAlign, FormatBorder, Workbook, Worksheet, XlsxError};

use serde::{Deserialize, Serialize};

use crate::core::reports::{Money, Report, decimals, format_hm, format_minor};
use crate::error::{AppError, Result};

pub use pdf::to_pdf;

const HOUR_MS: f64 = 3_600_000.0;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Heading {
    pub business: String,
    pub details: String,
    /// Empty when the sheet covers several clients.
    pub client: String,
    pub client_details: String,
    pub period: String,
}

/// What the person sending the sheet decides about it.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SheetOptions {
    pub reference: String,
    pub message: String,
    pub rates: bool,
    pub notes: bool,
    pub days: bool,
}

impl Default for SheetOptions {
    fn default() -> Self {
        Self {
            reference: String::new(),
            message: String::new(),
            rates: true,
            notes: true,
            days: true,
        }
    }
}

pub struct ProjectSum {
    pub project: String,
    pub client: String,
    pub color: String,
    pub ms: i64,
    pub amounts: Vec<Money>,
}

/// Totals by project, the longest first.
pub fn by_project(r: &Report) -> Vec<ProjectSum> {
    let mut sums: Vec<(i64, ProjectSum)> = Vec::new();
    for l in &r.lines {
        let at = sums.iter().position(|(id, _)| *id == l.project_id).unwrap_or_else(|| {
            sums.push((
                l.project_id,
                ProjectSum {
                    project: l.project.clone(),
                    client: l.client.clone(),
                    color: l.color.clone(),
                    ms: 0,
                    amounts: Vec::new(),
                },
            ));
            sums.len() - 1
        });
        let sum = &mut sums[at].1;
        sum.ms += l.ms;
        if !l.billable {
            continue;
        }
        match sum.amounts.iter_mut().find(|m| m.currency == l.currency) {
            Some(m) => m.minor += l.amount_minor,
            None => sum.amounts.push(Money {
                currency: l.currency.clone(),
                minor: l.amount_minor,
            }),
        }
    }
    let mut out: Vec<ProjectSum> = sums.into_iter().map(|(_, s)| s).collect();
    out.sort_by_key(|s| std::cmp::Reverse(s.ms));
    out
}

/// `1234567` in EUR becomes `12,345.67`. For people, not for CSV.
pub fn grouped(minor: i64, currency: &str) -> String {
    let plain = format_minor(minor, currency);
    let (whole, rest) = plain.find('.').map_or((plain.as_str(), ""), |i| plain.split_at(i));
    let (sign, digits) = whole.strip_prefix('-').map_or(("", whole), |d| ("-", d));
    let mut out = String::from(sign);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out + rest
}

/// Text that a spreadsheet would run as a formula gets an apostrophe in front.
fn inert(s: &str) -> String {
    if s.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        format!("'{s}")
    } else {
        s.to_string()
    }
}

pub fn to_csv(r: &Report) -> Result<Vec<u8>> {
    let fail = |e: csv::Error| AppError::Export(e.to_string());
    // The mark makes Excel read accents correctly.
    let mut w = csv::Writer::from_writer(b"\xEF\xBB\xBF".to_vec());
    w.write_record([
        "Date", "Client", "Project", "Task", "Notes", "Billable", "Hours", "Duration",
        "Measured duration", "Hourly rate", "Amount", "Currency",
    ])
    .map_err(fail)?;
    for l in &r.lines {
        let hundredths = (l.ms * 100 + 1_800_000) / 3_600_000;
        w.write_record([
            l.date.clone(),
            inert(&l.client),
            inert(&l.project),
            inert(&l.task),
            inert(&l.notes),
            if l.billable { "yes" } else { "no" }.into(),
            format!("{}.{:02}", hundredths / 100, hundredths % 100),
            format_hm(l.ms),
            format_hm(l.exact_ms),
            if l.billable {
                format_minor(l.rate_minor, &l.currency)
            } else {
                String::new()
            },
            if l.billable {
                format_minor(l.amount_minor, &l.currency)
            } else {
                String::new()
            },
            l.currency.clone(),
        ])
        .map_err(fail)?;
    }
    w.into_inner().map_err(|e| AppError::Export(e.to_string()))
}

pub fn to_xlsx(r: &Report, h: &Heading) -> Result<Vec<u8>> {
    build_xlsx(r, h).map_err(|e| AppError::Export(e.to_string()))
}

#[allow(clippy::cast_precision_loss)] // Amounts are far below 2^53.
fn build_xlsx(r: &Report, h: &Heading) -> std::result::Result<Vec<u8>, XlsxError> {
    let mut book = Workbook::new();
    let sheet: &mut Worksheet = book.add_worksheet();
    sheet.set_name("Timesheet")?;
    let title = Format::new().set_bold().set_font_size(16);
    let head = Format::new()
        .set_bold()
        .set_background_color(Color::RGB(0xDD_E9EC))
        .set_border_bottom(FormatBorder::Thin);
    let hours = Format::new().set_num_format("0.00");
    let total = Format::new().set_bold().set_border_top(FormatBorder::Thin);
    let total_hours = total.clone().set_num_format("0.00");
    let date = Format::new().set_num_format("yyyy-mm-dd").set_align(FormatAlign::Left);

    let name = if h.client.is_empty() {
        "Timesheet".to_string()
    } else {
        format!("Timesheet for {}", h.client)
    };
    sheet.write_string_with_format(0, 0, &name, &title)?;
    sheet.write_string(1, 0, &h.period)?;
    if !h.business.is_empty() {
        sheet.write_string(2, 0, &h.business)?;
    }
    let cols = [
        ("Date", 12.0),
        ("Client", 22.0),
        ("Project", 24.0),
        ("Task", 18.0),
        ("Notes", 44.0),
        ("Billable", 9.0),
        ("Hours", 9.0),
        ("Rate", 11.0),
        ("Amount", 12.0),
        ("Currency", 10.0),
    ];
    let top = 4;
    for (c, (name, width)) in (0u16..).zip(cols) {
        sheet.write_string_with_format(top, c, name, &head)?;
        sheet.set_column_width(c, width)?;
    }
    sheet.set_freeze_panes(top + 1, 0)?;

    let mut row = top + 1;
    for l in &r.lines {
        let day = rust_xlsxwriter::ExcelDateTime::parse_from_str(&l.date)?;
        sheet.write_datetime_with_format(row, 0, &day, &date)?;
        // Written as text cells, so nothing is ever run as a formula.
        sheet.write_string(row, 1, &l.client)?;
        sheet.write_string(row, 2, &l.project)?;
        sheet.write_string(row, 3, &l.task)?;
        sheet.write_string(row, 4, &l.notes)?;
        sheet.write_string(row, 5, if l.billable { "yes" } else { "no" })?;
        sheet.write_number_with_format(row, 6, l.ms as f64 / HOUR_MS, &hours)?;
        if l.billable {
            let unit = unit(&l.currency);
            let money = Format::new().set_num_format(money_format(&l.currency));
            sheet.write_number_with_format(row, 7, l.rate_minor as f64 / unit, &money)?;
            sheet.write_number_with_format(row, 8, l.amount_minor as f64 / unit, &money)?;
            sheet.write_string(row, 9, &l.currency)?;
        }
        row += 1;
    }
    sheet.write_string_with_format(row, 0, "Total", &total)?;
    for c in 1..=9 {
        sheet.write_blank(row, c, &total)?;
    }
    sheet.write_number_with_format(row, 6, r.total_ms as f64 / HOUR_MS, &total_hours)?;
    let last = row;
    for m in &r.amounts {
        sheet.write_number_with_format(
            row,
            8,
            m.minor as f64 / unit(&m.currency),
            &total.clone().set_num_format(money_format(&m.currency)),
        )?;
        sheet.write_string_with_format(row, 9, &m.currency, &total)?;
        row += 1;
    }
    if last > top + 1 {
        sheet.autofilter(top, 0, last - 1, 9)?;
    }
    sheet.set_landscape();
    sheet.set_print_fit_to_pages(1, 0);
    sheet.set_repeat_rows(top, top)?;

    let sums = book.add_worksheet();
    sums.set_name("By project")?;
    for (c, (name, width)) in
        (0u16..).zip([("Project", 30.0), ("Client", 26.0), ("Hours", 10.0), ("Amount", 14.0), ("Currency", 10.0)])
    {
        sums.write_string_with_format(0, c, name, &head)?;
        sums.set_column_width(c, width)?;
    }
    let mut row = 1;
    for p in by_project(r) {
        sums.write_string(row, 0, &p.project)?;
        sums.write_string(row, 1, &p.client)?;
        sums.write_number_with_format(row, 2, p.ms as f64 / HOUR_MS, &hours)?;
        for m in &p.amounts {
            let f = Format::new().set_num_format(money_format(&m.currency));
            sums.write_number_with_format(row, 3, m.minor as f64 / unit(&m.currency), &f)?;
            sums.write_string(row, 4, &m.currency)?;
            row += 1;
        }
        row += u32::from(p.amounts.is_empty());
    }
    book.save_to_buffer()
}

fn unit(currency: &str) -> f64 {
    10f64.powi(i32::try_from(decimals(currency)).unwrap_or(2))
}

fn money_format(currency: &str) -> &'static str {
    match decimals(currency) {
        0 => "#,##0",
        3 => "#,##0.000",
        _ => "#,##0.00",
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::core::reports::{Line, Money};

    pub fn sample(lines: usize) -> Report {
        let line = |i: usize| Line {
            date: format!("2026-05-{:02}", 1 + i * 28 / lines.max(1)),
            project_id: i64::from(i.is_multiple_of(3)),
            project: if i.is_multiple_of(3) { "Booking site" } else { "Brand refresh" }.into(),
            color: if i.is_multiple_of(3) { "azurite" } else { "ochre" }.into(),
            client_id: Some(1),
            client: "Harbour & Finch, Łódź".into(),
            task_id: None,
            task: "Build".into(),
            notes: "=1+1 \"quoted\", naïve façade Ωμέγα; a rather long note that has to wrap onto a second line in the printed timesheet".into(),
            billable: i % 5 != 4,
            exact_ms: 5_000_000,
            ms: 5_400_000,
            rate_minor: 9_000,
            amount_minor: if i % 5 == 4 { 0 } else { 13_500 },
            currency: "EUR".into(),
        };
        let lines: Vec<Line> = (0..lines).map(line).collect();
        Report {
            from: "2026-05-01".into(),
            to: "2026-05-31".into(),
            total_ms: lines.iter().map(|l| l.ms).sum(),
            billable_ms: lines.iter().filter(|l| l.billable).map(|l| l.ms).sum(),
            exact_ms: lines.iter().map(|l| l.exact_ms).sum(),
            amounts: vec![Money {
                currency: "EUR".into(),
                minor: lines.iter().map(|l| l.amount_minor).sum(),
            }],
            lines,
        }
    }

    pub fn heading() -> Heading {
        Heading {
            business: "Mara Lind Consulting".into(),
            details: "Quay 4, 9000 Ghent\nVAT BE 0000.000.000".into(),
            client: "Harbour & Finch".into(),
            client_details: "Accounts, 12 Dock Street".into(),
            period: "1 May 2026 to 31 May 2026".into(),
        }
    }

    pub fn options() -> SheetOptions {
        SheetOptions {
            reference: "PO 4471".into(),
            message: "Thank you for the quick feedback on the booking form this month.".into(),
            ..SheetOptions::default()
        }
    }

    #[test]
    fn amounts_are_grouped_for_reading() {
        for (minor, cur, text) in [
            (1_234_567, "EUR", "12,345.67"),
            (-100_000, "EUR", "-1,000.00"),
            (99, "EUR", "0.99"),
            (1_000_000, "JPY", "1,000,000"),
            (999_999, "KWD", "999.999"),
        ] {
            assert_eq!(grouped(minor, cur), text);
        }
    }

    #[test]
    fn projects_add_up_to_the_report() {
        let r = sample(37);
        let sums = by_project(&r);
        assert_eq!(sums.iter().map(|s| s.ms).sum::<i64>(), r.total_ms);
        let minor: i64 = sums.iter().flat_map(|s| &s.amounts).map(|m| m.minor).sum();
        assert_eq!(minor, r.amounts[0].minor);
    }

    #[test]
    fn csv_reads_back_and_cannot_run_formulas() {
        let bytes = to_csv(&sample(3)).unwrap();
        let mut r = csv::Reader::from_reader(&bytes[3..]);
        let rows: Vec<csv::StringRecord> = r.records().map(|r| r.unwrap()).collect();
        assert_eq!(rows.len(), 3);
        assert_eq!(&rows[0][1], "Harbour & Finch, Łódź");
        assert!(rows[0][4].starts_with("'=1+1"));
        assert_eq!((&rows[0][6], &rows[0][7], &rows[0][10]), ("1.50", "1:30", "135.00"));
    }

    #[test]
    fn xlsx_is_a_workbook() {
        let bytes = to_xlsx(&sample(40), &heading()).unwrap();
        assert!(bytes.starts_with(b"PK"));
        assert!(to_xlsx(&sample(0), &heading()).is_ok());
    }
}
