//! Pure HTML parsing helpers for adventofcode.com pages (unit-testable against fixtures).
//!
//! Everything here is a pure function of its input HTML: no IO, no clock (except
//! [`day_page`]'s `fetched_at`, which callers overwrite). Heuristics are documented in
//! `crates/adv-provider/GUIDE.md`.

use super::*;
use adv_core::doc::{Block, Doc, Inline};
use adv_core::samples::{Sample, SampleSet, SampleSource, input_hash};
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
static CAL_DAY: LazyLock<Selector> = LazyLock::new(|| sel(r#"a[class*="calendar-day"]"#));
static DIV_USER: LazyLock<Selector> = LazyLock::new(|| sel("div.user"));
static LINKS: LazyLock<Selector> = LazyLock::new(|| sel("a"));
static MAIN: LazyLock<Selector> = LazyLock::new(|| sel("main"));

static TITLE_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^-*\s*Day\s+\d+\s*:\s*(.*?)\s*-*$").unwrap());
static DAY_HREF_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"/day/(\d+)").unwrap());
static WAIT_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"please wait (one|an?|\d+) (minute|second)s?").unwrap());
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
    let mut out = DayParts { success: doc.select(&DAY_SUCCESS).next().is_some(), ..Default::default() };
    for art in doc.select(&ARTICLE) {
        out.articles.push((art.html(), answer_after(art)));
    }
    let first =
        doc.select(&ARTICLE).next().ok_or_else(|| ProviderError::Parse("day page has no article.day-desc".into()))?;
    if let Some(h2) = first.select(&H2).next() {
        let raw = collapse_ws(&h2.text().collect::<String>());
        let raw = raw.trim();
        out.title = match TITLE_RE.captures(raw) {
            Some(c) => c[1].to_string(),
            None => raw.trim_matches(|c: char| c == '-' || c.is_whitespace()).to_string(),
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
                    return el.select(&CODE).next().map(|c| c.text().collect::<String>().trim().to_string());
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
pub fn day_page_with_base(id: &PuzzleId, html: &str, page_url: &str) -> Result<PuzzleDescription, ProviderError> {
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
    let root = frag.select(&ANY_ARTICLE).next().unwrap_or_else(|| frag.root_element());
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
                        out.push(Block::Heading { level, inlines: block_inlines(c, base) });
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
                        out.push(Block::Code { text: c.text().collect() });
                    }
                    "ul" | "ol" => {
                        flush(&mut pending, out);
                        let items = c
                            .child_elements()
                            .filter(|li| li.value().name() == "li")
                            .map(|li| block_inlines(li, base))
                            .collect();
                        out.push(Block::List { ordered: e.name() == "ol", items });
                    }
                    "hr" => {
                        flush(&mut pending, out);
                        out.push(Block::Rule);
                    }
                    "div" | "blockquote" | "section" | "article" | "main" | "table" | "tbody" | "tr" | "td" => {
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
            Node::Element(_) => inline_element(ElementRef::wrap(child).expect("element node"), base, out),
            _ => {}
        }
    }
}

fn has_child_named(el: ElementRef<'_>, name: &str) -> bool {
    el.descendent_elements().skip(1).any(|d| d.value().name() == name)
}

