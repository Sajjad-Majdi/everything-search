//! AI search from the taskbar (Shift+Enter, or the "Ask AI" row): the same two steps as Rust File Explorer's AI
//! Search (fm ai.rs / ask.rs), wider: (1) the model turns the request into a few Everything queries plus key words
//! for apps and settings, (2) the real things found (files, folders, apps, settings pages) go back to it and it picks
//! the best. Only the request, today's date, the user's folder paths and the names/folders/dates of up to 50 found
//! things are sent.
use crate::apps::App;
use crate::search::{Hit, JUNK_TERMS, junk};
use crate::util::Res;
use serde_json::{Value, json};
use std::time::Duration;

pub struct Answer {
    pub hits: Vec<Hit>,
    /// a short line from the model (in the request's language), or which queries ran
    pub note: String,
    /// who answered ("DeepSeek", "Gemini")
    pub by: String,
}

fn clean_json(text: &str) -> Value {
    // the first {...} in the text (a web chat may wrap it in ``` or a sentence)
    let t = text.trim();
    let (a, b) = (t.find('{'), t.rfind('}'));
    let inner = match (a, b) {
        (Some(a), Some(b)) if b > a => &t[a..=b],
        _ => t,
    };
    serde_json::from_str(inner).unwrap_or(json!({}))
}

fn today() -> String {
    let st = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    format!("{:04}-{:02}-{:02}", st.wYear, st.wMonth, st.wDay)
}

pub fn plan_system() -> String {
    let home = std::env::var("USERPROFILE").unwrap_or_default();
    format!(
        r#"You are the search of a Windows taskbar. You turn a request into searches. Reply ONLY with JSON:
{{"queries": [2 to 4 Everything (voidtools) queries for files or folders], "core": "core name words", "words": [up to 6 short key words for installed apps and Windows settings pages, English AND Persian], "note": "under 8 words, in the request's language"}}.
Everything syntax: space = AND, every word must be part of the file or folder NAME; a|b = OR; !word = NOT; ext:pdf;docx;
folder: or file:; dm:today, dm:thisweek, dm:thismonth, dm:thisyear; "C:\some\folder\" (quoted, ending in a backslash) = only inside.
Rules: 1 or 2 short distinctive name words per query, never generic words (my, the, file, video, document) unless part of a
likely name; programs and games: title|abbreviation (gears|gow) and also ext:exe or folder:; kinds by ext: (videos
ext:mp4;mkv;avi;mov, pictures ext:jpg;jpeg;png;webp, documents ext:pdf;docx;doc;txt;md, installers ext:exe;msi;zip;rar;7z);
use | for spelling variants and the other language. The last query is the broad fallback (only the core words).
If the request is about a setting or an app and not a file, queries may be [] and words carry it (e.g. "wallpaper", "پس زمینه").
Today is {}. User folders: {home}\Desktop, {home}\Downloads, {home}\Documents, {home}\Pictures, {home}\Videos, {home}\Music."#,
        today()
    )
}

pub const PICK_SYSTEM: &str = r#"You pick results for a request typed in a Windows taskbar search. You get the request and numbered candidates
([app] name, [setting] page, [folder] or [file] name | in folder | date). Reply ONLY with JSON:
{"best": [numbers of the real matches, best first, up to 8], "note": "under 8 words, in the request's language"}.
Judge by meaning, not shared words: the folder tells what a file belongs to. If the exact thing is missing, the closest real
things are best (a game's exe or folder for a missing installer). Leave out what does not fit."#;

/// Step one's answer: (Everything queries, key words for apps and settings, note).
pub fn parse_plan(text: &str) -> (Vec<String>, Vec<String>, String) {
    let v = clean_json(text);
    let list = |k: &str, n: usize| -> Vec<String> { v[k].as_array().map(|a| a.iter().filter_map(|x| x.as_str()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).take(n).collect()).unwrap_or_default() };
    let mut qs = list("queries", 4);
    let core: String = v["core"].as_str().unwrap_or("").split_whitespace().filter(|w| !w.contains(':')).collect::<Vec<_>>().join(" ");
    if !core.is_empty() && !qs.contains(&core) {
        qs.push(core);
    }
    (qs, list("words", 6), v["note"].as_str().unwrap_or("").to_string())
}

/// Step two's answer: the candidate numbers, best first.
pub fn parse_pick(text: &str, n: usize) -> (Vec<usize>, String) {
    let v = clean_json(text);
    let mut seen = std::collections::HashSet::new();
    let best = v["best"].as_array().map(|a| a.iter().filter_map(|x| x.as_u64().map(|x| x as usize).or_else(|| x.as_str().and_then(|s| s.trim().parse().ok()))).filter(|i| *i < n && seen.insert(*i)).take(8).collect()).unwrap_or_default();
    (best, v["note"].as_str().unwrap_or("").to_string())
}

/// Everything's answers to the queries, merged: found by more queries first, then the more precise query, then
/// the newest. Files AND folders.
pub fn run_queries(qs: &[String], max: usize) -> Vec<crate::evipc::Item> {
    use crate::evipc::*;
    let mut merged: std::collections::HashMap<String, (u32, usize, Item)> = Default::default();
    for (qi, q) in qs.iter().enumerate() {
        let full = format!("{q} {JUNK_TERMS}");
        let Ok(r) = query(&full, 80, REQ_NAME | REQ_PATH | REQ_MODIFIED, SORT_DATE_MODIFIED_DESC, false, Duration::from_secs(3)) else { continue };
        for it in r.items {
            let f = it.full();
            if junk(&f) || it.name.starts_with('.') {
                continue;
            }
            let e = merged.entry(f.to_lowercase()).or_insert((0, qi, it));
            e.0 += 1;
            e.1 = e.1.min(qi);
        }
    }
    let mut v: Vec<(u32, usize, Item)> = merged.into_values().collect();
    v.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)).then(b.2.modified.cmp(&a.2.modified)));
    v.into_iter().take(max).map(|x| x.2).collect()
}

