use eframe::egui::{
    self, text::LayoutJob, Align, Color32, CornerRadius, FontData, FontDefinitions, FontFamily,
    FontId, Frame, Layout, Margin, RichText, Stroke, TextFormat, Vec2,
};
use pulldown_cmark::{
    Alignment, BlockQuoteKind, CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd,
};
use std::fs;
use std::sync::Arc;

const TEXT_PRIMARY: Color32 = Color32::from_rgb(0xe6, 0xed, 0xf3);
const TEXT_MUTED: Color32 = Color32::from_rgb(0x8b, 0x9b, 0xac);
const ACCENT: Color32 = Color32::from_rgb(0x4e, 0xd8, 0xb2);
const ACCENT_LINK: Color32 = Color32::from_rgb(0x6c, 0xc4, 0xf5);
const ACCENT_WARN: Color32 = Color32::from_rgb(0xf4, 0xb8, 0x52);
const ACCENT_ERR: Color32 = Color32::from_rgb(0xe8, 0x62, 0x58);
const ACCENT_PURPLE: Color32 = Color32::from_rgb(0xb8, 0x92, 0xf8);
const CODE_BG: Color32 = Color32::from_rgb(0x16, 0x1e, 0x27);
const CODE_HEADER_BG: Color32 = Color32::from_rgb(0x1c, 0x26, 0x31);
const CODE_BORDER: Color32 = Color32::from_rgb(0x2a, 0x38, 0x47);
const CODE_FG: Color32 = Color32::from_rgb(0xb8, 0xe8, 0xd8);
const TABLE_HEADER_BG: Color32 = Color32::from_rgb(0x1e, 0x2b, 0x38);
const TABLE_ROW_ALT: Color32 = Color32::from_rgb(0x17, 0x20, 0x2a);
const QUOTE_BG: Color32 = Color32::from_rgb(0x18, 0x22, 0x2d);
const DIVIDER: Color32 = Color32::from_rgb(0x28, 0x36, 0x45);

pub fn bold_family() -> FontFamily {
    FontFamily::Name(Arc::from("bold"))
}

fn load_first_font(candidates: &[&str]) -> Option<Vec<u8>> {
    for path in candidates {
        if let Ok(bytes) = fs::read(path) {
            return Some(bytes);
        }
    }
    None
}

