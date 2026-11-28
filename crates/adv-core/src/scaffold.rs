//! Creating new solutions from templates. **Contract; implementation WP 1a.**
//!
//! A template is a directory `templates/<template>/`. Every file is copied; files ending in `.tmpl`
//! are rendered (placeholders substituted) and written without the suffix. Placeholders:
//! `{{name}}`, `{{name_snake}}`, `{{year}}`, `{{day}}`, `{{day2}}` (zero-padded), `{{parts}}`
//! (TOML array), `{{event}}`, `{{adv_root}}` (absolute, `/` separators), `{{sdk_rel}}` (relative path
//! from the new solution dir to the project root, `/` separators, e.g. `../..`),
//! `{{parse_hint}}` (a language-neutral hint id from [`crate::shape::InputShape::hint`], or empty).
//! A template must contain `adv.toml.tmpl`.

use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct ScaffoldRequest {
    pub template: String,
    pub name: String,
    pub event: String,
    pub year: u32,
    pub day: u32,
    pub parts: Vec<u8>,
    /// The new solution's directory (absolute or relative to the root). `None` =
    /// `<default parent>/<name>` (see [`destination`]).
    pub dest: Option<PathBuf>,
    pub parse_hint: Option<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum ScaffoldError {
    #[error("template {0:?} not found")]
    NoTemplate(String),
    #[error("destination {0} already exists and is not empty")]
    Exists(PathBuf),
    #[error("no solution directory configured: run `adv config add-dir <DIR>` or add one to `solution_roots` in {0}")]
    NoSolutionRoot(PathBuf),
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
}

/// Names of available templates (subdirectories of the templates dir). **WP 1a.**
///
/// Only directories containing `adv.toml.tmpl` count; hidden directories are skipped. Sorted.
pub fn list_templates(project: &crate::Project) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(project.templates_dir()) else {
        return Vec::new();
    };
    let mut out: Vec<String> = entries
        .flatten()
        .filter(|e| e.path().join(TEMPLATE_MANIFEST).is_file())
        .filter_map(|e| e.file_name().to_str().map(str::to_string))
        .filter(|n| !n.starts_with('.'))
        .collect();
    out.sort();
    out
}

/// The manifest every template must contain.
pub const TEMPLATE_MANIFEST: &str = "adv.toml.tmpl";

/// Directories inside a template that are never copied (build output of trying the template).
const SKIP_COPY: &[&str] = &["target", "node_modules", ".git", "__pycache__"];

/// Where `req` would be scaffolded: `req.dest` (absolute, `~/...`, or relative to the root),
/// else `<project default parent>/<name>` ([`crate::Project::default_solution_parent`]; front
/// ends normally pass `dest`, using the state-aware [`crate::Project::new_solution_parent`]).
/// Absolute and normalized.
pub fn destination(project: &crate::Project, req: &ScaffoldRequest) -> Result<PathBuf, ScaffoldError> {
    match &req.dest {
        Some(d) => Ok(project.resolve(&d.to_string_lossy())),
        None => {
            let parent = project
                .default_solution_parent()
                .ok_or_else(|| ScaffoldError::NoSolutionRoot(project.config_path()))?;
            Ok(crate::util::absolute(&parent.join(&req.name)))
        }
    }
}

/// Render the template; returns the created solution directory. **WP 1a.**
///
/// The destination may exist only if it is an empty directory. On a copy error the partially
/// written destination is left in place.
pub fn scaffold(project: &crate::Project, req: &ScaffoldRequest) -> Result<PathBuf, ScaffoldError> {
    let template_dir = project.templates_dir().join(&req.template);
    let plain_name =
        !req.template.is_empty() && !req.template.contains(['/', '\\']) && req.template != ".." && req.template != ".";
    if !plain_name || !template_dir.join(TEMPLATE_MANIFEST).is_file() {
        return Err(ScaffoldError::NoTemplate(req.template.clone()));
    }
    let dest = destination(project, req)?;
    if dest.exists() && (!dest.is_dir() || std::fs::read_dir(&dest)?.next().is_some()) {
        return Err(ScaffoldError::Exists(dest));
    }
    std::fs::create_dir_all(&dest)?;
    let vars = variables(project, req, &dest);
    copy_dir(&template_dir, &dest, &vars)?;
    Ok(dest)
}

