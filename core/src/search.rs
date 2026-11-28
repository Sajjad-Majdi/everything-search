//! One search for everything: apps, open windows, settings, actions, calculator, files (Everything).
//! Normal typing has no AI and answers from memory; files come from Everything's IPC (15-60 ms).
//! Wrong keyboard layout: when the typed text finds nothing local and the other-layout text does, the other text
//! is used and `layout_switched` says so (the bar shows «قعسف ↺» to undo).
use crate::apps::App;
use crate::settings::{CATALOG, Setting};
use crate::winlist::WinInfo;
use serde_json::{Value, json};
use std::time::Duration;

/// Persian letters that come in two forms (Arabic keyboards, old texts) and marks that do not change a word.
pub fn fold(s: &str) -> String {
    s.chars()
        .filter(|c| !matches!(*c, '\u{064B}'..='\u{065F}' | '\u{0670}' | '\u{200C}' | '\u{200D}' | '\u{200F}' | '\u{200E}'))
        .map(|c| match c {
            'ي' | 'ى' => 'ی',
            'ك' => 'ک',
            'ة' => 'ه',
            'أ' | 'إ' | 'ٱ' => 'ا',
            'ؤ' => 'و',
            '‌' => ' ',
            _ => c,
        })
        .flat_map(|c| c.to_lowercase())
        .collect()
}

/// For each character of `fold(s)`, the index of the character of `s` it came from (marks that fold drops, like
/// ZWNJ and diacritics, have no entry).
fn fold_origin(s: &str) -> Vec<usize> {
    let mut out = vec![];
    for (i, c) in s.chars().enumerate() {
        let n = fold(&c.to_string()).chars().count();
        out.extend(std::iter::repeat_n(i, n));
    }
    out
}

/// Score `name` for query `q` (higher = better) and the matched character positions in `name` (for accent
/// colouring; positions of the original text, not of the folded one). None = no match.
pub fn score(q: &str, name: &str) -> Option<(i32, Vec<usize>)> {
    let (sc, folded) = score_folded(q, name)?;
    let origin = fold_origin(name);
    let mut m: Vec<usize> = folded.into_iter().filter_map(|i| origin.get(i).copied()).collect();
    m.dedup();
    Some((sc, m))
}

fn score_folded(q: &str, name: &str) -> Option<(i32, Vec<usize>)> {
    let qf: Vec<char> = fold(q.trim()).chars().collect();
    if qf.is_empty() {
        return None;
    }
    let nf: Vec<char> = fold(name).chars().collect();
    let nl = nf.len();
    let qs: String = qf.iter().collect();
    let ns: String = nf.iter().collect();
    let pos = |start: usize, len: usize| (start..start + len).collect::<Vec<_>>();
    // character index of a byte offset in ns
    let ci = |byte: usize| ns[..byte].chars().count();
    let short = (40 - nl as i32).max(0); // shorter names win ties
    if ns == qs {
        return Some((1000 + short, pos(0, qf.len())));
    }
    if ns.starts_with(&qs) {
        return Some((900 + short, pos(0, qf.len())));
    }
    // a word starts with the query
    let word_starts: Vec<usize> = (0..nl).filter(|&i| i == 0 || !nf[i - 1].is_alphanumeric()).collect();
    for &w in &word_starts {
        if nf[w..].starts_with(&qf) {
            return Some((800 + short, pos(w, qf.len())));
        }
    }
    // every query word is the start of some word ("vis stu" -> Visual Studio)
    let qwords: Vec<&str> = qs.split_whitespace().collect();
    if qwords.len() > 1 {
        let mut hits = vec![];
        let ok = qwords.iter().all(|qw| {
            let qwc: Vec<char> = qw.chars().collect();
            word_starts.iter().find(|&&w| nf[w..].starts_with(&qwc)).map(|&w| hits.extend(pos(w, qwc.len()))).is_some()
        });
        if ok {
            hits.sort();
            hits.dedup();
            return Some((700 + short, hits));
        }
    }
    if let Some(b) = ns.find(&qs) {
        return Some((500 + short, pos(ci(b), qf.len())));
    }
    // initials: "vsc" -> Visual Studio Code
    if qf.len() >= 2 && !qs.contains(' ') && word_starts.len() >= qf.len() {
        let mut hits = vec![];
        let mut k = 0;
        for &w in &word_starts {
            if k < qf.len() && nf[w] == qf[k] {
                hits.push(w);
                k += 1;
            }
        }
        if k == qf.len() {
            return Some((400 + short, hits));
        }
    }
    // in-order letters, fewer gaps first (at least 3 letters, so 2 letters never match everything)
    if qf.len() >= 3 && !qs.contains(' ') {
        let mut hits = vec![];
        let mut k = 0;
        for (i, c) in nf.iter().enumerate() {
            if k < qf.len() && *c == qf[k] {
                hits.push(i);
                k += 1;
            }
        }
        if k == qf.len() {
            let span = (hits.last().unwrap() - hits[0]) as i32;
            return Some((200 - span.min(150) + short / 4, hits));
        }
    }
    None
}

