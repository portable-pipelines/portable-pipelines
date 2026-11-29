//! Scan a folder of user REXX and Python stages for the Palette.

use std::cmp::Ordering;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Component, Path, PathBuf};

const SUMMARY_BYTES: usize = 4096;
const SUMMARY_CHARS: usize = 120;
const SCAN_CAP: usize = 500;

/// Language of a scanned script file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScriptLanguage {
    Rexx,
    Python,
}

/// One `.py` / `.rexx` / `.rex` file in the My scripts folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptEntry {
    pub file_name: String,
    pub path: PathBuf,
    pub language: ScriptLanguage,
    pub summary: Option<String>,
}

/// Top-level `.py` / `.rexx` / `.rex` files in `dir`, sorted case-insensitively.
///
/// Hidden names, non-UTF-8 names, and directories are skipped. At most 500
/// entries are returned. `dir` is not created.
pub fn scan_folder(dir: &Path) -> Vec<ScriptEntry> {
    let Ok(rd) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for ent in rd.flatten() {
        let path = ent.path();
        let Ok(ft) = ent.file_type() else {
            continue;
        };
        if ft.is_dir() {
            continue;
        }
        let Some(name) = ent.file_name().to_str().map(str::to_string) else {
            continue;
        };
        if name.starts_with('.') {
            continue;
        }
        let Some(language) = language_of(&name) else {
            continue;
        };
        let abs = if path.is_absolute() {
            normalize_components(&path)
        } else if dir.is_absolute() {
            normalize_components(&dir.join(&name))
        } else {
            match std::env::current_dir() {
                Ok(cwd) => normalize_components(&cwd.join(dir).join(&name)),
                Err(_) => normalize_components(&path),
            }
        };
        let summary = read_summary(&abs, language);
        out.push(ScriptEntry {
            file_name: name,
            path: abs,
            language,
            summary,
        });
    }
    out.sort_by(|a, b| cmp_ignore_ascii_case(&a.file_name, &b.file_name));
    out.truncate(SCAN_CAP);
    out
}

/// Path text to write into Source for a palette drop of `script_path`.
///
/// Relative to `cwd`, with `/` separators, including `../` when the script
/// sits outside the working directory. On Windows a different drive yields
/// an absolute `C:\…` path with `\`. Does not call `canonicalize`.
pub fn source_verb(cwd: &Path, script_path: &Path) -> Result<String, String> {
    let cwd_abs = make_absolute(cwd);
    let script_abs = make_absolute_from(script_path, &cwd_abs);
    let cwd_n = normalize_components(&cwd_abs);
    let script_n = normalize_components(&script_abs);

    #[cfg(windows)]
    {
        if windows_drive(&cwd_n) != windows_drive(&script_n) {
            let verb = windows_drive_path(&script_n);
            return check_verb(verb);
        }
    }

    let rel = relative_components(&cwd_n, &script_n);
    let verb = if rel.as_os_str().is_empty() {
        file_name_or(&script_n)
    } else {
        rel.to_string_lossy().replace('\\', "/")
    };
    let verb = verb.trim_start_matches("./").to_string();
    check_verb(verb)
}

/// Resolve `.` and `..` without touching the filesystem.
pub fn normalize_components(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => match out.components().next_back() {
                Some(Component::Normal(_)) => {
                    out.pop();
                }
                Some(Component::ParentDir) | None => {
                    out.push("..");
                }
                Some(Component::Prefix(_) | Component::RootDir | Component::CurDir) => {}
            },
            other => out.push(other.as_os_str()),
        }
    }
    if out.as_os_str().is_empty() {
        PathBuf::from(".")
    } else {
        out
    }
}

/// True when `verb` names a file in `entries` (same path after resolve).
pub fn matching_script<'a>(
    verb: &str,
    cwd: &Path,
    entries: &'a [ScriptEntry],
) -> Option<&'a ScriptEntry> {
    let verb_path = Path::new(verb);
    let resolved = if verb_path.is_absolute() {
        normalize_components(verb_path)
    } else {
        normalize_components(&make_absolute(cwd).join(verb_path))
    };
    entries.iter().find(|e| paths_match(&e.path, &resolved))
}

