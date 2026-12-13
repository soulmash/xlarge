//! The shared meaning service (spec 148, part E): one model in one container,
//! answering `POST /embed {texts:[...]}` for every XL server on the host.
//!
//! It is a subcommand of the same binary, so there is no second image and no
//! new crate: `xlarge-server meaning` reads the model from `XLARGE_MEANING_MODEL` and
//! listens on `XLARGE_MEANING_PORT` (3101 by default). The compose file puts it
//! on the stacks' internal network only, with no published port; a server asks
//! it through `XLARGE_MEANING_URL` and its `help::Embedder`.
//!
//! A call is capped in both directions: at most [`MOST_TEXTS`] texts and
//! [`MOST_CHARS`] characters in all, refused before the model is touched. The
//! model is a setting, and every answer carries its name, revision and
//! dimension, which is what a stored vector is keyed by.

use std::sync::Arc;

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::{get, post};
use serde::{Deserialize, Serialize};
use xlarge_platform::error::Result;
use xlarge_platform::help::{Embedder, Nearness};

/// The most texts one call may ask for.
pub const MOST_TEXTS: usize = 64;

/// The most characters one call may ask for, all its texts together.
pub const MOST_CHARS: usize = 20_000;

#[derive(Debug, Deserialize)]
struct Asked {
    texts: Vec<String>,
    /// A query is read with the model's instruction where it has one; a
    /// record as it is. Absent, it is a record: the first caller's shape.
    #[serde(default)]
    kind: Kind,
}

/// What the texts are to the model (spec 148, part E).
#[derive(Debug, Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Kind {
    #[default]
    Document,
    Query,
}

#[derive(Debug, Serialize)]
struct Reply {
    model: String,
    revision: String,
    dimension: usize,
    vectors: Vec<Vec<Nearness>>,
}

/// The service's routes.
pub fn router(embedder: Arc<dyn Embedder>) -> axum::Router {
    axum::Router::new()
        .route("/embed", post(embed))
        .route("/health", get(health))
        .with_state(embedder)
}

async fn health() -> &'static str {
    "ok"
}

fn refused(status: StatusCode, code: &'static str, because: String) -> impl IntoResponse {
    (
        status,
        Json(serde_json::json!({ "code": code, "because": because })),
    )
}

async fn embed(
    State(embedder): State<Arc<dyn Embedder>>,
    Json(asked): Json<Asked>,
) -> axum::response::Response {
    if asked.texts.len() > MOST_TEXTS {
        return refused(
            StatusCode::PAYLOAD_TOO_LARGE,
            "meaning.too_many_texts",
            format!("{} texts; the most is {MOST_TEXTS}", asked.texts.len()),
        )
        .into_response();
    }
    let characters: usize = asked.texts.iter().map(String::len).sum();
    if characters > MOST_CHARS {
        return refused(
            StatusCode::PAYLOAD_TOO_LARGE,
            "meaning.too_many_characters",
            format!("{characters} characters; the most is {MOST_CHARS}"),
        )
        .into_response();
    }

    let model = embedder.model();
    let texts = asked.texts;
    let kind = asked.kind;
    let worker = embedder.clone();
    let vectors = match tokio::task::spawn_blocking(move || {
        let refs: Vec<&str> = texts.iter().map(String::as_str).collect();
        match kind {
            Kind::Query => worker.embed_queries(&refs),
            Kind::Document => worker.embed_many(&refs),
        }
    })
    .await
    {
        Ok(Ok(vectors)) => vectors,
        Ok(Err(err)) => {
            return refused(
                StatusCode::INTERNAL_SERVER_ERROR,
                "meaning.failed",
                err.to_string(),
            )
            .into_response();
        }
        Err(err) => {
            return refused(
                StatusCode::INTERNAL_SERVER_ERROR,
                "meaning.failed",
                err.to_string(),
            )
            .into_response();
        }
    };
    Json(Reply {
        model: model.name,
        revision: model.revision,
        dimension: model.dimension,
        vectors,
    })
    .into_response()
}