#[derive(Clone, Debug)]
pub struct Hit {
    /// "app" | "window" | "setting" | "action" | "file" | "calc"
    pub kind: &'static str,
    pub title: String,
    pub detail: String,
    /// what to act on: app id, hwnd, setting id, file path
    pub target: String,
    pub score: i32,
    pub matched: Vec<usize>,
}

impl Hit {
    pub fn json(&self) -> Value {
        json!({"kind": self.kind, "title": self.title, "detail": self.detail, "target": self.target, "score": self.score, "matched": self.matched})
    }
}

fn best_of(q: &str, names: &[&str]) -> Option<(i32, Vec<usize>, usize)> {
    names.iter().enumerate().filter_map(|(i, n)| score(q, n).map(|(s, m)| (s, m, i))).max_by_key(|x| x.0)
}

pub fn search_apps(q: &str, apps: &[App], max: usize) -> Vec<Hit> {
    let mut v: Vec<Hit> = apps
        .iter()
        .filter_map(|a| {
            let (s, m) = score(q, &a.name)?;
            Some(Hit { kind: "app", title: a.name.clone(), detail: if a.packaged { "App".into() } else { a.path.clone() }, target: a.id.clone(), score: s, matched: m })
        })
        .collect();
    v.sort_by(|a, b| b.score.cmp(&a.score).then(a.title.len().cmp(&b.title.len())));
    v.truncate(max);
    v
}

pub fn search_windows(q: &str, wins: &[WinInfo], max: usize) -> Vec<Hit> {
    let mut v: Vec<Hit> = wins
        .iter()
        .filter_map(|w| {
            let exe = std::path::Path::new(&w.exe).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            let (s, m, i) = best_of(q, &[&w.title, &exe])?;
            // a match on the exe name alone ("chrome") ranks below the app itself
            Some(Hit { kind: "window", title: w.title.clone(), detail: exe, target: w.hwnd.to_string(), score: if i == 0 { s - 20 } else { s - 300 }, matched: if i == 0 { m } else { vec![] } })
        })
        .collect();
    v.sort_by(|a, b| b.score.cmp(&a.score));
    v.truncate(max);
    v
}

pub fn search_settings(q: &str, max: usize) -> Vec<Hit> {
    let mut v: Vec<Hit> = CATALOG
        .iter()
        .filter_map(|s: &Setting| {
            let mut names: Vec<&str> = vec![s.en, s.fa];
            names.extend_from_slice(s.words);
            // "vol 30", "dark on": the first word decides
            let first = q.split_whitespace().next().unwrap_or(q);
            let (sc, m, i) = best_of(q, &names).or_else(|| best_of(first, &names))?;
            // power actions only for a real word start of 3+ letters ("sl" or "lo" must never offer Sleep or
            // Lock as the best match)
            if s.kind == crate::settings::Kind::Action && (q.trim().chars().count() < 3 || sc < 800) {
                return None;
            }
            let persian = crate::layout::is_persian(q);
            let (title, matched) = if i == 1 || (persian && i > 1) { (s.fa.to_string(), if i == 1 { m } else { vec![] }) } else { (s.en.to_string(), if i == 0 { m } else { vec![] }) };
            let kind = if s.kind == crate::settings::Kind::Action { "action" } else { "setting" };
            Some(Hit { kind, title, detail: if s.uri.is_empty() { String::new() } else { s.uri.to_string() }, target: s.id.to_string(), score: sc - 10, matched })
        })
        .collect();
    v.sort_by(|a, b| b.score.cmp(&a.score));
    v.truncate(max);
    v
}

