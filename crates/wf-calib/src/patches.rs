//! Patch watcher: reads the wiki's patch notes for the newest updates and
//! flags the rules a balance or mechanics line mentions, so results that
//! depend on them carry a warning until a test re-checks them.

use anyhow::{Context, Result};
use regex::Regex;
use serde::Serialize;
use serde_json::{json, Value};
use std::sync::LazyLock;
use wf_engine::rules::{self, Rule, RULES};
use wf_import::fetch::Fetcher;
use wf_import::wiki::API;

/// Mechanic words a patch line and a rule can share. Matching is on whole
/// words, case-insensitive.
const TERMS: &[&str] = &[
    "Heat",
    "Cold",
    "Toxin",
    "Electricity",
    "Corrosive",
    "Viral",
    "Magnetic",
    "Radiation",
    "Gas",
    "Blast",
    "Slash",
    "Impact",
    "Puncture",
    "Tau",
    "Void",
    "Bind",
    "Marrow",
    "Rend",
    "armor",
    "shield",
    "shields",
    "Overguard",
    "status chance",
    "status duration",
    "status damage",
    "critical",
    "crit",
    "multishot",
    "fire rate",
    "magazine",
    "reload",
    "ammo",
    "punch through",
    "falloff",
    "Condition Overload",
    "Galvanized",
    "Peacemaker",
    "Razorwing",
    "Incarnon",
    "Enervate",
    "Cascadia Flare",
    "Arcane Velocity",
    "Ability Strength",
    "faction",
    "vulnerability",
    "damage over time",
    "DoT",
    "Bleed",
    "proc",
    "procs",
    "Steel Path",
    "level scaling",
    "Eximus",
    "burst",
    "spool",
    "beam",
    "headshot",
    "weak point",
];

/// Words that mark a line as a change to how something works.
static CHANGE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(changed?|now|no longer|increased?|decreased?|reduced?|buff(ed)?|nerf(ed)?|rework(ed)?|adjusted|fixed|will|scal(e|es|ing)|instead)\b")
        .expect("regex")
});
/// Words that mark a line as cosmetic or unrelated to the numbers.
static IGNORE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(vfx|fx|visual|visuals|ui|hud|sound|audio|animation|text|typo|description|tooltip|icon|cosmetic|skin|localization|crash|script error|camera|music|subtitle)\b")
        .expect("regex")
});

fn word_re(term: &str) -> Regex {
    Regex::new(&format!(r"(?i)\b{}\b", regex::escape(term))).expect("regex")
}

static TERM_RES: LazyLock<Vec<(&'static str, Regex)>> =
    LazyLock::new(|| TERMS.iter().map(|t| (*t, word_re(t))).collect());

/// Terms a rule talks about (id, statement and note).
fn rule_terms(r: &Rule) -> Vec<&'static str> {
    let text = format!("{} {} {}", r.id.replace(['.', '_'], " "), r.statement, r.note);
    TERM_RES.iter().filter(|(_, re)| re.is_match(&text)).map(|(t, _)| *t).collect()
}

#[derive(Debug, Clone, Serialize)]
pub struct Flag {
    pub rule: &'static str,
    pub term: &'static str,
    pub line: String,
}

/// Rules a block of patch-note lines touches.
pub fn flags(lines: &[String]) -> Vec<Flag> {
    let mut out: Vec<Flag> = Vec::new();
    let per_rule: Vec<(&'static Rule, Vec<&'static str>)> = RULES.iter().map(|r| (r, rule_terms(r))).collect();
    for line in lines {
        if !CHANGE.is_match(line) || IGNORE.is_match(line) {
            continue;
        }
        let hit: Vec<&'static str> = TERM_RES.iter().filter(|(_, re)| re.is_match(line)).map(|(t, _)| *t).collect();
        if hit.is_empty() {
            continue;
        }
        for (r, terms) in &per_rule {
            if let Some(t) = terms.iter().find(|t| hit.contains(t)) {
                if !out.iter().any(|f| f.rule == r.id) {
                    out.push(Flag { rule: r.id, term: t, line: line.clone() });
                }
            }
        }
    }
    out
}

/// One update or hotfix section of a patch-notes page.
#[derive(Debug, Clone)]
pub struct Section {
    pub title: String,
    pub url: String,
    pub lines: Vec<String>,
}

static TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)<[^>]*>").expect("regex"));
static HEADING: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)<h[2-4][^>]*>(.*?)</h[2-4]>").expect("regex"));
static BREAK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)</(li|p|div|tr|dd|dt)>|<br\s*/?>").expect("regex"));
static SECTION: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(Hotfix|Update) \d+(\.\d+)*").expect("regex"));

