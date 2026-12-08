//! 書き出すブックの共通の書式と、概要・一覧・詳細の描画。
#![allow(dead_code)] // 共有モジュールを読むプラグインごとに使う部品が異なる。

use rust_xlsxwriter::{Format, FormatAlign, FormatBorder, Url, Workbook, Worksheet, XlsxError};
use std::collections::BTreeMap;

pub type Result<T> = std::result::Result<T, XlsxError>;

const INK: u32 = 0x142A3B;
const MUTED: u32 = 0x465D6B;
const PAPER: u32 = 0xF1F6F8;
const WHITE: u32 = 0xFFFFFF;
const LINK: u32 = 0x075B99;
// Excel にはシートごとにハイパーリンク数の上限もある。
const LIST_PAGE: u32 = 60_000;
const LINK_LIMIT: usize = 65_530;
const DETAIL_PAGE: u32 = 60_000;

#[derive(Clone)]
pub struct Jump {
    sheet: String,
    row: u32,
}

impl Jump {
    pub fn top(sheet: &str) -> Self {
        Self {
            sheet: sheet.into(),
            row: 0,
        }
    }

    fn url(&self, label: &str) -> Url {
        Url::new(format!(
            "internal:'{}'!A{}",
            self.sheet.replace('\'', "''"),
            self.row + 1
        ))
        .set_text(label)
    }
}

#[derive(Clone)]
pub enum Cell {
    Blank,
    Text(String),
    Number(f64, &'static str),
}

impl From<&str> for Cell {
    fn from(value: &str) -> Self {
        Self::Text(value.into())
    }
}

impl From<String> for Cell {
    fn from(value: String) -> Self {
        Self::Text(value)
    }
}

pub fn integer(n: usize) -> Cell {
    Cell::Number(n as f64, "#,##0")
}

pub fn decimal(n: f64) -> Cell {
    Cell::Number(n, "#,##0.0")
}

pub fn text_rows(values: Vec<String>) -> Vec<Cell> {
    values.into_iter().map(Cell::from).collect()
}

pub fn tally<'a>(keys: impl IntoIterator<Item = &'a str>) -> Vec<(String, usize)> {
    let mut counts = BTreeMap::new();
    for key in keys {
        *counts
            .entry(if key.is_empty() { "未記載" } else { key })
            .or_insert(0) += 1;
    }
    let mut rows: Vec<_> = counts
        .into_iter()
        .map(|(key, n)| (key.to_string(), n))
        .collect();
    rows.sort_by(|(a, x), (b, y)| y.cmp(x).then_with(|| a.cmp(b)));
    rows
}

pub fn json_text(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::Null => String::new(),
        serde_json::Value::String(s) => s.clone(),
        _ => serde_json::to_string_pretty(value).expect("JSON の値を整形できる"),
    }
}

pub fn fact(label: impl Into<String>, value: impl Into<String>) -> (String, String) {
    (label.into(), value.into())
}

#[derive(Clone, Copy)]
pub struct Theme(pub u32);

impl Theme {
    fn base() -> Format {
        Format::new()
            .set_font_size(11)
            .set_font_color(INK)
            .set_align(FormatAlign::VerticalCenter)
    }

    fn band(self, size: u8) -> Format {
        Self::base()
            .set_bold()
            .set_font_size(size)
            .set_font_color(WHITE)
            .set_background_color(self.0)
    }

    fn muted() -> Format {
        Self::base().set_font_color(MUTED).set_text_wrap()
    }

    fn link(background: u32) -> Format {
        Self::base()
            .set_font_color(LINK)
            .set_bold()
            .set_text_wrap()
            .set_background_color(background)
    }

    fn sheet(self, name: &str) -> Result<Worksheet> {
        let mut sheet = Worksheet::new();
        sheet
            .set_name(name)?
            .set_screen_gridlines(false)
            .set_tab_color(self.0)
            .set_default_row_height(19)
            .set_landscape()
            .set_print_fit_to_pages(1, 0);
        Ok(sheet)
    }
}

fn preview(value: &str, chars: usize) -> String {
    let mut prefix: String = value.chars().take(chars).collect();
    if prefix.len() < value.len() {
        prefix.push('…');
    }
    prefix
}

fn text_width(c: char) -> usize {
    if c.is_ascii() { 1 } else { 2 }
}

