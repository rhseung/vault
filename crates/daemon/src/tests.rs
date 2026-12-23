use std::collections::BTreeMap;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};
use vault_core::crypto::{AccountKeys, KeyBundle, RootKey, VaultKey};
use vault_core::model::{Effect, Field, Item, ItemId};
use vault_core::registry::Caller;
use vault_core::sync::record::ItemRecord;
use vault_core::wire::{ErrorCode, Request, Response};

use super::{Daemon, OsRng};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn request(op: &str, input: Value) -> Request {
    Request {
        op: op.into(),
        input,
        caller: Caller::Human,
    }
}

fn ok(response: Response) -> Value {
    match response {
        Response::Ok(value) => value,
        other => unreachable!("expected ok, got {other:?}"),
    }
}

struct Fixture {
    root: RootKey,
    bundle: Vec<u8>,
    key: VaultKey,
}

impl Fixture {
    fn new() -> Result<Self, Box<dyn std::error::Error>> {
        let root = RootKey::generate(&mut OsRng)?;
        let key = VaultKey::generate(&mut OsRng)?;
        let keys = KeyBundle {
            retired: BTreeMap::new(),
            vaults: BTreeMap::from([("personal".to_owned(), key.clone())]),
            account: AccountKeys::generate(&mut OsRng)?,
        };
        let bundle = keys.seal(&root, "acct", &mut OsRng)?;
        Ok(Self { root, bundle, key })
    }

    fn unlock(&self, records: &[ItemRecord]) -> Request {
        let records: Vec<Value> = records.iter().map(encode).collect();
        request(
            "daemon.unlock",
            json!({
                "root_key": STANDARD.encode(self.root.expose()),
                "account": "acct",
                "bundle": STANDARD.encode(&self.bundle),
                "records": records,
            }),
        )
    }
}

fn encode(record: &ItemRecord) -> Value {
    json!({
        "id": record.id.0,
        "schema": record.schema,
        "key": STANDARD.encode(&record.key),
        "content": STANDARD.encode(&record.content),
    })
}

fn decode(value: &Value) -> ItemRecord {
    let bytes = |key: &str| {
        STANDARD
            .decode(value[key].as_str().unwrap_or_default())
            .unwrap_or_default()
    };
    ItemRecord {
        id: ItemId(value["id"].as_str().unwrap_or_default().to_owned()),
        schema: 1,
        key: bytes("key"),
        content: bytes("content"),
    }
}

#[test]
fn starts_locked_and_refuses_ops() {
    let mut daemon = Daemon::new("test");
    let response = daemon.handle(request("item.get", json!({ "id": "i" })), 1, [0; 16]);
    assert!(matches!(
        response,
        Response::Error {
            code: ErrorCode::Locked,
            ..
        }
    ));
    let status = ok(daemon.handle(request("daemon.status", json!({})), 1, [0; 16]));
    assert_eq!(status["locked"], true);
}

#[test]
fn unlock_without_a_key_points_to_the_app() {
    let mut daemon = Daemon::new("test");
    let response = daemon.handle(request("daemon.unlock", json!({})), 1, [0; 16]);
    assert!(matches!(
        response,
        Response::Error {
            code: ErrorCode::Locked,
            ..
        }
    ));
    let status = ok(daemon.handle(request("daemon.status", json!({})), 1, [0; 16]));
    assert_eq!(status["unlock_requested"], true);
}

#[test]
fn a_declined_unlock_shows_until_the_next_request() {
    let mut daemon = Daemon::new("test");
    let declined = |daemon: &mut Daemon| {
        ok(daemon.handle(request("daemon.status", json!({})), 1, [0; 16]))["unlock_declined"].clone()
    };
    daemon.handle(request("daemon.unlock", json!({})), 1, [0; 16]);
    assert_eq!(declined(&mut daemon), false);
    let agent = daemon.handle(as_agent("daemon.unlock-declined", json!({})), 1, [0; 16]);
    assert!(matches!(agent, Response::Error { .. }));
    ok(daemon.handle(request("daemon.unlock-declined", json!({})), 1, [0; 16]));
    assert_eq!(declined(&mut daemon), true);
    daemon.handle(request("daemon.unlock", json!({})), 1, [0; 16]);
    assert_eq!(declined(&mut daemon), false);
}

#[test]
fn a_declined_unlock_quiets_only_automatic_requests() {
    let mut daemon = Daemon::new("test");
    let requested = |daemon: &mut Daemon| {
        ok(daemon.handle(request("daemon.status", json!({})), 1, [0; 16]))["unlock_requested"].clone()
    };
    daemon.handle(request("daemon.ssh.keys", json!({})), 1_000, [0; 16]);
    assert_eq!(requested(&mut daemon), true);
    ok(daemon.handle(request("daemon.unlock-declined", json!({})), 2_000, [0; 16]));
    assert_eq!(requested(&mut daemon), false);
    daemon.handle(request("daemon.ssh.keys", json!({})), 3_000, [0; 16]);
    assert_eq!(requested(&mut daemon), false);
    daemon.handle(request("daemon.unlock", json!({})), 4_000, [0; 16]);
    assert_eq!(requested(&mut daemon), true);
    ok(daemon.handle(request("daemon.unlock-declined", json!({})), 5_000, [0; 16]));
    daemon.handle(request("daemon.ssh.keys", json!({})), 35_000, [0; 16]);
    assert_eq!(requested(&mut daemon), true);
}

#[test]
fn unlock_rejects_a_wrong_root_key() -> TestResult {
    let fixture = Fixture::new()?;
    let mut daemon = Daemon::new("test");
    let mut unlock = fixture.unlock(&[]);
    unlock.input["root_key"] = json!(STANDARD.encode([9u8; 32]));
    let response = daemon.handle(unlock, 1, [0; 16]);
    assert!(matches!(
        response,
        Response::Error {
            code: ErrorCode::Denied,
            ..
        }
    ));
    assert!(!daemon.is_unlocked());
    Ok(())
}

#[test]
fn unlocks_with_cached_records_and_serves_them() -> TestResult {
    let fixture = Fixture::new()?;
    let mut item = Item::new(ItemId("i".into()), "login", "GitHub", 1);
    item.fields.insert("password".into(), Field::new("hunter2"));
    let record = ItemRecord::seal("personal", &fixture.key, &item, None, &mut OsRng)?;
    let mut daemon = Daemon::new("test");
    let unlocked = ok(daemon.handle(fixture.unlock(&[record]), 10, [0; 16]));
    assert_eq!(unlocked["items"], 1);
    let again = ok(daemon.handle(request("daemon.unlock", json!({})), 10, [0; 16]));
    assert_eq!(again["locked"], false);
    let got = ok(daemon.handle(request("item.get", json!({ "id": "i" })), 11, [1; 16]));
    assert_eq!(got["title"], "GitHub");
    Ok(())
}

