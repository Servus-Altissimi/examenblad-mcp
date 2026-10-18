//! Opt-in checks against the real examenblad.nl. Run with:
//!   cargo test --test live -- --ignored
//! These prove the parsers and the sector filter against the live site; the
//! default suite never touches the network.

use examenblad::{Http, Server};
use rmcp::{
    RoleClient, ServiceExt,
    model::{CallToolRequestParams, CallToolResult},
    service::RunningService,
};
use serde_json::{Value, json};

const BASE: &str = "https://www.examenblad.nl";
const YEAR: u32 = 2027;

async fn connect() -> RunningService<RoleClient, ()> {
    let (server_io, client_io) = tokio::io::duplex(1 << 16);
    let server = Server::new(Http::new().unwrap(), BASE);
    tokio::spawn(async move {
        if let Ok(running) = server.serve(server_io).await {
            let _ = running.waiting().await;
        }
    });
    ().serve(client_io).await.expect("client connects")
}

async fn call(client: &RunningService<RoleClient, ()>, name: &'static str, args: Value) -> Value {
    let params = CallToolRequestParams::new(name).with_arguments(args.as_object().unwrap().clone());
    let result: CallToolResult = client.call_tool(params).await.expect("answers");
    assert_ne!(result.is_error, Some(true), "{name} failed");
    result.structured_content.expect("structured")
}

#[tokio::test]
#[ignore = "hits www.examenblad.nl"]
async fn status_is_up() {
    let out = call(&connect().await, "status", json!({})).await;
    assert_eq!(out["ok"], true, "{out}");
}

#[tokio::test]
#[ignore = "hits www.examenblad.nl"]
async fn rooster_vwo_has_dated_exams() {
    let out = call(&connect().await, "rooster", json!({"year": YEAR, "levels": ["vwo"]})).await;
    let exams = out["exams"].as_array().unwrap();
    assert!(exams.len() > 20, "a full vwo timetable, got {}", exams.len());
    // The sector filter really narrows: every parsed level is vwo.
    assert!(exams.iter().all(|e| e["level"] == "vwo" || e["level"].is_null()), "sector filter leaked a level");
    assert!(exams.iter().any(|e| e["date"].as_str().is_some_and(|d| d.starts_with("2027-05"))));
}

#[tokio::test]
#[ignore = "hits www.examenblad.nl"]
async fn vakken_vwo_lists_subjects() {
    let out = call(&connect().await, "vakken", json!({"year": YEAR, "level": "vwo"})).await;
    let subjects = out["subjects"].as_array().unwrap();
    assert!(subjects.len() > 20, "got {}", subjects.len());
    assert!(subjects.iter().any(|s| s["name"].as_str().is_some_and(|n| n.starts_with("Wiskunde B"))));
    assert!(subjects.iter().any(|s| s["central_exam"] == false), "some subjects are school-exam only");
}

#[tokio::test]
#[ignore = "hits www.examenblad.nl"]
async fn search_finds_news() {
    let out = call(&connect().await, "search", json!({"section": "nieuws", "query": "septembermededeling"})).await;
    assert!(out["total"].as_u64().unwrap() >= 1, "{out}");
}

#[tokio::test]
#[ignore = "hits www.examenblad.nl"]
async fn page_reads_a_subject() {
    let out = call(&connect().await, "page", json!({"urls": ["/2027/vwo/vakken/exacte-vakken/wiskunde-b-vwo"]})).await;
    let page = &out["pages"][0]["page"];
    assert!(page["text"].as_str().unwrap().len() > 100, "{out}");
}