/// Installs crisp system Regular, Bold, Monospace, and rich Unicode Symbol fallback fonts
/// (DejaVu Sans + Noto Sans Symbols 1 & 2) so arrows (`→`), bullets (`◦`, `▪`), checkmarks,
/// and mathematical/punctuation glyphs never render as missing-glyph squares.
pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    let regular = load_first_font(&[
        "/usr/share/fonts/noto/NotoSans-Regular.ttf",
        "/usr/share/fonts/TTF/DejaVuSans.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/usr/share/fonts/liberation/LiberationSans-Regular.ttf",
    ]);
    let bold = load_first_font(&[
        "/usr/share/fonts/noto/NotoSans-Bold.ttf",
        "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
        "/usr/share/fonts/liberation/LiberationSans-Bold.ttf",
    ]);
    let mono = load_first_font(&[
        "/usr/share/fonts/noto/NotoSansMono-Regular.ttf",
        "/usr/share/fonts/TTF/DejaVuSansMono.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
        "/usr/share/fonts/liberation/LiberationMono-Regular.ttf",
    ]);
    let dejavu_fallback = load_first_font(&[
        "/usr/share/fonts/TTF/DejaVuSans.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    ]);
    let symbols1 = load_first_font(&[
        "/usr/share/fonts/noto/NotoSansSymbols-Regular.ttf",
        "/usr/share/fonts/truetype/noto/NotoSansSymbols-Regular.ttf",
    ]);
    let symbols2 = load_first_font(&[
        "/usr/share/fonts/noto/NotoSansSymbols2-Regular.ttf",
        "/usr/share/fonts/truetype/noto/NotoSansSymbols2-Regular.ttf",
    ]);

    let mut fallbacks: Vec<String> = Vec::new();
    if let Some(bytes) = dejavu_fallback {
        fonts
            .font_data
            .insert("sys-dejavu".into(), Arc::new(FontData::from_owned(bytes)));
        fallbacks.push("sys-dejavu".into());
    }
    if let Some(bytes) = symbols1 {
        fonts
            .font_data
            .insert("sys-sym1".into(), Arc::new(FontData::from_owned(bytes)));
        fallbacks.push("sys-sym1".into());
    }
    if let Some(bytes) = symbols2 {
        fonts
            .font_data
            .insert("sys-sym2".into(), Arc::new(FontData::from_owned(bytes)));
        fallbacks.push("sys-sym2".into());
    }

    if let Some(bytes) = regular {
        fonts
            .font_data
            .insert("sys-regular".into(), Arc::new(FontData::from_owned(bytes)));
        if let Some(fam) = fonts.families.get_mut(&FontFamily::Proportional) {
            fam.insert(0, "sys-regular".into());
            for (i, fb) in fallbacks.iter().enumerate() {
                fam.insert(1 + i, fb.clone());
            }
        }
    }

    if let Some(bytes) = mono {
        fonts
            .font_data
            .insert("sys-mono".into(), Arc::new(FontData::from_owned(bytes)));
        if let Some(fam) = fonts.families.get_mut(&FontFamily::Monospace) {
            fam.insert(0, "sys-mono".into());
            for (i, fb) in fallbacks.iter().enumerate() {
                fam.insert(1 + i, fb.clone());
            }
        }
    }

    let mut bold_list = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    if let Some(bytes) = bold {
        fonts
            .font_data
            .insert("sys-bold".into(), Arc::new(FontData::from_owned(bytes)));
        bold_list.insert(0, "sys-bold".into());
    }
    fonts.families.insert(bold_family(), bold_list);

    ctx.set_fonts(fonts);
}

#[derive(Default, Clone)]
struct InlineStyle {
    bold_depth: usize,
    italic_depth: usize,
    strike_depth: usize,
    link_depth: usize,
    heading_level: Option<HeadingLevel>,
}

impl InlineStyle {
    fn font_size(&self) -> f32 {
        match self.heading_level {
            Some(HeadingLevel::H1) => 26.0,
            Some(HeadingLevel::H2) => 21.0,
            Some(HeadingLevel::H3) => 17.5,
            Some(HeadingLevel::H4) => 16.0,
            Some(_) => 15.5,
            None => 15.5,
        }
    }

    fn is_bold(&self) -> bool {
        self.bold_depth > 0 || self.heading_level.is_some()
    }

    fn text_format(&self) -> TextFormat {
        let size = self.font_size();
        let family = if self.is_bold() {
            bold_family()
        } else {
            FontFamily::Proportional
        };
        let color = if self.link_depth > 0 {
            ACCENT_LINK
        } else if self.heading_level == Some(HeadingLevel::H2) {
            ACCENT
        } else if self.is_bold() {
            Color32::WHITE
        } else {
            TEXT_PRIMARY
        };
        TextFormat {
            font_id: FontId::new(size, family),
            color,
            italics: self.italic_depth > 0,
            strikethrough: if self.strike_depth > 0 {
                Stroke::new(1.2_f32, TEXT_MUTED)
            } else {
                Stroke::NONE
            },
            underline: if self.link_depth > 0 {
                Stroke::new(1.0_f32, ACCENT_LINK)
            } else {
                Stroke::NONE
            },
            ..Default::default()
        }
    }

    fn code_format(&self) -> TextFormat {
        let size = (self.font_size() - 1.5).max(13.5);
        TextFormat {
            font_id: FontId::new(size, FontFamily::Monospace),
            color: CODE_FG,
            background: Color32::from_rgb(0x1e, 0x2a, 0x36),
            ..Default::default()
        }
    }
}

/// Strips leading YAML frontmatter (`--- ... ---`) and returns `(frontmatter_pairs, body)`.
fn split_frontmatter(content: &str) -> (Vec<(String, String)>, &str) {
    let mut lines = content.split_inclusive('\n');
    if lines.next().map(str::trim) != Some("---") {
        return (Vec::new(), content);
    }
    let mut pairs = Vec::new();
    let mut offset = content.find('\n').map(|i| i + 1).unwrap_or(content.len());
    for line in lines {
        offset += line.len();
        let trimmed = line.trim();
        if trimmed == "---" {
            return (pairs, &content[offset..]);
        }
        if let Some((k, v)) = trimmed.split_once(':') {
            pairs.push((k.trim().to_string(), v.trim().to_string()));
        }
    }
    (Vec::new(), content)
}

#[derive(Default)]
struct TableState {
    alignments: Vec<Alignment>,
    headers: Vec<LayoutJob>,
    rows: Vec<Vec<LayoutJob>>,
    current_row: Vec<LayoutJob>,
    in_head: bool,
}

#[derive(Clone, Copy)]
struct ListState {
    ordered: bool,
    next_index: u64,
}

#[derive(Clone, Copy)]
enum AlertKind {
    Note,
    Tip,
    Important,
    Warning,
    Caution,
}

impl AlertKind {
    fn from_cmark(kind: BlockQuoteKind) -> Self {
        match kind {
            BlockQuoteKind::Note => Self::Note,
            BlockQuoteKind::Tip => Self::Tip,
            BlockQuoteKind::Important => Self::Important,
            BlockQuoteKind::Warning => Self::Warning,
            BlockQuoteKind::Caution => Self::Caution,
        }
    }

    fn label_and_color(self) -> (&'static str, Color32) {
        match self {
            Self::Note => ("NOTE", ACCENT_LINK),
            Self::Tip => ("TIP", ACCENT),
            Self::Important => ("IMPORTANT", ACCENT_PURPLE),
            Self::Warning => ("WARNING", ACCENT_WARN),
            Self::Caution => ("CAUTION", ACCENT_ERR),
        }
    }
}

/// Renders CommonMark + GFM Markdown with real bold typography, full Unicode symbol
/// fallbacks, styled YAML frontmatter, GFM tables, nested lists, interactive vector
/// tasklist checkboxes (returning the 0-based index of any clicked checkbox),
/// blockquotes/GFM alerts, and fenced code blocks with copy buttons.
pub fn render_markdown(
    ui: &mut egui::Ui,
    content: &str,
    id_salt: &str,
) -> (egui::Response, Option<usize>) {
    let (frontmatter, body) = split_frontmatter(content);
    let mut clicked_checkbox: Option<usize> = None;

    let resp = ui
        .vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 6.0;

            // YAML frontmatter metadata bar
            if !frontmatter.is_empty() {
                Frame::NONE
                    .fill(CODE_BG)
                    .stroke(Stroke::new(1.0_f32, CODE_BORDER))
                    .inner_margin(Margin::symmetric(12, 8))
                    .corner_radius(CornerRadius::same(6))
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            for (k, v) in &frontmatter {
                                Frame::NONE
                                    .fill(CODE_HEADER_BG)
                                    .inner_margin(Margin::symmetric(9, 4))
                                    .corner_radius(CornerRadius::same(4))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 5.0;
                                            ui.label(
                                                RichText::new(format!("{k}:"))
                                                    .color(TEXT_MUTED)
                                                    .size(13.0)
                                                    .monospace(),
                                            );
                                            let val_color = if k == "status" {
                                                match v.as_str() {
                                                    "verify" => ACCENT_WARN,
                                                    "done" => ACCENT,
                                                    _ => ACCENT_LINK,
                                                }
                                            } else {
                                                Color32::WHITE
                                            };
                                            ui.label(
                                                RichText::new(v)
                                                    .color(val_color)
                                                    .font(FontId::new(13.0, bold_family())),
                                            );
                                        });
                                    });
                            }
                        });
                    });
                ui.add_space(6.0);
            }

            let options = Options::ENABLE_TABLES
                | Options::ENABLE_STRIKETHROUGH
                | Options::ENABLE_TASKLISTS
                | Options::ENABLE_GFM;
            let parser = Parser::new_ext(body, options);

            let mut style = InlineStyle::default();
            let mut job = LayoutJob::default();
            let mut in_code_block = false;
            let mut code_block_buf = String::new();
            let mut code_block_lang = String::new();
            let mut blockquote_depth: usize = 0;
            let mut quote_alert: Option<AlertKind> = None;
            let mut list_stack: Vec<ListState> = Vec::new();
            let mut pending_list_prefix: Option<String> = None;
            let mut pending_task_checkbox: Option<(usize, bool)> = None;
            let mut checkbox_counter: usize = 0;
            let mut table: Option<TableState> = None;
            let mut table_counter: usize = 0;
            let mut code_counter: usize = 0;
            let mut current_link_url: Option<String> = None;

            let flush_job = |ui: &mut egui::Ui,
                             job: &mut LayoutJob,
                             blockquote_depth: usize,
                             quote_alert: &mut Option<AlertKind>,
                             list_depth: usize,
                             prefix: &mut Option<String>,
                             task: &mut Option<(usize, bool)>,
                             clicked_cb: &mut Option<usize>| {
                if job.is_empty() && prefix.is_none() && task.is_none() {
                    return;
                }
                let taken = std::mem::take(job);
                let pfx = prefix.take();
                let cb = task.take();

                let indent = (list_depth.saturating_sub(1) as f32) * 20.0;
                let draw_line = |ui: &mut egui::Ui| {
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        if indent > 0.0 {
                            ui.add_space(indent);
                        }
                        if let Some((cb_idx, checked)) = cb {
                            if draw_interactive_checkbox(ui, checked).clicked() {
                                *clicked_cb = Some(cb_idx);
                            }
                            let lbl_resp =
                                ui.add(egui::Label::new(taken).wrap().sense(egui::Sense::click()));
                            if lbl_resp.clicked() {
                                *clicked_cb = Some(cb_idx);
                            }
                        } else {
                            if let Some(ref p) = pfx {
                                ui.label(
                                    RichText::new(p)
                                        .color(ACCENT)
                                        .font(FontId::new(15.5, bold_family())),
                                );
                            }
                            ui.add(egui::Label::new(taken).wrap());
                        }
                    });
                };

                if blockquote_depth > 0 {
                    let (accent_col, alert_label) = match *quote_alert {
                        Some(kind) => {
                            let (lbl, col) = kind.label_and_color();
                            (col, Some(lbl))
                        }
                        None => (Color32::from_rgb(0x47, 0x75, 0x87), None),
                    };
                    let resp = Frame::NONE
                        .fill(QUOTE_BG)
                        .inner_margin(Margin {
                            left: 14,
                            right: 12,
                            top: 8,
                            bottom: 8,
                        })
                        .corner_radius(CornerRadius::same(4))
                        .show(ui, |ui| {
                            ui.vertical(|ui| {
                                if let Some(lbl) = alert_label {
                                    ui.label(
                                        RichText::new(lbl)
                                            .color(accent_col)
                                            .font(FontId::new(12.5, bold_family())),
                                    );
                                }
                                draw_line(ui);
                            });
                        })
                        .response;
                    let rect = resp.rect;
                    let bar = egui::Rect::from_min_max(
                        rect.min,
                        egui::pos2(rect.min.x + 3.5, rect.max.y),
                    );
                    ui.painter()
                        .rect_filled(bar, CornerRadius::same(2), accent_col);
                    *quote_alert = None;
                } else {
                    draw_line(ui);
                }
            };

            for event in parser {
                match event {
                    Event::Start(tag) => match tag {
                        Tag::Heading { level, .. } => {
                            flush_job(
                                ui,
                                &mut job,
                                blockquote_depth,
                                &mut quote_alert,
                                list_stack.len(),
                                &mut pending_list_prefix,
                                &mut pending_task_checkbox,
                                &mut clicked_checkbox,
                            );
                            ui.add_space(match level {
                                HeadingLevel::H1 => 10.0,
                                HeadingLevel::H2 => 12.0,
                                _ => 8.0,
                            });
                            style.heading_level = Some(level);
                        }
                        Tag::Paragraph => {}
                        Tag::BlockQuote(kind) => {
                            flush_job(
                                ui,
                                &mut job,
                                blockquote_depth,
                                &mut quote_alert,
                                list_stack.len(),
                                &mut pending_list_prefix,
                                &mut pending_task_checkbox,
                                &mut clicked_checkbox,
                            );
                            blockquote_depth += 1;
                            quote_alert = kind.map(AlertKind::from_cmark);
                        }
                        Tag::CodeBlock(kind) => {
                            flush_job(
                                ui,
                                &mut job,
                                blockquote_depth,
                                &mut quote_alert,
                                list_stack.len(),
                                &mut pending_list_prefix,
                                &mut pending_task_checkbox,
                                &mut clicked_checkbox,
                            );
                            in_code_block = true;
                            code_block_buf.clear();
                            code_block_lang = match kind {
                                CodeBlockKind::Fenced(lang) => lang.to_string(),
                                CodeBlockKind::Indented => String::new(),
                            };
                        }
                        Tag::List(start_num) => {
                            flush_job(
                                ui,
                                &mut job,
                                blockquote_depth,
                                &mut quote_alert,
                                list_stack.len(),
                                &mut pending_list_prefix,
                                &mut pending_task_checkbox,
                                &mut clicked_checkbox,
                            );
                            list_stack.push(ListState {
                                ordered: start_num.is_some(),
                                next_index: start_num.unwrap_or(1),
                            });
                        }
                        Tag::Item => {
                            flush_job(
                                ui,
                                &mut job,
                                blockquote_depth,
                                &mut quote_alert,
                                list_stack.len(),
                                &mut pending_list_prefix,
                                &mut pending_task_checkbox,
                                &mut clicked_checkbox,
                            );
                            let depth = list_stack.len();
                            if let Some(top) = list_stack.last_mut() {
                                if top.ordered {
                                    pending_list_prefix = Some(format!("{}.", top.next_index));
                                    top.next_index += 1;
                                } else {
                                    let bullet = match depth {
                                        1 => "•",
                                        2 => "◦",
                                        _ => "▪",
                                    };
                                    pending_list_prefix = Some(bullet.to_string());
                                }
                            }
                        }
                        Tag::Strong => style.bold_depth += 1,
                        Tag::Emphasis => style.italic_depth += 1,
                        Tag::Strikethrough => style.strike_depth += 1,
                        Tag::Link { dest_url, .. } => {
                            style.link_depth += 1;
                            current_link_url = Some(dest_url.to_string());
                        }
                        Tag::Table(alignments) => {
                            flush_job(
                                ui,
                                &mut job,
                                blockquote_depth,
                                &mut quote_alert,
                                list_stack.len(),
                                &mut pending_list_prefix,
                                &mut pending_task_checkbox,
                                &mut clicked_checkbox,
                            );
                            table = Some(TableState {
                                alignments,
                                ..Default::default()
                            });
                        }
                        Tag::TableHead => {
                            if let Some(ref mut t) = table {
                                t.in_head = true;
                                t.current_row.clear();
                            }
                        }
                        Tag::TableRow => {
                            if let Some(ref mut t) = table {
                                t.current_row.clear();
                            }
                        }
                        Tag::TableCell => {
                            if let Some(ref mut t) = table {
                                job = LayoutJob::default();
                                if t.in_head {
                                    style.bold_depth += 1;
                                }
                            }
                        }
                        _ => {}
                    },
                    Event::End(tag_end) => match tag_end {
                        TagEnd::Heading(level) => {
                            flush_job(
                                ui,
                                &mut job,
                                blockquote_depth,
                                &mut quote_alert,
                                list_stack.len(),
                                &mut pending_list_prefix,
                                &mut pending_task_checkbox,
                                &mut clicked_checkbox,
                            );
                            style.heading_level = None;
                            if matches!(level, HeadingLevel::H1 | HeadingLevel::H2) {
                                let avail = ui.available_width();
                                let (rect, _) = ui.allocate_exact_size(
                                    Vec2::new(avail, 2.0),
                                    egui::Sense::hover(),
                                );
                                ui.painter().hline(
                                    rect.x_range(),
                                    rect.center().y,
                                    Stroke::new(1.0_f32, DIVIDER),
                                );
                                ui.add_space(4.0);
                            }
                        }
                        TagEnd::Paragraph => {
                            flush_job(
                                ui,
                                &mut job,
                                blockquote_depth,
                                &mut quote_alert,
                                list_stack.len(),
                                &mut pending_list_prefix,
                                &mut pending_task_checkbox,
                                &mut clicked_checkbox,
                            );
                            ui.add_space(4.0);
                        }
                        TagEnd::BlockQuote(_) => {
                            flush_job(
                                ui,
                                &mut job,
                                blockquote_depth,
                                &mut quote_alert,
                                list_stack.len(),
                                &mut pending_list_prefix,
                                &mut pending_task_checkbox,
                                &mut clicked_checkbox,
                            );
                            blockquote_depth = blockquote_depth.saturating_sub(1);
                            quote_alert = None;
                            ui.add_space(4.0);
                        }
                        TagEnd::CodeBlock => {
                            in_code_block = false;
                            code_counter += 1;
                            let code_text = code_block_buf.trim_end_matches('\n').to_string();
                            render_code_block(
                                ui,
                                &code_block_lang,
                                &code_text,
                                format!("{id_salt}-code-{code_counter}"),
                            );
                            ui.add_space(6.0);
                        }
                        TagEnd::List(_) => {
                            flush_job(
                                ui,
                                &mut job,
                                blockquote_depth,
                                &mut quote_alert,
                                list_stack.len(),
                                &mut pending_list_prefix,
                                &mut pending_task_checkbox,
                                &mut clicked_checkbox,
                            );
                            list_stack.pop();
                            if list_stack.is_empty() {
                                ui.add_space(5.0);
                            }
                        }
                        TagEnd::Item => {
                            flush_job(
                                ui,
                                &mut job,
                                blockquote_depth,
                                &mut quote_alert,
                                list_stack.len(),
                                &mut pending_list_prefix,
                                &mut pending_task_checkbox,
                                &mut clicked_checkbox,
                            );
                        }
                        TagEnd::Strong => style.bold_depth = style.bold_depth.saturating_sub(1),
                        TagEnd::Emphasis => {
                            style.italic_depth = style.italic_depth.saturating_sub(1)
                        }
                        TagEnd::Strikethrough => {
                            style.strike_depth = style.strike_depth.saturating_sub(1)
                        }
                        TagEnd::Link => {
                            style.link_depth = style.link_depth.saturating_sub(1);
                            if let Some(url) = current_link_url.take() {
                                if !url.is_empty() && !url.starts_with('#') {
                                    job.append(
                                        &format!(" ({url})"),
                                        0.0,
                                        TextFormat {
                                            font_id: FontId::new(13.0, FontFamily::Proportional),
                                            color: TEXT_MUTED,
                                            ..Default::default()
                                        },
                                    );
                                }
                            }
                        }
                        TagEnd::TableCell => {
                            if let Some(ref mut t) = table {
                                let cell_job = std::mem::take(&mut job);
                                t.current_row.push(cell_job);
                                if t.in_head {
                                    style.bold_depth = style.bold_depth.saturating_sub(1);
                                }
                            }
                        }
                        TagEnd::TableHead => {
                            if let Some(ref mut t) = table {
                                t.headers = std::mem::take(&mut t.current_row);
                                t.in_head = false;
                            }
                        }
                        TagEnd::TableRow => {
                            if let Some(ref mut t) = table {
                                let row = std::mem::take(&mut t.current_row);
                                t.rows.push(row);
                            }
                        }
                        TagEnd::Table => {
                            if let Some(t) = table.take() {
                                table_counter += 1;
                                render_table(ui, &t, format!("{id_salt}-tbl-{table_counter}"));
                                ui.add_space(10.0);
                            }
                        }
                        _ => {}
                    },
                    Event::Text(text) => {
                        if in_code_block {
                            code_block_buf.push_str(&text);
                        } else {
                            job.append(&text, 0.0, style.text_format());
                        }
                    }
                    Event::Code(code) => {
                        job.append(&format!(" {code} "), 0.0, style.code_format());
                    }
                    Event::SoftBreak => {
                        if in_code_block {
                            code_block_buf.push('\n');
                        } else {
                            job.append(" ", 0.0, style.text_format());
                        }
                    }
                    Event::HardBreak => {
                        if in_code_block {
                            code_block_buf.push('\n');
                        } else {
                            job.append("\n", 0.0, style.text_format());
                        }
                    }
                    Event::Rule => {
                        flush_job(
                            ui,
                            &mut job,
                            blockquote_depth,
                            &mut quote_alert,
                            list_stack.len(),
                            &mut pending_list_prefix,
                            &mut pending_task_checkbox,
                            &mut clicked_checkbox,
                        );
                        ui.add_space(5.0);
                        ui.separator();
                        ui.add_space(5.0);
                    }
                    Event::TaskListMarker(checked) => {
                        let idx = checkbox_counter;
                        checkbox_counter += 1;
                        pending_task_checkbox = Some((idx, checked));
                        pending_list_prefix = None;
                    }
                    _ => {}
                }
            }

            flush_job(
                ui,
                &mut job,
                blockquote_depth,
                &mut quote_alert,
                list_stack.len(),
                &mut pending_list_prefix,
                &mut pending_task_checkbox,
                &mut clicked_checkbox,
            );
        })
        .response;

    (resp, clicked_checkbox)
}