#[test]
fn idle_lock_and_explicit_lock() -> TestResult {
    let fixture = Fixture::new()?;
    let mut daemon = Daemon::new("test").idle_lock_after(1_000);
    let get = || request("item.get", json!({ "id": "missing" }));
    let is_locked = |response: &Response| {
        matches!(
            response,
            Response::Error {
                code: ErrorCode::Locked,
                ..
            }
        )
    };
    ok(daemon.handle(fixture.unlock(&[]), 0, [0; 16]));
    assert!(!is_locked(&daemon.handle(get(), 900, [0; 16])));
    assert!(!is_locked(&daemon.handle(get(), 1_800, [0; 16])));
    assert!(is_locked(&daemon.handle(get(), 2_801, [0; 16])));

    ok(daemon.handle(fixture.unlock(&[]), 3_000, [0; 16]));
    ok(daemon.handle(request("daemon.lock", json!({})), 3_001, [0; 16]));
    assert!(!daemon.is_unlocked());
    Ok(())
}

#[test]
fn refresh_brings_new_records_and_keeps_daemon_edits() -> TestResult {
    let fixture = Fixture::new()?;
    let sealed = |id: &str, title: &str| {
        let item = Item::new(ItemId(id.into()), "login", title, 1);
        ItemRecord::seal("personal", &fixture.key, &item, None, &mut OsRng)
    };
    let refresh = |records: &[ItemRecord]| Request {
        op: "daemon.refresh".into(),
        ..fixture.unlock(records)
    };
    let (old, gone, new) = (
        sealed("old", "Old")?,
        sealed("gone", "Gone")?,
        sealed("new", "New")?,
    );
    let mut daemon = Daemon::new("test");
    let early = daemon.handle(refresh(std::slice::from_ref(&old)), 1, [0; 16]);
    assert!(matches!(early, Response::Error { .. }));
    assert!(!daemon.is_unlocked());

    ok(daemon.handle(fixture.unlock(&[old.clone(), gone.clone()]), 2, [0; 16]));
    ok(daemon.handle(
        request("item.edit", json!({ "id": "old", "title": "Edited" })),
        3,
        [1; 16],
    ));
    daemon.track(&Effect::DeleteItem {
        id: ItemId("gone".into()),
        deleted_ms: 4,
    });
    ok(daemon.handle(refresh(&[old, gone, new]), 5, [0; 16]));
    let title = |daemon: &mut Daemon, id: &str| {
        ok(daemon.handle(request("item.get", json!({ "id": id })), 6, [0; 16]))["title"].clone()
    };
    assert_eq!(title(&mut daemon, "old"), "Edited");
    assert_eq!(title(&mut daemon, "new"), "New");
    assert!(daemon.state.record(&ItemId("gone".into())).is_none());
    let changes = ok(daemon.handle(request("daemon.changes", json!({})), 7, [0; 16]));
    assert_eq!(changes["put"].as_array().map(Vec::len), Some(1));
    assert_eq!(changes["deleted"], json!(["gone"]));
    Ok(())
}

#[test]
fn stays_open_while_the_app_says_so() -> TestResult {
    let fixture = Fixture::new()?;
    let mut daemon = Daemon::new("test").idle_lock_after(1_000);
    let get = || request("item.list", json!({}));
    let idle = |daemon: &mut Daemon, at| {
        ok(daemon.handle(request("daemon.status", json!({})), at, [0; 16]))["idle_locked"].clone()
    };
    ok(daemon.handle(fixture.unlock(&[]), 0, [0; 16]));
    ok(daemon.handle(request("daemon.keep-open", json!({})), 900, [0; 16]));
    ok(daemon.handle(get(), 1_800, [0; 16]));
    assert_eq!(idle(&mut daemon, 1_800), false);

    let denied = daemon.handle(as_agent("daemon.keep-open", json!({})), 1_900, [0; 16]);
    assert!(matches!(denied, Response::Error { .. }));
    assert!(matches!(
        daemon.handle(get(), 2_801, [0; 16]),
        Response::Error { .. }
    ));
    assert_eq!(idle(&mut daemon, 2_801), true);

    ok(daemon.handle(fixture.unlock(&[]), 3_000, [0; 16]));
    assert_eq!(idle(&mut daemon, 3_000), false);
    ok(daemon.handle(request("daemon.lock", json!({})), 3_001, [0; 16]));
    assert_eq!(idle(&mut daemon, 3_001), false);
    Ok(())
}

#[test]
fn hands_sealed_changes_to_the_app_even_across_a_lock() -> TestResult {
    let fixture = Fixture::new()?;
    let mut daemon = Daemon::new("test");
    ok(daemon.handle(fixture.unlock(&[]), 1, [0; 16]));
    let created = ok(daemon.handle(
        request("item.create", json!({ "type": "login", "title": "GitHub" })),
        2,
        [7; 16],
    ));
    let id = created["id"].as_str().unwrap_or_default().to_owned();
    ok(daemon.handle(request("daemon.lock", json!({})), 3, [0; 16]));

    let changes = ok(daemon.handle(request("daemon.changes", json!({})), 4, [0; 16]));
    let put = changes["put"].as_array().cloned().unwrap_or_default();
    assert_eq!(put.len(), 1);
    let record = decode(&put[0]);
    assert_eq!(record.id.0, id);
    assert_eq!(record.open("personal", &fixture.key)?.title, "GitHub");
    assert!(!put[0].to_string().contains("GitHub"));

    let again = ok(daemon.handle(request("daemon.changes", json!({})), 5, [0; 16]));
    assert_eq!(again["put"], json!([]));

    ok(daemon.handle(fixture.unlock(&[record]), 6, [0; 16]));
    daemon.track(&Effect::DeleteItem {
        id: ItemId(id.clone()),
        deleted_ms: 7,
    });
    let deleted = ok(daemon.handle(request("daemon.changes", json!({})), 8, [0; 16]));
    assert_eq!(deleted["deleted"], json!([id]));
    Ok(())
}

fn as_agent(op: &str, input: Value) -> Request {
    Request {
        op: op.into(),
        input,
        caller: Caller::Agent {
            name: "claude-code".into(),
        },
    }
}