fn inline_element(el: ElementRef<'_>, base: &str, out: &mut Vec<Inline>) {
    match el.value().name() {
        "em" | "strong" | "b" | "i" => {
            let text: String = el.text().collect();
            if has_child_named(el, "code") {
                out.push(Inline::CodeEm { text });
            } else {
                out.push(Inline::Em { text: collapse_ws(&text) });
            }
        }
        "code" => {
            if has_child_named(el, "em") {
                // Mixed `<code>ab<em>c</em></code>`: plain parts → Code, emphasized → CodeEm.
                for child in el.children() {
                    let text: String = match child.value() {
                        Node::Text(t) => t.to_string(),
                        Node::Element(_) => ElementRef::wrap(child).expect("element").text().collect(),
                        _ => continue,
                    };
                    if text.is_empty() {
                        continue;
                    }
                    let is_em = child.value().as_element().is_some_and(|e| e.name() == "em");
                    out.push(if is_em { Inline::CodeEm { text } } else { Inline::Code { text } });
                }
            } else {
                out.push(Inline::Code { text: el.text().collect() });
            }
        }
        "a" => {
            let text = collapse_ws(&el.text().collect::<String>());
            let url = el.value().attr("href").map(|h| resolve_url(h, base)).unwrap_or_default();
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
        let scheme = if scheme_end > 3 { &base[..scheme_end - 3] } else { "https" };
        return format!("{scheme}://{rest}");
    }
    let path_start = base[scheme_end..].find('/').map(|i| i + scheme_end).unwrap_or(base.len());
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

/// One extraction candidate or answer, in document order.
#[derive(Debug, Clone)]
enum Event {
    /// A `<pre><code>` block. `example` = the most recent "…example…" paragraph (lowercased) if
    /// one came before it; `fresh` = a paragraph introducing an example came after the previous
    /// block; `another` = that paragraph announces a further example ("another", "larger", …).
    Pre { text: String, example: Option<String>, fresh: bool, another: bool },
    /// A `<li>` / `<p>` with inline sample inputs and its own answer.
    Inline { inputs: Vec<String>, answer: String },
    /// An answer-like emphasised code outside `pre` and outside inline candidates. `intro` = in a
    /// paragraph introducing the next example; `ordinal` = in a paragraph about the k-th example.
    Answer { text: String, intro: bool, ordinal: Option<usize> },
}

/// One article's events, plus the last answer-like emphasis (for the single-`pre` fallback).
#[derive(Debug, Default)]
struct ArticleScan {
    events: Vec<Event>,
    first_pre: Option<String>,
    /// The last answer-like emphasised code outside `pre` (inline candidates included).
    last_answer: Option<String>,
}

/// Text of an element with `<br>` as a newline.
fn code_text(el: ElementRef<'_>) -> String {
    let mut s = String::new();
    for child in el.children() {
        match child.value() {
            Node::Text(t) => s.push_str(t),
            Node::Element(e) if e.name() == "br" => s.push('\n'),
            Node::Element(_) => s.push_str(&code_text(ElementRef::wrap(child).expect("element node"))),
            _ => {}
        }
    }
    s
}

/// An emphasised code that reads as an answer: `<code><em>x</em></code>` (the emphasised part),
/// or `<em><code>x</code></em>` when the emphasis holds nothing but the code (not a highlighted
/// phrase such as "*row `44`*" or "*How many steps to reach `ZZZ`?*").
fn answer_text(el: ElementRef<'_>) -> Option<String> {
    let parent = el.parent().and_then(ElementRef::wrap)?;
    let ok = match (el.value().name(), parent.value().name()) {
        ("em", "code") => true,
        ("code", "em") => collapse_ws(&parent.text().collect::<String>()).trim() == collapse_ws(&code_text(el)).trim(),
        _ => false,
    };
    let text = code_text(el).trim().to_string();
    (ok && !text.is_empty() && !has_ancestor(el, "pre")).then_some(text)
}

fn answers_in(el: ElementRef<'_>) -> impl Iterator<Item = String> + '_ {
    el.descendent_elements().filter_map(answer_text)
}

/// An inline token of a `li`/`p`: code (emphasised = answer-like, or not) or plain text.
#[derive(Debug)]
enum Tok {
    Code { text: String, em: bool },
    Text(String),
}

fn inline_tokens(el: ElementRef<'_>, out: &mut Vec<Tok>) {
    for child in el.children() {
        match child.value() {
            Node::Text(t) => match out.last_mut() {
                Some(Tok::Text(s)) => s.push_str(t),
                _ => out.push(Tok::Text(t.to_string())),
            },
            Node::Element(e) => {
                let c = ElementRef::wrap(child).expect("element node");
                match e.name() {
                    "code" => {
                        let em = answers_in(c).next().is_some();
                        out.push(Tok::Code { text: code_text(c), em });
                    }
                    // A nested block (list in a list item): not this item's text.
                    "ul" | "ol" | "pre" | "p" | "li" => out.push(Tok::Text(" ; ".into())),
                    _ => inline_tokens(c, out),
                }
            }
            _ => {}
        }
    }
}

/// Text between two inputs that keeps them in one list: "`a` and `b`", "`a`, `b`, or `c`".
fn is_connector(t: &str) -> bool {
    let t = collapse_ws(t).trim().to_lowercase();
    matches!(t.as_str(), "" | "," | "and" | ", and" | "or" | ", or" | "/")
}

static NUMBER_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[-+]?\d+$").unwrap());

fn is_number(s: &str) -> bool {
    NUMBER_RE.is_match(s.trim())
}

/// An inline sample in a `li` / `p`: the leading run of non-emphasised `code`s (joined by
/// "and"/","/"or") are the inputs; the answer is the item's last emphasised code after them.
/// Only when `plain_ok` and the item has no emphasised code at all: a plain integer `code` after
/// the inputs, if all such integers agree or the last one is a "total". `None` if the item
/// doesn't look like that.
fn inline_candidate(el: ElementRef<'_>, plain_ok: bool) -> Option<(Vec<String>, String)> {
    let mut toks = Vec::new();
    inline_tokens(el, &mut toks);
    let first = toks.iter().position(|t| matches!(t, Tok::Code { em: false, .. }))?;
    // Only a short lead-in before the first input ("A present with dimensions `…`").
    let lead: String =
        toks[..first].iter().filter_map(|t| if let Tok::Text(s) = t { Some(s.as_str()) } else { None }).collect();
    if toks[..first].iter().any(|t| matches!(t, Tok::Code { .. })) || collapse_ws(&lead).trim().chars().count() > 60 {
        return None;
    }
    let mut inputs = vec![];
    let mut i = first;
    let mut end = first;
    while let Some(Tok::Code { text, em: false }) = toks.get(i) {
        inputs.push(text.clone());
        end = i + 1;
        // A connector text and another plain code continue the run.
        match (toks.get(i + 1), toks.get(i + 2)) {
            (Some(Tok::Text(t)), Some(Tok::Code { em: false, .. })) if is_connector(t) => i += 2,
            (Some(Tok::Code { em: false, .. }), _) => i += 1,
            _ => break,
        }
    }
    let rest = &toks[end..];
    let has_em = toks.iter().any(|t| matches!(t, Tok::Code { em: true, .. }));
    let answer = if !has_em {
        if !plain_ok {
            return None;
        }
        let text: String =
            rest.iter().filter_map(|t| if let Tok::Text(s) = t { Some(s.as_str()) } else { None }).collect();
        // "`1` becomes `100`": a transformation step, not the puzzle's answer; "`x` means …",
        // "`""` is `2` characters …": a definition or a per-item count.
        let after = match rest.first() {
            Some(Tok::Text(s)) => collapse_ws(s).trim().to_lowercase(),
            _ => String::new(),
        };
        let first_word = after.split_whitespace().next().unwrap_or("");
        if text.to_lowercase().contains("becomes") || ["means", "is", "are"].contains(&first_word) {
            return None;
        }
        let nums: Vec<(usize, &str)> = rest
            .iter()
            .enumerate()
            .filter_map(|(i, t)| match t {
                Tok::Code { text, .. } if is_number(text) => Some((i, text.trim())),
                _ => None,
            })
            .collect();
        let (li, last) = *nums.last()?;
        let before = match li.checked_sub(1).and_then(|j| rest.get(j)) {
            Some(Tok::Text(s)) => s.to_lowercase(),
            _ => String::new(),
        };
        if !(nums.iter().all(|(_, n)| *n == last) || before.contains("total")) {
            return None;
        }
        last.to_string()
    } else {
        // The item's last emphasised code, which must come after the inputs.
        let ai = rest.iter().rposition(|t| matches!(t, Tok::Code { em: true, .. }))?;
        // "`10` players; last marble worth `1618` points: high score `8317`": a numeric input
        // next to another plain number is a parameter, not the whole input.
        if inputs.iter().all(|s| is_number(s))
            && rest[..ai].iter().any(|t| matches!(t, Tok::Code { text, em: false } if is_number(text)))
        {
            return None;
        }
        let Tok::Code { text, .. } = &rest[ai] else { unreachable!() };
        text.trim().to_string()
    };
    let inputs: Vec<String> = inputs.into_iter().filter(|s| !s.trim().is_empty()).collect();
    if answer.is_empty() || inputs.is_empty() || inputs.iter().any(|s| s.trim() == answer) {
        return None;
    }
    Some((inputs, answer))
}

fn with_newline(mut s: String) -> String {
    if !s.ends_with('\n') {
        s.push('\n');
    }
    s
}

fn is_example_p(t: &str) -> bool {
    t.contains("example")
}

/// "In this example", "the first example", "the example above": explains an example shown
/// already.
static EXPLAINS_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(this|the|that|these|those|each|both|every)( \w+)? examples?\b|examples? above|above examples?|same examples?")
        .unwrap()
});
static ORDINAL_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b(first|second|third|fourth|fifth|sixth)( \w+)? example\b").unwrap());
static ANOTHER_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b(another|larger|bigger|more|other|second|next|new)\b").unwrap());

/// An "example" paragraph that introduces a new example ("For example:", "Here are some
/// examples:"), not one that explains the one just shown ("In this example, …").
fn introduces_example(t: &str) -> bool {
    is_example_p(t) && !EXPLAINS_RE.is_match(t)
}

/// The single example ordinal a paragraph talks about ("In the second example, …"), 1-based.
fn ordinal(t: &str) -> Option<usize> {
    let mut found: Vec<usize> = ORDINAL_RE
        .captures_iter(t)
        .map(|c| ["first", "second", "third", "fourth", "fifth", "sixth"].iter().position(|w| *w == &c[1]).unwrap() + 1)
        .collect();
    found.dedup();
    match found.as_slice() {
        [k] => Some(*k),
        _ => None,
    }
}

fn lower_text(el: ElementRef<'_>) -> String {
    collapse_ws(&el.text().collect::<String>()).to_lowercase()
}

fn has_plain_code(el: ElementRef<'_>) -> bool {
    el.descendent_elements().any(|c| c.value().name() == "code" && answers_in(c).next().is_none())
}

fn scan_article(html: &str) -> ArticleScan {
    let frag = Html::parse_fragment(html);
    let root = frag.select(&ANY_ARTICLE).next().unwrap_or_else(|| frag.root_element());
    let mut out = ArticleScan::default();
    let mut example: Option<String> = None;
    // A paragraph introducing an example since the last block (for pairing blocks) …
    let mut fresh = false;
    let mut another = false;
    // … and one without an inline example of its own (for inline candidates).
    let mut inline_ok = false;
    let has_answer_em = answers_in(root).next().is_some();
    // Elements consumed as inline candidates: their emphasis is not a free-standing answer.
    let mut consumed: Vec<ElementRef<'_>> = vec![];
    let inside =
        |el: ElementRef<'_>, items: &[ElementRef<'_>]| el.ancestors().any(|a| items.iter().any(|c| c.id() == a.id()));
    for el in root.descendent_elements() {
        let name = el.value().name();
        if inside(el, &consumed) || has_ancestor(el, "pre") {
            continue;
        }
        match name {
            "p" | "li" if !has_ancestor(el, "li") || name == "li" => {
                // Inline examples only between a paragraph introducing examples and the next
                // block: after a block (or an inline example in that paragraph), lists and
                // paragraphs explain it.
                let candidate = if !inline_ok {
                    None
                } else if name == "li" {
                    // Plain-number answers only on pages without emphasised answers (2015), in a
                    // list right after the introducing paragraph.
                    let after_intro = el
                        .parent()
                        .and_then(ElementRef::wrap)
                        .and_then(|list| list.prev_siblings().find_map(ElementRef::wrap))
                        .is_some_and(|p| p.value().name() == "p" && introduces_example(&lower_text(p)));
                    inline_candidate(el, after_intro && !has_answer_em)
                } else {
                    inline_candidate(el, false)
                };
                if let Some((inputs, answer)) = candidate {
                    consumed.push(el);
                    out.last_answer = Some(answer.clone());
                    out.events.push(Event::Inline { inputs: inputs.into_iter().map(with_newline).collect(), answer });
                } else if name == "p" {
                    let t = lower_text(el);
                    if is_example_p(&t) {
                        fresh = introduces_example(&t);
                        another = fresh && ANOTHER_RE.is_match(&t);
                        inline_ok = fresh && !has_plain_code(el);
                        example = Some(t);
                    }
                }
            }
            "pre" => {
                let Some(code) = el.child_elements().find(|c| c.value().name() == "code") else {
                    continue;
                };
                let text = code_text(code);
                if text.is_empty() {
                    continue;
                }
                let text = with_newline(text);
                if out.first_pre.is_none() {
                    out.first_pre = Some(text.clone());
                }
                out.events.push(Event::Pre { text, example: example.clone(), fresh, another });
                (fresh, another, inline_ok) = (false, false, false);
            }
            "em" | "code" => {
                if let Some(text) = answer_text(el) {
                    let p = el
                        .ancestors()
                        .filter_map(ElementRef::wrap)
                        .find(|a| a.value().name() == "p")
                        .map(lower_text)
                        .unwrap_or_default();
                    out.last_answer = Some(text.clone());
                    out.events.push(Event::Answer { text, intro: introduces_example(&p), ordinal: ordinal(&p) });
                }
            }
            _ => {}
        }
    }
    out
}