fn lines(value: &str, width: usize) -> usize {
    value
        .split('\n')
        .map(|s| {
            s.chars()
                .map(text_width)
                .sum::<usize>()
                .max(1)
                .div_ceil(width)
        })
        .sum()
}

fn needs_detail(value: &str, width: u16) -> bool {
    value.encode_utf16().count() > 32_767
        || value.matches('\n').count() > 253
        || lines(value, usize::from(width).saturating_sub(2).max(4)) > 26
}

fn chunks(value: &str, width: usize, max_lines: usize) -> Vec<&str> {
    let mut pieces = Vec::new();
    let mut start = 0;
    let mut line = 1;
    let mut column = 0;
    for (offset, ch) in value.char_indices() {
        if ch == '\n' || column + text_width(ch) > width {
            line += 1;
            column = 0;
        }
        if line > max_lines {
            pieces.push(&value[start..offset]);
            start = offset;
            line = 1;
        }
        if ch != '\n' {
            column += text_width(ch);
        }
    }
    pieces.push(&value[start..]);
    pieces
}

fn merge(
    sheet: &mut Worksheet,
    row: u32,
    first: u16,
    last: u16,
    value: &str,
    format: &Format,
) -> Result<()> {
    if first == last {
        sheet.write_string_with_format(row, first, value, format)?;
    } else {
        sheet.merge_range(row, first, row, last, value, format)?;
    }
    Ok(())
}

fn overview_back(sheet: &mut Worksheet, overview: &str) -> Result<()> {
    sheet.write_url_with_format(1, 0, Jump::top(overview).url("← 概要"), &Theme::link(WHITE))?;
    Ok(())
}

pub struct Overview {
    sheet: Worksheet,
    theme: Theme,
    next: u32,
}

impl Overview {
    pub fn new(theme: Theme, title: &str, against: Option<&str>) -> Result<Self> {
        let mut sheet = theme.sheet(title)?;
        for col in 0..12 {
            sheet.set_column_width(col, 11)?;
        }
        merge(&mut sheet, 0, 0, 11, title, &theme.band(23))?;
        sheet.set_row_height(0, 43)?;
        let compare = against.map_or("通常出力".into(), |s| format!("比較先  {s}"));
        merge(
            &mut sheet,
            1,
            0,
            11,
            &preview(&compare, 80),
            &Theme::muted(),
        )?;
        sheet.set_row_height(1, 32)?;
        Ok(Self {
            sheet,
            theme,
            next: 8,
        })
    }

    pub fn card(&mut self, index: u16, caption: &str, value: Cell) -> Result<()> {
        let first = index * 4;
        let last = if index == 2 { 11 } else { first + 2 };
        let label = Theme::base()
            .set_bold()
            .set_text_wrap()
            .set_background_color(PAPER);
        merge(&mut self.sheet, 3, first, last, caption, &label)?;
        self.sheet.set_row_height(3, 25)?;
        let number = Theme::base()
            .set_font_size(23)
            .set_bold()
            .set_font_color(self.theme.0)
            .set_background_color(PAPER)
            .set_align(FormatAlign::Left);
        merge(&mut self.sheet, 4, first, last, "", &number)?;
        self.sheet.set_row_height(4, 40)?;
        if let Cell::Number(n, format) = value {
            self.sheet
                .write_number_with_format(4, first, n, &number.set_num_format(format))?;
        }
        Ok(())
    }

    pub fn nav(&mut self, names: &[&str]) -> Result<()> {
        for (i, name) in names.iter().enumerate() {
            let col = u16::try_from(i).expect("シートへの入口は数個") * 3;
            let style = Theme::link(PAPER);
            merge(&mut self.sheet, 6, col, col + 2, "", &style)?;
            self.sheet.write_url_with_format(
                6,
                col,
                Jump::top(name).url(&format!("{name} →")),
                &style,
            )?;
        }
        self.sheet.set_row_height(6, 24)?;
        Ok(())
    }

    pub fn section(&mut self, caption: &str) -> Result<()> {
        merge(
            &mut self.sheet,
            self.next,
            0,
            11,
            caption,
            &self.theme.band(12),
        )?;
        self.sheet.set_row_height(self.next, 24)?;
        self.next += 1;
        Ok(())
    }

    pub fn note(&mut self, value: &str) -> Result<()> {
        merge(
            &mut self.sheet,
            self.next,
            0,
            11,
            &preview(value, 250),
            &Theme::muted(),
        )?;
        self.sheet.set_row_height(self.next, 32)?;
        self.next += 2;
        Ok(())
    }

