use super::*;
use crate::config::{Config, Network};
use crate::testing::TestRepository;

#[test]
fn every_template_is_a_valid_and_isolated_step_file() {
    for template in TEMPLATES.iter().chain([&FALLBACK]) {
        let config = Config::parse(&step_file(template)).unwrap();
        assert_eq!(config.images, [template.image]);
        assert_eq!(config.network, Network::None);
        assert_eq!(config.steps.len(), template.steps.len());
    }
}

#[test]
fn template_follows_the_files_of_the_project() {
    let project = TestRepository::new();
    assert_eq!(template_for(project.path()).image, FALLBACK.image);
    project.write("requirements.txt", "");
    assert_eq!(template_for(project.path()).image, "python:3");
}