fn has_ancestor(el: ElementRef<'_>, name: &str) -> bool {
    el.ancestors().any(|a| a.value().as_element().is_some_and(|e| e.name() == name))
}

/// "…the example above…", "…the same example…": part 2 talking about part 1's sample.
fn refers_back(p: &str) -> bool {
    ["above", "same", "previous", "earlier", "before"].iter().any(|w| p.contains(w))
}

/// A sample found in one article: inputs (several for "`a` and `b` both give `x`") and the
/// answer (`None` = unknown).
#[derive(Debug, Clone)]
struct Found {
    inputs: Vec<String>,
    answer: Option<String>,
    /// Part 2 only: from a `pre` whose "example" paragraph refers back to part 1.
    refers_back: bool,
}

/// A `pre` input being collected: later `pre`s with no answer between them are its state dumps.
#[derive(Default)]
struct Group {
    input: String,
    /// Answers after the block, answers naming it by ordinal ("the second example"), answers in
    /// the paragraph that introduced it.
    answers: Vec<String>,
    by_ordinal: Vec<String>,
    leading: Vec<String>,
    refers_back: bool,
}

impl Group {
    fn answer(&self) -> Option<String> {
        self.by_ordinal.last().or(self.answers.last()).or(self.leading.last()).cloned()
    }
    fn has_answer(&self) -> bool {
        self.answer().is_some()
    }
}