    pub fn bars(&mut self, caption: &str, rows: &[(String, Cell)]) -> Result<()> {
        self.section(caption)?;
        if rows.is_empty() {
            return self.note("該当するデータはありません");
        }
        let max = rows
            .iter()
            .filter_map(|(_, cell)| {
                if let Cell::Number(n, _) = cell {
                    Some(*n)
                } else {
                    None
                }
            })
            .fold(0.0, f64::max);
        for (label, cell) in rows.iter().take(12) {
            let row = self.next;
            let style = Theme::base().set_text_wrap();
            merge(&mut self.sheet, row, 0, 4, &preview(label, 100), &style)?;
            self.sheet
                .set_row_height(row, if lines(label, 48) > 1 { 34 } else { 22 })?;
            if let Cell::Number(n, num_format) = cell {
                let segments = if max > 0.0 {
                    ((n / max) * 5.0).ceil() as u16
                } else {
                    0
                };
                let track = Format::new()
                    .set_border_top(FormatBorder::Medium)
                    .set_border_top_color(WHITE)
                    .set_border_bottom(FormatBorder::Medium)
                    .set_border_bottom_color(WHITE);
                for i in 0..5 {
                    let color = if i < segments { self.theme.0 } else { PAPER };
                    self.sheet.write_blank(
                        row,
                        5 + i,
                        &track.clone().set_background_color(color),
                    )?;
                }
                let number = style.set_bold().set_num_format(*num_format);
                merge(&mut self.sheet, row, 10, 11, "", &number)?;
                self.sheet.write_number_with_format(row, 10, *n, &number)?;
            }
            self.next += 1;
        }
        if rows.len() > 12 {
            self.note(&format!("ほか {} 件は一覧で確認できます", rows.len() - 12))?;
        } else {
            self.next += 1;
        }
        Ok(())
    }

    pub fn counts(&mut self, caption: &str, rows: &[(String, usize)]) -> Result<()> {
        self.bars(
            caption,
            &rows
                .iter()
                .map(|(s, n)| (s.clone(), integer(*n)))
                .collect::<Vec<_>>(),
        )
    }

    pub fn changes<'a>(
        &mut self,
        against: Option<&str>,
        rows: impl IntoIterator<Item = &'a str>,
    ) -> Result<()> {
        if against.is_some() {
            let counts = tally(rows);
            let changes = ["追加", "変更", "削除"].map(|label| {
                (
                    label.to_string(),
                    counts
                        .iter()
                        .find(|(k, _)| k == label)
                        .map_or(0, |(_, n)| *n),
                )
            });
            self.counts("差分の内訳", &changes)?;
        }
        Ok(())
    }

    pub fn schedule(&mut self, rows: &[(String, &str)]) -> Result<()> {
        self.section("定期実行")?;
        if rows.is_empty() {
            return self.note("対象の定期実行はありません");
        }
        let heading = Theme::base().set_bold().set_background_color(PAPER);
        for (first, last, label) in [(0, 3, "ジョブ"), (4, 11, "起動条件")] {
            merge(&mut self.sheet, self.next, first, last, label, &heading)?;
        }
        self.next += 1;
        let style = Theme::base().set_text_wrap();
        for (name, condition) in rows.iter().take(12) {
            let name = preview(name, 80);
            merge(&mut self.sheet, self.next, 0, 3, &name, &style)?;
            merge(&mut self.sheet, self.next, 4, 11, condition, &style)?;
            let height = lines(&name, 42).max(lines(condition, 84));
            self.sheet
                .set_row_height(self.next, (height * 15 + 10) as f64)?;
            self.next += 1;
        }
        if rows.len() > 12 {
            self.note(&format!(
                "ほか {} 件はジョブ一覧で確認できます",
                rows.len() - 12
            ))?;
        }
        Ok(())
    }

    pub fn finish(self, book: &mut Workbook) {
        book.push_worksheet(self.sheet);
    }
}

fn page_name(base: &str, count: usize) -> String {
    if count == 1 {
        base.into()
    } else {
        format!("{base} {count}")
    }
}

pub struct List<'a> {
    theme: Theme,
    title: &'a str,
    overview: &'a str,
    columns: &'a [(&'a str, u16)],
    fixed: u16,
    filter: bool,
    sheets: Vec<Worksheet>,
    next: u32,
    links: usize,
    long: Option<Details<'a>>,
}

