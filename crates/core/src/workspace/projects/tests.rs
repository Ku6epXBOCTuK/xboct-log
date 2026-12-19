use super::*;
use crate::{Db, PatchField};

#[test]
fn parses_and_canonicalizes_repository_keys() {
    assert_eq!(
        RepoKey::parse("https://GitHub.com/xboct/SPA.git")
            .unwrap()
            .as_str(),
        "github.com/xboct/spa"
    );
    assert_eq!(
        RepoKey::parse("git@github.com:xboct/SPA.git")
            .unwrap()
            .as_str(),
        "github.com/xboct/spa"
    );
    assert_eq!(
        RepoKey::parse("ssh://git@GitHub.com:3000/xboct/SPA/")
            .unwrap()
            .as_str(),
        "github.com:3000/xboct/spa"
    );
    assert_eq!(
        RepoKey::parse("  gitea.local/Group/Sub/Repo.git ")
            .unwrap()
            .as_str(),
        "gitea.local/group/sub/repo"
    );
    assert_eq!(
        RepoKey::parse("").unwrap_err().to_string(),
        "Repository must look like host/owner/name"
    );
    assert_eq!(
        RepoKey::parse("github.com").unwrap_err().to_string(),
        "Repository must look like host/owner/name"
    );
    assert_eq!(
        RepoKey::parse("github.com/owner/../name")
            .unwrap_err()
            .to_string(),
        "Repository must look like host/owner/name"
    );
    assert_eq!(
        RepoKey::parse("github.com/owner").unwrap_err().to_string(),
        "Repository must look like host/owner/name"
    );
    assert_eq!(
        RepoKey::parse("github.com/xboct/sp a")
            .unwrap_err()
            .to_string(),
        "Repository must look like host/owner/name"
    );
    assert_eq!(
        RepoKey::parse(&format!("github.com/{}/spa", "a".repeat(REPO_MAX_LENGTH)))
            .unwrap_err()
            .to_string(),
        "Repository must be 200 characters or fewer"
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
    assert_eq!(first.repo.as_deref(), Some("github.com/acme/hooks"));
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