fn draw_interactive_checkbox(ui: &mut egui::Ui, checked: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(18.0, 18.0), egui::Sense::click());
    let painter = ui.painter();
    if checked {
        let fill = if resp.hovered() {
            Color32::from_rgb(0x63, 0xe5, 0xc2)
        } else {
            ACCENT
        };
        painter.rect_filled(rect, CornerRadius::same(4), fill);
        let c = rect.center();
        let stroke = Stroke::new(2.2_f32, Color32::from_rgb(0x10, 0x20, 0x28));
        painter.line_segment(
            [egui::pos2(c.x - 4.0, c.y), egui::pos2(c.x - 1.0, c.y + 3.5)],
            stroke,
        );
        painter.line_segment(
            [
                egui::pos2(c.x - 1.0, c.y + 3.5),
                egui::pos2(c.x + 4.8, c.y - 3.5),
            ],
            stroke,
        );
    } else {
        if resp.hovered() {
            painter.rect_filled(
                rect,
                CornerRadius::same(4),
                Color32::from_rgb(0x23, 0x32, 0x40),
            );
        }
        painter.rect_stroke(
            rect,
            CornerRadius::same(4),
            Stroke::new(1.6_f32, if resp.hovered() { ACCENT } else { TEXT_MUTED }),
            egui::StrokeKind::Inside,
        );
    }
    resp
}