#[test]
fn agents_get_values_only_inside_a_grant() -> TestResult {
    let fixture = Fixture::new()?;
    let mut item = Item::new(ItemId("db".into()), "login", "Supabase", 1);
    item.fields.insert("password".into(), Field::new("pg-secret"));
    let record = ItemRecord::seal("personal", &fixture.key, &item, None, &mut OsRng)?;
    let mut daemon = Daemon::new("test");
    ok(daemon.handle(fixture.unlock(&[record]), 1, [0; 16]));

    let wanted = |name: &str| {
        json!({
            "project": "/p",
            "command": "pnpm dev",
            "mode": "exec",
            "entries": [{ "name": name, "ref": "vault://personal/db/password", "policy": "exec" }],
        })
    };
    let refused = daemon.handle(as_agent("daemon.use", wanted("DATABASE_URL")), 2, [0; 16]);
    assert!(matches!(refused, Response::NeedsApproval { .. }));
    let pending = ok(daemon.handle(request("daemon.requests", json!({})), 2, [0; 16]));
    assert_eq!(pending["requests"][0]["secrets"], json!(["DATABASE_URL"]));

    let self_grant = daemon.handle(
        as_agent(
            "daemon.grant.add",
            json!({ "project": "/p", "agent": "claude-code", "secrets": ["*"], "modes": ["exec"], "for": "30d" }),
        ),
        3,
        [0; 16],
    );
    assert!(matches!(self_grant, Response::NeedsApproval { .. }));

    let grant = ok(daemon.handle(
        request(
            "daemon.grant.add",
            json!({ "project": "/p", "agent": "claude-code", "secrets": ["DATABASE_*"], "modes": ["exec"], "commands": ["pnpm *"], "for": "30d" }),
        ),
        4,
        [9; 16],
    ));
    let used = ok(daemon.handle(as_agent("daemon.use", wanted("DATABASE_URL")), 5, [0; 16]));
    assert_eq!(used["values"]["DATABASE_URL"], "pg-secret");
    let other = daemon.handle(as_agent("daemon.use", wanted("STRIPE_KEY")), 6, [0; 16]);
    assert!(matches!(other, Response::NeedsApproval { .. }));

    ok(daemon.handle(
        request("daemon.grant.revoke", json!({ "id": grant["id"] })),
        7,
        [0; 16],
    ));
    let revoked = daemon.handle(as_agent("daemon.use", wanted("DATABASE_URL")), 8, [0; 16]);
    assert!(matches!(revoked, Response::NeedsApproval { .. }));

    let lock = daemon.handle(as_agent("daemon.lock", json!({})), 9, [0; 16]);
    assert!(matches!(
        lock,
        Response::Error {
            code: ErrorCode::Denied,
            ..
        }
    ));
    Ok(())
}

fn approval_id(response: &Response) -> String {
    match response {
        Response::NeedsApproval { id: Some(id), .. } => id.clone(),
        other => unreachable!("expected an approval, got {other:?}"),
    }
}

#[test]
fn approved_ops_run_once_the_person_says_yes() -> TestResult {
    let fixture = Fixture::new()?;
    let mut daemon = Daemon::new("test");
    ok(daemon.handle(fixture.unlock(&[]), 1, [0; 16]));

    let asked = daemon.handle(
        as_agent(
            "item.create",
            json!({ "type": "login", "title": "GitHub", "fields": { "password": "hunter2" } }),
        ),
        2,
        [1; 16],
    );
    let id = approval_id(&asked);
    let listed = ok(daemon.handle(request("daemon.requests", json!({})), 3, [0; 16]));
    assert_eq!(listed["requests"][0]["op"], "item.create");
    assert!(!listed.to_string().contains("hunter2"));

    let waiting = ok(daemon.handle(as_agent("daemon.approval", json!({ "id": id })), 3, [0; 16]));
    assert_eq!(waiting["status"], "pending");
    let decide = daemon.handle(
        as_agent("daemon.decide", json!({ "id": id, "approve": true })),
        4,
        [0; 16],
    );
    assert!(matches!(
        decide,
        Response::Error {
            code: ErrorCode::Denied,
            ..
        }
    ));

    ok(daemon.handle(
        request("daemon.decide", json!({ "id": id, "approve": true })),
        4,
        [2; 16],
    ));
    let done = ok(daemon.handle(as_agent("daemon.approval", json!({ "id": id })), 5, [0; 16]));
    assert_eq!(done["status"], "approved");
    assert!(done["result"]["id"].is_string());
    let status = ok(daemon.handle(request("daemon.status", json!({})), 5, [0; 16]));
    assert_eq!(status["items"], 1);
    Ok(())
}

#[test]
fn once_approvals_are_used_up() -> TestResult {
    let fixture = Fixture::new()?;
    let mut item = Item::new(ItemId("db".into()), "login", "Supabase", 1);
    item.fields.insert("password".into(), Field::new("pg-secret"));
    let record = ItemRecord::seal("personal", &fixture.key, &item, None, &mut OsRng)?;
    let mut daemon = Daemon::new("test");
    ok(daemon.handle(fixture.unlock(&[record]), 1, [0; 16]));
    let wanted = json!({
        "project": "/p",
        "command": "pnpm dev",
        "mode": "exec",
        "entries": [{ "name": "DATABASE_URL", "ref": "vault://personal/db/password", "policy": "exec" }],
    });

    let id = approval_id(&daemon.handle(as_agent("daemon.use", wanted.clone()), 2, [3; 16]));
    ok(daemon.handle(
        request(
            "daemon.decide",
            json!({ "id": id, "approve": true, "scope": "once" }),
        ),
        3,
        [4; 16],
    ));
    let used = ok(daemon.handle(as_agent("daemon.use", wanted.clone()), 4, [0; 16]));
    assert_eq!(used["values"]["DATABASE_URL"], "pg-secret");
    let again = daemon.handle(as_agent("daemon.use", wanted.clone()), 5, [5; 16]);
    let id = approval_id(&again);

    ok(daemon.handle(
        request("daemon.decide", json!({ "id": id, "approve": false })),
        6,
        [0; 16],
    ));
    let denied = ok(daemon.handle(as_agent("daemon.approval", json!({ "id": id })), 6, [0; 16]));
    assert_eq!(denied["status"], "denied");
    Ok(())
}

#[test]
fn dry_runs_change_nothing() -> TestResult {
    let fixture = Fixture::new()?;
    let mut daemon = Daemon::new("test");
    ok(daemon.handle(fixture.unlock(&[]), 1, [0; 16]));
    let preview = ok(daemon.handle(
        request(
            "daemon.dry-run",
            json!({ "op": "item.create", "input": { "type": "login", "title": "GitHub" } }),
        ),
        2,
        [1; 16],
    ));
    assert_eq!(preview["changes"][0]["change"], "create");
    assert_eq!(preview["changes"][0]["title"], "GitHub");
    let status = ok(daemon.handle(request("daemon.status", json!({})), 3, [0; 16]));
    assert_eq!(status["items"], 0);
    Ok(())
}