/// Files from Everything (name terms; most recent first). Err when Everything is not running.
pub fn search_files(q: &str, max: u32) -> Result<(u32, Vec<Hit>), String> {
    use crate::evipc::*;
    let terms = q.trim();
    if terms.chars().count() < 2 {
        return Ok((0, vec![]));
    }
    // system, build and program folders are left out by Everything itself (a build folder can hold thousands of
    // newer matches); what slips through is dropped after
    let q = format!("{terms} {JUNK_TERMS}");
    let r = query(&q, max * 8, REQ_NAME | REQ_PATH | REQ_MODIFIED, SORT_DATE_MODIFIED_DESC, false, Duration::from_millis(1500))?;
    let mut hits: Vec<Hit> = r
        .items
        .into_iter()
        .filter(|it| !junk(&it.full()))
        .map(|it| {
            let (s, m) = score(terms, &it.name).unwrap_or((100, vec![]));
            // a file never takes the top card from an app, window or setting with the same match
            Hit { kind: "file", title: it.name.clone(), detail: it.path.clone(), target: it.full(), score: s - 150, matched: m }
        })
        .collect();
    // the better name match first ("rust..." before "trust..."); among equals the newest stays first (stable sort)
    hits.sort_by_key(|h| -h.score);
    hits.truncate(max as usize);
    Ok((r.total, hits))
}

/// Files the user saved or changed lately in their own folders (Desktop, Downloads, Documents, Pictures, Videos,
/// Music), newest first, from Everything: what the Start page shows as "Recent" (Windows' own recent list is
/// often switched off).
pub fn recent_changed(max: u32) -> Result<Vec<crate::evipc::Item>, String> {
    use crate::evipc::*;
    let home = std::env::var("USERPROFILE").map_err(|_| "no USERPROFILE")?;
    let dirs = ["Desktop", "Downloads", "Documents", "Pictures", "Videos", "Music"];
    let paths: Vec<String> = dirs.iter().map(|d| format!("\"{home}\\{d}\\\"")).collect();
    let q = format!("file: dm:last30days <{}> !ext:ini;lnk;tmp;crdownload;part;partial;log;db;dat;lock", paths.join("|"));
    let r = query(&q, max * 4, REQ_NAME | REQ_PATH | REQ_MODIFIED, SORT_DATE_MODIFIED_DESC, false, Duration::from_millis(1500))?;
    Ok(r.items.into_iter().filter(|it| !junk(&it.full()) && !it.name.starts_with('~') && !it.name.starts_with('.')).take(max as usize).collect())
}

/// The same as `junk`, as Everything exclusions.
pub const JUNK_TERMS: &str = r#"!c:\windows\ !\appdata\ !\$recycle.bin\ !\node_modules\ !\.git\ !\target\debug\ !\target\release\ !\windowsapps\ !\__pycache__\ !"c:\program files" !"c:\programdata" !\.vscode\extensions\ !\.cargo\ !\.rustup\ !\site-packages\ !"\user data\" !\default\network\ !\default\storage\ !ext:dll;pf;tmp;mui;pdb;pyc;cat;manifest"#;