fn ymd(ft: u64) -> String {
    let secs = (ft / 10_000_000).saturating_sub(11_644_473_600) as i64;
    let (y, m, d) = crate::datetime::d2g(secs / 86_400 + 2_440_588);
    format!("{y:04}-{m:02}-{d:02}")
}

/// The whole AI search, with the AI and Everything swapped in tests.
pub fn ask_with(request: &str, apps: &[App], complete: &dyn Fn(&str, &str) -> Res<(String, String)>, files: &dyn Fn(&[String]) -> Vec<crate::evipc::Item>) -> Res<Answer> {
    let request = request.trim();
    if request.is_empty() {
        return Err("type what you are looking for".into());
    }
    let (plan, by) = complete(&plan_system(), &format!("Request: {request}"))?;
    let (qs, mut words, note1) = parse_plan(&plan);
    // the request's own words find apps and settings too
    words.extend(request.split_whitespace().filter(|w| w.chars().count() >= 3).map(String::from));
    // candidates: apps, settings pages, then files and folders
    let mut cands: Vec<Hit> = vec![];
    let push = |cands: &mut Vec<Hit>, h: Hit| {
        if !cands.iter().any(|c| c.kind == h.kind && c.target == h.target) {
            cands.push(h);
        }
    };
    for w in std::iter::once(request.to_string()).chain(words.iter().cloned()) {
        for h in crate::search::search_apps(&w, apps, 3) {
            if cands.iter().filter(|c| c.kind == "app").count() < 8 {
                push(&mut cands, h);
            }
        }
        for h in crate::search::search_settings(&w, 3).into_iter().filter(|h| h.kind == "setting") {
            if cands.iter().filter(|c| c.kind == "setting").count() < 8 {
                push(&mut cands, h);
            }
        }
    }
    for it in files(&qs) {
        let full = it.full();
        push(&mut cands, Hit { kind: "file", title: it.name.clone(), detail: it.path.clone(), target: full, score: if it.is_dir { 1 } else { 0 }, matched: vec![] });
        if cands.len() >= 50 {
            break;
        }
    }
    if cands.is_empty() {
        return Err(if note1.is_empty() { "AI search found nothing".into() } else { format!("Nothing found ({note1})") });
    }
    let line = |i: usize, h: &Hit| -> String {
        match h.kind {
            "app" => format!("{i}. [app] {}", h.title),
            "setting" => format!("{i}. [setting] {}", h.title),
            _ => {
                let parts: Vec<&str> = h.detail.split('\\').filter(|s| !s.is_empty()).collect();
                let short = parts[parts.len().saturating_sub(3)..].join("\\");
                let date = std::fs::metadata(&h.target).ok().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| ymd(d.as_secs() * 10_000_000 + 116_444_736_000_000_000)).unwrap_or_default();
                format!("{i}. [{}] {} | in {short} | {date}", if h.score == 1 { "folder" } else { "file" }, h.title)
            }
        }
    };
    let list: Vec<String> = cands.iter().enumerate().map(|(i, h)| line(i, h)).collect();
    let picked = complete(PICK_SYSTEM, &format!("Request: {request}\nCandidates:\n{}", list.join("\n")));
    let (order, note2) = match &picked {
        Ok((t, _)) => parse_pick(t, cands.len()),
        Err(_) => (vec![], String::new()),
    };
    let mut hits: Vec<Hit> = if order.is_empty() {
        // the pick failed or found nothing it liked: what was found, as found (at most 8)
        cands.iter().take(8).cloned().collect()
    } else {
        order.iter().map(|&i| cands[i].clone()).collect()
    };
    for (k, h) in hits.iter_mut().enumerate() {
        h.score = 2000 - k as i32;
    }
    let note = [note2, note1].into_iter().find(|n| !n.is_empty()).unwrap_or_default();
    Ok(Answer { hits, note, by })
}

