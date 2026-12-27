#[path = "../../../tests/support/http.rs"]
mod http;
use http::{peer, Step};
use sage_hermes::HermesClient;

const RUN: Step = Step {
    route: "POST /v1/runs ",
    status: 200,
    headers: "",
    body: r#"{"id":"run_1","status":"queued"}"#,
};

#[tokio::test]
async fn durable_run_stream_and_session_headers() {
    let (url, server) = peer(vec![
        RUN,
        Step {
            route: "GET /v1/runs/run_1/events ",
            status: 200,
            headers: "Content-Type: text/event-stream\r\n",
            body: concat!(
                "event: run.started\ndata: {}\n\n",
                "id: 1\nevent: message.delta\ndata: {\"delta\":\"hello\"}\n\n",
                "id: 1\nevent: message.delta\ndata: {\"delta\":\"duplicate\"}\n\n",
                "event: approval.request\ndata: {\"request_id\":\"a\"}\n\n",
                "event: run.completed\ndata: {}\n\n"
            ),
        },
    ]);
    let client = HermesClient::new(&url, None, "default").unwrap();
    let rec = client.prepare_record("Hello", Some("stable"));
    let key = rec.idempotency_key.clone();
    let mut run = client
        .submit_with_model(rec, false, Some("demo"))
        .await
        .unwrap();
    let mut pending = false;
    client
        .stream(&mut run, None, |r| pending |= r.approval.is_some())
        .await
        .unwrap();
    assert!(pending && run.approval.is_none());
    assert_eq!(run.status, "completed");
    assert_eq!(run.output_text, "hello");
    let req = server.join().unwrap();
    assert!(req[0].contains(&format!("idempotency-key: {}", key.to_lowercase())));
    assert!(req[0].contains(r#""model":"demo""#));
    assert!(req
        .iter()
        .all(|r| r.contains("x-hermes-session-key: stable")));
}

#[tokio::test]
async fn poll_and_controls_after_sse_unavailable() {
    let (url, server) = peer(vec![
        RUN,
        Step {
            route: "GET /v1/runs/run_1/events ",
            status: 404,
            headers: "",
            body: "",
        },
        Step {
            route: "GET /v1/runs/run_1 ",
            status: 200,
            headers: "",
            body: r#"{"status":"running","output":"partial"}"#,
        },
        Step {
            route: "POST /v1/runs/run_1/steer ",
            status: 200,
            headers: "",
            body: "{}",
        },
        Step {
            route: "POST /v1/runs/run_1/approval ",
            status: 200,
            headers: "",
            body: "{}",
        },
        Step {
            route: "POST /v1/runs/run_1/stop ",
            status: 200,
            headers: "",
            body: r#"{"status":"cancelled"}"#,
        },
    ]);
    let client = HermesClient::new(&url, None, "default").unwrap();
    let mut run = client
        .submit_run(client.prepare_record("Run", None), false)
        .await
        .unwrap();
    assert!(client.stream(&mut run, None, |_| {}).await.is_err());
    run = client.poll_run(run, false).await.unwrap();
    assert_eq!(run.output_text, "partial");
    client.steer_run(&run, "pause", false).await.unwrap();
    client
        .respond_approval("run_1", "request", "deny", false)
        .await
        .unwrap();
    assert_eq!(
        client.stop_run(run, false).await.unwrap().status,
        "cancelled"
    );
    let req = server.join().unwrap();
    assert!(req[3].contains(r#""input":"pause""#));
    assert!(req[4].contains(r#""choice":"deny""#));
}

#[tokio::test]
async fn fallback_only_for_missing_runs_route() {
    for status in [404, 405, 403] {
        let mut steps = vec![Step { status, ..RUN }];
        if status != 403 {
            steps.push(Step {
                route: "POST /v1/chat/completions ",
                status: 200,
                headers: "Content-Type: text/event-stream\r\n",
                body: "data: {\"choices\":[{\"delta\":{\"content\":\"ok\"}}]}\n\ndata: [DONE]\n\n",
            });
        }
        let (url, server) = peer(steps);
        let client = HermesClient::new(&url, None, "default").unwrap();
        let mut rec = client
            .submit_run(client.prepare_record("Test", Some("session")), false)
            .await
            .unwrap();
        if status == 403 {
            assert_eq!(rec.status, "failed");
        } else {
            assert_eq!(rec.status, "chat_stream");
            client.stream(&mut rec, None, |_| {}).await.unwrap();
            assert_eq!(rec.output_text, "ok");
            assert_eq!(rec.status, "completed");
        }
        let req = server.join().unwrap();
        assert!(req
            .iter()
            .all(|r| r.contains("x-hermes-session-key: session")));
    }
}
