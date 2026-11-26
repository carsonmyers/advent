//! Pure HTML parsing helpers for adventofcode.com pages (unit-testable against fixtures).
//!
//! Everything here is a pure function of its input HTML: no IO, no clock (except
//! [`day_page`]'s `fetched_at`, which callers overwrite). Heuristics are documented in
//! `crates/adv-provider/GUIDE.md`.

use super::*;
use adv_core::doc::{Block, Doc, Inline};
use adv_core::samples::{Sample, SampleSet, SampleSource};
use regex::Regex;
use scraper::{ElementRef, Html, Node, Selector};
use std::sync::LazyLock;
use std::time::Duration;

/// Base used to absolutize links when the caller gives no page URL.
pub const DEFAULT_BASE_URL: &str = "https://adventofcode.com";

fn sel(s: &str) -> Selector {
    Selector::parse(s).expect("static selector is valid")
}

static ARTICLE: LazyLock<Selector> = LazyLock::new(|| sel("article.day-desc"));
static ANY_ARTICLE: LazyLock<Selector> = LazyLock::new(|| sel("article"));
static H2: LazyLock<Selector> = LazyLock::new(|| sel("h2"));
static CODE: LazyLock<Selector> = LazyLock::new(|| sel("code"));
static DAY_SUCCESS: LazyLock<Selector> = LazyLock::new(|| sel("p.day-success"));
static ANSWER_EM: LazyLock<Selector> = LazyLock::new(|| sel("code > em, em > code"));
static CAL_DAY: LazyLock<Selector> = LazyLock::new(|| sel(r#"a[class*="calendar-day"]"#));
static DIV_USER: LazyLock<Selector> = LazyLock::new(|| sel("div.user"));
static LINKS: LazyLock<Selector> = LazyLock::new(|| sel("a"));
static MAIN: LazyLock<Selector> = LazyLock::new(|| sel("main"));

static TITLE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^-*\s*Day\s+\d+\s*:\s*(.*?)\s*-*$").unwrap());
static DAY_HREF_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"/day/(\d+)").unwrap());
static WAIT_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"please wait (one|an?|\d+) (minute|second)s?").unwrap());
static LEFT_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"you have (?:(\d+)m)?\s*(?:(\d+)s)?\s*left to wait").unwrap());
static STAR_COUNT_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s*\d+\s*\*\s*$").unwrap());
static AOCPP_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s*\(AoC\+\+\)\s*").unwrap());

// ---------------------------------------------------------------------------------------------
// Day page
// ---------------------------------------------------------------------------------------------

/// Raw structure of a day page, before conversion.
#[derive(Debug, Clone, Default)]
pub(crate) struct DayParts {
    pub title: String,
    /// Outer HTML of each `article.day-desc`, with the answer shown after it (if any).
    pub articles: Vec<(String, Option<String>)>,
    /// `p.day-success` present ("Both parts of this puzzle are complete!").
    pub success: bool,
}

impl DayParts {
    /// Nothing more can appear on this page: both answers are shown, or AoC says it's complete.
    pub fn is_complete(&self) -> bool {
        self.success || (self.articles.len() >= 2 && self.articles.iter().all(|(_, a)| a.is_some()))
    }
}

pub(crate) fn split_day(html: &str) -> Result<DayParts, ProviderError> {
    let doc = Html::parse_document(html);
    let mut out = DayParts {
        success: doc.select(&DAY_SUCCESS).next().is_some(),
        ..Default::default()
    };
    for art in doc.select(&ARTICLE) {
        out.articles.push((art.html(), answer_after(art)));
    }
    let first = doc
        .select(&ARTICLE)
        .next()
        .ok_or_else(|| ProviderError::Parse("day page has no article.day-desc".into()))?;
    if let Some(h2) = first.select(&H2).next() {
        let raw = collapse_ws(&h2.text().collect::<String>());
        let raw = raw.trim();
        out.title = match TITLE_RE.captures(raw) {
            Some(c) => c[1].to_string(),
            None => raw
                .trim_matches(|c: char| c == '-' || c.is_whitespace())
                .to_string(),
        };
    }
    Ok(out)
}

/// The `<p>Your puzzle answer was <code>X</code>.</p>` following `article` (before the next one).
fn answer_after(article: ElementRef<'_>) -> Option<String> {
    for sib in article.next_siblings() {
        let Some(el) = ElementRef::wrap(sib) else {
            continue;
        };
        match el.value().name() {
            "article" => return None,
            "p" => {
                let text = collapse_ws(&el.text().collect::<String>());
                if text.trim_start().starts_with("Your puzzle answer was") {
                    return el
                        .select(&CODE)
                        .next()
                        .map(|c| c.text().collect::<String>().trim().to_string());
                }
            }
            _ => {}
        }
    }
    None
}