fn render_code_block(ui: &mut egui::Ui, lang: &str, code_text: &str, salt: String) {
    Frame::NONE
        .fill(CODE_BG)
        .stroke(Stroke::new(1.0_f32, CODE_BORDER))
        .corner_radius(CornerRadius::same(6))
        .show(ui, |ui| {
            Frame::NONE
                .fill(CODE_HEADER_BG)
                .inner_margin(Margin::symmetric(12, 5))
                .corner_radius(CornerRadius {
                    nw: 6,
                    ne: 6,
                    sw: 0,
                    se: 0,
                })
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let label = if lang.is_empty() { "code" } else { lang };
                        ui.label(
                            RichText::new(label)
                                .color(TEXT_MUTED)
                                .size(12.5)
                                .monospace(),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("Copy").color(TEXT_MUTED).size(12.0),
                                    )
                                    .fill(Color32::TRANSPARENT),
                                )
                                .clicked()
                            {
                                ui.ctx().copy_text(code_text.to_string());
                            }
                        });
                    });
                });

            Frame::NONE.inner_margin(Margin::same(12)).show(ui, |ui| {
                egui::ScrollArea::horizontal().id_salt(salt).show(ui, |ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new(code_text)
                                .monospace()
                                .color(CODE_FG)
                                .size(14.0),
                        )
                        .extend(),
                    );
                });
            });
        });
}