/// The placeholder values for `req` scaffolded into `dest`.
pub fn variables(
    project: &crate::Project,
    req: &ScaffoldRequest,
    dest: &std::path::Path,
) -> Vec<(&'static str, String)> {
    let root = crate::util::absolute(&project.root);
    let dest = crate::util::absolute(dest);
    let sdk_rel = match crate::util::relative_to(&root, &dest) {
        Some(rel) => crate::util::rel_slash(&rel),
        None => crate::manifest::path_to_slash(&root),
    };
    let parts = req.parts.iter().map(u8::to_string).collect::<Vec<_>>().join(", ");
    vec![
        ("name", req.name.clone()),
        ("name_snake", snake(&req.name)),
        ("year", req.year.to_string()),
        ("day", req.day.to_string()),
        ("day2", format!("{:02}", req.day)),
        ("parts", format!("[{parts}]")),
        ("event", req.event.clone()),
        ("adv_root", crate::manifest::path_to_slash(&root)),
        ("sdk_rel", sdk_rel),
        ("parse_hint", req.parse_hint.clone().unwrap_or_default()),
    ]
}

/// The suggested solution name (and folder name) for `year`/`day` and the selected `parts`:
/// `2025-day01` when every one of the puzzle's `parts_per_puzzle` parts is selected (or none,
/// which is invalid anyway), otherwise `2025-day01part1`, `2025-day03part1_3`, ... The year keeps
/// names unique when solutions of several years share one folder.
pub fn default_name(year: u32, day: u32, parts: &[u8], parts_per_puzzle: u8) -> String {
    let mut sel: Vec<u8> = parts.to_vec();
    sel.sort_unstable();
    sel.dedup();
    let all = sel.is_empty() || (1..=parts_per_puzzle.max(1)).all(|p| sel.contains(&p));
    if all {
        format!("{year}-day{day:02}")
    } else {
        let list = sel.iter().map(u8::to_string).collect::<Vec<_>>().join("_");
        format!("{year}-day{day:02}part{list}")
    }
}

/// `"BFS flood-fill"` → `"bfs_flood_fill"`.
fn snake(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('_') && !out.is_empty() {
            out.push('_');
        }
    }
    while out.ends_with('_') {
        out.pop();
    }
    out
}

fn copy_dir(from: &std::path::Path, to: &std::path::Path, vars: &[(&str, String)]) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let name = entry.file_name();
        let src = entry.path();
        if entry.file_type()?.is_dir() {
            if SKIP_COPY.iter().any(|s| name == *s) {
                continue;
            }
            copy_dir(&src, &to.join(&name), vars)?;
        } else if let Some(stem) = name.to_str().and_then(|n| n.strip_suffix(".tmpl")) {
            let text = std::fs::read_to_string(&src)?;
            std::fs::write(to.join(render(stem, vars)), render(&text, vars))?;
        } else {
            std::fs::copy(&src, to.join(&name))?;
        }
    }
    Ok(())
}