fn language_of(name: &str) -> Option<ScriptLanguage> {
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(".py") {
        Some(ScriptLanguage::Python)
    } else if lower.ends_with(".rexx") || lower.ends_with(".rex") {
        Some(ScriptLanguage::Rexx)
    } else {
        None
    }
}

fn cmp_ignore_ascii_case(a: &str, b: &str) -> Ordering {
    a.to_ascii_lowercase().cmp(&b.to_ascii_lowercase())
}

fn read_summary(path: &Path, language: ScriptLanguage) -> Option<String> {
    let mut f = File::open(path).ok()?;
    let mut buf = vec![0u8; SUMMARY_BYTES];
    let n = f.read(&mut buf).ok()?;
    buf.truncate(n);
    let text = String::from_utf8_lossy(&buf);
    let raw = match language {
        ScriptLanguage::Python => python_comment(&text),
        ScriptLanguage::Rexx => rexx_comment(&text),
    }?;
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(trimmed.chars().take(SUMMARY_CHARS).collect())
}

fn python_comment(text: &str) -> Option<String> {
    for line in text.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix('#') {
            let body = rest.trim();
            if !body.is_empty() {
                return Some(body.to_string());
            }
        }
    }
    None
}

fn rexx_comment(text: &str) -> Option<String> {
    let start = text.find("/*")?;
    let body = &text[start + 2..];
    let body = match body.find("*/") {
        Some(end) => &body[..end],
        None => body,
    };
    for line in body.lines() {
        let t = line.trim().trim_start_matches('*').trim();
        if !t.is_empty() {
            return Some(t.to_string());
        }
    }
    None
}

fn make_absolute(path: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        match std::env::current_dir() {
            Ok(cwd) => cwd.join(path),
            Err(_) => path.to_path_buf(),
        }
    }
}

fn make_absolute_from(path: &Path, base: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        base.join(path)
    }
}

fn relative_components(from: &Path, to: &Path) -> PathBuf {
    let from_c: Vec<Component<'_>> = from.components().collect();
    let to_c: Vec<Component<'_>> = to.components().collect();
    let mut i = 0;
    while i < from_c.len() && i < to_c.len() && from_c[i] == to_c[i] {
        i += 1;
    }
    let mut rel = PathBuf::new();
    for c in &from_c[i..] {
        if matches!(c, Component::Normal(_)) {
            rel.push("..");
        }
    }
    for c in &to_c[i..] {
        rel.push(c.as_os_str());
    }
    rel
}

fn file_name_or(path: &Path) -> String {
    path.file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("script")
        .to_string()
}

fn check_verb(verb: String) -> Result<String, String> {
    if verb.starts_with('/') {
        return Err("that path would start with /, so it cannot be a stage verb".into());
    }
    if verb.chars().any(char::is_whitespace) {
        return Err("that path has a space in it, so it cannot be a stage verb".into());
    }
    if verb.contains('|') {
        return Err("that path has a | in it, so it cannot be a stage verb".into());
    }
    if verb.contains('"') || verb.contains('\'') {
        return Err("that path has a quote in it, so it cannot be a stage verb".into());
    }
    confirm_roundtrip(&verb)?;
    Ok(verb)
}

fn confirm_roundtrip(verb: &str) -> Result<(), String> {
    let spec = format!("literal x | {verb} | hole");
    let parsed = pipe_parser::parse_pipeline(&spec)
        .map_err(|_| format!("that path cannot be a stage verb: {verb}"))?;
    let stage = parsed
        .pipelines
        .first()
        .and_then(|p| p.get(1))
        .or_else(|| parsed.stages.get(1));
    match stage {
        Some(s) if s.verb == verb => Ok(()),
        _ => Err(format!("that path cannot be a stage verb: {verb}")),
    }
}