#[test]
fn audit_keeps_who_did_what_without_values() -> TestResult {
    let fixture = Fixture::new()?;
    let mut item = Item::new(ItemId("db".into()), "login", "Supabase", 1);
    item.fields.insert("password".into(), Field::new("pg-secret"));
    let record = ItemRecord::seal("personal", &fixture.key, &item, None, &mut OsRng)?;
    let mut daemon = Daemon::new("test");
    ok(daemon.handle(fixture.unlock(&[record]), 1, [0; 16]));
    let wanted = json!({
        "project": "/p",
        "mode": "exec",
        "entries": [{ "name": "DATABASE_URL", "ref": "vault://personal/db/password", "policy": "exec" }],
    });
    let _ = daemon.handle(as_agent("daemon.use", wanted.clone()), 2, [1; 16]);
    ok(daemon.handle(request("daemon.use", wanted), 3, [0; 16]));
    ok(daemon.handle(request("daemon.status", json!({})), 4, [0; 16]));

    let log = ok(daemon.handle(request("daemon.audit", json!({})), 5, [0; 16]));
    let entries = log["entries"].as_array().cloned().unwrap_or_default();
    let ops: Vec<&str> = entries.iter().filter_map(|e| e["op"].as_str()).collect();
    assert_eq!(ops, ["daemon.unlock", "daemon.use", "daemon.use"]);
    assert_eq!(entries[1]["agent"], "claude-code");
    assert_eq!(entries[1]["outcome"], "approval_required");
    assert_eq!(entries[2]["detail"]["secrets"], json!(["DATABASE_URL"]));
    assert!(!log.to_string().contains("pg-secret"));
    let denied = daemon.handle(as_agent("daemon.audit", json!({})), 6, [0; 16]);
    assert!(matches!(
        denied,
        Response::Error {
            code: ErrorCode::Denied,
            ..
        }
    ));
    Ok(())
}

#[test]
fn sealed_values_open_with_the_age_key_in_vault() -> TestResult {
    use std::str::FromStr as _;

    let fixture = Fixture::new()?;
    let mut daemon = Daemon::new("test");
    ok(daemon.handle(fixture.unlock(&[]), 1, [0; 16]));
    let first = ok(daemon.handle(request("daemon.age.identity", json!({})), 2, [7; 16]));
    assert_eq!(first["created"], true);
    let again = ok(daemon.handle(request("daemon.age.identity", json!({})), 3, [8; 16]));
    assert_eq!(again["recipient"], first["recipient"]);

    #[allow(deprecated)]
    let recipient = age::x25519::Recipient::from_str(first["recipient"].as_str().unwrap_or_default())?;
    let armored = age::encrypt_and_armor(&recipient, b"sentry-dsn")?;
    let wanted = json!({
        "project": "/p",
        "mode": "exec",
        "entries": [{ "name": "SENTRY_DSN", "sealed": armored, "policy": "exec" }],
    });
    let used = ok(daemon.handle(request("daemon.use", wanted), 4, [0; 16]));
    assert_eq!(used["values"]["SENTRY_DSN"], "sentry-dsn");
    let refused = daemon.handle(as_agent("daemon.age.identity", json!({})), 5, [0; 16]);
    assert!(matches!(
        refused,
        Response::Error {
            code: ErrorCode::Denied,
            ..
        }
    ));
    Ok(())
}

#[test]
fn imports_many_items_in_one_call_and_logs_no_values() -> TestResult {
    let fixture = Fixture::new()?;
    let mut daemon = Daemon::new("test");
    ok(daemon.handle(fixture.unlock(&[]), 1, [0; 16]));
    let items = json!([
        { "type": "login", "title": "GitHub", "fields": { "username": "octo", "password": "gh-secret" }, "urls": ["https://github.com"] },
        { "type": "login", "title": "GitHub again", "fields": { "username": "octo", "password": "other" }, "urls": ["https://www.github.com/x"] },
        { "type": "secure-note", "title": "Note", "fields": { "notes": "hello" } }
    ]);
    let preview = ok(daemon.handle(request("import.preview", json!({ "items": items })), 2, [1; 16]));
    assert_eq!(preview["duplicates"][0]["index"], 1);
    let applied = ok(daemon.handle(request("import.apply", json!({ "items": items })), 3, [2; 16]));
    assert_eq!(applied["created"].as_array().map(Vec::len), Some(2));
    let status = ok(daemon.handle(request("daemon.status", json!({})), 4, [0; 16]));
    assert_eq!(status["items"], 2);
    let log = ok(daemon.handle(request("daemon.audit", json!({})), 5, [0; 16]));
    assert!(!log.to_string().contains("gh-secret"));
    Ok(())
}

#[test]
fn proxy_sessions_hand_out_fakes_and_close_with_the_grant() -> TestResult {
    let fixture = Fixture::new()?;
    let mut item = Item::new(ItemId("stripe".into()), "login", "Stripe", 1);
    item.fields
        .insert("key".into(), Field::new("sk_live_0123456789abcdefABCD"));
    let record = ItemRecord::seal("personal", &fixture.key, &item, None, &mut OsRng)?;
    let mut daemon = Daemon::new("test");
    ok(daemon.handle(fixture.unlock(&[record]), 1, [0; 16]));

    let entries = json!([
        { "name": "STRIPE", "ref": "vault://personal/stripe/key", "policy": "proxy" },
        { "name": "OTHER", "ref": "vault://personal/stripe/key", "policy": "exec" },
    ]);
    let start = json!({
        "project": "/p",
        "entries": entries,
        "proxy": { "rules": { "stripe": { "secret": "STRIPE", "host": "api.stripe.com" } } },
    });
    let asked = daemon.handle(as_agent("daemon.proxy.start", start.clone()), 2, [1; 16]);
    assert!(matches!(&asked, Response::NeedsApproval { op, .. } if op == "daemon.proxy.start"));

    let as_values = json!({ "project": "/p", "mode": "proxy", "entries": [entries[0].clone()] });
    let refused = daemon.handle(request("daemon.use", as_values), 3, [0; 16]);
    assert!(matches!(
        refused,
        Response::Error {
            code: ErrorCode::Denied,
            ..
        }
    ));

    let grant = ok(daemon.handle(
        request(
            "daemon.grant.add",
            json!({ "project": "/p", "agent": "claude-code", "secrets": ["STRIPE"], "modes": ["proxy"], "for": "30d" }),
        ),
        4,
        [2; 16],
    ));
    let started = ok(daemon.handle(as_agent("daemon.proxy.start", start.clone()), 5, [0; 16]));
    let fake = started["fakes"]["STRIPE"].as_str().unwrap_or_default();
    assert_eq!(fake.len(), "sk_live_0123456789abcdefABCD".len());
    assert!(fake.starts_with("sk_live_"));
    assert!(!started.to_string().contains("sk_live_0123456789abcdefABCD"));
    assert!(started["fakes"].get("OTHER").is_none());
    assert!(
        started["ca"]
            .as_str()
            .unwrap_or_default()
            .contains("BEGIN CERTIFICATE")
    );
    assert_eq!(daemon.proxy.as_ref().map(super::proxy::Server::len), Some(1));

    ok(daemon.handle(
        request("daemon.grant.revoke", json!({ "id": grant["id"] })),
        6,
        [0; 16],
    ));
    assert_eq!(daemon.proxy.as_ref().map(super::proxy::Server::len), Some(0));

    ok(daemon.handle(request("daemon.proxy.start", start), 7, [3; 16]));
    assert_eq!(daemon.proxy.as_ref().map(super::proxy::Server::len), Some(1));
    daemon.lock();
    assert_eq!(daemon.proxy.as_ref().map(super::proxy::Server::len), Some(0));
    Ok(())
}

