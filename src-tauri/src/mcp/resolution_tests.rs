use super::*;
use std::fs;

fn state_with_docs() -> (tempfile::TempDir, McpServerState, String) {
    let dir = tempfile::tempdir().unwrap();
    let mut state =
        McpServerState::new(SkillStore::new(dir.path().join("skills")).unwrap()).read_only();
    state.stdio = true;
    state.bound_project = None;
    let first =
        "---\r\nname: Colour report\r\ndescription: Check colours\r\n---\r\n# Original 💡\r\n";
    for (slug,body) in [
        ("paint",first),
        ("layers","---\nname: Container builder\ndescription: Build small Docker container images with reproducible layers.\ntags: [docker]\n---\nDo not summarize this."),
        ("ui-red","---\nname: Audit\ndescription: Android layouts\n---\nprivate red"),
        ("ui-blue","---\nname: Audit\ndescription: Browser usability\n---\nprivate blue"),
    ]{
        let path=state.store.skill_dir(slug).unwrap();
        fs::create_dir_all(&path).unwrap();
        fs::write(path.join("SKILL.md"),body).unwrap();
    }
    (dir, state, first.to_owned())
}
async fn invoke(state: &McpServerState, name: &str, args: Value, meta: Value) -> Value {
    call_tool(state, &json!({"name":name,"arguments":args,"_meta":meta}))
        .await
        .unwrap()
}
fn text(r: &Value) -> &str {
    r["content"][0]["text"].as_str().unwrap()
}

#[tokio::test]
async fn batch_reads_once_per_selected_slug_and_bills_all_blocks_once() {
    let (_dir, state, original) = state_with_docs();
    let total = state.store.index.stats(&state.store).unwrap().total;
    let before = state.store.index.reads();
    let args = json!({"queries":["paint","Colour report","layers","paint","Audit","nonexistentzx987"],"auto":true});
    let r = invoke(&state, "resolve", args, Value::Null).await;
    assert_eq!(r["isError"], false);
    let summary: Value = serde_json::from_str(text(&r)).unwrap();
    assert_eq!(summary["files"], json!(["paint", "layers"]));
    assert_eq!(summary["matches"][0], "paint");
    assert_eq!(summary["matches"][1], "paint");
    assert_eq!(summary["matches"][3], "paint");
    assert_eq!(summary["matches"][4].as_array().unwrap().len(), 2);
    assert!(summary["matches"][5].is_null());
    assert_eq!(r["content"].as_array().unwrap().len(), 3);
    assert_eq!(r["content"][1]["text"], original);
    assert!(!r.to_string().contains("private red"));
    assert_eq!(state.store.index.reads() - before, 2);
    let follow = invoke(&state, "read", json!({"skill":"ui-red"}), Value::Null).await;
    let expected = r["content"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| estimate_tokens(b["text"].as_str().unwrap()))
        .sum::<u64>()
        + estimate_tokens(text(&follow));
    let m = state.metrics.load(&state.store);
    assert_eq!((m.total_calls, m.resolve_calls, m.read_calls), (2, 1, 1));
    assert_eq!(m.baseline_tokens, total.max(expected));
    assert_eq!(m.consumed_tokens, expected);
    assert_eq!(m.saved_tokens, total.saturating_sub(expected));
}

#[tokio::test]
async fn no_match_differs_from_ambiguity_budget_and_invalid_requests() {
    let (_dir, state, raw) = state_with_docs();
    for invalid in [
        json!({}),
        json!({"queries":[]}),
        json!({"queries":["paint"," "]}),
        json!({"queries":vec!["paint";9]}),
        json!({"query":"x".repeat(513)}),
        json!({"query":"paint","queries":["layers"]}),
        json!({"query":"paint","code":"exit()"}),
        json!({"query":"paint","budget":0}),
        json!({"queries":[true]}),
    ] {
        let r = invoke(&state, "resolve", invalid, Value::Null).await;
        assert_eq!(r["isError"], true);
        assert!(!text(&r).contains("Original"));
    }
    let missing = invoke(&state, "resolve", json!({"query":"qzx900zzz"}), Value::Null).await;
    assert!(text(&missing).starts_with("No match"));
    let budget = invoke(
        &state,
        "resolve",
        json!({"query":"Audit","budget":1}),
        Value::Null,
    )
    .await;
    let choices: Value = serde_json::from_str(text(&budget)).unwrap();
    assert_eq!(choices, json!({"choices":[],"more":2}));
    let doc = invoke(
        &state,
        "resolve",
        json!({"query":"paint","budget":1}),
        Value::Null,
    )
    .await;
    assert_eq!(text(&doc), raw);
    let preview = preview_resolution(
        state.store.clone(),
        vec!["paint".into(), "paint".into()],
        false,
        None,
    )
    .unwrap();
    assert_eq!(preview.len(), 2);
    assert_eq!(preview[1], raw);
}