enum Item {
    Group(usize),
    Inline(Found),
}

/// Turn one article's events into samples (see GUIDE.md "Sample-extraction heuristics").
/// `part2`: the article is part 2, so blocks may refer back to part 1's examples.
fn pair(scan: &ArticleScan, part2: bool) -> Vec<Found> {
    let mut groups: Vec<Group> = vec![];
    let mut items: Vec<Item> = vec![];
    let mut cur: Option<usize> = None;
    // Answers in a paragraph introducing an example: the next block's, if one starts.
    let mut pending: Vec<String> = vec![];
    for ev in &scan.events {
        match ev {
            Event::Pre { example: None, .. } => {}
            Event::Pre { text, example: Some(p), fresh, another } => {
                let back = part2 && refers_back(p);
                let start = match cur {
                    None => true,
                    // A new example: an introducing paragraph after the current one got its
                    // answer, or one announcing another example. Otherwise this block shows the
                    // current example's state (dropped).
                    Some(c) => {
                        let g = &groups[c];
                        *fresh && (g.has_answer() || *another || (g.refers_back && !back))
                    }
                };
                if start {
                    groups.push(Group {
                        input: text.clone(),
                        leading: std::mem::take(&mut pending),
                        refers_back: back,
                        ..Default::default()
                    });
                    cur = Some(groups.len() - 1);
                    items.push(Item::Group(groups.len() - 1));
                } else if let Some(c) = cur {
                    groups[c].answers.append(&mut pending);
                }
            }
            Event::Inline { inputs, answer } => {
                if let Some(c) = cur.take() {
                    groups[c].answers.append(&mut pending);
                }
                pending.clear();
                items.push(Item::Inline(Found {
                    inputs: inputs.clone(),
                    answer: Some(answer.clone()),
                    refers_back: false,
                }));
            }
            Event::Answer { text, intro, ordinal } => match ordinal {
                Some(k) if *k <= groups.len() => groups[k - 1].by_ordinal.push(text.clone()),
                _ if *intro => pending.push(text.clone()),
                _ => {
                    if let Some(c) = cur {
                        groups[c].answers.append(&mut pending);
                        groups[c].answers.push(text.clone());
                    }
                }
            },
        }
    }
    if let Some(c) = cur {
        groups[c].answers.append(&mut pending);
    }
    let mut found: Vec<Found> = items
        .into_iter()
        .map(|it| match it {
            Item::Group(i) => {
                let g = &groups[i];
                Found { inputs: vec![g.input.clone()], answer: g.answer(), refers_back: g.refers_back }
            }
            Item::Inline(f) => f,
        })
        .collect();
    // Only one `pre` input and nothing else: the answer is the article's last emphasised code,
    // wherever it is (format A, unchanged).
    if let [only] = found.as_mut_slice()
        && only.answer.is_none()
        && !scan.events.iter().any(|e| matches!(e, Event::Inline { .. }))
    {
        only.answer = scan.last_answer.clone();
    }
    found
}