/// Parse a day page into title, per-part docs and known answers, plus extracted samples.
/// Links are absolutized against `https://adventofcode.com/<year>/day/<day>`.
pub fn day_page(id: &PuzzleId, html: &str) -> Result<PuzzleDescription, ProviderError> {
    let url = format!("{DEFAULT_BASE_URL}/{}/day/{}", id.set, id.puzzle);
    day_page_with_base(id, html, &url)
}

/// [`day_page`] with an explicit page URL used to absolutize relative links.
pub fn day_page_with_base(
    id: &PuzzleId,
    html: &str,
    page_url: &str,
) -> Result<PuzzleDescription, ProviderError> {
    let parts = split_day(html)?;
    let htmls: Vec<String> = parts.articles.iter().map(|(h, _)| h.clone()).collect();
    Ok(PuzzleDescription {
        id: id.clone(),
        title: parts.title.clone(),
        parts: parts
            .articles
            .iter()
            .enumerate()
            .map(|(i, (h, answer))| PartDescription {
                part: (i + 1) as u8,
                doc: article_to_doc_with_base(h, page_url),
                answer: answer.clone(),
            })
            .collect(),
        samples: extract_samples(&htmls),
        fetched_at: Utc::now(),
    })
}

// ---------------------------------------------------------------------------------------------
// Article → Doc
// ---------------------------------------------------------------------------------------------

/// Convert one `article.day-desc` element's HTML to a [`Doc`]. Relative links are resolved
/// against [`DEFAULT_BASE_URL`].
pub fn article_to_doc(article_html: &str) -> Doc {
    article_to_doc_with_base(article_html, DEFAULT_BASE_URL)
}

/// [`article_to_doc`] with an explicit base/page URL for resolving relative links.
pub fn article_to_doc_with_base(article_html: &str, page_url: &str) -> Doc {
    let frag = Html::parse_fragment(article_html);
    let root = frag
        .select(&ANY_ARTICLE)
        .next()
        .unwrap_or_else(|| frag.root_element());
    let mut blocks = Vec::new();
    convert_blocks(root, page_url, &mut blocks);
    Doc { blocks }
}

fn convert_blocks(el: ElementRef<'_>, base: &str, out: &mut Vec<Block>) {
    let mut pending: Vec<Inline> = Vec::new();
    let flush = |pending: &mut Vec<Inline>, out: &mut Vec<Block>| {
        let inl = normalize(std::mem::take(pending));
        if !inl.is_empty() {
            out.push(Block::Para { inlines: inl });
        }
    };
    for child in el.children() {
        match child.value() {
            Node::Text(t) => push_text(&mut pending, t),
            Node::Element(e) => {
                let c = ElementRef::wrap(child).expect("element node");
                match e.name() {
                    "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                        flush(&mut pending, out);
                        let level = e.name()[1..].parse().unwrap_or(2);
                        out.push(Block::Heading {
                            level,
                            inlines: block_inlines(c, base),
                        });
                    }
                    "p" => {
                        flush(&mut pending, out);
                        let inl = block_inlines(c, base);
                        if !inl.is_empty() {
                            out.push(Block::Para { inlines: inl });
                        }
                    }
                    "pre" => {
                        flush(&mut pending, out);
                        out.push(Block::Code {
                            text: c.text().collect(),
                        });
                    }
                    "ul" | "ol" => {
                        flush(&mut pending, out);
                        let items = c
                            .child_elements()
                            .filter(|li| li.value().name() == "li")
                            .map(|li| block_inlines(li, base))
                            .collect();
                        out.push(Block::List {
                            ordered: e.name() == "ol",
                            items,
                        });
                    }
                    "hr" => {
                        flush(&mut pending, out);
                        out.push(Block::Rule);
                    }
                    "div" | "blockquote" | "section" | "article" | "main" | "table" | "tbody"
                    | "tr" | "td" => {
                        flush(&mut pending, out);
                        convert_blocks(c, base, out);
                    }
                    "script" | "style" => {}
                    _ => inline_element(c, base, &mut pending),
                }
            }
            _ => {}
        }
    }
    flush(&mut pending, out);
}