/// Run the service: read the model named by the folder, then listen on the
/// port. A folder that is not given, or a file that is not the one measured,
/// stops it at the terminal.
pub async fn serve(port: u16, folder: Option<&str>, dimension: Option<usize>) -> Result<()> {
    let folder = folder
        .map(str::trim)
        .filter(|folder| !folder.is_empty())
        .ok_or_else(|| {
            xlarge_platform::error::AppError::new("meaning.no_model")
                .with("setting", "XLARGE_MEANING_MODEL")
        })?;
    let folder = std::path::PathBuf::from(folder);
    let model = tokio::task::spawn_blocking(move || {
        xlarge_meaning::Model::open_with(&folder, dimension, None)
    })
    .await
    .map_err(|_| xlarge_platform::error::AppError::internal("meaning.failed"))??;
    let wanted = model.model_id().named();
    let listener = tokio::net::TcpListener::bind(("0.0.0.0", port))
        .await
        .map_err(|err| {
            tracing::error!(error = %err, port, "the meaning service cannot bind");
            xlarge_platform::error::AppError::internal("server.cannot_bind")
        })?;
    tracing::info!(
        port,
        model = wanted.as_str(),
        "the meaning service is listening"
    );
    axum::serve(listener, router(Arc::new(model)))
        .await
        .map_err(|err| {
            tracing::error!(error = %err, "the meaning service stopped");
            xlarge_platform::error::AppError::internal("server.stopped")
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use xlarge_platform::help::{Library, ModelId};

    /// A stand-in with fixed vectors: the tests never download or run a model.
    struct Fixed {
        model: ModelId,
        vectors: Vec<Vec<Nearness>>,
    }

    impl Embedder for Fixed {
        fn embed(&self, _text: &str) -> Result<Vec<Nearness>> {
            Ok(self.vectors[0].clone())
        }

        fn model(&self) -> ModelId {
            self.model.clone()
        }

        fn embed_many(&self, texts: &[&str]) -> Result<Vec<Vec<Nearness>>> {
            Ok(texts
                .iter()
                .enumerate()
                .map(|(at, _)| self.vectors[at % self.vectors.len()].clone())
                .collect())
        }
    }

    fn stand_in() -> Arc<dyn Embedder> {
        Arc::new(Fixed {
            model: ModelId::new("test-embedder", "1", 3),
            vectors: vec![vec![1.0, 0.0, 0.0], vec![0.0, 1.0, 0.0]],
        })
    }

    async fn post(router: axum::Router, body: serde_json::Value) -> (u16, serde_json::Value) {
        use tower::ServiceExt;
        let request = axum::http::Request::builder()
            .method("POST")
            .uri("/embed")
            .header("content-type", "application/json")
            .body(axum::body::Body::from(body.to_string()))
            .expect("a request");
        let response = router.oneshot(request).await.expect("a response");
        let status = response.status().as_u16();
        let bytes = axum::body::to_bytes(response.into_body(), 1 << 24)
            .await
            .expect("a body");
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null),
        )
    }

    #[tokio::test]
    async fn the_embed_endpoint_answers_with_the_model_and_a_vector_for_each_text() {
        let (status, answer) = post(
            router(stand_in()),
            serde_json::json!({ "texts": ["one", "two"] }),
        )
        .await;
        assert_eq!(status, 200, "{answer}");
        assert_eq!(answer["model"], "test-embedder");
        assert_eq!(answer["revision"], "1");
        assert_eq!(answer["dimension"], 3);
        assert_eq!(answer["vectors"].as_array().map(Vec::len), Some(2));
        assert_eq!(answer["vectors"][0], serde_json::json!([1.0, 0.0, 0.0]));
    }

    #[tokio::test]
    async fn an_oversized_request_is_refused_before_the_model_is_asked() {
        let many = vec!["a"; MOST_TEXTS + 1];
        let (status, answer) = post(router(stand_in()), serde_json::json!({ "texts": many })).await;
        assert_eq!(status, 413, "{answer}");
        assert_eq!(answer["code"], "meaning.too_many_texts");

        let long = "a".repeat(MOST_CHARS + 1);
        let (status, answer) =
            post(router(stand_in()), serde_json::json!({ "texts": [long] })).await;
        assert_eq!(status, 413, "{answer}");
        assert_eq!(answer["code"], "meaning.too_many_characters");
    }

    #[tokio::test]
    async fn a_query_waits_five_seconds_and_a_batch_waits_longer() {
        use std::sync::Arc;
        use std::time::Duration;

        // A service whose probe is instant and whose real texts are slow: the
        // query must give up, the batch must wait it out.
        let app = axum::Router::new().route(
            "/embed",
            axum::routing::post(|Json(asked): Json<Asked>| async move {
                if asked.texts.iter().any(|text| text != "probe") {
                    tokio::time::sleep(Duration::from_secs(4)).await;
                }
                Json(serde_json::json!({
                    "model": "slow",
                    "revision": "1",
                    "dimension": 2,
                    "vectors": asked.texts.iter().map(|_| vec![1.0, 0.0]).collect::<Vec<_>>(),
                }))
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("a port");
        let address = format!("http://{}", listener.local_addr().expect("an address"));
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let opened = {
            let address = address.clone();
            tokio::task::spawn_blocking(move || {
                xlarge_platform::help::RemoteEmbedder::open_with_timeouts(
                    &address,
                    Duration::from_secs(2),
                    xlarge_platform::db::TEST_BUDGET,
                )
            })
            .await
            .expect("a task")
        };
        let embedder = Arc::new(opened.expect("a service that answers the probe"));

        let query = {
            let embedder = embedder.clone();
            tokio::task::spawn_blocking(move || embedder.embed("a slow query"))
                .await
                .expect("a task")
        };
        assert!(
            query.is_err(),
            "a query waited past its five seconds, here two"
        );

        let batch = tokio::task::spawn_blocking(move || embedder.embed_many(&["a slow record"]))
            .await
            .expect("a task");
        assert_eq!(
            batch.expect("a batch waits the longer timeout"),
            vec![vec![1.0, 0.0]]
        );
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_service_that_was_down_at_boot_is_found_on_a_later_probe() {
        use std::time::Duration;

        // A port nobody answers, then the service on it: the watcher fails
        // once and takes the second answer, as a server does after a service
        // is started again.
        let reserved = std::net::TcpListener::bind("127.0.0.1:0").expect("a port");
        let port = reserved.local_addr().expect("an address").port();
        drop(reserved);
        let address = format!("http://127.0.0.1:{port}");

        let watching = tokio::spawn(crate::meaning_watch(address, Duration::from_millis(50)));
        tokio::time::sleep(Duration::from_millis(200)).await;

        let listener = tokio::net::TcpListener::bind(("127.0.0.1", port))
            .await
            .expect("the service's port");
        let app = router(stand_in());
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let embedder = tokio::time::timeout(xlarge_platform::db::TEST_BUDGET, watching)
            .await
            .expect("the watcher found the service")
            .expect("the watcher's task");
        assert_eq!(embedder.model().name, "test-embedder");
    }

    #[tokio::test]
    async fn a_server_without_the_service_still_searches_by_words() {
        // Nothing listens on this port: the remote embedder cannot be opened.
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .expect("a port")
            .local_addr()
            .expect("an address")
            .port();
        let address = format!("http://127.0.0.1:{port}");
        let opened = tokio::task::spawn_blocking(move || {
            xlarge_platform::help::RemoteEmbedder::open(&address)
        })
        .await
        .expect("a task");
        assert!(
            opened.is_err(),
            "a service that is not there was taken for one"
        );

        // And the help library, without an embedder, answers the query by its
        // words alone.
        let article = concat!(
            "+++\n",
            "id = \"partners.start\"\n",
            "module = \"partners\"\n",
            "lang = \"en\"\n",
            "title = \"Partner record\"\n",
            "+++\n",
            "A partner is saved in two steps.\n",
        );
        let library = Library::open(&[article]).await.expect("an article");
        let found = library.search("partner", "en").await.expect("a search");
        assert_eq!(
            found.first().map(|article| article.id.as_str()),
            Some("partners.start")
        );
    }
}
