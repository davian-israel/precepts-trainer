//! Precepts Trainer — voice-driven spaced repetition for the Basic Camp
//! Precepts. Layers: domain (pure), application (use-cases),
//! infrastructure (SQLite), web (axum + maud + htmx 4).

mod application;
mod domain;
mod infrastructure;
mod web;

use application::study::StudyService;
use domain::deck::Catalog;
use infrastructure::sqlite::Repo;
use std::sync::Arc;

#[tokio::main]
async fn main() {
    let catalog: &'static Catalog = Box::leak(Box::new(Catalog::load().expect("study sets load")));
    let db_path = std::env::var("DATABASE_PATH").unwrap_or_else(|_| "precepts.db".into());
    if let Some(dir) = std::path::Path::new(&db_path).parent() {
        if !dir.as_os_str().is_empty() {
            let _ = std::fs::create_dir_all(dir);
        }
    }
    let repo = Repo::open(&db_path).expect("open database");
    let study = Arc::new(StudyService::new(catalog, repo).expect("seed cards"));
    let pass_hash = std::env::var("APP_PASSCODE").ok().filter(|s| !s.is_empty()).map(|p| web::passcode_hash(&p));

    let port = std::env::var("PORT").unwrap_or_else(|_| "8080".into());
    let addr = format!("0.0.0.0:{port}");
    let listener = tokio::net::TcpListener::bind(&addr).await.expect("bind");
    println!(
        "Precepts Trainer on http://localhost:{port}  ({}; db {db_path}{})",
        catalog.decks.iter().map(|d| format!("{}: {} precepts, {} scriptures", d.name, d.corpus.precepts.len(), d.corpus.total_references())).collect::<Vec<_>>().join(" | "),
        if pass_hash.is_some() { ", passcode on" } else { "" }
    );
    axum::serve(listener, web::router(web::AppState { study, pass_hash }))
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await
        .expect("server");
}