impl<'a> List<'a> {
    pub fn new(
        theme: Theme,
        title: &'a str,
        overview: &'a str,
        columns: &'a [(&'a str, u16)],
        fixed: u16,
    ) -> Result<Self> {
        let mut list = Self {
            theme,
            title,
            overview,
            columns,
            fixed,
            filter: true,
            sheets: Vec::new(),
            next: 0,
            links: 0,
            long: None,
        };
        list.new_page()?;
        Ok(list)
    }

    pub fn preserve_order(mut self) -> Self {
        self.filter = false;
        self
    }

    fn new_page(&mut self) -> Result<()> {
        let name = page_name(self.title, self.sheets.len() + 1);
        let mut sheet = self.theme.sheet(&name)?;
        merge(
            &mut sheet,
            0,
            0,
            (self.columns.len() - 1) as u16,
            &name,
            &self.theme.band(18),
        )?;
        sheet.set_row_height(0, 34)?;
        overview_back(&mut sheet, self.overview)?;
        sheet.set_row_height(3, 35)?;
        for (col, (label, width)) in self.columns.iter().enumerate() {
            sheet.set_column_width(col as u16, *width)?;
            sheet.write_string_with_format(
                3,
                col as u16,
                *label,
                &self.theme.band(10).set_text_wrap(),
            )?;
        }
        sheet.set_freeze_panes(4, self.fixed)?;
        self.sheets.push(sheet);
        self.next = 4;
        self.links = 1;
        Ok(())
    }

    fn close_page(&mut self) -> Result<()> {
        let sheet = self.sheets.last_mut().expect("一覧のシート");
        if self.filter {
            sheet.autofilter(
                3,
                0,
                self.next.saturating_sub(1).max(3),
                (self.columns.len() - 1) as u16,
            )?;
        }
        if self.next == 4 {
            sheet.write_string_with_format(5, 0, "該当するデータはありません", &Theme::muted())?;
        }
        Ok(())
    }

    pub fn row(&mut self, cells: Vec<Cell>, link: Option<(&str, &Jump)>) -> Result<Jump> {
        self.grouped_row(cells, link, 0)
    }

    pub fn grouped_row(
        &mut self,
        mut cells: Vec<Cell>,
        link: Option<(&str, &Jump)>,
        repeated: usize,
    ) -> Result<Jump> {
        debug_assert_eq!(
            cells.len() + usize::from(link.is_some()),
            self.columns.len()
        );
        let mut overflows: Vec<_> = cells.iter().zip(self.columns).map(|(cell, (_, width))| {
            matches!(cell, Cell::Text(value) if needs_detail(value, *width))
        }).collect();
        let links = usize::from(link.is_some()) + overflows.iter().filter(|&&x| x).count();
        if self.next == LIST_PAGE || self.links + links > LINK_LIMIT {
            self.close_page()?;
            self.new_page()?;
        }
        if self.next != 4 {
            for (cell, overflow) in cells.iter_mut().zip(&mut overflows).take(repeated) {
                *cell = Cell::Blank;
                *overflow = false;
            }
        }
        self.links += usize::from(link.is_some()) + overflows.iter().filter(|&&x| x).count();
        let row = self.next;
        let list_page = Jump::top(&self.sheets.last().expect("一覧のシート").name());
        let sheet = self.sheets.last_mut().expect("一覧のシート");
        let background = if row.is_multiple_of(2) { WHITE } else { PAPER };
        let format = Theme::base()
            .set_background_color(background)
            .set_text_wrap()
            .set_align(FormatAlign::Top);
        let mut height = 1;
        for (i, (cell, overflow)) in cells.into_iter().zip(overflows).enumerate() {
            let (label, width) = self.columns[i];
            let col = i as u16;
            match cell {
                Cell::Text(value) => {
                    // 長文は、元の値を保管した詳細に一覧から移動できるようにする。
                    if overflow {
                        if self.long.is_none() {
                            let name = format!("{} 長文", self.title);
                            self.long = Some(Details::new(self.theme, name, self.overview)?);
                        }
                        let jump = self.long.as_mut().expect("長文のシート").block(
                            label,
                            &list_page,
                            &[fact(label, &value)],
                            &[],
                        )?;
                        let label = format!("{}  [全文 →]", preview(&value, 100));
                        height =
                            height.max(lines(&label, usize::from(width).saturating_sub(2).max(4)));
                        sheet.write_url_with_format(
                            row,
                            col,
                            jump.url(&label),
                            &Theme::link(background),
                        )?;
                    } else {
                        height =
                            height.max(lines(&value, usize::from(width).saturating_sub(2).max(4)));
                        let status = match value.as_str() {
                            "追加" | "新規" => Some((0xE0F3E9, 0x155839)),
                            "変更" | "改修" => Some((0xFFF0D3, 0x754806)),
                            "削除" => Some((0xFCE7E7, 0x852629)),
                            _ => None,
                        };
                        let status = if matches!(label, "差分" | "変更" | "区分" | "テーブル差分")
                        {
                            status
                        } else {
                            None
                        };
                        let colored = status.map(|(bg, fg)| {
                            format
                                .clone()
                                .set_background_color(bg)
                                .set_font_color(fg)
                                .set_bold()
                        });
                        sheet.write_string_with_format(
                            row,
                            col,
                            &value,
                            colored.as_ref().unwrap_or(&format),
                        )?;
                    }
                }
                Cell::Number(n, num_format) => {
                    sheet.write_number_with_format(
                        row,
                        col,
                        n,
                        &format.clone().set_num_format(num_format),
                    )?;
                }
                Cell::Blank => {
                    sheet.write_blank(row, col, &format)?;
                }
            }
        }
        if let Some((label, jump)) = link {
            sheet.write_url_with_format(
                row,
                (self.columns.len() - 1) as u16,
                jump.url(label),
                &Theme::link(background),
            )?;
        }
        sheet.set_row_height(row, (height.min(26) * 15 + 7) as f64)?;
        self.next += 1;
        Ok(Jump {
            sheet: list_page.sheet,
            row,
        })
    }

    pub fn finish(mut self, book: &mut Workbook) -> Result<()> {
        self.close_page()?;
        for sheet in self.sheets {
            book.push_worksheet(sheet);
        }
        if let Some(long) = self.long {
            long.finish(book)?;
        }
        Ok(())
    }
}