#[test]
fn ssh_signatures_wait_for_the_person() -> TestResult {
    use ssh_key::private::{Ed25519Keypair, KeypairData};

    let fixture = Fixture::new()?;
    let private = ssh_key::PrivateKey::new(KeypairData::Ed25519(Ed25519Keypair::from_seed(&[3; 32])), "me")?
        .to_openssh(ssh_key::LineEnding::LF)?;
    let mut item = Item::new(ItemId("gh".into()), "ssh-key", "GitHub", 1);
    item.fields
        .insert("private-key".into(), Field::new(private.as_str().to_owned()));
    let record = ItemRecord::seal("personal", &fixture.key, &item, None, &mut OsRng)?;
    let mut daemon = Daemon::new("test");

    let locked = daemon.handle(request("daemon.ssh.keys", json!({})), 1, [0; 16]);
    assert!(matches!(
        locked,
        Response::Error {
            code: ErrorCode::Locked,
            ..
        }
    ));
    ok(daemon.handle(fixture.unlock(std::slice::from_ref(&record)), 2, [0; 16]));
    let keys = ok(daemon.handle(request("daemon.ssh.keys", json!({})), 3, [0; 16]));
    assert_eq!(keys["keys"][0]["title"], "GitHub");
    assert!(!keys.to_string().contains("PRIVATE KEY"));

    let sign = json!({ "key": keys["keys"][0]["key"], "data": STANDARD.encode(b"hash"), "flags": 0 });
    let asked = daemon.handle(request("daemon.ssh.sign", sign.clone()), 4, [1; 16]);
    let id = approval_id(&asked);
    let decided = ok(daemon.handle(
        request("daemon.decide", json!({ "id": id, "approve": true })),
        5,
        [0; 16],
    ));
    assert!(decided["result"]["signature"].is_string());
    let answer = ok(daemon.handle(request("daemon.approval", json!({ "id": id })), 6, [0; 16]));
    assert_eq!(answer["result"], decided["result"]);

    let again = daemon.handle(request("daemon.ssh.sign", sign.clone()), 7, [2; 16]);
    let id = approval_id(&again);
    ok(daemon.handle(
        request(
            "daemon.decide",
            json!({ "id": id, "approve": true, "scope": "grant", "for": "1h" }),
        ),
        8,
        [0; 16],
    ));
    let direct = ok(daemon.handle(request("daemon.ssh.sign", sign.clone()), 9, [0; 16]));
    assert!(direct["signature"].is_string());

    daemon.lock();
    ok(daemon.handle(fixture.unlock(&[record]), 10, [0; 16]));
    let after_lock = daemon.handle(request("daemon.ssh.sign", sign), 11, [3; 16]);
    assert!(matches!(after_lock, Response::NeedsApproval { .. }));
    Ok(())
}

#[test]
fn a_phone_answer_counts_only_with_the_phone_signature() -> TestResult {
    use vault_core::sync::remote_approval::{RemoteAnswer, device_key};

    let fixture = Fixture::new()?;
    let mut daemon = Daemon::new("test");
    ok(daemon.handle(fixture.unlock(&[]), 1, [0; 16]));
    let (secret, public) = device_key(&[7; 32]);
    ok(daemon.handle(
        request(
            "device.register",
            json!({ "name": "iPhone", "kind": "iphone", "signing_key": STANDARD.encode(public) }),
        ),
        1,
        [3; 16],
    ));

    let asked = daemon.handle(
        as_agent("item.create", json!({ "type": "login", "title": "GitHub" })),
        2,
        [1; 16],
    );
    let id = approval_id(&asked);
    let records = ok(daemon.handle(request("daemon.remote-records", json!({})), 3, [0; 16]));
    assert_eq!(records["records"][0]["id"], id.as_str());
    assert_eq!(records["records"][0]["mac"], "test");
    let denied = daemon.handle(as_agent("daemon.remote-records", json!({})), 3, [0; 16]);
    assert!(matches!(
        denied,
        Response::Error {
            code: ErrorCode::Denied,
            ..
        }
    ));

    let (other, _) = device_key(&[8; 32]);
    let forged = RemoteAnswer::sign(&id, true, "once", None, "test", 3, &other);
    let refused = daemon.handle(
        request("daemon.decide-remote", json!({ "answer": forged })),
        4,
        [0; 16],
    );
    assert!(matches!(
        refused,
        Response::Error {
            code: ErrorCode::Denied,
            ..
        }
    ));
    let still = ok(daemon.handle(as_agent("daemon.approval", json!({ "id": id })), 4, [0; 16]));
    assert_eq!(still["status"], "pending");

    let answer = RemoteAnswer::sign(&id, true, "once", None, "test", 3, &secret);
    let decided = ok(daemon.handle(
        request("daemon.decide-remote", json!({ "answer": answer.clone() })),
        4,
        [2; 16],
    ));
    assert_eq!(decided["approved_by"], "iPhone");
    let done = ok(daemon.handle(as_agent("daemon.approval", json!({ "id": id })), 5, [0; 16]));
    assert_eq!(done["status"], "approved");

    let replayed = daemon.handle(
        request("daemon.decide-remote", json!({ "answer": answer })),
        6,
        [0; 16],
    );
    assert!(matches!(
        replayed,
        Response::Error {
            code: ErrorCode::NotFound,
            ..
        }
    ));
    Ok(())
}