#[tokio::test]
async fn receipts_require_current_bytes_context_project_session_and_permission() {
    let (dir, state, raw) = state_with_docs();
    let req = json!({"query":"paint","project":"game"});
    let base = json!({"skeel.azks.fr/session":"editor-a","skeel.azks.fr/context":"window-1"});
    let sent = invoke(&state, "resolve", req.clone(), base.clone()).await;
    assert_eq!(text(&sent), raw);
    let token = sent["_meta"]["skeel.azks.fr/receipts"]["paint"]
        .as_str()
        .unwrap();
    let mut proof = base.clone();
    proof["skeel.azks.fr/retained"] = json!([token]);
    let cached = invoke(&state, "resolve", req.clone(), proof.clone()).await;
    assert_eq!(text(&cached), r#"{"retained":"paint"}"#);
    let counters = state.metrics.load(&state.store);
    assert_eq!(
        counters.baseline_tokens,
        counters.store_full_load_tokens + estimate_tokens(text(&cached))
    );
    for (k, v) in [
        ("skeel.azks.fr/session", "editor-b"),
        ("skeel.azks.fr/context", "window-2"),
        ("skeel.azks.fr/context", ""),
    ] {
        let mut other = proof.clone();
        other[k] = json!(v);
        assert_eq!(
            text(&invoke(&state, "resolve", req.clone(), other).await),
            raw
        );
    }
    let mut other = state.clone();
    other.read_only = false;
    assert_eq!(
        text(&invoke(&other, "resolve", req.clone(), proof.clone()).await),
        raw
    );
    assert_eq!(
        text(
            &invoke(
                &state,
                "resolve",
                json!({"query":"paint","project":"other"}),
                proof.clone()
            )
            .await
        ),
        raw
    );
    assert_eq!(
        text(&invoke(&state, "resolve", req.clone(), base.clone()).await),
        raw
    );
    assert_eq!(
        text(
            &invoke(
                &state,
                "read",
                json!({"skill":"paint","project":"game"}),
                proof.clone()
            )
            .await
        ),
        raw
    );
    assert_eq!(
        text(&invoke(&state, "search", req.clone(), proof.clone()).await),
        raw
    );
    let sliced = invoke(
        &state,
        "read",
        json!({"skill":"paint","length":7}),
        base.clone(),
    )
    .await;
    assert!(sliced["_meta"]["skeel.azks.fr/receipts"].is_null());
    let batch = invoke(
        &state,
        "resolve",
        json!({"queries":["layers","paint","paint"],"project":"game"}),
        proof.clone(),
    )
    .await;
    assert_eq!(batch["content"].as_array().unwrap().len(), 2);
    let summary: Value = serde_json::from_str(text(&batch)).unwrap();
    assert_eq!(summary["matches"][1], summary["matches"][2]);
    assert_eq!(summary["matches"][1]["retained"], "paint");
    let file = state.store.skill_dir("paint").unwrap().join("SKILL.md");
    let revised = raw.replace("Original", "Modified");
    fs::write(&file, &revised).unwrap();
    assert_eq!(text(&invoke(&state, "resolve", req, proof).await), revised);
    let stats = fs::read_to_string(dir.path().join("metrics.json")).unwrap();
    for sensitive in [token, "game", "paint", "window-1", "editor-a", "Original"] {
        assert!(!stats.contains(sensitive));
    }
}

#[tokio::test]
async fn codex_stages_the_read_hint_only_for_unbudgeted_choices() {
    let (_dir, state, raw) = state_with_docs();
    let init =
        json!({"id":1,"method":"initialize","params":{"clientInfo":{"name":"codex-mcp-client"}}});
    let response = handle_jsonrpc_message(&state, init).await.unwrap();
    assert!(!response["result"]["instructions"]
        .as_str()
        .unwrap()
        .contains("read({skill})"));
    let run = |args| invoke(&state, "resolve", args, Value::Null);
    let list: Value = serde_json::from_str(text(&run(json!({"query":"Audit"})).await)).unwrap();
    assert_eq!(list["choices"].as_array().unwrap().len(), 2);
    assert_eq!(list["select"], "tools.mcp__skeel__read({skill})");
    let batch = run(json!({"queries":["Audit","paint"]})).await;
    let manifest: Value = serde_json::from_str(text(&batch)).unwrap();
    assert_eq!(manifest["select"], list["select"]);
    assert_eq!(batch["content"][1]["text"], raw);
    for args in [
        json!({"query":"Audit","budget":10}),
        json!({"query":"paint"}),
        json!({"query":"xxyyzz321"}),
        json!({"queries":["paint","layers"]}),
    ] {
        assert!(!text(&run(args).await).contains("read({skill})"));
    }
    let reset = json!({"id":2,"method":"initialize","params":{"clientInfo":{"name":"other"}}});
    handle_jsonrpc_message(&state, reset).await.unwrap();
    assert!(text(&run(json!({"query":"Audit"})).await).starts_with('['));
}

#[tokio::test]
async fn guide_does_not_block_the_handshake_behind_an_index_writer() {
    let (dir, mut state, raw) = state_with_docs();
    state.bound_project = Some("demo".into());
    fs::write(
        dir.path().join("settings.json"),
        json!({"projects":{"demo":{
            "preferred":["paint"],"codexGuide":true
        }}})
        .to_string(),
    )
    .unwrap();
    let writer = fs::File::create(dir.path().join("search-v1.lock")).unwrap();
    writer.lock().unwrap();
    let request =
        json!({"id":1,"method":"initialize","params":{"clientInfo":{"name":"codex-mcp-client"}}});
    let handshake = tokio::time::timeout(
        std::time::Duration::from_secs(3),
        handle_jsonrpc_message(&state, request.clone()),
    )
    .await;
    drop(writer);
    let response = handshake.unwrap().unwrap();
    let hint = response["result"]["instructions"].as_str().unwrap();
    assert!(hint.contains("resolve") && !hint.contains("paint"));
    let result = invoke(&state, "resolve", json!({"query":"paint"}), Value::Null).await;
    assert_eq!(text(&result), raw);
    let reconnected = handle_jsonrpc_message(&state, request).await.unwrap();
    assert!(reconnected["result"]["instructions"]
        .as_str()
        .unwrap()
        .contains("paint"));
}

#[tokio::test]
async fn guide_requires_bound_stdio_and_opt_in_and_only_includes_valid_unambiguous_ids() {
    let (dir, mut state, _) = state_with_docs();
    let request = json!({"id":1,"method":"initialize","params":{"clientInfo":{"name":"codex-mcp-client"},"project":"game"}});
    let path = dir.path().join("settings.json");
    let mut config = json!({"projects":{"game":{"preferred":["paint","absent","bad\nname","../../x"],"collections":["testing"],"autoResolve":true}},"collections":[{"name":"testing","slugs":["layers"]}]});
    fs::write(&path, config.to_string()).unwrap();
    state.bound_project = Some("game".into());
    let init = handle_jsonrpc_message(&state, request.clone())
        .await
        .unwrap();
    assert!(!init.to_string().contains("paint"));
    config["projects"]["game"]["codexGuide"] = true.into();
    fs::write(&path, config.to_string()).unwrap();
    let init = handle_jsonrpc_message(&state, request.clone())
        .await
        .unwrap();
    let hint = init["result"]["instructions"].as_str().unwrap();
    assert!(hint.contains("layers,paint"));
    for secret in ["bad", "absent", "Original", "Colour report"] {
        assert!(!hint.contains(secret));
    }
    let mut unknown = request.clone();
    unknown["params"]["clientInfo"]["name"] = "other".into();
    assert!(!handle_jsonrpc_message(&state, unknown)
        .await
        .unwrap()
        .to_string()
        .contains("paint"));
    let no_auto = invoke(
        &state,
        "resolve",
        json!({"query":"docker container images","auto":false}),
        Value::Null,
    )
    .await;
    assert!(text(&no_auto).starts_with('['));
    let auto = invoke(
        &state,
        "resolve",
        json!({"query":"docker container images"}),
        Value::Null,
    )
    .await;
    assert!(text(&auto).contains("Do not summarize"));
    let untrusted = invoke(
        &state,
        "resolve",
        json!({"query":"docker container images or paint","auto":true}),
        Value::Null,
    )
    .await;
    assert!(text(&untrusted).starts_with('['));
    state.stdio = false;
    assert!(!handle_jsonrpc_message(&state, request.clone())
        .await
        .unwrap()
        .to_string()
        .contains("paint"));
    state.stdio = true;
    state.bound_project = None;
    assert!(!handle_jsonrpc_message(&state, request)
        .await
        .unwrap()
        .to_string()
        .contains("paint"));
    let unbound = invoke(
        &state,
        "resolve",
        json!({"query":"docker container images","project":"game"}),
        Value::Null,
    )
    .await;
    let shortlist: Value = serde_json::from_str(text(&unbound)).unwrap();
    assert_eq!(shortlist["choices"][0]["slug"], "layers");
    assert!(!text(&unbound).contains("Do not summarize"));
}