pub struct Details<'a> {
    theme: Theme,
    name: String,
    overview: &'a str,
    sheets: Vec<Worksheet>,
    next: u32,
}

impl<'a> Details<'a> {
    pub fn new(theme: Theme, name: impl Into<String>, overview: &'a str) -> Result<Self> {
        let mut detail = Self {
            theme,
            name: name.into(),
            overview,
            sheets: Vec::new(),
            next: 0,
        };
        detail.new_page()?;
        Ok(detail)
    }

    fn new_page(&mut self) -> Result<()> {
        let name = page_name(&self.name, self.sheets.len() + 1);
        let mut sheet = self.theme.sheet(&name)?;
        for col in 0..12 {
            sheet.set_column_width(col, 11)?;
        }
        merge(&mut sheet, 0, 0, 11, &name, &self.theme.band(20))?;
        sheet.set_row_height(0, 36)?;
        overview_back(&mut sheet, self.overview)?;
        self.next = 3;
        self.sheets.push(sheet);
        Ok(())
    }

    fn heading(&mut self, title: &str, back: &Jump) -> Result<Jump> {
        let sheet = self.sheets.last_mut().expect("詳細のシート");
        let row = self.next;
        let jump = Jump {
            sheet: sheet.name().to_string(),
            row,
        };
        merge(
            sheet,
            row,
            0,
            11,
            &preview(title, 180),
            &self.theme.band(13).set_text_wrap(),
        )?;
        sheet.set_row_height(row, if lines(title, 125) > 1 { 38 } else { 26 })?;
        merge(sheet, row + 1, 0, 3, "", &Theme::link(WHITE))?;
        sheet.write_url_with_format(row + 1, 0, back.url("← 一覧へ"), &Theme::link(WHITE))?;
        self.next += 2;
        Ok(jump)
    }

