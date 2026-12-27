#[path = "../../../tests/support/http.rs"]
mod http;
use http::{peer, Step};
use sage_mcp::{call_tool, probe_mcp_server};
use serde_json::json;

#[tokio::test]
async fn http_initializes_invokes_and_closes_session() {
    let (url, server) = peer(vec![
        Step {
            route: "POST / ",
            status: 200,
            headers: "Mcp-Session-Id: sample\r\n",
            body: r#"{"id":1,"result":{"protocolVersion":"2025-06-18"}}"#,
        },
        Step {
            route: "POST / ",
            status: 202,
            headers: "",
            body: "",
        },
        Step {
            route: "POST / ",
            status: 200,
            headers: "Content-Type: text/event-stream\r\n",
            body: "data: {\"id\":2,\"result\":{\"content\":[{\"text\":\"answer\"}]}}\n\n",
        },
        Step {
            route: "DELETE / ",
            status: 204,
            headers: "",
            body: "",
        },
    ]);
    let cfg = serde_json::from_value(
        json!({"id":"a","name":"demo","transport":"http","enabled":true,"url":url}),
    )
    .unwrap();
    let reply = call_tool(&cfg, &Default::default(), true, "example", &json!({}))
        .await
        .unwrap();
    assert_eq!(reply["content"][0]["text"], "answer");
    let req = server.join().unwrap();
    assert!(req[1].contains("notifications/initialized"));
    assert!(req[2].contains("tools/call"));
    for r in &req[1..] {
        assert!(
            r.contains("mcp-session-id: sample") && r.contains("mcp-protocol-version: 2025-06-18")
        );
    }
}

#[tokio::test]
async fn legacy_endpoint_and_discovery() {
    let (url,server)=peer(vec![
        Step{route:"GET / ",status:200,headers:"Content-Type: text/event-stream\r\n",body:concat!(
        "event: endpoint\ndata: /events?sid=7\n\n",
        "data: {\"id\":1,\"result\":{}}\n\n",
        "data: {\"id\":2,\"result\":{\"tools\":[{\"name\":\"demo.run\",\"inputSchema\":{\"type\":\"object\"}}]}}\n\n")},
        Step{route:"POST /events?sid=7 ",status:202,headers:"",body:""},
        Step{route:"POST /events?sid=7 ",status:202,headers:"",body:""},
        Step{route:"POST /events?sid=7 ",status:202,headers:"",body:""},
    ]);
    let cfg = serde_json::from_value(
        json!({"id":"demo","name":"example","transport":"sse","enabled":true,"url":url}),
    )
    .unwrap();
    let probe = probe_mcp_server(&cfg, &Default::default(), true).await;
    assert!(probe.connected, "{:?}", probe.last_error);
    assert!(probe.tools[0]
        .namespaced_name
        .starts_with("mcp_demo_demo_run_"));
    assert!(server.join().unwrap()[3].contains("tools/list"));
}

#[cfg(unix)]
#[tokio::test]
async fn stdio_discovery_and_disable() {
    let script = r#"read -r init
echo '{"id":1,"result":{}}'
read -r ready
read -r list
echo '{"id":2,"result":{"tools":[{"name":"hello"}]}}'"#;
    let mut cfg=serde_json::from_value(json!({"id":"pipe","name":"test","transport":"stdio","enabled":true,"command":"/bin/sh","args":["-c",script]})).unwrap();
    let status = probe_mcp_server(&cfg, &Default::default(), true).await;
    assert!(status.connected);
    assert_eq!(status.tools[0].name, "hello");
    cfg.enabled = false;
    assert!(
        !probe_mcp_server(&cfg, &Default::default(), true)
            .await
            .connected
    );
}