#[test]
fn provider_and_lease_entries_follow_the_variable_they_fill() -> TestResult {
    let fixture = Fixture::new()?;
    let mut item = Item::new(ItemId("app".into()), "login", "GitHub App", 1);
    item.fields.insert("password".into(), Field::new("pem-secret"));
    let record = ItemRecord::seal("personal", &fixture.key, &item, None, &mut OsRng)?;
    let mut daemon = Daemon::new("test");
    ok(daemon.handle(fixture.unlock(&[record]), 1, [0; 16]));

    let wanted = json!({
        "project": "/p",
        "command": "gh pr list",
        "mode": "exec",
        "entries": [
            { "name": "GITHUB_TOKEN", "policy": "exec", "external": true },
            { "name": "__vault.lease.gh.private_key", "ref": "vault://personal/app/password", "policy": "exec", "for": "GITHUB_TOKEN" },
        ],
    });
    let refused = daemon.handle(as_agent("daemon.use", wanted.clone()), 2, [0; 16]);
    assert!(matches!(refused, Response::NeedsApproval { .. }));
    let pending = ok(daemon.handle(request("daemon.requests", json!({})), 2, [0; 16]));
    assert_eq!(pending["requests"][0]["secrets"], json!(["GITHUB_TOKEN"]));

    ok(daemon.handle(
        request(
            "daemon.grant.add",
            json!({ "project": "/p", "agent": "claude-code", "secrets": ["GITHUB_TOKEN"], "modes": ["exec"], "for": "30d" }),
        ),
        3,
        [9; 16],
    ));
    let used = ok(daemon.handle(as_agent("daemon.use", wanted), 4, [0; 16]));
    assert_eq!(used["values"]["__vault.lease.gh.private_key"], "pem-secret");
    assert!(used["values"].get("GITHUB_TOKEN").is_none());
    Ok(())
}

// 맥 앱이 승인 창에서 확인을 누른 것처럼 답하고 결과를 돌려받는다.
fn confirmed(daemon: &mut Daemon, asked: &Response) -> Value {
    let Response::NeedsApproval { id: Some(id), .. } = asked else {
        return Value::Null;
    };
    let decided = ok(daemon.handle(
        request("daemon.decide", json!({ "id": id, "approve": true })),
        10,
        [0; 16],
    ));
    decided["result"].clone()
}

#[test]
fn cards_and_fields_marked_for_reauth_are_confirmed_before_filling() -> TestResult {
    let fixture = Fixture::new()?;
    let mut daemon = Daemon::new("test");
    seeded(&mut daemon, &fixture);
    let card = ok(daemon.handle(request("item.list", json!({ "query": "Test Card" })), 3, [0; 16]));
    let card = card["items"][0]["id"].clone();
    let fields = json!([{ "autocomplete": "cc-number", "type": "text" }]);
    let page = "https://shop.example.com/pay";
    let asked = daemon.handle(
        request(
            "daemon.fill",
            json!({ "page": page, "item": card, "fields": fields }),
        ),
        4,
        [7; 16],
    );
    assert!(matches!(asked, Response::NeedsApproval { .. }));
    assert!(!format!("{asked:?}").contains("4111"));
    let filled = confirmed(&mut daemon, &asked);
    assert_eq!(filled["values"][0]["text"], "4111111111111111");

    let found = ok(daemon.handle(request("item.list", json!({ "query": "GitHub" })), 5, [0; 16]));
    let github = found["items"][0]["id"].clone();
    ok(daemon.handle(
        request(
            "item.edit-field",
            json!({ "item": github, "field": "password", "reauth": true }),
        ),
        6,
        [8; 16],
    ));
    let login = json!([{ "autocomplete": "current-password", "type": "password" }]);
    let asked = daemon.handle(
        request(
            "daemon.fill",
            json!({ "page": "https://github.com/login", "item": github, "fields": login }),
        ),
        7,
        [9; 16],
    );
    assert_eq!(confirmed(&mut daemon, &asked)["values"][0]["text"], "fake-pass-1");
    Ok(())
}

fn seeded(daemon: &mut Daemon, fixture: &Fixture) {
    ok(daemon.handle(fixture.unlock(&[]), 1, [0; 16]));
    let items = [
        json!({ "type": "login", "title": "GitHub", "fields": {
            "username": "octo", "password": "fake-pass-1", "website": "https://github.com",
            "otp": "otpauth://totp/GitHub:octo?secret=JBSWY3DPEHPK3PXP&issuer=GitHub" } }),
        json!({ "type": "login", "title": "Other", "fields": {
            "username": "someone", "password": "fake-pass-2", "website": "example.org" } }),
        json!({ "type": "card", "title": "Test Card", "fields": { "number": "4111111111111111" } }),
    ];
    for (i, item) in items.into_iter().enumerate() {
        ok(daemon.handle(
            request("item.create", item),
            2,
            [u8::try_from(i).unwrap_or(0) + 1; 16],
        ));
    }
}

#[test]
fn fill_offers_only_items_for_the_page() -> TestResult {
    let fixture = Fixture::new()?;
    let mut daemon = Daemon::new("test");
    seeded(&mut daemon, &fixture);
    let page = "https://github.com/login";
    let fields = json!([
        { "autocomplete": "username", "type": "text" },
        { "autocomplete": "current-password", "type": "password" },
        { "autocomplete": "one-time-code", "type": "text" },
    ]);
    let found = ok(daemon.handle(
        request(
            "daemon.fill-candidates",
            json!({ "page": page, "fields": fields }),
        ),
        3,
        [0; 16],
    ));
    let titles: Vec<&str> = found["items"]
        .as_array()
        .map_or_default(|a| a.iter().filter_map(|i| i["title"].as_str()).collect());
    assert_eq!(titles, ["GitHub"]);
    assert!(!found.to_string().contains("fake-pass"));

    let id = found["items"][0]["id"].as_str().unwrap_or_default().to_owned();
    let filled = ok(daemon.handle(
        request(
            "daemon.fill",
            json!({ "page": page, "item": id, "fields": fields }),
        ),
        4_000,
        [0; 16],
    ));
    let values: Vec<&str> = filled["values"]
        .as_array()
        .map_or_default(|a| a.iter().filter_map(|v| v["text"].as_str()).collect());
    assert_eq!(values[..2], ["octo", "fake-pass-1"]);
    assert_eq!(values[2].len(), 6);

    let elsewhere = daemon.handle(
        request(
            "daemon.fill",
            json!({ "page": "https://github.com.evil.example", "item": id, "fields": fields }),
        ),
        5_000,
        [0; 16],
    );
    assert!(matches!(
        elsewhere,
        Response::Error {
            code: ErrorCode::Denied,
            ..
        }
    ));
    Ok(())
}