/// Add `input` to `part` with `answer`: into the sample with the same input, else a new one.
fn add(set: &mut SampleSet, input: &str, part: u8, answer: &str) {
    match set.samples.iter_mut().find(|s| s.hash() == input_hash(input)) {
        Some(s) => {
            let e = s.expected.entry(part).or_default();
            if e.is_empty() {
                *e = answer.to_string();
            }
        }
        None => set.samples.push(Sample::new(input, SampleSource::Extracted).with(part, answer)),
    }
}

/// Sample heuristics (see GUIDE.md "Sample-extraction heuristics").
///
/// * Candidates in document order: `<pre><code>` after a paragraph containing "example", and
///   `li` / `p` items with inline `code` inputs and their own answer right after a paragraph
///   introducing examples.
/// * Each `pre` takes the answers that follow it; a `pre` not introduced as a new example is a
///   state dump of the current one and is dropped.
/// * Part 1 falls back to the article's first `<pre><code>` when no paragraph says "example".
/// * Part 2's own candidates add part 2 to the sample with the same input or become part-2-only
///   samples. A `pre` whose "…example…" paragraph refers back ("above", "same", "previous",
///   "earlier", "before") gives its answer to the part 1 sample with the same input; with no own
///   candidates, answers one per list item are paired in order with part 1's samples, or the last
///   answer goes to part 1's only sample. Nothing else is shared between the parts.
/// * A missing answer is recorded as `""` (applies, answer unknown).
/// * Inputs are entity-decoded (by the HTML parser) and end with a newline.
pub fn extract_samples(article_htmls: &[String]) -> SampleSet {
    let mut set = SampleSet::default();
    let scans: Vec<ArticleScan> = article_htmls.iter().map(|h| scan_article(h)).collect();
    if let Some(s1) = scans.first() {
        let found = pair(s1, false);
        if found.is_empty()
            && let Some(input) = &s1.first_pre
        {
            add(&mut set, input, 1, s1.last_answer.as_deref().unwrap_or(""));
        }
        for f in &found {
            for input in &f.inputs {
                add(&mut set, input, 1, f.answer.as_deref().unwrap_or(""));
            }
        }
    }
    if let Some(s2) = scans.get(1) {
        let found = pair(s2, true);
        let (own, back): (Vec<&Found>, Vec<&Found>) = found.iter().partition(|f| !f.refers_back);
        for f in &own {
            for input in &f.inputs {
                add(&mut set, input, 2, f.answer.as_deref().unwrap_or(""));
            }
        }
        // The same block shown again ("the example above, now …"): its answer is that sample's.
        let mut matched = false;
        for f in &back {
            if let (Some(a), Some(s)) =
                (&f.answer, set.samples.iter_mut().find(|s| s.applies(1) && s.hash() == input_hash(&f.inputs[0])))
            {
                s.expected.entry(2).or_insert_with(|| a.clone());
                matched = true;
            }
        }
        if own.is_empty() && !matched && !set.samples.is_empty() {
            let per_item = list_answers(&article_htmls[1]);
            if per_item.len() >= 2 && per_item.len() <= set.samples.len() {
                for (s, a) in set.samples.iter_mut().zip(per_item) {
                    s.expected.insert(2, a);
                }
            } else if let (Some(a), [only]) = (&s2.last_answer, set.samples.as_mut_slice()) {
                // With several part 1 samples, which one part 2 means is a guess: none.
                only.expected.insert(2, a.clone());
            }
        }
    }
    set
}

