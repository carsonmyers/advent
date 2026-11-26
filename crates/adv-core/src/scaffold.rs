//! Creating new solutions from templates. **Contract; implementation WP 1a.**
//!
//! A template is a directory `templates/<template>/`. Every file is copied; files ending in `.tmpl`
//! are rendered (placeholders substituted) and written without the suffix. Placeholders:
//! `{{name}}`, `{{name_snake}}`, `{{year}}`, `{{day}}`, `{{day2}}` (zero-padded), `{{parts}}`
//! (TOML array), `{{event}}`, `{{adv_root}}` (absolute, `/` separators), `{{sdk_rel}}` (relative path
//! from the new solution dir to the project root, `/` separators, e.g. `../../../..`),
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
    /// Target dir (absolute or relative to root). `None` = `ProjectConfig::scaffold_pattern`.
    pub dest: Option<PathBuf>,
    pub parse_hint: Option<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum ScaffoldError {
    #[error("template {0:?} not found")]
    NoTemplate(String),
    #[error("destination {0} already exists and is not empty")]
    Exists(PathBuf),
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
}

/// Names of available templates (subdirectories of the templates dir). **WP 1a.**
pub fn list_templates(project: &crate::Project) -> Vec<String> {
    let _ = project;
    todo!("WP 1a: scaffold::list_templates")
}

/// Render the template; returns the created solution directory. **WP 1a.**
pub fn scaffold(project: &crate::Project, req: &ScaffoldRequest) -> Result<PathBuf, ScaffoldError> {
    let _ = (project, req);
    todo!("WP 1a: scaffold::scaffold")
}

/// Substitute `{{key}}` placeholders. Unknown keys are left as-is. **WP 1a.**
pub fn render(template: &str, vars: &[(&str, String)]) -> String {
    let _ = (template, vars);
    todo!("WP 1a: scaffold::render")
}