#[test]
fn fill_refuses_lookalike_domains_and_agents() -> TestResult {
    let fixture = Fixture::new()?;
    let mut daemon = Daemon::new("test");
    seeded(&mut daemon, &fixture);
    let found = ok(daemon.handle(
        request(
            "daemon.fill-candidates",
            json!({ "page": "https://githuh.com/login", "fields": [{ "type": "password" }] }),
        ),
        3,
        [0; 16],
    ));
    assert_eq!(found["lookalike"], "github.com");
    assert_eq!(found["items"], json!([]));

    let card = ok(daemon.handle(
        request(
            "daemon.fill-candidates",
            json!({ "page": "https://shop.example", "fields": [{ "autocomplete": "cc-number" }] }),
        ),
        3,
        [0; 16],
    ));
    assert_eq!(card["items"][0]["title"], "Test Card");

    let agent = daemon.handle(
        as_agent(
            "daemon.fill-candidates",
            json!({ "page": "https://shop.example", "fields": [] }),
        ),
        3,
        [0; 16],
    );
    assert!(matches!(
        agent,
        Response::Error {
            code: ErrorCode::Denied,
            ..
        }
    ));
    Ok(())
}

#[test]
fn fill_splits_a_phone_number_across_korean_boxes() -> TestResult {
    let fixture = Fixture::new()?;
    let mut daemon = Daemon::new("test");
    ok(daemon.handle(fixture.unlock(&[]), 1, [0; 16]));
    let created = ok(daemon.handle(
        request(
            "item.create",
            json!({ "type": "identity", "title": "Me", "fields": { "phone": "010-1234-5678" } }),
        ),
        2,
        [9; 16],
    ));
    let fields = json!([
        { "type": "select-one", "name": "hp1", "label": "휴대폰 번호",
          "options": [{ "value": "", "text": "선택" }, { "value": "010", "text": "010" }, { "value": "011", "text": "011" }] },
        { "type": "text", "name": "hp2", "maxlength": 4 },
        { "type": "text", "name": "hp3", "maxlength": 4 },
    ]);
    let page = "https://member.example.co.kr/join";
    let found = ok(daemon.handle(
        request(
            "daemon.fill-candidates",
            json!({ "page": page, "fields": fields }),
        ),
        3,
        [0; 16],
    ));
    assert_eq!(found["items"][0]["title"], "Me");
    let asked = daemon.handle(
        request(
            "daemon.fill",
            json!({ "page": page, "item": created["id"], "fields": fields }),
        ),
        4,
        [0; 16],
    );
    let filled = confirmed(&mut daemon, &asked);
    assert_eq!(filled["values"][0]["pick"], 1);
    assert_eq!(filled["values"][1]["text"], "1234");
    assert_eq!(filled["values"][2]["text"], "5678");
    Ok(())
}

#[test]
fn the_helper_reports_its_permissions_to_the_app() {
    let mut daemon = Daemon::new("test");
    let none = ok(daemon.handle(request("daemon.helper", json!({})), 1, [0; 16]));
    assert_eq!(none["running"], false);
    ok(daemon.handle(
        request(
            "daemon.helper.report",
            json!({ "running": true, "accessibility": true, "team": "TEAM" }),
        ),
        2,
        [0; 16],
    ));
    let seen = ok(daemon.handle(request("daemon.helper", json!({})), 3, [0; 16]));
    assert_eq!(seen["accessibility"], true);
    assert_eq!(seen["reported_ms"], 2);
    let denied = daemon.handle(as_agent("daemon.helper", json!({})), 4, [0; 16]);
    assert!(matches!(
        denied,
        Response::Error {
            code: ErrorCode::Denied,
            ..
        }
    ));
}

#[test]
fn a_locked_daemon_still_names_the_permission() {
    let mut daemon = Daemon::new("test");
    let named = ok(daemon.handle(
        request("autofill.universal-permission", json!({ "os": "27.3" })),
        1,
        [0; 16],
    ));
    assert_eq!(named["name"], "System & App Protection Override");
    let refused = daemon.handle(request("item.list", json!({})), 2, [0; 16]);
    assert!(matches!(
        refused,
        Response::Error {
            code: ErrorCode::Locked,
            ..
        }
    ));
}

#[test]
fn the_app_hands_the_helper_its_shortcuts() {
    let mut daemon = Daemon::new("test");
    let empty = ok(daemon.handle(request("daemon.shortcuts", json!({})), 1, [0; 16]));
    assert_eq!(empty, json!({}));
    ok(daemon.handle(
        request(
            "daemon.shortcuts.set",
            json!({ "palette": { "key": 49, "modifiers": 2304 }, "fill": null }),
        ),
        2,
        [0; 16],
    ));
    let seen = ok(daemon.handle(request("daemon.shortcuts", json!({})), 3, [0; 16]));
    assert_eq!(seen["palette"]["key"], 49);
    assert!(seen["fill"].is_null());
    let bad = daemon.handle(
        request(
            "daemon.shortcuts.set",
            json!({ "lock": { "key": 1, "modifiers": 0 } }),
        ),
        4,
        [0; 16],
    );
    assert!(matches!(
        bad,
        Response::Error {
            code: ErrorCode::Input,
            ..
        }
    ));
    let denied = daemon.handle(as_agent("daemon.shortcuts.set", json!({})), 5, [0; 16]);
    assert!(matches!(
        denied,
        Response::Error {
            code: ErrorCode::Denied,
            ..
        }
    ));
}

#[test]
fn the_app_sees_which_agents_called_lately() {
    let mut daemon = Daemon::new("test");
    daemon.handle(as_agent("daemon.status", json!({})), 10, [0; 16]);
    daemon.handle(as_agent("daemon.requests", json!({})), 20, [0; 16]);
    let denied = daemon.handle(as_agent("daemon.agents", json!({})), 30, [0; 16]);
    assert!(matches!(
        denied,
        Response::Error {
            code: ErrorCode::Denied,
            ..
        }
    ));
    let seen = ok(daemon.handle(request("daemon.agents", json!({})), 40, [0; 16]));
    assert_eq!(seen["agents"][0]["name"], "claude-code");
    assert_eq!(seen["agents"][0]["first_ms"], 10);
    assert_eq!(seen["agents"][0]["last_ms"], 30);
    assert_eq!(seen["agents"][0]["calls"], 3);
    assert_eq!(seen["agents"][0]["last_op"], "daemon.agents");
    assert_eq!(seen["agents"].as_array().map(Vec::len), Some(1));
}

