//! `flexloads-cli docs`: turns the Markdown chapters of the `docs` folder into a small static
//! website (one self-contained HTML page per chapter, no scripts, no external resources).
//!
//! Only the Markdown subset the chapters use is understood - the same subset the workbench
//! renders on its Learn page: headings, paragraphs, bulleted and numbered lists, tables, fenced
//! code, block quotes, bold, inline code and links.

use std::fmt::Write as _;
use std::path::Path;

/// Chapters in reading order; anything else in the folder follows alphabetically.
const ORDER: [&str; 7] = ["index", "user-guide", "theory-fixed-wing", "theory-rotorcraft", "examples", "validation", "limits"];

const STYLE: &str = r#"
:root { --bg:#000; --panel:#0c0e12; --border:#262c36; --text:#e8ecf2; --muted:#8d98a8; --accent:#4c9aff; --soft:#0e2a54; }
* { box-sizing: border-box; }
html { scroll-behavior: smooth; }
body { margin:0; background:var(--bg); color:var(--text); font: 16px/1.6 "Segoe UI", system-ui, -apple-system, Roboto, sans-serif; }
a { color:var(--accent); text-decoration:none; } a:hover { text-decoration:underline; }
.layout { display:grid; grid-template-columns: 270px minmax(0, 1fr); min-height:100vh; }
nav { border-right:1px solid var(--border); padding:26px 18px; position:sticky; top:0; align-self:start; height:100vh; overflow-y:auto; }
nav .brand { font-size:20px; font-weight:650; color:var(--text); display:block; margin-bottom:2px; }
nav .tag { color:var(--muted); font-size:12.5px; margin-bottom:20px; }
nav a.chapter { display:block; padding:7px 10px; border-radius:6px; color:var(--text); font-size:14.5px; }
nav a.chapter.current { background:var(--soft); color:#fff; }
nav a.chapter:hover { background:#161c26; text-decoration:none; }
nav .toc { margin:4px 0 10px 10px; border-left:1px solid var(--border); }
nav .toc a { display:block; padding:3px 12px; color:var(--muted); font-size:13px; }
nav .toc a:hover { color:var(--text); text-decoration:none; }
main { padding:34px 48px 90px; max-width:980px; }
h1 { font-size:34px; line-height:1.2; margin:0 0 18px; font-weight:650; }
h2 { font-size:22px; color:var(--accent); margin:44px 0 12px; padding-top:8px; border-top:1px solid var(--border); font-weight:600; }
h3 { font-size:17px; margin:26px 0 8px; font-weight:600; }
p { margin:0 0 14px; }
ul, ol { margin:0 0 14px; padding-left:26px; } li { margin:4px 0; }
code { font: 13.5px/1.5 "Cascadia Mono", Consolas, "SF Mono", monospace; background:var(--panel); border:1px solid var(--border); border-radius:4px; padding:1px 5px; }
pre { background:var(--panel); border:1px solid var(--border); border-radius:6px; padding:14px 16px; overflow-x:auto; margin:0 0 18px; }
pre code { background:none; border:0; padding:0; font-size:13px; }
table { border-collapse:collapse; width:100%; margin:0 0 20px; font-size:14.5px; display:block; overflow-x:auto; }
th { text-align:left; color:var(--accent); font-weight:600; border-bottom:1px solid var(--border); padding:8px 12px 8px 0; white-space:nowrap; }
td { border-bottom:1px solid #151a22; padding:8px 12px 8px 0; vertical-align:top; }
blockquote { margin:0 0 16px; padding:12px 16px; background:var(--soft); border-radius:6px; }
blockquote p { margin:0; }
footer { margin-top:60px; padding-top:16px; border-top:1px solid var(--border); color:var(--muted); font-size:13px; display:flex; justify-content:space-between; gap:20px; }
@media (max-width: 860px) { .layout { grid-template-columns: 1fr; } nav { position:static; height:auto; border-right:0; border-bottom:1px solid var(--border); } nav .toc { display:none; } main { padding:24px 20px 60px; } }
@media print { :root { --bg:#fff; --panel:#f4f5f7; --border:#c9ced6; --text:#111; --muted:#555; --accent:#0b57c2; --soft:#e8f0fd; } nav, footer { display:none; } .layout { display:block; } main { max-width:none; padding:0; } h2 { break-after:avoid; } pre, table { break-inside:avoid; } }
"#;

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Anchor name of a heading: lower-case letters and digits, everything else a hyphen.
fn slug(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    out.trim_end_matches('-').to_string()
}

/// A link target written in a chapter: other chapters become their HTML page, web links are
/// kept, anything else (scripts, data URLs) is dropped.
fn href(target: &str) -> Option<String> {
    let t = target.trim();
    let safe = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/' | '#' | ':' | '%' | '?' | '=' | '&' | '+'));
    if !safe(t) {
        return None;
    }
    if t.starts_with("https://") || t.starts_with('#') {
        return Some(t.to_string());
    }
    if t.contains(':') || t.starts_with('/') || t.contains("..") {
        return None;
    }
    let (file, frag) = t.split_once('#').map(|(a, b)| (a, Some(b))).unwrap_or((t, None));
    let page = file.strip_suffix(".md").map(|s| format!("{}.html", s)).unwrap_or_else(|| file.to_string());
    Some(match frag {
        Some(f) => format!("{}#{}", page, f),
        None => page,
    })
}

fn inline(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut buf = String::new();
    let (mut bold, mut code) = (false, false);
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '`' {
            out.push_str(&escape(&buf));
            buf.clear();
            out.push_str(if code { "</code>" } else { "<code>" });
            code = !code;
        } else if !code && c == '*' && chars.get(i + 1) == Some(&'*') {
            out.push_str(&escape(&buf));
            buf.clear();
            out.push_str(if bold { "</strong>" } else { "<strong>" });
            bold = !bold;
            i += 1;
        } else if !code && c == '[' {
            let close = (i + 1..chars.len()).find(|&k| chars[k] == ']');
            let end = close.filter(|&k| chars.get(k + 1) == Some(&'(')).and_then(|k| (k + 2..chars.len()).find(|&m| chars[m] == ')'));
            if let (Some(k), Some(m)) = (close, end) {
                out.push_str(&escape(&buf));
                buf.clear();
                let label: String = chars[i + 1..k].iter().collect();
                let target: String = chars[k + 2..m].iter().collect();
                match href(&target) {
                    Some(h) => write!(out, "<a href=\"{}\">{}</a>", escape(&h), escape(&label)).unwrap(),
                    None => out.push_str(&escape(&label)),
                }
                i = m;
            } else {
                buf.push(c);
            }
        } else {
            buf.push(c);
        }
        i += 1;
    }
    out.push_str(&escape(&buf));
    if code {
        out.push_str("</code>");
    }
    if bold {
        out.push_str("</strong>");
    }
    out
}

pub struct Page {
    pub title: String,
    pub body: String,
    /// (anchor, text) of every second-level heading.
    pub sections: Vec<(String, String)>,
}

pub fn render(src: &str) -> Page {
    let lines: Vec<&str> = src.lines().collect();
    let mut page = Page { title: String::new(), body: String::new(), sections: Vec::new() };
    let mut para = String::new();
    let mut list: Option<&str> = None;
    let mut i = 0;
    fn close(body: &mut String, para: &mut String, list: &mut Option<&str>) {
        if !para.is_empty() {
            writeln!(body, "<p>{}</p>", inline(para)).unwrap();
            para.clear();
        }
        if let Some(tag) = list.take() {
            writeln!(body, "</{}>", tag).unwrap();
        }
    }
    while i < lines.len() {
        let t = lines[i].trim_end().trim_start();
        let numbered = t.len() > 2 && t.as_bytes()[0].is_ascii_digit() && (t[1..].starts_with(". ") || (t.as_bytes()[1].is_ascii_digit() && t[2..].starts_with(". ")));
        if t.starts_with("```") {
            close(&mut page.body, &mut para, &mut list);
            let mut code = Vec::new();
            i += 1;
            while i < lines.len() && !lines[i].trim_start().starts_with("```") {
                code.push(lines[i]);
                i += 1;
            }
            writeln!(page.body, "<pre><code>{}</code></pre>", escape(&code.join("\n"))).unwrap();
        } else if t.starts_with('|') {
            close(&mut page.body, &mut para, &mut list);
            page.body.push_str("<table>\n");
            let mut row = 0;
            while i < lines.len() && lines[i].trim_start().starts_with('|') {
                let cells: Vec<&str> = lines[i].trim().trim_matches('|').split('|').map(|c| c.trim()).collect();
                let rule = cells.iter().all(|c| !c.is_empty() && c.chars().all(|ch| ch == '-' || ch == ':'));
                if !rule {
                    let tag = if row == 0 { "th" } else { "td" };
                    page.body.push_str("<tr>");
                    for c in cells {
                        write!(page.body, "<{0}>{1}</{0}>", tag, inline(c)).unwrap();
                    }
                    page.body.push_str("</tr>\n");
                    row += 1;
                }
                i += 1;
            }
            page.body.push_str("</table>\n");
            continue;
        } else if let Some(h) = t.strip_prefix("### ") {
            close(&mut page.body, &mut para, &mut list);
            writeln!(page.body, "<h3 id=\"{}\">{}</h3>", slug(h), inline(h)).unwrap();
        } else if let Some(h) = t.strip_prefix("## ") {
            close(&mut page.body, &mut para, &mut list);
            page.sections.push((slug(h), h.to_string()));
            writeln!(page.body, "<h2 id=\"{}\">{}</h2>", slug(h), inline(h)).unwrap();
        } else if let Some(h) = t.strip_prefix("# ") {
            close(&mut page.body, &mut para, &mut list);
            if page.title.is_empty() {
                page.title = h.to_string();
            }
            writeln!(page.body, "<h1>{}</h1>", inline(h)).unwrap();
        } else if let Some(q) = t.strip_prefix("> ") {
            close(&mut page.body, &mut para, &mut list);
            writeln!(page.body, "<blockquote><p>{}</p></blockquote>", inline(q)).unwrap();
        } else if t.starts_with("- ") || numbered {
            let tag = if numbered { "ol" } else { "ul" };
            if list != Some(tag) {
                close(&mut page.body, &mut para, &mut list);
                writeln!(page.body, "<{}>", tag).unwrap();
                list = Some(tag);
            }
            let item = if numbered { t.split_once(". ").map(|x| x.1).unwrap_or(t) } else { &t[2..] };
            writeln!(page.body, "<li>{}</li>", inline(item)).unwrap();
        } else if t.is_empty() {
            close(&mut page.body, &mut para, &mut list);
        } else {
            if list.is_some() {
                close(&mut page.body, &mut para, &mut list);
            }
            if !para.is_empty() {
                para.push(' ');
            }
            para.push_str(t);
        }
        i += 1;
    }
    close(&mut page.body, &mut para, &mut list);
    page
}

/// Builds the site. Returns the number of pages written.
pub fn build(src: &Path, out: &Path) -> Result<usize, String> {
    let mut names: Vec<String> = std::fs::read_dir(src)
        .map_err(|e| format!("Cannot read {}: {}", src.display(), e))?
        .filter_map(|e| e.ok())
        .filter_map(|e| e.file_name().to_str().and_then(|n| n.strip_suffix(".md")).map(str::to_string))
        .collect();
    if names.is_empty() {
        return Err(format!("No Markdown chapters in {}", src.display()));
    }
    let rank = |n: &str| ORDER.iter().position(|o| *o == n).unwrap_or(ORDER.len());
    names.sort_by(|a, b| rank(a).cmp(&rank(b)).then(a.cmp(b)));
    let mut pages = Vec::new();
    for n in &names {
        let text = std::fs::read_to_string(src.join(format!("{}.md", n))).map_err(|e| format!("Cannot read {}.md: {}", n, e))?;
        let mut page = render(&text);
        if page.title.is_empty() {
            page.title = n.clone();
        }
        pages.push(page);
    }
    std::fs::create_dir_all(out).map_err(|e| format!("Cannot create {}: {}", out.display(), e))?;
    for (k, page) in pages.iter().enumerate() {
        let mut nav = String::new();
        for (j, other) in pages.iter().enumerate() {
            let label = if names[j] == "index" { "Overview" } else { other.title.as_str() };
            writeln!(nav, "<a class=\"chapter{}\" href=\"{}.html\">{}</a>", if j == k { " current" } else { "" }, names[j], escape(label)).unwrap();
            if j == k && !page.sections.is_empty() {
                nav.push_str("<div class=\"toc\">\n");
                for (id, text) in &page.sections {
                    writeln!(nav, "<a href=\"#{}\">{}</a>", id, escape(text)).unwrap();
                }
                nav.push_str("</div>\n");
            }
        }
        let link = |j: usize, arrow: &str, before: bool| {
            let label = if names[j] == "index" { "Overview" } else { pages[j].title.as_str() };
            if before {
                format!("<a href=\"{}.html\">{} {}</a>", names[j], arrow, escape(label))
            } else {
                format!("<a href=\"{}.html\">{} {}</a>", names[j], escape(label), arrow)
            }
        };
        let prev = if k > 0 { link(k - 1, "&larr;", true) } else { "<span></span>".into() };
        let next = if k + 1 < pages.len() { link(k + 1, "&rarr;", false) } else { "<span></span>".into() };
        let html = format!(
            "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<meta name=\"color-scheme\" content=\"dark\">\n<title>{title} - FlexLoads</title>\n<link rel=\"icon\" type=\"image/svg+xml\" href=\"logo.svg\">\n<style>{style}</style>\n</head>\n<body>\n<div class=\"layout\">\n<nav>\n<a class=\"brand\" href=\"index.html\"><img src=\"logo.svg\" alt=\"\" width=\"30\" height=\"30\" style=\"vertical-align:middle;margin-right:10px\">FlexLoads</a>\n<div class=\"tag\">Aeroelastic loads workbench, version {version}</div>\n{nav}</nav>\n<main>\n{body}<footer>{prev}{next}</footer>\n</main>\n</div>\n</body>\n</html>\n",
            title = escape(&page.title),
            style = STYLE,
            version = flexloads_core::VERSION,
            nav = nav,
            body = page.body,
            prev = prev,
            next = next,
        );
        std::fs::write(out.join(format!("{}.html", names[k])), html).map_err(|e| format!("Cannot write {}.html: {}", names[k], e))?;
    }
    std::fs::write(out.join("logo.svg"), flexloads_core::logo::svg(256)).map_err(|e| format!("Cannot write logo.svg: {}", e))?;
    // Pictures and the walkthrough video sit beside the chapters and are copied as they are.
    let media = src.join("media");
    if media.is_dir() {
        let to = out.join("media");
        std::fs::create_dir_all(&to).map_err(|e| format!("Cannot create {}: {}", to.display(), e))?;
        for entry in std::fs::read_dir(&media).map_err(|e| format!("Cannot read {}: {}", media.display(), e))?.filter_map(|e| e.ok()) {
            if entry.path().is_file() {
                std::fs::copy(entry.path(), to.join(entry.file_name())).map_err(|e| format!("Cannot copy {}: {}", entry.path().display(), e))?;
            }
        }
    }
    Ok(pages.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_and_inline_markup() {
        let p = render("# Title\n\nSome **bold** and `code <x>`.\n\n## First part\n\n- one\n- two\n\n1. a\n2. b\n\n| A | B |\n| --- | --- |\n| 1 | `2` |\n\n```\nx < y\n```\n");
        assert_eq!(p.title, "Title");
        assert_eq!(p.sections, vec![("first-part".to_string(), "First part".to_string())]);
        assert!(p.body.contains("<strong>bold</strong>") && p.body.contains("<code>code &lt;x&gt;</code>"));
        assert!(p.body.contains("<ul>\n<li>one</li>\n<li>two</li>\n</ul>") && p.body.contains("<ol>\n<li>a</li>\n<li>b</li>\n</ol>"));
        assert!(p.body.contains("<th>A</th><th>B</th>") && p.body.contains("<td>1</td><td><code>2</code></td>"));
        assert!(p.body.contains("<pre><code>x &lt; y</code></pre>"));
    }

    #[test]
    fn links_are_rewritten_or_dropped() {
        assert_eq!(inline("[Guide](user-guide.md)"), "<a href=\"user-guide.html\">Guide</a>");
        assert_eq!(inline("[S](limits.md#software)"), "<a href=\"limits.html#software\">S</a>");
        assert_eq!(inline("[W](https://example.org/a)"), "<a href=\"https://example.org/a\">W</a>");
        assert_eq!(inline("[bad](javascript:alert(1))"), "bad)");
        assert_eq!(inline("[up](../secret.md)"), "up");
        assert_eq!(inline("a [bracket] b"), "a [bracket] b");
    }
}