fn render_table(ui: &mut egui::Ui, table: &TableState, salt: String) {
    let col_count = table
        .headers
        .len()
        .max(table.rows.iter().map(Vec::len).max().unwrap_or(0));
    if col_count == 0 {
        return;
    }

    Frame::NONE
        .fill(CODE_BG)
        .stroke(Stroke::new(1.0_f32, CODE_BORDER))
        .inner_margin(Margin::same(10))
        .corner_radius(CornerRadius::same(6))
        .show(ui, |ui| {
            egui::ScrollArea::horizontal()
                .id_salt(format!("{salt}-hscroll"))
                .show(ui, |ui| {
                    egui::Grid::new(salt)
                        .num_columns(col_count)
                        .spacing([16.0, 8.0])
                        .striped(false)
                        .show(ui, |ui| {
                            if !table.headers.is_empty() {
                                for (col_i, cell) in table.headers.iter().enumerate() {
                                    let align = table_cell_align(&table.alignments, col_i);
                                    Frame::NONE
                                        .fill(TABLE_HEADER_BG)
                                        .inner_margin(Margin::symmetric(10, 6))
                                        .corner_radius(CornerRadius::same(4))
                                        .show(ui, |ui| {
                                            ui.with_layout(Layout::left_to_right(align), |ui| {
                                                ui.add(egui::Label::new(cell.clone()).extend());
                                            });
                                        });
                                }
                                ui.end_row();
                            }

                            for (r_idx, row) in table.rows.iter().enumerate() {
                                let bg = if r_idx % 2 == 1 {
                                    TABLE_ROW_ALT
                                } else {
                                    Color32::TRANSPARENT
                                };
                                for col_i in 0..col_count {
                                    let align = table_cell_align(&table.alignments, col_i);
                                    Frame::NONE
                                        .fill(bg)
                                        .inner_margin(Margin::symmetric(10, 5))
                                        .show(ui, |ui| {
                                            ui.with_layout(Layout::left_to_right(align), |ui| {
                                                if let Some(cell) = row.get(col_i) {
                                                    ui.add(egui::Label::new(cell.clone()).extend());
                                                }
                                            });
                                        });
                                }
                                ui.end_row();
                            }
                        });
                });
        });
}

fn table_cell_align(alignments: &[Alignment], col_i: usize) -> Align {
    match alignments.get(col_i).copied() {
        Some(Alignment::Center) => Align::Center,
        Some(Alignment::Right) => Align::Max,
        _ => Align::Min,
    }
}
