//! Drives the real server through an in-process client with a fake seam. No network.

use std::sync::{Arc, Mutex};

use examenblad::{Error, Fetch, Server};
use rmcp::{
    ClientHandler, RoleClient, ServiceExt,
    model::{
        CallToolRequestParams, CallToolResult, NumberOrString, ProgressNotificationParam, ProgressToken,
        RequestParamsMeta,
    },
    service::{NotificationContext, RunningService},
};
use serde_json::{Value, json};

const BASE: &str = "https://www.examenblad.nl";
const SITEMAP: &str = include_str!("fixtures/sitemap.xml");
const ROOSTER: &str = include_str!("fixtures/rooster.html");
const VAKKEN_INDEX: &str = include_str!("fixtures/vakken-index.html");
const VAKKEN_EXACTE: &str = include_str!("fixtures/vakken-exacte.html");
const VAKKEN_TALEN: &str = include_str!("fixtures/vakken-talen.html");
const HULP: &str = include_str!("fixtures/hulpmiddelen.html");

// Every advertised tool must have a test below; the registration test checks this list.
const TESTED: [&str; 6] = ["hulpmiddelen", "page", "rooster", "search", "status", "vakken"];

type Route = (&'static str, Result<String, Error>);

/// Answers with the first route whose needle occurs in the URL, records every
/// URL, and errors on a request it has no route for.
#[derive(Clone)]
struct Fake {
    routes: Arc<Vec<Route>>,
    seen: Arc<Mutex<Vec<String>>>,
}

impl Fake {
    fn new(routes: Vec<Route>) -> Self {
        Self { routes: Arc::new(routes), seen: Arc::default() }
    }

    fn seen(&self) -> Vec<String> {
        self.seen.lock().unwrap().clone()
    }
}

impl Fetch for Fake {
    async fn get(&self, url: &str) -> Result<String, Error> {
        self.seen.lock().unwrap().push(url.to_string());
        self.routes
            .iter()
            .find(|(needle, _)| url.contains(needle))
            .map(|(_, response)| response.clone())
            .unwrap_or_else(|| Err(Error::Transport(format!("fake has no route for {url}"))))
    }
}

type Step = (f64, Option<f64>);

#[derive(Clone, Default)]
struct Recorder {
    progress: Arc<Mutex<Vec<Step>>>,
}

impl ClientHandler for Recorder {
    async fn on_progress(&self, params: ProgressNotificationParam, _context: NotificationContext<RoleClient>) {
        self.progress.lock().unwrap().push((params.progress, params.total));
    }
}

type Client = RunningService<RoleClient, Recorder>;

async fn connect(fake: &Fake) -> (Client, Recorder) {
    let (server_io, client_io) = tokio::io::duplex(1 << 16);
    let server = Server::new(fake.clone(), BASE);
    tokio::spawn(async move {
        if let Ok(running) = server.serve(server_io).await {
            let _ = running.waiting().await;
        }
    });
    let recorder = Recorder::default();
    let client = recorder.clone().serve(client_io).await.expect("client connects");
    (client, recorder)
}

fn request(name: &'static str, args: Value) -> CallToolRequestParams {
    CallToolRequestParams::new(name).with_arguments(args.as_object().expect("object args").clone())
}

async fn call(client: &Client, name: &'static str, args: Value) -> CallToolResult {
    client.call_tool(request(name, args)).await.expect("tool call answers")
}

fn text(result: &CallToolResult) -> String {
    result.content.iter().filter_map(|c| c.as_text()).map(|t| t.text.as_str()).collect()
}

fn data(result: &CallToolResult) -> Value {
    assert_ne!(result.is_error, Some(true), "{}", text(result));
    result.structured_content.clone().expect("structured content")
}

fn sitemap() -> Fake {
    Fake::new(vec![("/sitemap.xml", Ok(SITEMAP.into()))])
}

#[tokio::test]
async fn registration() {
    let (client, _) = connect(&Fake::new(vec![])).await;
    let tools = client.list_all_tools().await.unwrap();
    let mut names: Vec<&str> = tools.iter().map(|t| t.name.as_ref()).collect();
    names.sort_unstable();
    assert_eq!(names, TESTED);
    for tool in &tools {
        let hints = tool.annotations.as_ref().expect("annotations");
        assert_eq!(hints.read_only_hint, Some(true), "{}", tool.name);
        assert_eq!(hints.open_world_hint, Some(true), "{}", tool.name);
        assert!(tool.output_schema.is_some(), "{}", tool.name);
    }
    for name in ["search", "page", "rooster", "vakken", "hulpmiddelen"] {
        let tool = tools.iter().find(|t| t.name == name).unwrap();
        let schema = Value::Object((*tool.input_schema).clone());
        assert_eq!(schema["additionalProperties"], json!(false), "{name} must deny unknown fields");
    }
}

#[tokio::test]
async fn status_reports() {
    let (client, _) = connect(&sitemap()).await;
    let up = data(&call(&client, "status", json!({})).await);
    assert_eq!(up["ok"], true);
    assert!(up["detail"].as_str().unwrap().contains("pages indexed"), "{}", up["detail"]);

    let down = Fake::new(vec![("/sitemap.xml", Err(Error::Status(503)))]);
    let (client, _) = connect(&down).await;
    let result = data(&call(&client, "status", json!({})).await);
    assert_eq!(result, json!({"ok": false, "detail": "upstream returned HTTP 503"}));
}

#[tokio::test]
async fn search_filters_only_the_sitemap() {
    let fake = sitemap();
    let (client, _) = connect(&fake).await;

    let nieuws = data(&call(&client, "search", json!({"section": "nieuws"})).await);
    assert_eq!(nieuws["total"], 2);

    let scoped = data(&call(&client, "search", json!({"section": "nieuws", "year": 2027})).await);
    assert_eq!(scoped["total"], 1);
    assert_eq!(scoped["items"][0]["section"], "nieuws");
    assert_eq!(scoped["items"][0]["year"], 2027);

    let kw = data(&call(&client, "search", json!({"query": "wiskunde b"})).await);
    assert_eq!(kw["total"], 1);
    assert_eq!(kw["items"][0]["slug"], "wiskunde-b-vwo");
    assert_eq!(kw["items"][0]["level"], "vwo");

    // Only the sitemap is ever fetched; no page scraping, no /zoeken.
    assert!(fake.seen().iter().all(|u| u.ends_with("/sitemap.xml")));
}

#[tokio::test]
async fn search_clamps_limit_and_validates_year() {
    let (client, _) = connect(&sitemap()).await;
    let big = data(&call(&client, "search", json!({"limit": 100000})).await);
    assert_eq!(big["total"], 7);
    assert!(big["items"].as_array().unwrap().len() <= 100);

    let bad = call(&client, "search", json!({"year": 1999})).await;
    assert_eq!(bad.is_error, Some(true));
    assert!(text(&bad).contains("out of range"), "{}", text(&bad));
}

#[tokio::test]
async fn page_cleans_and_separates_documents() {
    let fake = Fake::new(vec![("/2027/onderwerpen", Ok(HULP.into()))]);
    let (client, _) = connect(&fake).await;
    let result =
        data(&call(&client, "page", json!({"urls": ["/2027/onderwerpen/hulpmiddelen-centrale-examens"]})).await);
    let page = &result["pages"][0]["page"];
    assert!(page["text"].as_str().unwrap().contains("woordenboek"));
    assert_eq!(page["documents"].as_array().unwrap().len(), 1);
    assert!(page["documents"][0]["url"].as_str().unwrap().ends_with("regeling.pdf"));
    // The off-site Staatscourant link and the nav/footer links are gone.
    let links = page["links"].as_array().unwrap();
    assert!(links.iter().all(|l| l["url"].as_str().unwrap().contains("examenblad.nl")));
}

#[tokio::test]
async fn page_refuses_offsite_and_denied_before_sending() {
    let fake = Fake::new(vec![("", Ok(HULP.into()))]);
    let (client, _) = connect(&fake).await;
    let args = json!({"urls": [
        "/2027/vwo",
        "https://169.254.169.254/2027/vwo",
        "https://www.examenblad.nl/zoeken?q=x",
    ]});
    let result = call(&client, "page", args).await;
    assert_eq!(result.is_error, Some(true));
    let message = text(&result);
    assert!(message.starts_with("nothing was sent"), "{message}");
    assert!(message.contains("169.254.169.254"), "{message}");
    assert!(message.contains("robots.txt"), "{message}");
    assert!(fake.seen().is_empty(), "nothing is sent when any URL is bad");
}

#[tokio::test(start_paused = true)]
async fn page_keeps_going_past_a_404() {
    let fake = Fake::new(vec![("/2027/vwo", Ok(HULP.into())), ("/2027/havo", Err(Error::Status(404)))]);
    let (client, _) = connect(&fake).await;
    let result = data(&call(&client, "page", json!({"urls": ["/2027/vwo", "/2027/havo"]})).await);
    assert!(result["pages"][0]["page"].is_object());
    assert_eq!(result["pages"][1]["error"], "page not found (HTTP 404)");
    assert!(result["pages"][1].get("page").is_none());
}

#[tokio::test]
async fn rooster_builds_sector_url_and_filters_level() {
    let fake = Fake::new(vec![("/2027/examenrooster", Ok(ROOSTER.into()))]);
    let (client, _) = connect(&fake).await;
    let result = data(&call(&client, "rooster", json!({"year": 2027, "levels": ["vwo"]})).await);
    assert_eq!(fake.seen(), ["https://www.examenblad.nl/2027/examenrooster?sector%5B12%5D=12"]);
    let subjects: Vec<&str> =
        result["exams"].as_array().unwrap().iter().map(|e| e["subject"].as_str().unwrap()).collect();
    assert!(subjects.contains(&"Geschiedenis vwo"));
    assert!(!subjects.contains(&"Engels havo"), "havo filtered out");
    let gesch = result["exams"].as_array().unwrap().iter().find(|e| e["subject"] == "Geschiedenis vwo").unwrap();
    assert_eq!(gesch["date"], "2027-05-14");
    assert_eq!(gesch["time"], "13:30 - 16:30");
}

#[tokio::test]
async fn rooster_asks_each_level_once() {
    let fake = Fake::new(vec![("/2027/examenrooster", Ok(ROOSTER.into()))]);
    let (client, _) = connect(&fake).await;
    let args = json!({"year": 2027, "levels": ["vwo", "havo", "vwo"]});
    let result = data(&call(&client, "rooster", args).await);
    assert_eq!(result["levels"], json!(["vwo", "havo"]));
    assert!(fake.seen()[0].ends_with("?sector%5B12%5D=12&sector%5B11%5D=11"), "{:?}", fake.seen());
}

#[tokio::test]
async fn rooster_defaults_to_all_levels() {
    let fake = Fake::new(vec![("/2027/examenrooster", Ok(ROOSTER.into()))]);
    let (client, _) = connect(&fake).await;
    let result = data(&call(&client, "rooster", json!({"year": 2027})).await);
    let url = &fake.seen()[0];
    for code in [11, 12, 13, 14, 15, 16] {
        assert!(url.contains(&format!("sector%5B{code}%5D={code}")), "{url}");
    }
    let subjects: Vec<&str> =
        result["exams"].as_array().unwrap().iter().map(|e| e["subject"].as_str().unwrap()).collect();
    assert!(subjects.contains(&"Engels havo"));
}

#[tokio::test(start_paused = true)]
async fn vakken_aggregates_categories() {
    let fake = Fake::new(vec![
        ("/vakken/exacte-vakken", Ok(VAKKEN_EXACTE.into())),
        ("/vakken/talen", Ok(VAKKEN_TALEN.into())),
        ("/2027/vwo/vakken", Ok(VAKKEN_INDEX.into())),
    ]);
    let (client, _) = connect(&fake).await;
    let result = data(&call(&client, "vakken", json!({"year": 2027, "level": "vwo"})).await);
    assert_eq!(result["count"], 3);
    let subjects = result["subjects"].as_array().unwrap();
    let inf = subjects.iter().find(|s| s["name"] == "Informatica vwo").unwrap();
    assert_eq!(inf["central_exam"], false);
    assert_eq!(inf["category"], "Exacte vakken");
    let eng = subjects.iter().find(|s| s["name"] == "Engels vwo").unwrap();
    assert_eq!(eng["category"], "Talen");
    assert!(eng["path"].as_str().unwrap().ends_with("/engels-vwo"));
}

#[tokio::test(start_paused = true)]
async fn vakken_names_failed_categories() {
    let fake = Fake::new(vec![
        ("/vakken/exacte-vakken", Ok(VAKKEN_EXACTE.into())),
        ("/vakken/talen", Err(Error::Status(503))),
        ("/2027/vwo/vakken", Ok(VAKKEN_INDEX.into())),
    ]);
    let (client, _) = connect(&fake).await;
    let result = data(&call(&client, "vakken", json!({"year": 2027, "level": "vwo"})).await);
    assert_eq!(result["count"], 2);
    assert_eq!(result["failed"], json!(["Talen: upstream returned HTTP 503"]));

    let down = Fake::new(vec![("/vakken/", Err(Error::Status(503))), ("/2027/vwo/vakken", Ok(VAKKEN_INDEX.into()))]);
    let (client, _) = connect(&down).await;
    let result = call(&client, "vakken", json!({"year": 2027, "level": "vwo"})).await;
    assert_eq!(result.is_error, Some(true));
    assert!(text(&result).starts_with("every category failed:\nExacte vakken: upstream"), "{}", text(&result));
}

#[tokio::test]
async fn hulpmiddelen_returns_content_and_documents() {
    let fake = Fake::new(vec![("/hulpmiddelen-centrale-examens", Ok(HULP.into()))]);
    let (client, _) = connect(&fake).await;
    let result = data(&call(&client, "hulpmiddelen", json!({"year": 2027})).await);
    assert_eq!(result["year"], 2027);
    assert!(result["page"]["text"].as_str().unwrap().contains("rekenmachine"));
    assert!(result["page"]["documents"][0]["url"].as_str().unwrap().ends_with("regeling.pdf"));
}

#[tokio::test]
async fn rejects_bad_shape() {
    let (client, _) = connect(&sitemap()).await;
    let typo = call(&client, "search", json!({"sectien": "nieuws"})).await;
    assert_eq!(typo.is_error, Some(true));
    assert!(text(&typo).contains("unknown field"), "{}", text(&typo));

    let empty = call(&client, "page", json!({"urls": []})).await;
    assert_eq!(text(&empty), "urls: pass 1 to 10 URLs, got 0");
}

#[tokio::test(start_paused = true)]
async fn page_reports_progress() {
    let fake = Fake::new(vec![("/2027", Ok(HULP.into()))]);
    let (client, recorder) = connect(&fake).await;
    let mut req = request("page", json!({"urls": ["/2027/vwo", "/2027/havo"]}));
    req.set_progress_token(ProgressToken(NumberOrString::Number(7)));
    let result = client.call_tool(req).await.unwrap();
    data(&result);
    tokio::task::yield_now().await;
    assert_eq!(*recorder.progress.lock().unwrap(), [(1.0, Some(2.0)), (2.0, Some(2.0))]);
}