    pub fn block(
        &mut self,
        title: &str,
        back: &Jump,
        left: &[(String, String)],
        right: &[(String, String)],
    ) -> Result<Jump> {
        if self.next >= DETAIL_PAGE - 4 {
            self.new_page()?;
        }
        let jump = self.heading(title, back)?;
        let width = if right.is_empty() { 115 } else { 54 };
        let left = detail_lines(left, width);
        let right = detail_lines(right, width);
        for i in 0..left.len().max(right.len()) {
            if self.next >= DETAIL_PAGE {
                self.new_page()?;
                self.heading(&format!("{}（続き）", preview(title, 150)), back)?;
            }
            let sheet = self.sheets.last_mut().expect("詳細のシート");
            let row = self.next;
            let mut height = 1;
            for (entry, first, last) in [
                (left.get(i), 0, if right.is_empty() { 11 } else { 5 }),
                (right.get(i), 6, 11),
            ] {
                if let Some((text, label)) = entry {
                    let format = if *label {
                        Theme::base()
                            .set_bold()
                            .set_font_color(self.theme.0)
                            .set_background_color(PAPER)
                    } else {
                        Theme::base().set_text_wrap().set_align(FormatAlign::Top)
                    };
                    merge(sheet, row, first, last, text, &format)?;
                    height = height.max(lines(text, width));
                }
            }
            sheet.set_row_height(row, (height * 15 + 7) as f64)?;
            self.next += 1;
        }
        self.next += 1;
        Ok(jump)
    }

    pub fn finish(mut self, book: &mut Workbook) -> Result<()> {
        if self.sheets.len() == 1 && self.next == 3 {
            merge(
                &mut self.sheets[0],
                3,
                0,
                11,
                "該当するデータはありません",
                &Theme::muted(),
            )?;
        }
        for sheet in self.sheets {
            book.push_worksheet(sheet);
        }
        Ok(())
    }
}

fn detail_lines(fields: &[(String, String)], width: usize) -> Vec<(String, bool)> {
    let mut result = Vec::new();
    for (label, text) in fields {
        if text.is_empty() {
            continue;
        }
        result.push((preview(label, width / 2), true));
        result.extend(
            chunks(text, width, 16)
                .into_iter()
                .map(|s| (s.to_string(), false)),
        );
    }
    result
}

pub fn save(mut book: Workbook) -> std::result::Result<Vec<u8>, String> {
    book.save_to_buffer().map_err(error)
}

pub fn error(error: XlsxError) -> String {
    format!("XLSX の生成に失敗しました: {error}")
}

// 契約の参照先は内容を表示し、識別子と参照パスはブックに書かない。
pub fn contract_text(value: &serde_json::Value, definitions: &serde_json::Value) -> String {
    use serde_json::Value;
    use std::collections::BTreeSet;

    fn visible<'a>(
        value: &'a Value,
        definitions: &'a Value,
        seen: &mut BTreeSet<&'a str>,
        depth: usize,
    ) -> Value {
        if depth == 64 {
            return Value::String("入れ子の定義".into());
        }
        match value {
            Value::Object(fields) => {
                let mut result: serde_json::Map<_, _> = fields
                    .iter()
                    .filter(|(key, _)| {
                        !matches!(
                            key.as_str(),
                            "$id" | "$ref" | "operationId" | "operationRef"
                        )
                    })
                    .map(|(key, value)| {
                        let field = match key.as_str() {
                            // データの項目名や値は契約の一部なので、識別子と同じ綴りでも保持する。
                            "properties" | "patternProperties" if value.is_object() => {
                                Value::Object(
                                    value
                                        .as_object()
                                        .expect("項目の定義")
                                        .iter()
                                        .map(|(name, schema)| {
                                            (
                                                name.clone(),
                                                visible(schema, definitions, seen, depth + 1),
                                            )
                                        })
                                        .collect(),
                                )
                            }
                            "example" | "default" | "const" | "enum" => value.clone(),
                            _ => visible(value, definitions, seen, depth + 1),
                        };
                        (key.clone(), field)
                    })
                    .collect();
                if let Some(reference) = fields.get("$ref").and_then(Value::as_str) {
                    let target = if !seen.insert(reference) {
                        Value::String("再帰する定義".into())
                    } else {
                        let target = definitions.get(reference).map_or_else(
                            || Value::String("共通定義を参照".into()),
                            |target| visible(target, definitions, seen, depth + 1),
                        );
                        seen.remove(reference);
                        target
                    };
                    if result.is_empty() {
                        return target;
                    }
                    result.insert("参照先".into(), target);
                }
                Value::Object(result)
            }
            Value::Array(items) => Value::Array(
                items
                    .iter()
                    .map(|item| visible(item, definitions, seen, depth + 1))
                    .collect(),
            ),
            _ => value.clone(),
        }
    }
    json_text(&visible(value, definitions, &mut BTreeSet::new(), 0))
}