fn block_inlines(el: ElementRef<'_>, base: &str) -> Vec<Inline> {
    let mut v = Vec::new();
    collect_inlines(el, base, &mut v);
    normalize(v)
}

fn collect_inlines(el: ElementRef<'_>, base: &str, out: &mut Vec<Inline>) {
    for child in el.children() {
        match child.value() {
            Node::Text(t) => push_text(out, t),
            Node::Element(_) => {
                inline_element(ElementRef::wrap(child).expect("element node"), base, out)
            }
            _ => {}
        }
    }
}

fn has_child_named(el: ElementRef<'_>, name: &str) -> bool {
    el.descendent_elements()
        .skip(1)
        .any(|d| d.value().name() == name)
}

fn inline_element(el: ElementRef<'_>, base: &str, out: &mut Vec<Inline>) {
    match el.value().name() {
        "em" | "strong" | "b" | "i" => {
            let text: String = el.text().collect();
            if has_child_named(el, "code") {
                out.push(Inline::CodeEm { text });
            } else {
                out.push(Inline::Em {
                    text: collapse_ws(&text),
                });
            }
        }
        "code" => {
            if has_child_named(el, "em") {
                // Mixed `<code>ab<em>c</em></code>`: plain parts → Code, emphasized → CodeEm.
                for child in el.children() {
                    let text: String = match child.value() {
                        Node::Text(t) => t.to_string(),
                        Node::Element(_) => {
                            ElementRef::wrap(child).expect("element").text().collect()
                        }
                        _ => continue,
                    };
                    if text.is_empty() {
                        continue;
                    }
                    let is_em = child.value().as_element().is_some_and(|e| e.name() == "em");
                    out.push(if is_em {
                        Inline::CodeEm { text }
                    } else {
                        Inline::Code { text }
                    });
                }
            } else {
                out.push(Inline::Code {
                    text: el.text().collect(),
                });
            }
        }
        "a" => {
            let text = collapse_ws(&el.text().collect::<String>());
            let url = el
                .value()
                .attr("href")
                .map(|h| resolve_url(h, base))
                .unwrap_or_default();
            out.push(Inline::Link { text, url });
        }
        "br" => out.push(Inline::Text { text: "\n".into() }),
        "script" | "style" => {}
        _ => collect_inlines(el, base, out),
    }
}

fn collapse_ws(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut ws = false;
    for c in s.chars() {
        if c.is_whitespace() && c != '\u{a0}' {
            if !ws {
                out.push(' ');
            }
            ws = true;
        } else {
            out.push(c);
            ws = false;
        }
    }
    out
}

fn push_text(out: &mut Vec<Inline>, s: &str) {
    let s = collapse_ws(s);
    if s.is_empty() {
        return;
    }
    if let Some(Inline::Text { text }) = out.last_mut() {
        if text.ends_with(' ') && s.starts_with(' ') {
            text.push_str(&s[1..]);
        } else {
            text.push_str(&s);
        }
    } else {
        out.push(Inline::Text { text: s });
    }
}

/// Merge adjacent text, trim the block's outer whitespace, drop empty text runs.
fn normalize(v: Vec<Inline>) -> Vec<Inline> {
    let mut out: Vec<Inline> = Vec::with_capacity(v.len());
    for i in v {
        match (out.last_mut(), i) {
            (Some(Inline::Text { text: a }), Inline::Text { text: b }) => a.push_str(&b),
            (_, i) => out.push(i),
        }
    }
    if let Some(Inline::Text { text }) = out.first_mut() {
        *text = text.trim_start().to_string();
    }
    if let Some(Inline::Text { text }) = out.last_mut() {
        *text = text.trim_end().to_string();
    }
    out.retain(|i| !matches!(i, Inline::Text { text } if text.is_empty()));
    out
}

/// Resolve `href` against `base` (a page URL or site root). Minimal RFC 3986 subset that covers
/// AoC's links: absolute, scheme-relative, root-relative, fragment-only and path-relative.
pub fn resolve_url(href: &str, base: &str) -> String {
    let href = href.trim();
    if href.contains("://") || href.starts_with("mailto:") || href.starts_with("data:") {
        return href.to_string();
    }
    let base = base.trim_end_matches('/');
    let scheme_end = base.find("://").map(|i| i + 3).unwrap_or(0);
    if let Some(rest) = href.strip_prefix("//") {
        let scheme = if scheme_end > 3 {
            &base[..scheme_end - 3]
        } else {
            "https"
        };
        return format!("{scheme}://{rest}");
    }
    let path_start = base[scheme_end..]
        .find('/')
        .map(|i| i + scheme_end)
        .unwrap_or(base.len());
    let origin = &base[..path_start];
    if href.starts_with('/') {
        return format!("{origin}{href}");
    }
    let page = base.split('#').next().unwrap_or(base);
    if href.starts_with('#') {
        return format!("{page}{href}");
    }
    let page = page.split('?').next().unwrap_or(page);
    // Directory of the page: everything up to the last '/' of the path part.
    let dir = match page[path_start..].rfind('/') {
        Some(i) => &page[..path_start + i + 1],
        None => return format!("{origin}/{href}"),
    };
    format!("{dir}{href}")
}