/// The last answer-like emphasised code of each `li` that has one (refers-back answers, one per
/// example).
fn list_answers(html: &str) -> Vec<String> {
    static LI: LazyLock<Selector> = LazyLock::new(|| sel("li"));
    let frag = Html::parse_fragment(html);
    frag.select(&LI).filter_map(|li| answers_in(li).last()).collect()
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
    let mut progress = SetProgress { set: year, user: user_name(&doc), ..Default::default() };
    for a in doc.select(&CAL_DAY) {
        let classes: Vec<&str> = a.value().classes().collect();
        let day = classes
            .iter()
            .find_map(|c| c.strip_prefix("calendar-day").and_then(|n| n.parse::<u32>().ok()))
            .or_else(|| a.value().attr("href").and_then(|h| DAY_HREF_RE.captures(h)).and_then(|c| c[1].parse().ok()));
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
    let mut s = collapse_ws(&div.text().collect::<String>()).trim().to_string();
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
                || a.value().attr("href").is_some_and(|h| h.contains("/auth/logout"))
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
    let t = collapse_ws(&text).replace(['\u{2019}', '\u{2018}'], "'").to_lowercase();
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
        Err(ProviderError::Parse(format!("unrecognized submit response: {snippet}")))
    }
}

// ---------------------------------------------------------------------------------------------
// Private leaderboards
// ---------------------------------------------------------------------------------------------