/// System, temp and tool folders nobody opens from a search box.
pub fn junk(path: &str) -> bool {
    let p = path.to_lowercase();
    const PARTS: &[&str] = &[
        r"c:\windows\",
        r"\appdata\",
        r"\$recycle.bin\",
        r"\node_modules\",
        r"\.git\",
        r"\target\debug\",
        r"\target\release\",
        r"\appdata\local\microsoft\windows\",
        r"\programdata\microsoft\windows\wer\",
        r"\windowsapps\",
        r"\__pycache__\",
        r"c:\program files",
        r"c:\programdata\",
        r"\.vscode\extensions\",
        r"\.cargo\",
        r"\.rustup\",
        r"\site-packages\",
        r"\user data\",
        r"\default\network\",
        r"\default\storage\",
    ];
    PARTS.iter().any(|x| p.contains(x)) || [".pf", ".tmp", ".dll", ".mui", ".pdb", ".pyc"].iter().any(|e| p.ends_with(e))
}

#[derive(Clone, Debug, Default)]
pub struct Results {
    pub query: String,
    /// Some(other text) when the wrong-layout fix was used
    pub layout_switched: Option<String>,
    pub calc: Option<crate::calc::Answer>,
    pub apps: Vec<Hit>,
    pub windows: Vec<Hit>,
    pub settings: Vec<Hit>,
    pub files: Vec<Hit>,
    pub files_total: u32,
    /// "" when Everything answered; else why files are missing ("Everything is not running")
    pub files_note: String,
}

impl Results {
    pub fn local_count(&self) -> usize {
        self.apps.len() + self.windows.len() + self.settings.len()
    }
    /// The single best hit (the top card).
    pub fn top(&self) -> Option<&Hit> {
        self.apps.iter().chain(&self.windows).chain(&self.settings).chain(&self.files).max_by_key(|h| h.score)
    }
    pub fn json(&self) -> Value {
        let list = |v: &Vec<Hit>| v.iter().map(|h| h.json()).collect::<Vec<_>>();
        json!({
            "query": self.query, "layout_switched": self.layout_switched,
            "calc": self.calc.as_ref().map(|c| json!({"value": c.value, "text": c.text, "expr": c.expr})),
            "top": self.top().map(|h| h.json()),
            "apps": list(&self.apps), "windows": list(&self.windows), "settings": list(&self.settings),
            "files": list(&self.files), "files_total": self.files_total, "files_note": self.files_note,
        })
    }
}

fn local(q: &str, apps: &[App], wins: &[WinInfo], n: usize) -> Results {
    Results { query: q.to_string(), apps: search_apps(q, apps, n), windows: search_windows(q, wins, n), settings: search_settings(q, n), ..Default::default() }
}

/// The full search. `files`: also ask Everything (the bar does it on its search thread).
pub fn run(q: &str, apps: &[App], wins: &[WinInfo], files: bool) -> Results {
    run_opts(q, apps, wins, files, true)
}

/// `fix_layout`: false after the user pressed undo on a layout fix (the typed text stays as it is).
pub fn run_opts(q: &str, apps: &[App], wins: &[WinInfo], files: bool, fix_layout: bool) -> Results {
    run_opts_n(q, apps, wins, files, fix_layout, 5, 3)
}