// ---------------------------------------------------------------------------------------------
// Samples
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Default)]
struct ArticleSamples {
    first_pre: Option<String>,
    /// Every `<pre><code>` that follows a `<p>` mentioning "example", with the (lowercased)
    /// text of the most recent such paragraph, in document order.
    after_example: Vec<(String, String)>,
    expected: Option<String>,
}

fn has_ancestor(el: ElementRef<'_>, name: &str) -> bool {
    el.ancestors()
        .any(|a| a.value().as_element().is_some_and(|e| e.name() == name))
}

fn scan_article(html: &str) -> ArticleSamples {
    let frag = Html::parse_fragment(html);
    let root = frag
        .select(&ANY_ARTICLE)
        .next()
        .unwrap_or_else(|| frag.root_element());
    let mut out = ArticleSamples::default();
    let mut example_p: Option<String> = None;
    for el in root.descendent_elements() {
        match el.value().name() {
            "p" => {
                let t = collapse_ws(&el.text().collect::<String>()).to_lowercase();
                if t.contains("example") {
                    example_p = Some(t);
                }
            }
            "pre" => {
                let Some(code) = el.child_elements().find(|c| c.value().name() == "code") else {
                    continue;
                };
                let mut text: String = code.text().collect();
                if text.is_empty() {
                    continue;
                }
                if !text.ends_with('\n') {
                    text.push('\n');
                }
                if out.first_pre.is_none() {
                    out.first_pre = Some(text.clone());
                }
                if let Some(p) = &example_p {
                    out.after_example.push((text, p.clone()));
                }
            }
            _ => {}
        }
    }
    out.expected = root
        .select(&ANSWER_EM)
        .filter(|e| !has_ancestor(*e, "pre"))
        .last()
        .map(|e| e.text().collect::<String>().trim().to_string())
        .filter(|s| !s.is_empty());
    out
}

/// "…the example above…", "…the same example…": part 2 talking about part 1's sample.
fn refers_back(p: &str) -> bool {
    ["above", "same", "previous", "earlier", "before"]
        .iter()
        .any(|w| p.contains(w))
}

/// Sample heuristics (see GUIDE.md): first `<pre><code>` after a paragraph containing
/// "example"; expected = last `<code><em>` / `<em><code>` in that article.
///
/// * Part 1 falls back to the article's first `<pre><code>` when no paragraph says "example".
/// * Part 2 gets its own input only from a `<pre><code>` whose preceding "…example…" paragraph
///   doesn't refer back to the earlier one ("above", "same", "previous", "earlier", "before");
///   otherwise it reuses part 1's input with part 2's expected answer (if one was found).
/// * Inputs are entity-decoded (by the HTML parser) and end with a newline.
pub fn extract_samples(article_htmls: &[String]) -> SampleSet {
    let mut set = SampleSet::default();
    let scans: Vec<ArticleSamples> = article_htmls.iter().map(|h| scan_article(h)).collect();
    let p1_input = scans.first().and_then(|s| {
        s.after_example
            .first()
            .map(|(t, _)| t.clone())
            .or(s.first_pre.clone())
    });
    if let (Some(s1), Some(input)) = (scans.first(), &p1_input) {
        set.part1.push(Sample {
            input: input.clone(),
            expected: s1.expected.clone(),
            source: SampleSource::Extracted,
        });
    }
    if let Some(s2) = scans.get(1) {
        let own = s2.after_example.iter().find(|(_, p)| !refers_back(p));
        match (own, &p1_input) {
            (Some((input, _)), _) => set.part2.push(Sample {
                input: input.clone(),
                expected: s2.expected.clone(),
                source: SampleSource::Extracted,
            }),
            (None, Some(input)) if s2.expected.is_some() => set.part2.push(Sample {
                input: input.clone(),
                expected: s2.expected.clone(),
                source: SampleSource::Extracted,
            }),
            _ => {}
        }
    }
    set
}