static VIEW_HREF_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"/leaderboard/private/view/(\d+)(?:\.json)?(?:[?#].*)?$").unwrap());
/// The user's own join code, `<user id>-<hex>`, shown on the private leaderboard page.
static JOIN_CODE_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(\d+)-[0-9a-f]{6,}\b").unwrap());
static ANON_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"anonymous user #(\d+)").unwrap());
static BRACKETED_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[[^\]]*\]").unwrap());

/// The `/<year>/leaderboard/private` page: every `…/leaderboard/private/view/<id>` link is a
/// board the user belongs to. Its name is the text around the link with `[View]`-style
/// bracketed link labels removed (else the link's own text, else `leaderboard #<id>`). The
/// user's id is the prefix of their own join code (`<id>-<hex>`) on the page, when shown.
pub fn private_leaderboards(html: &str) -> Result<Memberships, ProviderError> {
    let doc = Html::parse_document(html);
    let main = doc.select(&MAIN).next().unwrap_or_else(|| doc.root_element());
    let mut boards: Vec<BoardRef> = Vec::new();
    for a in main.select(&LINKS) {
        let Some(id) = a.value().attr("href").and_then(|h| VIEW_HREF_RE.captures(h)).map(|c| c[1].to_string()) else {
            continue;
        };
        if boards.iter().any(|b| b.id == id) {
            continue;
        }
        let own = collapse_ws(&a.text().collect::<String>()).trim().to_string();
        let around = a
            .parent()
            .and_then(ElementRef::wrap)
            .map(|p| collapse_ws(&BRACKETED_RE.replace_all(&p.text().collect::<String>(), " ")).trim().to_string())
            .unwrap_or_default();
        let own_plain = own.trim_matches(|c| c == '[' || c == ']').trim().to_string();
        let name = if !around.is_empty() {
            around
        } else if !own_plain.is_empty() && !own_plain.eq_ignore_ascii_case("view") {
            own_plain
        } else {
            format!("leaderboard #{id}")
        };
        boards.push(BoardRef { id, name });
    }
    let text = collapse_ws(&main.text().collect::<String>());
    let me = JOIN_CODE_RE.captures(&text).map(|c| c[1].to_string()).or_else(|| anonymous_id(html));
    Ok(Memberships { me, boards })
}