/// Same, with up to `n_files` files and `n_local` apps, windows and settings each (a scope of the search page
/// shows more of its own kind).
pub fn run_opts_n(q: &str, apps: &[App], wins: &[WinInfo], files: bool, fix_layout: bool, n_files: usize, n_local: usize) -> Results {
    let mut r = local(q, apps, wins, n_local);
    r.calc = crate::calc::eval(q);
    // only from the third letter on: one or two Persian letters with no match are normal while typing Persian
    if fix_layout && q.trim().chars().count() >= 3 && r.local_count() == 0 && r.calc.is_none() {
        let other = crate::layout::convert(q);
        if other != q {
            let r2 = local(&other, apps, wins, n_local);
            // only for a strong match (a word that starts with it): «درس» found "Blend for Visual Studio" by letters in
            // order and switched a Persian search to English
            let best = r2.apps.iter().chain(&r2.windows).chain(&r2.settings).map(|h| h.score).max().unwrap_or(0);
            if crate::layout::should_switch(0, r2.local_count()) && best >= 700 {
                r = r2;
                r.layout_switched = Some(other);
            }
        }
    }
    if files {
        let fq = r.query.clone();
        match search_files(&fq, n_files as u32) {
            Ok((total, hits)) => {
                r.files_total = total;
                r.files = hits;
            }
            Err(e) => r.files_note = e,
        }
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn power_needs_a_real_word() {
        assert!(search_settings("sl", 5).iter().all(|h| h.kind != "action"));
        assert!(search_settings("lo", 5).iter().all(|h| h.kind != "action"));
        assert!(search_settings("sleep", 5).iter().any(|h| h.kind == "action"));
    }
    #[test]
    fn weak_other_layout_match_does_not_switch() {
        let apps = vec![App { name: "Blend for Visual Studio".into(), id: "b".into(), ..Default::default() }];
        let r = run_opts("درس", &apps, &[], false, true);
        assert!(r.layout_switched.is_none());
    }
    #[test]
    fn persian_marks_keep_highlight_in_place() {
        // ZWNJ (index 2) is dropped by fold: the highlight must still fall on the letters 3..=6
        let (_, m) = score("خواه", "می\u{200C}خواهم").unwrap();
        assert_eq!(m, vec![3, 4, 5, 6]);
    }
    #[test]
    fn junk_paths() {
        assert!(junk(r"C:\Windows\Prefetch\CHROME.EXE-AED7BA46.pf"));
        assert!(junk(r"C:\Users\a\AppData\Local\Temp\x.txt"));
        assert!(!junk(r"C:\Users\a\Documents\rust.pdf"));
    }
    #[test]
    fn scoring_order() {
        let s = |q: &str, n: &str| score(q, n).map(|x| x.0).unwrap_or(-1);
        assert!(s("chrome", "Chrome") > s("chrome", "Google Chrome"));
        assert!(s("chr", "Chrome") > s("chr", "Google Chrome"));
        assert!(s("code", "Visual Studio Code") > s("code", "Unicode Viewer"));
        assert!(s("vsc", "Visual Studio Code") > 0);
        assert!(s("vis stu", "Visual Studio Code") > 0);
        assert_eq!(s("zz", "Chrome"), -1);
        assert_eq!(s("ch", "Notepad"), -1);
    }
    #[test]
    fn matched_positions() {
        assert_eq!(score("stu", "Visual Studio").unwrap().1, vec![7, 8, 9]);
        assert_eq!(score("vsc", "Visual Studio Code").unwrap().1, vec![0, 7, 14]);
    }
    #[test]
    fn persian_forms_fold() {
        assert!(score("تنظیمات", "تنظيمات").is_some()); // Arabic yeh
        assert!(score("کروم", "كروم").is_some());
        assert_eq!(fold("می‌خواهم"), "میخواهم");
    }
    #[test]
    fn settings_in_both_languages() {
        let en = search_settings("dark", 3);
        assert_eq!(en[0].target, "dark");
        let fa = search_settings("تاریک", 3);
        assert_eq!(fa[0].target, "dark");
        assert_eq!(fa[0].title, "حالت تاریک");
        let v = search_settings("vol 30", 3);
        assert_eq!(v[0].target, "volume");
        assert_eq!(search_settings("shut", 3)[0].kind, "action");
    }
    #[test]
    fn wrong_layout_is_fixed_only_when_nothing_found() {
        let apps = vec![App { name: "Rust File Explorer".into(), id: "x".into(), ..Default::default() }, App { name: "سلام".into(), id: "y".into(), ..Default::default() }];
        let r = run("قعسف", &apps, &[], false);
        assert_eq!(r.layout_switched.as_deref(), Some("rust"));
        assert_eq!(r.apps[0].title, "Rust File Explorer");
        // typed text finds something: no switch
        let r = run("سلام", &apps, &[], false);
        assert!(r.layout_switched.is_none());
        // calculator wins over layout fixing
        let r = run("2*3", &apps, &[], false);
        assert_eq!(r.calc.unwrap().value, 6.0);
    }
}