/// AI search with the real AI chain and Everything.
pub fn ask(request: &str, apps: &[App]) -> Res<Answer> {
    ask_with(request, apps, &|s, p| crate::aiweb::complete(s, p).map(|(t, by)| (t, by.to_string())), &|qs| run_queries(qs, 40))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::evipc::Item;
    #[test]
    fn plans_and_picks_parse() {
        let (qs, words, note) = parse_plan("Sure!\n```json\n{\"queries\": [\"gears|gow ext:exe\", \"gears war\"], \"core\": \"gears war\", \"words\": [\"gears\", \"بازی\"], \"note\": \"بازی\"}\n```");
        assert_eq!(qs, ["gears|gow ext:exe", "gears war"]);
        assert_eq!(words, ["gears", "بازی"]);
        assert_eq!(note, "بازی");
        let (qs, _, _) = parse_plan("{\"queries\": [\"a ext:pdf\"], \"core\": \"a\"}");
        assert_eq!(qs, ["a ext:pdf", "a"]);
        assert_eq!(parse_pick("{\"best\": [2, \"0\", 2, 9], \"note\": \"x\"}", 3), (vec![2, 0], "x".into()));
        assert_eq!(parse_pick("nonsense", 3).0, Vec::<usize>::new());
    }
    #[test]
    fn two_steps_with_a_fake_ai() {
        let apps = vec![App { name: "Gears of War".into(), id: "gow".into(), ..Default::default() }, App { name: "Notepad".into(), id: "np".into(), ..Default::default() }];
        let asked = std::cell::RefCell::new(vec![]);
        let complete = |sys: &str, prompt: &str| -> Res<(String, String)> {
            asked.borrow_mut().push(prompt.to_string());
            if sys.contains("You pick results") {
                // the folder, then the app
                let folder = prompt.lines().find(|l| l.contains("[folder]")).and_then(|l| l.split('.').next()).unwrap().to_string();
                let app = prompt.lines().find(|l| l.contains("[app] Gears")).and_then(|l| l.split('.').next()).unwrap().to_string();
                Ok((format!("{{\"best\": [{folder}, {app}], \"note\": \"the game\"}}"), "DeepSeek".into()))
            } else {
                Ok(("{\"queries\": [\"gears|gow folder:\"], \"core\": \"gears\", \"words\": [\"gears\"], \"note\": \"\"}".into(), "DeepSeek".into()))
            }
        };
        let files = |qs: &[String]| -> Vec<Item> {
            assert_eq!(qs, ["gears|gow folder:", "gears"]);
            vec![
                Item { name: "Gears of War".into(), path: r"D:\Games".into(), is_dir: true, size: None, modified: 0, attrs: 0x10 },
                Item { name: "gears.txt".into(), path: r"C:\Users\a\Documents".into(), is_dir: false, size: None, modified: 0, attrs: 0 },
            ]
        };
        let a = ask_with("a game I had installed, gears", &apps, &complete, &files).unwrap();
        assert_eq!(a.by, "DeepSeek");
        assert_eq!(a.note, "the game");
        assert_eq!(a.hits.len(), 2);
        assert_eq!(a.hits[0].target, r"D:\Games\Gears of War");
        assert_eq!(a.hits[1].kind, "app");
        assert!(a.hits[0].score > a.hits[1].score);
        assert_eq!(asked.borrow().len(), 2);
    }
    #[test]
    fn a_failed_pick_keeps_what_was_found() {
        let apps = vec![App { name: "Gears of War".into(), id: "gow".into(), ..Default::default() }];
        let complete = |sys: &str, _: &str| -> Res<(String, String)> { if sys.contains("You pick") { Err("DeepSeek is busy".into()) } else { Ok(("{\"queries\": [], \"words\": [\"gears\"]}".into(), "Gemini".into())) } };
        let a = ask_with("gears", &apps, &complete, &|_| vec![]).unwrap();
        assert_eq!(a.hits[0].target, "gow");
        let e = ask_with("zzqq", &[], &complete, &|_| vec![]);
        assert!(e.is_err());
    }
}
