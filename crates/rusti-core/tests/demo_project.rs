use rusti_core::{search_project, validate_project, Project, Severity};
use std::path::Path;

#[test]
fn loads_searches_and_validates_demo_2d() {
    let demo_path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("legacy")
        .join("examples")
        .join("demo_2d");

    let project = Project::load(&demo_path).expect("demo_2d should load cleanly");
    assert_eq!(project.manifest.name, "Demo 2D Rusti");
    assert_eq!(project.scenes.len(), 1);
    assert_eq!(project.objects.len(), 5);
    assert_eq!(project.scripts.len(), 4);

    let issues = validate_project(&project);
    let errors: Vec<_> = issues
        .iter()
        .filter(|i| i.severity == Severity::Error)
        .collect();
    assert!(errors.is_empty(), "Expected no errors, got: {:?}", errors);

    let hits = search_project(&project, "puntos");
    assert!(
        hits.len() >= 2,
        "Expected global search to find variable and block references to 'puntos', got {:?}",
        hits
    );
}