// ---------------------------------------------------------------------------------------------
// Calendar / login
// ---------------------------------------------------------------------------------------------

/// Calendar page → stars per day and user name.
///
/// Days are the `<a class="calendar-dayN …">` links (`calendar-complete` = 1 star,
/// `calendar-verycomplete` = 2). Locked days have no link and are absent from `stars`.
pub fn calendar(year: u32, html: &str) -> Result<SetProgress, ProviderError> {
    let doc = Html::parse_document(html);
    let mut progress = SetProgress {
        set: year,
        user: user_name(&doc),
        ..Default::default()
    };
    for a in doc.select(&CAL_DAY) {
        let classes: Vec<&str> = a.value().classes().collect();
        let day = classes
            .iter()
            .find_map(|c| {
                c.strip_prefix("calendar-day")
                    .and_then(|n| n.parse::<u32>().ok())
            })
            .or_else(|| {
                a.value()
                    .attr("href")
                    .and_then(|h| DAY_HREF_RE.captures(h))
                    .and_then(|c| c[1].parse().ok())
            });
        let Some(day) = day else { continue };
        let stars = if classes.contains(&"calendar-verycomplete") {
            2
        } else if classes.contains(&"calendar-complete") {
            1
        } else {
            0
        };
        let e = progress.stars.entry(day).or_insert(0);
        *e = (*e).max(stars);
    }
    Ok(progress)
}

fn user_name(doc: &Html) -> Option<String> {
    let div = doc.select(&DIV_USER).next()?;
    let mut s = collapse_ws(&div.text().collect::<String>())
        .trim()
        .to_string();
    loop {
        let before = s.clone();
        s = STAR_COUNT_RE.replace(&s, "").to_string();
        s = AOCPP_RE.replace_all(&s, " ").trim().to_string();
        if s == before {
            break;
        }
    }
    (!s.is_empty()).then_some(s)
}

/// True if the page shows a logged-in user (`[Log Out]` link or `div.user`).
pub fn is_logged_in(html: &str) -> bool {
    let doc = Html::parse_document(html);
    doc.select(&DIV_USER).next().is_some()
        || doc.select(&LINKS).any(|a| {
            a.text().collect::<String>().trim() == "[Log Out]"
                || a.value()
                    .attr("href")
                    .is_some_and(|h| h.contains("/auth/logout"))
        })
}

// ---------------------------------------------------------------------------------------------
// Submit
// ---------------------------------------------------------------------------------------------

/// Answer-submission response page → outcome.
pub fn submit_response(html: &str) -> Result<SubmitOutcome, ProviderError> {
    let doc = Html::parse_document(html);
    let text: String = match doc.select(&MAIN).next() {
        Some(m) => m.text().collect(),
        None => doc.root_element().text().collect(),
    };
    let t = collapse_ws(&text)
        .replace(['\u{2019}', '\u{2018}'], "'")
        .to_lowercase();
    if t.contains("that's the right answer") {
        Ok(SubmitOutcome::Correct)
    } else if t.contains("you don't seem to be solving the right level") {
        Ok(SubmitOutcome::WrongLevel)
    } else if t.contains("you gave an answer too recently") {
        let wait = LEFT_RE.captures(&t).and_then(|c| {
            let m: u64 = c.get(1).and_then(|m| m.as_str().parse().ok()).unwrap_or(0);
            let s: u64 = c.get(2).and_then(|m| m.as_str().parse().ok()).unwrap_or(0);
            (c.get(1).is_some() || c.get(2).is_some()).then(|| Duration::from_secs(m * 60 + s))
        });
        Ok(SubmitOutcome::RateLimited { wait })
    } else if t.contains("that's not the right answer") {
        let hint = if t.contains("your answer is too high") {
            Some(Hint::TooHigh)
        } else if t.contains("your answer is too low") {
            Some(Hint::TooLow)
        } else {
            None
        };
        let wait = WAIT_RE.captures(&t).map(|c| {
            let n: u64 = match &c[1] {
                "one" | "a" | "an" => 1,
                n => n.parse().unwrap_or(1),
            };
            Duration::from_secs(if &c[2] == "minute" { n * 60 } else { n })
        });
        Ok(SubmitOutcome::Wrong { hint, wait })
    } else {
        let snippet: String = t.trim().chars().take(200).collect();
        Err(ProviderError::Parse(format!(
            "unrecognized submit response: {snippet}"
        )))
    }
}