fn paths_match(a: &Path, b: &Path) -> bool {
    let a = normalize_components(a);
    let b = normalize_components(b);
    #[cfg(windows)]
    {
        return a
            .to_string_lossy()
            .eq_ignore_ascii_case(&b.to_string_lossy());
    }
    #[cfg(not(windows))]
    {
        a == b
    }
}

#[cfg(windows)]
fn windows_drive(path: &Path) -> Option<String> {
    path.components().find_map(|c| match c {
        Component::Prefix(p) => Some(p.as_os_str().to_string_lossy().to_ascii_uppercase()),
        _ => None,
    })
}

#[cfg(windows)]
fn windows_drive_path(path: &Path) -> String {
    let s = path.to_string_lossy();
    let s = s
        .strip_prefix(r"\\?\")
        .or_else(|| s.strip_prefix(r"//?/"))
        .unwrap_or(&s);
    s.replace('/', "\\")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_dir(tag: &str) -> PathBuf {
        let n = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let p = std::env::temp_dir().join(format!(
            "pipe-gui-scripts-{}-{}-{}",
            tag,
            std::process::id(),
            n
        ));
        fs::create_dir_all(&p).unwrap();
        p
    }

    fn write(dir: &Path, name: &str, body: &str) {
        fs::write(dir.join(name), body).unwrap();
    }

    #[test]
    fn scan_filters_sorts_and_skips_hidden() {
        let dir = unique_dir("scan");
        write(&dir, "Upper.py", "# later python\n");
        write(&dir, "alpha.rexx", "/* alpha rexx */\n");
        write(&dir, "mid.REX", "/* rex */\n");
        write(&dir, "notes.txt", "# not a stage\n");
        write(&dir, ".hidden.py", "# hidden\n");
        fs::create_dir_all(dir.join("nested")).unwrap();
        write(&dir.join("nested"), "child.py", "# nested\n");
        let rows = scan_folder(&dir);
        let names: Vec<_> = rows.iter().map(|e| e.file_name.as_str()).collect();
        assert_eq!(names, ["alpha.rexx", "mid.REX", "Upper.py"]);
        assert_eq!(rows[0].language, ScriptLanguage::Rexx);
        assert_eq!(rows[1].language, ScriptLanguage::Rexx);
        assert_eq!(rows[2].language, ScriptLanguage::Python);
        assert_eq!(rows[0].summary.as_deref(), Some("alpha rexx"));
        assert_eq!(rows[2].summary.as_deref(), Some("later python"));
        assert!(rows.iter().all(|e| e.path.is_absolute()));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn scan_reads_hash_and_block_comments() {
        let dir = unique_dir("comments");
        write(
            &dir,
            "a.py",
            "\n#   Uppercase each record  \nimport pipelines\n",
        );
        write(
            &dir,
            "b.rexx",
            "/* Uppercase each input record.\n * more\n */\nDO FOREVER\n",
        );
        write(&dir, "c.rex", "say hi\n");
        let rows = scan_folder(&dir);
        assert_eq!(rows[0].summary.as_deref(), Some("Uppercase each record"));
        assert_eq!(
            rows[1].summary.as_deref(),
            Some("Uppercase each input record.")
        );
        assert_eq!(rows[2].summary, None);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn scan_summary_stays_inside_4kb() {
        let dir = unique_dir("4kb");
        let mut body = "# visible summary\n".to_string();
        body.push_str(&"x".repeat(5000));
        body.push_str("\n# too late\n");
        write(&dir, "keep.py", &body);

        let mut buried = "x".repeat(SUMMARY_BYTES);
        buried.push_str("\n# buried\n");
        write(&dir, "buried.py", &buried);

        let long = format!("# {}\n", "z".repeat(200));
        write(&dir, "long.py", &long);

        let rows = scan_folder(&dir);
        let keep = rows.iter().find(|e| e.file_name == "keep.py").unwrap();
        let buried = rows.iter().find(|e| e.file_name == "buried.py").unwrap();
        let long = rows.iter().find(|e| e.file_name == "long.py").unwrap();
        assert_eq!(keep.summary.as_deref(), Some("visible summary"));
        assert_eq!(buried.summary, None);
        assert_eq!(long.summary.as_ref().map(|s| s.chars().count()), Some(120));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn scan_caps_at_500() {
        let dir = unique_dir("cap");
        for i in 0..510 {
            write(&dir, &format!("s{i:03}.py"), "# n\n");
        }
        let rows = scan_folder(&dir);
        assert_eq!(rows.len(), 500);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn source_verb_same_folder_child_sibling_and_deeper() {
        let root = unique_dir("verb");
        let work = root.join("work");
        let scripts = root.join("scripts");
        fs::create_dir_all(&work).unwrap();
        fs::create_dir_all(scripts.join("deep")).unwrap();
        let same = work.join("upper.py");
        let child = work.join("scripts").join("upper.py");
        fs::create_dir_all(child.parent().unwrap()).unwrap();
        let sibling = scripts.join("upper.py");
        let deeper = scripts.join("deep").join("upper.py");
        write(&work, "upper.py", "# same\n");
        write(child.parent().unwrap(), "upper.py", "# child\n");
        write(&scripts, "upper.py", "# sibling\n");
        write(deeper.parent().unwrap(), "upper.py", "# deep\n");

        assert_eq!(source_verb(&work, &same).unwrap(), "upper.py");
        assert_eq!(source_verb(&work, &child).unwrap(), "scripts/upper.py");
        assert_eq!(source_verb(&work, &sibling).unwrap(), "../scripts/upper.py");
        assert_eq!(
            source_verb(&work, &deeper).unwrap(),
            "../scripts/deep/upper.py"
        );
        let nested_work = work.join("a");
        fs::create_dir_all(&nested_work).unwrap();
        assert_eq!(
            source_verb(&nested_work, &sibling).unwrap(),
            "../../scripts/upper.py"
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn source_verb_keeps_case_and_round_trips() {
        let root = unique_dir("case");
        write(&root, "Upper.py", "# U\n");
        let verb = source_verb(&root, &root.join("Upper.py")).unwrap();
        assert_eq!(verb, "Upper.py");
        let spec = format!("literal x | {verb} | hole");
        let p = pipe_parser::parse_pipeline(&spec).unwrap();
        assert_eq!(p.pipelines[0][1].verb, "Upper.py");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn source_verb_refuses_whitespace() {
        let root = unique_dir("space");
        let work = root.join("work");
        let spaced = root.join("my scripts");
        fs::create_dir_all(&work).unwrap();
        fs::create_dir_all(&spaced).unwrap();
        write(&spaced, "upper.py", "# u\n");
        let err = source_verb(&work, &spaced.join("upper.py")).unwrap_err();
        assert!(err.contains("space"), "{err}");
        assert!(!err.contains("debugger"), "{err}");
        write(&work, "up per.py", "# u\n");
        let err = source_verb(&work, &work.join("up per.py")).unwrap_err();
        assert!(err.contains("space"), "{err}");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn source_verb_never_starts_with_slash() {
        let root = unique_dir("slash");
        write(&root, "upper.py", "# u\n");
        let verb = source_verb(&root, &root.join("upper.py")).unwrap();
        assert!(!verb.starts_with('/'), "{verb}");
        let _ = fs::remove_dir_all(&root);
    }

    #[cfg(windows)]
    #[test]
    fn source_verb_windows_drives() {
        let cwd = PathBuf::from(r"C:\work");
        let same = PathBuf::from(r"C:\work\scripts\upper.py");
        let other = PathBuf::from(r"D:\scripts\upper.py");
        assert_eq!(source_verb(&cwd, &same).unwrap(), "scripts/upper.py");
        assert_eq!(source_verb(&cwd, &other).unwrap(), r"D:\scripts\upper.py");
        assert!(!source_verb(&cwd, &same).unwrap().starts_with('/'));
    }
}
