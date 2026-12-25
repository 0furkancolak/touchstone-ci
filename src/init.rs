//! Writes a first step file that fits the project.

use crate::config;
use anyhow::{Context, Result, bail};
use std::fs::File;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

struct Template {
    /// The project is of this kind if one of these files exists.
    markers: &'static [&'static str],
    image: &'static str,
    /// Name and script.
    steps: &'static [(&'static str, &'static str)],
}

const TEMPLATES: [Template; 4] = [
    Template { markers: &["Cargo.toml"], image: "rust:1", steps: &[("test", "cargo test")] },
    Template {
        markers: &["go.mod"],
        image: "golang:1",
        steps: &[("vet", "go vet ./..."), ("test", "go test ./...")],
    },
    Template { markers: &["package.json"], image: "node:22", steps: &[("test", "npm test")] },
    Template {
        markers: &["pyproject.toml", "setup.py", "requirements.txt"],
        image: "python:3",
        steps: &[("test", "python -m unittest")],
    },
];

const FALLBACK: Template =
    Template { markers: &[], image: "alpine:3.20", steps: &[("files", "ls -la # replace with your tests")] };

/// Returns the path of the new file. Never replaces an existing one.
pub fn write_step_file(directory: &Path) -> Result<PathBuf> {
    let path = directory.join(config::FILE_NAME);
    let mut file = match File::create_new(&path) {
        Err(error) if error.kind() == ErrorKind::AlreadyExists => bail!("{} already exists", path.display()),
        file => file.with_context(|| format!("cannot create {}", path.display()))?,
    };
    file.write_all(step_file(template_for(directory)).as_bytes())?;
    Ok(path)
}

fn template_for(directory: &Path) -> &'static Template {
    let fits = |template: &&Template| template.markers.iter().any(|marker| directory.join(marker).exists());
    TEMPLATES.iter().find(fits).unwrap_or(&FALLBACK)
}

fn step_file(template: &Template) -> String {
    let mut text = format!(
        "# Steps run without network. Dependencies have to be in the image or in the repository.\n\
         # To allow downloads, uncomment the next line.\n\
         # network = \"bridge\"\n\n\
         image = \"{}\"\n",
        template.image
    );
    for (name, script) in template.steps {
        text += &format!("\n[[steps]]\nname = \"{name}\"\nrun = \"{script}\"\n");
    }
    text
}

#[cfg(test)]
mod tests;