fn unescape(s: &str) -> String {
    s.replace("&nbsp;", " ")
        .replace("&#160;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}

/// Splits a rendered page into its "Hotfix x" / "Update x" sections.
pub fn sections(page: &str, html: &str) -> Vec<Section> {
    let marked = HEADING.replace_all(html, |c: &regex::Captures| format!("\n\u{1}{}\n", TAG.replace_all(&c[1], "")));
    let text = unescape(&TAG.replace_all(&BREAK.replace_all(&marked, "\n"), ""));
    let mut out: Vec<Section> = Vec::new();
    let mut current: Option<Section> = None;
    for raw in text.lines() {
        let line = raw.trim();
        if let Some(h) = line.strip_prefix('\u{1}') {
            let h = h.replace("[edit]", "").replace("[]", "").trim().to_string();
            if let Some(s) = current.take() {
                out.push(s);
            }
            if SECTION.is_match(&h) {
                current = Some(Section {
                    url: format!("https://wiki.warframe.com/w/{}#{}", page.replace(' ', "_"), h.replace(' ', "_")),
                    title: h,
                    lines: vec![],
                });
            }
            continue;
        }
        if let Some(s) = current.as_mut() {
            if line.len() > 3 {
                s.lines.push(line.to_string());
            }
        }
    }
    out.extend(current);
    out
}

static UPDATE_TITLE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^Update (\d+)(:|$)").expect("regex"));

/// The newest `n` "Update NN: name" pages on the wiki.
pub fn latest_update_pages(fetcher: &dyn Fetcher, n: usize) -> Result<Vec<String>> {
    let url = format!(
        "{API}?action=query&list=search&srsearch=intitle%3AUpdate&srnamespace=0&srlimit=50&srsort=create_timestamp_desc&format=json"
    );
    let v: Value = serde_json::from_slice(&fetcher.get(&url)?).context("wiki search")?;
    let mut pages: Vec<(u32, String)> = v["query"]["search"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|x| x["title"].as_str())
        .filter_map(|t| UPDATE_TITLE.captures(t).and_then(|c| c[1].parse().ok()).map(|k| (k, t.to_string())))
        .collect();
    pages.sort_by_key(|p| std::cmp::Reverse(p.0));
    pages.dedup_by_key(|p| p.0);
    Ok(pages.into_iter().take(n).map(|p| p.1).collect())
}

pub fn fetch_sections(fetcher: &dyn Fetcher, page: &str) -> Result<Vec<Section>> {
    let url = format!(
        "{API}?action=parse&prop=text&formatversion=2&format=json&page={}",
        page.replace(' ', "_").replace('&', "%26")
    );
    let v: Value = serde_json::from_slice(&fetcher.get(&url)?).with_context(|| format!("parsing {page}"))?;
    let html = v["parse"]["text"].as_str().unwrap_or_default();
    Ok(sections(page, html))
}

#[derive(Debug, Clone, Serialize)]
pub struct WatchReport {
    pub pages: Vec<String>,
    /// Sections read for the first time.
    pub new_sections: Vec<String>,
    /// First run: sections recorded as already known, nothing flagged.
    pub baseline: bool,
    pub flagged: Vec<(String, Flag)>,
}

/// Reads the newest updates' patch notes; flags rules for sections not
/// seen before. On the first run everything is recorded as the baseline
/// (the rules were read from the wiki after those patches).
pub fn watch(store: &wf_store::Store, fetcher: &dyn Fetcher, pages: usize) -> Result<WatchReport> {
    let baseline = store.patch_notes(1)?.is_empty();
    let data_version = store.latest_data_version()?.map(|d| d.id);
    let names = latest_update_pages(fetcher, pages)?;
    let mut report = WatchReport { pages: names.clone(), new_sections: vec![], baseline, flagged: vec![] };
    for page in &names {
        for s in fetch_sections(fetcher, page)? {
            let f = if baseline { vec![] } else { flags(&s.lines) };
            let stored = json!(f);
            if !store.add_patch_note(data_version, &s.title, &s.url, &stored)? {
                continue;
            }
            report.new_sections.push(s.title.clone());
            for flag in f {
                let mut o = rules::override_of(flag.rule).unwrap_or_default();
                o.needs_recheck = Some(format!("{}: {}", s.title, flag.line));
                store.set_rule_override(flag.rule, Some(&serde_json::to_value(&o)?))?;
                report.flagged.push((s.title.clone(), flag));
            }
        }
    }
    crate::load_overrides(store)?;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mechanic_lines_flag_rules_and_cosmetic_lines_do_not() {
        let lines = vec![
            "Heat status now strips armor over 2 seconds instead of instantly.".to_string(),
            "Fixed Heat proc VFX not showing on Grineer.".to_string(),
            "Added new Tennogen skins.".to_string(),
        ];
        let f = flags(&lines);
        assert!(f.iter().any(|x| x.rule == "status.heat"), "{f:?}");
        assert!(f.iter().all(|x| x.line.starts_with("Heat status")));
    }

    #[test]
    fn splits_hotfix_sections() {
        let html = r#"<h2><span id="Patch_Notes">Patch Notes</span></h2><h3><span>Hotfix 45.0.5</span></h3>
<ul><li>Fixed Corrosive procs not stacking past 10.</li><li>Changed &amp; reduced Gas cloud radius.</li></ul>
<h3>Update 45</h3><p>Viral now deals more.</p><h2>References</h2><p>nope</p>"#;
        let s = sections("Update 45: Tau", html);
        assert_eq!(s.len(), 2);
        assert_eq!(s[0].title, "Hotfix 45.0.5");
        assert_eq!(s[0].lines.len(), 2);
        assert!(s[0].lines[1].contains("Changed & reduced"));
        assert!(s[0].url.ends_with("Update_45:_Tau#Hotfix_45.0.5"));
        assert_eq!(s[1].lines, vec!["Viral now deals more.".to_string()]);
    }
}
