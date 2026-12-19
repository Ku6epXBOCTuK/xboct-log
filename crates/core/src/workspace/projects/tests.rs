use super::*;
use crate::{Db, PatchField};

#[test]
fn normalizes_repositories_like_node() {
    assert_eq!(
        normalize_repo("https://GitHub.com/xboct/spa.git").as_deref(),
        Some("github.com/xboct/spa")
    );
    assert_eq!(
        normalize_repo("git@github.com:xboct/spa.git").as_deref(),
        Some("github.com/xboct/spa")
    );
    assert_eq!(
        normalize_repo("ssh://git@github.com/xboct/spa/").as_deref(),
        Some("github.com/xboct/spa")
    );
    assert_eq!(normalize_repo("  "), None);
    assert_eq!(normalize_repo("github.com"), None);
    assert_eq!(normalize_repo("github.com/owner/../name"), None);
}

#[test]
fn rejects_repositories_like_node() {
    assert_eq!(repo_error("").map(|error| error.to_string()), None);
    assert_eq!(
        repo_error("github.com/xboct/spa").map(|error| error.to_string()),
        None
    );
    assert_eq!(
        repo_error("github.com/xboct").map(|error| error.to_string()),
        Some("Repository must look like host/owner/name".to_string())
    );
    assert_eq!(
        repo_error("github.com/xboct/sp a").map(|error| error.to_string()),
        Some("Repository must look like host/owner/name".to_string())
    );
    assert_eq!(
        repo_error(&format!("github.com/{}/spa", "a".repeat(REPO_MAX_LENGTH)))
            .map(|error| error.to_string()),
        Some("Repository must be 200 characters or fewer".to_string())
    );
}

#[tokio::test]
async fn finds_a_project_by_any_form_of_its_repository() {
    let db = Db::open(":memory:").await.unwrap();
    db.migrate().await.unwrap();
    let project = create_project(
        &db,
        NewProject {
            name: "Hook".to_owned(),
            prefix: "HOK".to_owned(),
            repo: Some(Some("https://GitHub.com/acme/hooks.git".to_owned())),
        },
    )
    .await
    .unwrap();

    let found = project_by_repo(&db, "git@github.com:acme/hooks.git")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(found.id, project.id);
    assert!(
        project_by_repo(&db, "github.com/acme/other")
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(
        project_by_repo(&db, "github.com/acme")
            .await
            .unwrap_err()
            .kind(),
        crate::AppErrorKind::Validation
    );
}

#[tokio::test]
async fn keeps_one_owner_per_repository_and_allows_projects_without_one() {
    let db = Db::open(":memory:").await.unwrap();
    db.migrate().await.unwrap();
    let first = create_project(
        &db,
        NewProject {
            name: "First".to_owned(),
            prefix: "FIR".to_owned(),
            repo: Some(Some("github.com/acme/hooks".to_owned())),
        },
    )
    .await
    .unwrap();
    let mut projects = Vec::new();
    for (name, prefix) in [("Second", "SEC"), ("Third", "THI")] {
        projects.push(
            create_project(
                &db,
                NewProject {
                    name: name.to_owned(),
                    prefix: prefix.to_owned(),
                    repo: None,
                },
            )
            .await
            .unwrap(),
        );
    }

    let error = create_project(
        &db,
        NewProject {
            name: "Clash".to_owned(),
            prefix: "CLS".to_owned(),
            repo: Some(Some("git@github.com:acme/hooks.git".to_owned())),
        },
    )
    .await
    .unwrap_err();
    assert_eq!(error.kind(), crate::AppErrorKind::Conflict);
    assert!(error.message().contains(first.id.as_str()), "{error}");

    let error = update_project(
        &db,
        projects[0].id.as_str(),
        ProjectPatch {
            repo: PatchField::value("github.com/acme/hooks".to_owned()),
            ..Default::default()
        },
    )
    .await
    .unwrap_err();
    assert!(error.message().contains(first.id.as_str()), "{error}");

    let cleared = update_project(
        &db,
        projects[0].id.as_str(),
        ProjectPatch {
            repo: PatchField::Null,
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(cleared.repo, None);
}

#[test]
fn validates_project_prefixes() {
    assert_eq!(
        project_prefix_error("SPA").map(|error| error.to_string()),
        None
    );
    assert_eq!(normalize_prefix(" spa ").as_str(), "SPA");
    assert_eq!(
        project_prefix_error("SPA-1").map(|error| error.to_string()),
        Some(
            "Project prefix must be 1-6 uppercase letters or digits, optionally followed by -ARCHn"
                .to_string(),
        )
    );
}

#[test]
fn reserves_the_plan_prefix() {
    assert_eq!(
        project_prefix_error("PL").map(|error| error.to_string()),
        Some("Project prefix PL is reserved for plans".to_string())
    );
    assert!(project_prefix_error("pl").is_some());
    assert_eq!(
        project_prefix_error("PLX").map(|error| error.to_string()),
        None
    );
    assert_eq!(
        project_prefix_error("SPA-ARCH1").map(|error| error.to_string()),
        Some("Project prefix SPA-ARCH1 is reserved for archived projects".to_string())
    );
}