#[test]
fn sign_in_values_go_only_to_the_process_holding_the_claim() -> TestResult {
    let fixture = Fixture::new()?;
    let mut daemon = Daemon::new("test");
    seeded(&mut daemon, &fixture);
    let claim = "c".repeat(48);
    let short = daemon.handle(
        as_agent(
            "daemon.login",
            json!({ "url": "https://github.com/login", "claim": "short" }),
        ),
        3,
        [0; 16],
    );
    assert!(matches!(
        short,
        Response::Error {
            code: ErrorCode::Input,
            ..
        }
    ));

    let asked = daemon.handle(
        as_agent(
            "daemon.login",
            json!({ "url": "https://github.com/login", "claim": claim }),
        ),
        3,
        [9; 16],
    );
    let id = approval_id(&asked);
    let listed = ok(daemon.handle(request("daemon.requests", json!({})), 3, [0; 16]));
    assert_eq!(listed["requests"][0]["site"], "github.com");
    assert_eq!(listed["requests"][0]["title"], "GitHub");
    assert!(!listed.to_string().contains(&claim));

    ok(daemon.handle(
        request("daemon.decide", json!({ "id": id, "approve": true })),
        4,
        [2; 16],
    ));
    let guessed = ok(daemon.handle(as_agent("daemon.approval", json!({ "id": id })), 5, [0; 16]));
    assert_eq!(guessed["status"], "approved");
    assert!(guessed.get("result").is_none());

    let taken = ok(daemon.handle(
        as_agent("daemon.approval", json!({ "id": id, "claim": claim })),
        5,
        [0; 16],
    ));
    assert_eq!(taken["result"]["user"], "octo");
    assert_eq!(taken["result"]["password"], "fake-pass-1");
    let again = ok(daemon.handle(
        as_agent("daemon.approval", json!({ "id": id, "claim": claim })),
        5,
        [0; 16],
    ));
    assert!(again.get("result").is_none());

    let elsewhere = daemon.handle(
        as_agent(
            "daemon.login",
            json!({ "url": "https://evil.example", "claim": claim }),
        ),
        6,
        [3; 16],
    );
    assert!(matches!(elsewhere, Response::Error { .. }));
    Ok(())
}

#[test]
fn suggests_passwords_while_locked_following_site_rules() {
    let mut daemon = Daemon::new("test");
    let out = ok(daemon.handle(request("daemon.password", json!({})), 0, [0; 16]));
    let kinds: Vec<&str> = out["passwords"]
        .as_array()
        .map_or_default(|a| a.iter().filter_map(|p| p["kind"].as_str()).collect());
    assert_eq!(kinds, ["strong", "alphanumeric", "passphrase"]);
    let ruled = ok(daemon.handle(
        request(
            "daemon.password",
            json!({ "rules": "minlength: 12; maxlength: 12; required: digit;" }),
        ),
        0,
        [0; 16],
    ));
    let first = ruled["passwords"][0]["value"].as_str().unwrap_or_default();
    assert_eq!(first.chars().count(), 12);
    assert!(first.chars().all(|c| c.is_ascii_digit()));
}

#[test]
fn granted_values_outlive_the_lock_only_with_the_grant_key() -> TestResult {
    let fixture = Fixture::new()?;
    let mut item = Item::new(ItemId("db".into()), "login", "Supabase", 1);
    item.fields.insert("password".into(), Field::new("pg-secret"));
    let record = ItemRecord::seal("personal", &fixture.key, &item, None, &mut OsRng)?;
    let mut daemon = Daemon::new("test");
    let wanted = json!({
        "project": "/p",
        "command": "pnpm dev",
        "mode": "exec",
        "entries": [{ "name": "DATABASE_URL", "ref": "vault://personal/db/password", "policy": "exec" }],
    });
    let denied = daemon.handle(
        as_agent("daemon.grant-key", json!({ "key": STANDARD.encode([5; 32]) })),
        0,
        [0; 16],
    );
    assert!(matches!(
        denied,
        Response::Error {
            code: ErrorCode::Denied,
            ..
        }
    ));
    ok(daemon.handle(
        request("daemon.grant-key", json!({ "key": STANDARD.encode([5; 32]) })),
        0,
        [0; 16],
    ));
    let status = ok(daemon.handle(request("daemon.status", json!({})), 0, [0; 16]));
    assert_eq!(status["grant_key"], true);

    ok(daemon.handle(fixture.unlock(&[record]), 1, [0; 16]));
    let grant = ok(daemon.handle(
        request(
            "daemon.grant.add",
            json!({ "project": "/p", "agent": "claude-code", "secrets": ["DATABASE_URL"], "modes": ["exec"], "for": "30d" }),
        ),
        2,
        [9; 16],
    ));
    ok(daemon.handle(as_agent("daemon.use", wanted.clone()), 3, [0; 16]));
    ok(daemon.handle(request("daemon.lock", json!({})), 4, [0; 16]));

    let used = ok(daemon.handle(as_agent("daemon.use", wanted.clone()), 5, [0; 16]));
    assert_eq!(used["values"]["DATABASE_URL"], "pg-secret");
    let person = daemon.handle(request("daemon.use", wanted.clone()), 6, [0; 16]);
    assert!(matches!(
        person,
        Response::Error {
            code: ErrorCode::Locked,
            ..
        }
    ));
    let mut moved = wanted.clone();
    moved["entries"][0]["ref"] = json!("vault://personal/other/password");
    let elsewhere = daemon.handle(as_agent("daemon.use", moved), 7, [0; 16]);
    assert!(matches!(
        elsewhere,
        Response::Error {
            code: ErrorCode::Locked,
            ..
        }
    ));

    ok(daemon.handle(
        request("daemon.grant.revoke", json!({ "id": grant["id"] })),
        8,
        [0; 16],
    ));
    ok(daemon.handle(
        request(
            "daemon.grant.add",
            json!({ "project": "/p", "agent": "claude-code", "secrets": ["DATABASE_URL"], "modes": ["exec"], "for": "30d" }),
        ),
        9,
        [8; 16],
    ));
    let gone = daemon.handle(as_agent("daemon.use", wanted), 10, [0; 16]);
    assert!(matches!(
        gone,
        Response::Error {
            code: ErrorCode::Locked,
            ..
        }
    ));
    Ok(())
}

#[test]
fn unlocks_with_the_device_copy_the_app_opened() -> TestResult {
    let fixture = Fixture::new()?;
    let keys = KeyBundle::open(&fixture.root, "acct", &fixture.bundle)?;
    let copy = keys.to_device_copy()?;
    let mut daemon = Daemon::new("test");
    let unlocked = ok(daemon.handle(
        request(
            "daemon.unlock",
            json!({ "device_copy": STANDARD.encode(&*copy), "records": [] }),
        ),
        1,
        [0; 16],
    ));
    assert_eq!(unlocked["locked"], false);
    Ok(())
}
