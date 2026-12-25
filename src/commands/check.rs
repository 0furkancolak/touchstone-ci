use crate::config::{Config, Network, Step, When};
use crate::local::LocalSettings;

/// What touchstone-ci understood from both files, so that a typing mistake with a valid meaning shows.
pub fn summary(config: &Config, local: &LocalSettings) -> String {
    let limits = &config.limits;
    let steps: Vec<_> = config.steps.iter().map(describe).collect();
    let network = match config.network {
        Network::None => "none",
        Network::Bridge => "bridge, steps can reach the internet",
    };
    let disk = limits.disk_mb.map_or_else(|| "no disk limit".to_owned(), |disk| format!("{disk} MB disk"));
    format!(
        "images: {}\nsteps: {}\nnetwork: {network}\n\
         limits: {} MB memory, {} cpus, {} processes, {} s per step, {disk}\n\
         local: {} jobs, {}, notify {}, {} read-only cache(s)\nok\n",
        config.images.join(", "),
        steps.join(", "),
        limits.memory_mb,
        limits.cpus,
        limits.processes,
        limits.step_seconds,
        local.jobs.unwrap_or(1),
        local.keep.map_or_else(|| "keep all results".to_owned(), |keep| format!("keep {keep} results")),
        if local.notify.is_some() { "on" } else { "off" },
        local.caches.len(),
    )
}

fn describe(step: &Step) -> String {
    let when = match step.when {
        When::Success => "",
        When::Failure => " (after a failure)",
        When::Always => " (always)",
    };
    let changed = if step.changed.is_empty() { "" } else { " (if files changed)" };
    format!("{}{when}{changed}", step.name)
}