/// The user id from a page offering "(anonymous user #<id>)" (AoC's `/settings`).
pub fn anonymous_id(html: &str) -> Option<String> {
    let doc = Html::parse_document(html);
    let text = collapse_ws(&doc.root_element().text().collect::<String>());
    ANON_RE.captures(&text).map(|c| c[1].to_string())
}

/// The text of `<main>`, collapsed, at most 200 chars (error messages from the site).
pub fn main_text(html: &str) -> String {
    let doc = Html::parse_document(html);
    let text: String = match doc.select(&MAIN).next() {
        Some(m) => m.text().collect(),
        None => doc.root_element().text().collect(),
    };
    collapse_ws(&text).trim().chars().take(200).collect()
}

/// `/<year>/leaderboard/private/view/<id>.json`. Ids and timestamps may be numbers or numeric
/// strings; `name` may be null; members without stars may lack `completion_day_level`.
pub fn leaderboard_json(set: u32, id: &str, json: &str) -> Result<Leaderboard, ProviderError> {
    use serde_json::Value;
    let bad = |what: &str| ProviderError::Parse(format!("leaderboard {id}: {what}"));
    let v: Value = serde_json::from_str(json).map_err(|e| bad(&format!("not JSON ({e})")))?;
    let text = |v: &Value| match v {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    };
    let num = |v: &Value| match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse::<f64>().ok(),
        _ => None,
    };
    let ts = |v: Option<&Value>| {
        v.and_then(num).filter(|t| *t > 0.0).and_then(|t| DateTime::<Utc>::from_timestamp(t as i64, 0))
    };
    let members = v.get("members").and_then(Value::as_object).ok_or_else(|| bad("no members"))?;
    let mut out = Vec::with_capacity(members.len());
    for (key, m) in members {
        let days = m
            .get("completion_day_level")
            .and_then(Value::as_object)
            .map(|days| {
                days.iter()
                    .filter_map(|(d, parts)| {
                        let n = parts.as_object().map_or(0, |p| p.values().filter(|x| !x.is_null()).count());
                        Some((d.parse::<u32>().ok()?, n.min(u8::MAX as usize) as u8))
                    })
                    .filter(|(_, n)| *n > 0)
                    .collect()
            })
            .unwrap_or_default();
        out.push(Member {
            id: m.get("id").and_then(text).unwrap_or_else(|| key.clone()),
            name: m.get("name").and_then(Value::as_str).map(str::to_string),
            local_score: m.get("local_score").and_then(num).unwrap_or(0.0).max(0.0) as u64,
            stars: m.get("stars").and_then(num).unwrap_or(0.0).max(0.0) as u32,
            last_star: ts(m.get("last_star_ts")),
            days,
        });
    }
    Ok(Leaderboard {
        id: id.to_string(),
        set,
        owner_id: v.get("owner_id").and_then(text).unwrap_or_else(|| id.to_string()),
        members: out,
    })
}

/// The board a join code is for: AoC codes are `<owner id>-<hex>`, and the board id is the
/// owner's id. `None` when the code doesn't look like one.
pub fn join_code_board(code: &str) -> Option<String> {
    let code = code.trim();
    let (id, rest) = code.split_once('-')?;
    (!id.is_empty()
        && id.bytes().all(|b| b.is_ascii_digit())
        && !rest.is_empty()
        && rest.bytes().all(|b| b.is_ascii_alphanumeric()))
    .then(|| id.to_string())
}