/// Substitute `{{key}}` placeholders. Unknown keys are left as-is. **WP 1a.**
///
/// Whitespace inside the braces is allowed (`{{ name }}`).
pub fn render(template: &str, vars: &[(&str, String)]) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let Some(end) = after.find("}}") else {
            out.push_str(&rest[start..]);
            return out;
        };
        let key = after[..end].trim();
        match vars.iter().find(|(k, _)| *k == key) {
            Some((_, v)) => out.push_str(v),
            None => out.push_str(&rest[start..start + 2 + end + 2]),
        }
        rest = &after[end + 2..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Manifest, Project, ProjectConfig};

    #[test]
    fn default_names() {
        assert_eq!(default_name(2025, 1, &[1, 2], 2), "2025-day01");
        assert_eq!(default_name(2025, 1, &[2, 1, 2], 2), "2025-day01");
        assert_eq!(default_name(2025, 1, &[1], 2), "2025-day01part1");
        assert_eq!(default_name(2024, 12, &[2], 2), "2024-day12part2");
        assert_eq!(default_name(1, 3, &[3, 1], 3), "1-day03part1_3");
        assert_eq!(default_name(2025, 3, &[], 2), "2025-day03");
    }

    fn req(dest: Option<PathBuf>) -> ScaffoldRequest {
        ScaffoldRequest {
            template: "py".into(),
            name: "Fast BFS".into(),
            event: "aoc".into(),
            year: 2025,
            day: 3,
            parts: vec![1, 2],
            dest,
            parse_hint: Some("grid".into()),
        }
    }

    fn project() -> (tempfile::TempDir, Project) {
        let tmp = tempfile::tempdir().unwrap();
        let p =
            Project::init_with(tmp.path(), ProjectConfig::default(), &crate::config::ConfigSources::none()).unwrap();
        let t = p.root.join("templates").join("py");
        std::fs::create_dir_all(t.join("src")).unwrap();
        std::fs::create_dir_all(t.join("target")).unwrap();
        std::fs::write(t.join("target").join("junk"), "x").unwrap();
        std::fs::write(
            t.join("adv.toml.tmpl"),
            "name = \"{{name}}\"\n[run]\ncommand = [\"python\", \"main.py\"]\nenv = { PYTHONPATH = \"{{sdk_rel}}/sdk/python\" }\n[[solves]]\nevent = \"{{event}}\"\nyear = {{year}}\nday = {{day}}\nparts = {{parts}}\n",
        )
        .unwrap();
        std::fs::write(t.join("src").join("main.py.tmpl"), "# {{name_snake}} day{{day2}} {{parse_hint}} {{unknown}}\n")
            .unwrap();
        std::fs::write(t.join("{{name_snake}}.txt.tmpl"), "{{adv_root}}").unwrap();
        std::fs::write(t.join("data.bin"), [0u8, 159, 146, 150]).unwrap();
        std::fs::create_dir_all(p.root.join("templates").join("not-a-template")).unwrap();
        (tmp, p)
    }

    #[test]
    fn render_rules() {
        let vars = [("a", "1".to_string()), ("b", "two".to_string())];
        assert_eq!(render("{{a}}-{{ b }}-{{c}}-{{a", &vars), "1-two-{{c}}-{{a");
        assert_eq!(render("no placeholders {", &vars), "no placeholders {");
        assert_eq!(snake("Fast BFS-2!"), "fast_bfs_2");
    }

    #[test]
    fn scaffolds_from_template() {
        let (_tmp, p) = project();
        assert_eq!(list_templates(&p), vec!["py".to_string()]);
        let dest = scaffold(&p, &req(None)).unwrap();
        assert_eq!(dest, p.root.join("solutions").join("Fast BFS"));
        let m = Manifest::load(&dest.join("adv.toml")).unwrap();
        assert_eq!(m.name, "Fast BFS");
        assert_eq!(m.solves[0].parts, vec![1, 2]);
        assert_eq!(m.run.env["PYTHONPATH"], "../../sdk/python");
        let main = std::fs::read_to_string(dest.join("src").join("main.py")).unwrap();
        assert_eq!(main, "# fast_bfs day03 grid {{unknown}}\n");
        assert_eq!(
            std::fs::read_to_string(dest.join("fast_bfs.txt")).unwrap(),
            crate::manifest::path_to_slash(&p.root)
        );
        assert_eq!(std::fs::read(dest.join("data.bin")).unwrap(), vec![0u8, 159, 146, 150]);
        assert!(!dest.join("target").exists());
        assert!(!dest.join("adv.toml.tmpl").exists());
        // The scaffolded solution is discoverable.
        let reg = crate::Registry::discover(&p.root, &p.solution_roots());
        assert_eq!(reg.solutions.len(), 1, "{:?}", reg.errors);
        // Refuses a non-empty destination.
        assert!(matches!(scaffold(&p, &req(None)), Err(ScaffoldError::Exists(_))));
    }

    #[test]
    fn custom_destinations_and_errors() {
        let (_tmp, p) = project();
        // Relative to the root, may already exist if empty.
        std::fs::create_dir_all(p.root.join("mine")).unwrap();
        let dest = scaffold(&p, &req(Some("mine".into()))).unwrap();
        let m = Manifest::load(&dest.join("adv.toml")).unwrap();
        assert_eq!(m.run.env["PYTHONPATH"], "../sdk/python");
        // Outside the root.
        let outside = tempfile::tempdir().unwrap();
        let dest = scaffold(&p, &req(Some(outside.path().join("x")))).unwrap();
        let m = Manifest::load(&dest.join("adv.toml")).unwrap();
        assert!(m.run.env["PYTHONPATH"].ends_with("/sdk/python"));
        let mut bad = req(None);
        bad.template = "not-a-template".into();
        assert!(matches!(scaffold(&p, &bad), Err(ScaffoldError::NoTemplate(_))));
        bad.template = "missing".into();
        assert!(matches!(scaffold(&p, &bad), Err(ScaffoldError::NoTemplate(_))));
    }
}
