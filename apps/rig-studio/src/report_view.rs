use base64::Engine;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedCriterion {
    pub name: String,
    pub description: String,
    pub status: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HtmlBlock {
    Heading(u8, String),
    Paragraph(String),
    Pre(String),
    ListItem(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedReport {
    pub banner_meta: String,
    pub title: String,
    pub subtitle: String,
    pub status: String,
    pub revision: Option<String>,
    pub dirty: Option<bool>,
    pub display_backend: Option<String>,
    pub criteria: Vec<ParsedCriterion>,
    pub metrics: Vec<(String, String)>,
    pub renderer_summary: Option<String>,
    pub steps: Vec<ReportStep>,
    pub generic_blocks: Vec<HtmlBlock>,
    pub raw_html: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReportStep {
    pub class: String,
    pub kind: String,
    pub heading: String,
    pub timing: String,
    pub expected: Option<String>,
    pub actual: Option<String>,
    pub pretty_actual: Option<String>,
    pub caption: Option<String>,
    pub body: String,
    pub image_png_bytes: Option<(String, Vec<u8>)>,
}

fn decode_html_entities(input: &str) -> String {
    input
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

fn strip_tags(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut in_tag = false;
    for ch in input.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    decode_html_entities(&out)
}

fn extract_between<'a>(haystack: &'a str, start_pat: &str, end_pat: &str) -> Option<&'a str> {
    let start = haystack.find(start_pat)? + start_pat.len();
    let rest = &haystack[start..];
    let end = rest.find(end_pat)?;
    Some(&rest[..end])
}

fn parse_criterion_line(text: &str) -> ParsedCriterion {
    let (body, status) = if let Some((left, right)) = text.rsplit_once(" — ") {
        (left.trim(), right.trim().to_string())
    } else {
        (text.trim(), "info".to_string())
    };
    let (name, description) = if let Some((n, d)) = body.split_once(" · ") {
        (n.trim().to_string(), d.trim().to_string())
    } else {
        (body.to_string(), String::new())
    };
    ParsedCriterion {
        name,
        description,
        status,
    }
}

fn parse_expected_actual(body: &str) -> (Option<String>, Option<String>) {
    let mut expected = None;
    let mut actual = None;
    for line in body.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("Expected ") {
            expected = Some(rest.trim().to_string());
        } else if let Some(rest) = trimmed.strip_prefix("Actual ") {
            actual = Some(rest.trim().to_string());
        }
    }
    (expected, actual)
}

fn format_metric_value(key: &str, raw: &serde_json::Value) -> String {
    if let Some(n) = raw.as_u64() {
        if key == "peak_kib" {
            return format!("{:.1} MB", (n as f64) / 1024.0);
        }
        if key.ends_with("_ms") {
            return format!("{n} ms");
        }
        return n.to_string();
    }
    raw.to_string()
}

fn pretty_json_if_valid(s: &str) -> Option<String> {
    let v = serde_json::from_str::<serde_json::Value>(s).ok()?;
    serde_json::to_string_pretty(&v).ok()
}

fn extract_caption_from_actual(actual: Option<&str>) -> Option<String> {
    let raw = actual?;
    let v = serde_json::from_str::<serde_json::Value>(raw).ok()?;
    v.get("caption").and_then(|c| c.as_str()).map(String::from)
}

fn parse_generic_blocks(raw_html: &str) -> Vec<HtmlBlock> {
    // Strip <style>...</style> and <script>...</script> blocks first
    let mut cleaned = raw_html.to_string();
    for tag in ["style", "script"] {
        let open = format!("<{tag}");
        let close = format!("</{tag}>");
        while let Some(s) = cleaned.find(&open) {
            if let Some(e_rel) = cleaned[s..].find(&close) {
                cleaned.replace_range(s..s + e_rel + close.len(), "");
            } else {
                break;
            }
        }
    }

    let mut blocks = Vec::new();
    let mut cur = cleaned.as_str();
    while let Some(pos) = cur.find('<') {
        let rest = &cur[pos..];
        let Some(gt) = rest.find('>') else {
            break;
        };
        let tag_inner = rest[1..gt].trim();
        let tag_name = tag_inner
            .split_whitespace()
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        let after = &rest[gt + 1..];

        let close_tag = format!("</{tag_name}>");
        match tag_name.as_str() {
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                if let Some(end) = after.find(&close_tag) {
                    let lvl = tag_name[1..].parse::<u8>().unwrap_or(2);
                    let txt = strip_tags(&after[..end]).trim().to_string();
                    if !txt.is_empty() {
                        blocks.push(HtmlBlock::Heading(lvl, txt));
                    }
                    cur = &after[end + close_tag.len()..];
                    continue;
                }
            }
            "pre" => {
                if let Some(end) = after.find(&close_tag) {
                    let txt = strip_tags(&after[..end]).trim().to_string();
                    if !txt.is_empty() {
                        blocks.push(HtmlBlock::Pre(txt));
                    }
                    cur = &after[end + close_tag.len()..];
                    continue;
                }
            }
            "li" => {
                if let Some(end) = after.find(&close_tag) {
                    let txt = strip_tags(&after[..end]).trim().to_string();
                    if !txt.is_empty() {
                        blocks.push(HtmlBlock::ListItem(txt));
                    }
                    cur = &after[end + close_tag.len()..];
                    continue;
                }
            }
            "p" => {
                let end = after
                    .find("</p>")
                    .or_else(|| after.find("<p>"))
                    .or_else(|| after.find("<h"))
                    .unwrap_or(after.len());
                let txt = strip_tags(&after[..end]).trim().to_string();
                if !txt.is_empty() {
                    blocks.push(HtmlBlock::Paragraph(txt));
                }
                cur = &after[end..];
                continue;
            }
            _ => {}
        }
        cur = after;
    }
    blocks
}

/// Parses a `rig-verify` `report.html` (and optional sibling `results.json`)
/// into a rich structured model with decoded PNG screenshots, metrics, criteria,
/// step timeline, and generic HTML fallback blocks.
pub fn parse_report(
    report_html_path: Option<&Path>,
    results_json_path: Option<&Path>,
) -> ParsedReport {
    let raw_html = report_html_path
        .and_then(|p| fs::read_to_string(p).ok())
        .unwrap_or_default();

    let mut banner_meta = String::new();
    let mut title = String::new();
    let mut subtitle = String::new();
    let mut status = "unknown".to_string();
    let mut revision = None;
    let mut dirty = None;
    let mut display_backend = None;
    let mut criteria = Vec::new();
    let mut metrics = Vec::new();
    let mut renderer_summary = None;
    let mut steps = Vec::new();

    if let Some(header) = extract_between(&raw_html, "<header>", "</header>") {
        if let Some((before_h1, _)) = header.split_once("<h1>") {
            banner_meta = strip_tags(before_h1).trim().to_string();
        }
        if let Some(h1) = extract_between(header, "<h1>", "</h1>") {
            title = strip_tags(h1).trim().to_string();
            if title.contains("passed") {
                status = "passed".to_string();
            } else if title.contains("failed") {
                status = "failed".to_string();
            }
            if let Some(after_h1) = header.split_once("</h1>").map(|(_, r)| r) {
                subtitle = strip_tags(after_h1).trim().to_string();
            }
        } else {
            title = strip_tags(header).trim().to_string();
        }
    }

    if let Some(crit_section) = extract_between(&raw_html, "<h2>Criteria</h2>", "<h2>") {
        for part in crit_section.split("<p>").skip(1) {
            let text = strip_tags(part).trim().to_string();
            if text.starts_with("Metrics ") {
                if let Some((m_part, r_part)) = text.split_once(" · renderer ") {
                    if let Ok(mv) = serde_json::from_str::<serde_json::Value>(
                        m_part.trim_start_matches("Metrics ").trim(),
                    ) {
                        if let Some(obj) = mv.as_object() {
                            for (k, v) in obj {
                                metrics.push((k.clone(), format_metric_value(k, v)));
                            }
                        }
                    }
                    renderer_summary = Some(r_part.trim().to_string());
                }
            } else if !text.is_empty() {
                criteria.push(parse_criterion_line(&text));
            }
        }
    }

    let mut cursor = raw_html.as_str();
    while let Some(art_idx) = cursor.find("<article") {
        let rest = &cursor[art_idx..];
        let Some(tag_end) = rest.find('>') else {
            break;
        };
        let open_tag = &rest[..tag_end];
        let class = extract_between(open_tag, "class=\"", "\"")
            .unwrap_or("step")
            .to_string();
        let after_open = &rest[tag_end + 1..];
        let Some(close_idx) = after_open.find("</article>") else {
            break;
        };
        let inner = &after_open[..close_idx];
        cursor = &after_open[close_idx + "</article>".len()..];

        let heading = extract_between(inner, "<strong>", "</strong>")
            .map(|s| strip_tags(s).trim().to_string())
            .unwrap_or_else(|| class.clone());
        let kind = heading
            .split(" · ")
            .next()
            .unwrap_or(&heading)
            .trim()
            .to_string();
        let timing = extract_between(inner, "<small>", "</small>")
            .map(|s| strip_tags(s).trim().to_string())
            .unwrap_or_default();

        let mut image_png_bytes = None;
        if let Some(img_pos) = inner.find("<img ") {
            let img_slice = &inner[img_pos..];
            let alt = extract_between(img_slice, "alt=\"", "\"")
                .unwrap_or("capture.png")
                .to_string();
            if let Some(b64) = extract_between(img_slice, "src=\"data:image/png;base64,", "\"") {
                if let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(b64) {
                    image_png_bytes = Some((alt, bytes));
                }
            }
        }

        let body_slice = inner.split("<img ").next().unwrap_or(inner);
        let body_with_breaks = body_slice.replace("<br>", "\n").replace("<br/>", "\n");
        let body_clean = strip_tags(&body_with_breaks);
        let stripped = body_clean
            .trim()
            .strip_prefix(&heading)
            .unwrap_or(body_clean.trim())
            .trim();
        let body = stripped
            .strip_prefix(&timing)
            .unwrap_or(stripped)
            .trim()
            .to_string();

        let (expected, actual) = parse_expected_actual(&body);
        let pretty_actual = actual.as_deref().and_then(pretty_json_if_valid);
        let caption = extract_caption_from_actual(actual.as_deref());

        steps.push(ReportStep {
            class,
            kind,
            heading,
            timing,
            expected,
            actual,
            pretty_actual,
            caption,
            body,
            image_png_bytes,
        });
    }

    if let Some(v) = results_json_path
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
    {
        if status == "unknown" {
            if let Some(s) = v.get("status").and_then(|x| x.as_str()) {
                status = s.to_string();
            }
        }
        if title.is_empty() {
            let app = v.get("app").and_then(|x| x.as_str()).unwrap_or("app");
            title = format!("{app} — {status}");
        }
        if subtitle.is_empty() {
            if let Some(g) = v
                .get("plan")
                .and_then(|p| p.get("goal"))
                .and_then(|x| x.as_str())
            {
                subtitle = g.to_string();
            }
        }
        revision = v
            .get("revision")
            .and_then(|x| x.as_str())
            .map(|s| s.chars().take(10).collect());
        dirty = v.get("dirty").and_then(|x| x.as_bool());
        display_backend = v
            .get("environment")
            .and_then(|e| e.get("display_backend"))
            .and_then(|x| x.as_str())
            .map(String::from);

        if metrics.is_empty() {
            if let Some(obj) = v.get("metrics").and_then(|m| m.as_object()) {
                for (k, val) in obj {
                    metrics.push((k.clone(), format_metric_value(k, val)));
                }
            }
        }
        if let Some(r) = v.get("renderer").and_then(|r| r.as_object()) {
            let name = r.get("name").and_then(|x| x.as_str()).unwrap_or("?");
            let toolkit = r.get("toolkit").and_then(|x| x.as_str()).unwrap_or("?");
            let class = r.get("class").and_then(|x| x.as_str()).unwrap_or("?");
            renderer_summary = Some(format!("{name} · {toolkit} ({class})"));
        }
    }

    let generic_blocks = if steps.is_empty() && criteria.is_empty() && !raw_html.is_empty() {
        parse_generic_blocks(&raw_html)
    } else {
        Vec::new()
    };

    if title.is_empty() {
        title = report_html_path
            .and_then(|p| p.file_name())
            .and_then(|s| s.to_str())
            .unwrap_or("Verification Report")
            .to_string();
    }

    ParsedReport {
        banner_meta,
        title,
        subtitle,
        status,
        revision,
        dirty,
        display_backend,
        criteria,
        metrics,
        renderer_summary,
        steps,
        generic_blocks,
        raw_html,
    }
}
