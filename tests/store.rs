use hoja::config::{TypeFile, Workspace};
use hoja::gates::{Actor, Author};
use hoja::lint;
use hoja::model::{
    CreateDocument, CreateRecord, Decide, Decision, Outcome, SelectSection, UpdateDocument,
    UpdateRecord,
};
use hoja::store::{Store, StoreError};
use hoja::templates::DiskTemplate;
use serde_json::{Map, Value, json};

const RESUME: &str = r#"
first_draft = "human"
template = "resume.typ"

[kinds.role.fields.employer]
type = "string"
required = true
person_only = true

[kinds.bullet]
label = "text"
[kinds.bullet.fields.text]
type = "text"
required = true
[kinds.bullet.fields.role]
type = "ref"
ref_kind = "role"
[kinds.bullet.fields.tags]
type = "tags"

[kinds.degree]
proposal_source = "source"
[kinds.degree.fields.field]
type = "string"
required = true
person_only = true
[kinds.degree.fields.source]
type = "text"
person_only = true

[document.fields.summary]
type = "text"
person_only = true

[[document.sections]]
name = "experience"
kind = "bullet"
group_by = "role"
"#;

const REPORT: &str = include_str!("../examples/project/types/status-report.toml");

struct Fixture {
    _dir: tempfile::TempDir,
    root: std::path::PathBuf,
    store: Store,
}

impl Fixture {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        std::fs::create_dir_all(root.join("types")).unwrap();
        std::fs::write(root.join("types/resume.toml"), RESUME).unwrap();
        std::fs::write(root.join("types/status-report.toml"), REPORT).unwrap();
        let store = Store::init(&root.join("hoja.sqlite3")).unwrap();
        let fixture = Self {
            _dir: dir,
            root,
            store,
        };
        for file in fixture.files() {
            fixture
                .store
                .accept_type(&Actor::Person, &file.name, &file.hash, &fixture.files())
                .unwrap();
        }
        fixture
    }

    fn files(&self) -> Vec<TypeFile> {
        Workspace::open(&self.root).unwrap().type_files().unwrap()
    }

    fn templates(&self) -> Vec<DiskTemplate> {
        Workspace::open(&self.root)
            .unwrap()
            .template_files()
            .unwrap()
    }

    fn write_template(&self, path: &str, body: &str) {
        let target = self.root.join("templates").join(path);
        std::fs::create_dir_all(target.parent().unwrap()).unwrap();
        std::fs::write(target, body).unwrap();
    }

    fn accept_template(&self, path: &str) -> Result<(), StoreError> {
        let files = self.templates();
        let hash = files
            .iter()
            .find(|f| f.path == path)
            .unwrap()
            .file
            .hash
            .clone();
        self.store
            .accept_template(&Actor::Person, path, &hash, &files)
    }

    /// An agent-drafted status report selecting one item, with the person's
    /// summary, ready to approve.
    fn report(&self) -> (hoja::model::Record, hoja::model::Document) {
        let item = applied(
            create(
                &self.store,
                &agent(),
                "status-report",
                "item",
                json!({"text": "Shipped", "status": "done", "refs": ["!1"]}),
            )
            .unwrap(),
        );
        let doc = applied(
            self.store
                .create_document(
                    &agent(),
                    CreateDocument {
                        type_name: "status-report".into(),
                        title: "October".into(),
                        fields: obj(json!({"period": "2026-10"})),
                        note: String::new(),
                    },
                )
                .unwrap(),
        );
        let doc = applied(
            self.store
                .select(
                    &agent(),
                    &doc.id,
                    "done",
                    SelectSection {
                        version: doc.version,
                        record_ids: vec![item.id.clone()],
                        note: String::new(),
                    },
                )
                .unwrap(),
        );
        let doc = applied(
            self.store
                .update_document(
                    &Actor::Person,
                    &doc.id,
                    UpdateDocument {
                        version: doc.version,
                        title: None,
                        fields: obj(json!({"summary": "A good month."})),
                        note: String::new(),
                    },
                )
                .unwrap(),
        );
        (item, doc)
    }
}

fn agent() -> Actor {
    Actor::agent("claude")
}

fn obj(value: Value) -> Map<String, Value> {
    value.as_object().unwrap().clone()
}

fn create(
    store: &Store,
    actor: &Actor,
    type_name: &str,
    kind: &str,
    fields: Value,
) -> Result<Outcome<hoja::model::Record>, StoreError> {
    store.create_record(
        actor,
        CreateRecord {
            type_name: type_name.into(),
            kind: kind.into(),
            fields: obj(fields),
            note: String::new(),
        },
    )
}

fn applied<T>(outcome: Outcome<T>) -> T {
    match outcome {
        Outcome::Applied { result } => result,
        Outcome::AwaitingPerson { approval_id } => {
            panic!("expected applied, got card {approval_id}")
        }
    }
}

fn card<T: std::fmt::Debug>(outcome: Outcome<T>) -> String {
    match outcome {
        Outcome::AwaitingPerson { approval_id } => approval_id,
        Outcome::Applied { result } => panic!("expected a card, got {result:?}"),
    }
}

fn accept(
    store: &Store,
    id: &str,
    payload: Option<Value>,
) -> Result<hoja::model::Approval, StoreError> {
    store.decide(
        &Actor::Person,
        id,
        Decide {
            decision: Decision::Accept,
            reason: None,
            payload,
        },
    )
}

fn hash(store: &Store, id: &str) -> String {
    store.resolve(id).unwrap().content_hash()
}

#[test]
fn types_take_effect_only_once_accepted() {
    let f = Fixture::new();
    let statuses = f.store.type_statuses(&f.files()).unwrap();
    assert!(statuses.iter().all(|s| s.state == "accepted"));

    // A loosened file on disk changes nothing until the person accepts its exact hash.
    let loosened = RESUME.replace("person_only = true\n\n[kinds.bullet]", "\n[kinds.bullet]");
    std::fs::write(f.root.join("types/resume.toml"), &loosened).unwrap();
    let files = f.files();
    let status = f
        .store
        .type_statuses(&files)
        .unwrap()
        .into_iter()
        .find(|s| s.name == "resume")
        .unwrap();
    assert_eq!(status.state, "changed");
    let role = applied(
        create(
            &f.store,
            &Actor::Person,
            "resume",
            "role",
            json!({"employer": "Acme"}),
        )
        .unwrap(),
    );
    let suggest = || UpdateRecord {
        version: role.version,
        fields: obj(json!({"employer": "Acme Corp"})),
        note: String::new(),
    };
    assert!(
        matches!(
            f.store.update_record(&agent(), &role.id, suggest()),
            Err(StoreError::Refused(_))
        ),
        "the accepted copy still makes employer person-only"
    );

    let new_hash = files
        .iter()
        .find(|t| t.name == "resume")
        .unwrap()
        .hash
        .clone();
    assert!(matches!(
        f.store.accept_type(&agent(), "resume", &new_hash, &files),
        Err(StoreError::Refused(_))
    ));
    assert!(matches!(
        f.store
            .accept_type(&Actor::Person, "resume", "stale-hash", &files),
        Err(StoreError::Conflict)
    ));
    f.store
        .accept_type(&Actor::Person, "resume", &new_hash, &files)
        .unwrap();
    assert_eq!(
        f.store
            .type_statuses(&f.files())
            .unwrap()
            .iter()
            .find(|s| s.name == "resume")
            .unwrap()
            .state,
        "accepted"
    );
    card(
        f.store
            .update_record(&agent(), &role.id, suggest())
            .unwrap(),
    );

    // A new file is unusable until accepted.
    std::fs::write(
        f.root.join("types/letter.toml"),
        "first_draft = \"human\"\n[kinds.p.fields.t]\ntype = \"text\"\n",
    )
    .unwrap();
    assert!(matches!(
        create(&f.store, &Actor::Person, "letter", "p", json!({"t": "x"})),
        Err(StoreError::Invalid(_))
    ));
}

#[test]
fn every_revision_records_its_author() {
    let f = Fixture::new();
    let person = applied(
        create(
            &f.store,
            &Actor::Person,
            "resume",
            "role",
            json!({"employer": "Acme"}),
        )
        .unwrap(),
    );
    assert_eq!(person.created_by.as_ref().unwrap().author, Author::Person);
    let item = applied(
        create(
            &f.store,
            &agent(),
            "status-report",
            "item",
            json!({"text": "Shipped it", "status": "done", "refs": ["!1"]}),
        )
        .unwrap(),
    );
    let by = item.created_by.unwrap();
    assert_eq!(by.author, Author::Agent);
    assert_eq!(by.agent.as_deref(), Some("claude"));
    let revisions = f.store.revisions("record", &item.id).unwrap();
    assert_eq!(revisions.len(), 1);
    assert_eq!(revisions[0].author, Author::Agent);
}

#[test]
fn agents_cannot_review_approve_delete_or_change_person_only_fields() {
    let f = Fixture::new();
    let item = applied(
        create(
            &f.store,
            &agent(),
            "status-report",
            "item",
            json!({"text": "A", "status": "done", "refs": ["!1"]}),
        )
        .unwrap(),
    );
    assert!(matches!(
        f.store.set_reviewed(&agent(), &item.id, item.version, true),
        Err(StoreError::Refused(_))
    ));
    assert!(matches!(
        f.store.delete_record(&agent(), &item.id, item.version),
        Err(StoreError::Refused(_))
    ));

    let doc = applied(
        f.store
            .create_document(
                &agent(),
                CreateDocument {
                    type_name: "status-report".into(),
                    title: "October".into(),
                    fields: obj(json!({"period": "2026-10"})),
                    note: String::new(),
                },
            )
            .unwrap(),
    );
    assert!(matches!(
        f.store
            .approve_document(&agent(), &doc.id, doc.version, &hash(&f.store, &doc.id)),
        Err(StoreError::Refused(_))
    ));
    let summary = UpdateDocument {
        version: doc.version,
        title: None,
        fields: obj(json!({"summary": "Mine"})),
        note: String::new(),
    };
    assert!(matches!(
        f.store.update_document(&agent(), &doc.id, summary),
        Err(StoreError::Refused(_))
    ));
    assert!(matches!(
        f.store.approvals(Some("pending")).unwrap().len(),
        0
    ));
}

#[test]
fn a_new_entry_may_propose_person_only_fields_on_a_card() {
    let f = Fixture::new();
    // A person-only value on create, even in an agent-drafted type, is a card.
    let with_summary = CreateDocument {
        type_name: "status-report".into(),
        title: "Nov".into(),
        fields: obj(json!({"period": "2026-11", "summary": "From the old report"})),
        note: "moved in from the previous report".into(),
    };
    let id = card(f.store.create_document(&agent(), with_summary).unwrap());
    let accepted = accept(&f.store, &id, None).unwrap();
    let doc_id = accepted.result.unwrap()["document_id"]
        .as_str()
        .unwrap()
        .to_string();
    let doc = f.store.document(&doc_id).unwrap();
    assert_eq!(doc.fields["summary"], "From the old report");
    let revisions = f.store.revisions("document", &doc_id).unwrap();
    assert_eq!(revisions[0].author, Author::AgentAccepted);

    // Once it exists, the agent can neither change nor suggest the field.
    let change = UpdateDocument {
        version: doc.version,
        title: None,
        fields: obj(json!({"summary": "Better"})),
        note: String::new(),
    };
    assert!(matches!(
        f.store.update_document(&agent(), &doc_id, change),
        Err(StoreError::Refused(_))
    ));

    // A human-drafted type still refuses agent first drafts outright.
    assert!(matches!(
        create(
            &f.store,
            &agent(),
            "resume",
            "role",
            json!({"employer": "Acme"})
        ),
        Err(StoreError::Refused(_))
    ));
}

#[test]
fn human_types_refuse_agent_first_drafts_and_take_suggestions() {
    let f = Fixture::new();
    assert!(matches!(
        create(
            &f.store,
            &agent(),
            "resume",
            "bullet",
            json!({"text": "Wrote it all"})
        ),
        Err(StoreError::Refused(_))
    ));
    let role = applied(
        create(
            &f.store,
            &Actor::Person,
            "resume",
            "role",
            json!({"employer": "Acme"}),
        )
        .unwrap(),
    );
    let bullet = applied(
        create(
            &f.store,
            &Actor::Person,
            "resume",
            "bullet",
            json!({"text": "Led the migraton", "role": role.id}),
        )
        .unwrap(),
    );

    let suggestion = UpdateRecord {
        version: bullet.version,
        fields: obj(json!({"text": "Led the migration"})),
        note: "typo".into(),
    };
    let id = card(
        f.store
            .update_record(&agent(), &bullet.id, suggestion)
            .unwrap(),
    );
    // Asking twice doesn't open a second card.
    let again = UpdateRecord {
        version: bullet.version,
        fields: obj(json!({"text": "Led the migration"})),
        note: "typo".into(),
    };
    assert_eq!(
        card(f.store.update_record(&agent(), &bullet.id, again).unwrap()),
        id
    );
    assert_eq!(
        f.store.record(&bullet.id).unwrap().fields["text"],
        "Led the migraton"
    );

    // Agents can't decide their own cards.
    assert!(matches!(
        f.store.decide(
            &agent(),
            &id,
            Decide {
                decision: Decision::Accept,
                reason: None,
                payload: None
            }
        ),
        Err(StoreError::Refused(_))
    ));
    let decided = accept(&f.store, &id, None).unwrap();
    assert_eq!(decided.state, "accepted");
    let after = f.store.record(&bullet.id).unwrap();
    assert_eq!(after.fields["text"], "Led the migration");
    let by = after.updated_by.unwrap();
    assert_eq!(by.author, Author::AgentAccepted);
    let revision = &f.store.revisions("record", &bullet.id).unwrap()[0];
    assert_eq!(revision.approval_id.as_deref(), Some(id.as_str()));
    assert!(!revision.edited);
    // The creator is still the person.
    assert_eq!(after.created_by.unwrap().author, Author::Person);
}

#[test]
fn agents_propose_facts_citing_a_source_and_the_person_accepts_once() {
    let f = Fixture::new();
    let degrees = |f: &Fixture| f.store.records(Some("resume"), Some("degree")).unwrap();
    // No source, no proposal.
    assert!(matches!(
        create(
            &f.store,
            &agent(),
            "resume",
            "degree",
            json!({"field": "Information Technology"})
        ),
        Err(StoreError::Refused(_))
    ));
    let id = card(
        create(
            &f.store,
            &agent(),
            "resume",
            "degree",
            json!({"field": "Entrepreneurship", "source": "NAU diploma, 2018"}),
        )
        .unwrap(),
    );
    assert!(degrees(&f).is_empty());

    // The person can correct the card but not strip its citation.
    assert!(matches!(
        accept(
            &f.store,
            &id,
            Some(json!({"kind": "degree", "fields": {"field": "Entrepreneurship", "source": " "}}))
        ),
        Err(StoreError::Refused(_))
    ));
    assert!(degrees(&f).is_empty());
    let decided = accept(&f.store, &id, None).unwrap();
    assert_eq!(decided.state, "accepted");
    let degree = f
        .store
        .record(decided.result.unwrap()["record_id"].as_str().unwrap())
        .unwrap();
    assert_eq!(degree.fields["field"], "Entrepreneurship");
    assert_eq!(degree.created_by.unwrap().author, Author::AgentAccepted);

    // Accepted once; after that agents can't change it, or its source.
    for fields in [
        json!({"field": "Information Technology"}),
        json!({"source": "a different source"}),
    ] {
        assert!(matches!(
            f.store.update_record(
                &agent(),
                &degree.id,
                UpdateRecord {
                    version: degree.version,
                    fields: obj(fields),
                    note: String::new(),
                },
            ),
            Err(StoreError::Refused(_))
        ));
    }
}

#[test]
fn the_person_can_edit_a_card_but_not_widen_it() {
    let f = Fixture::new();
    let role = applied(
        create(
            &f.store,
            &Actor::Person,
            "resume",
            "role",
            json!({"employer": "Acme"}),
        )
        .unwrap(),
    );
    let bullet = applied(
        create(
            &f.store,
            &Actor::Person,
            "resume",
            "bullet",
            json!({"text": "Did a thing", "role": role.id}),
        )
        .unwrap(),
    );
    let id = card(
        f.store
            .update_record(
                &agent(),
                &bullet.id,
                UpdateRecord {
                    version: bullet.version,
                    fields: obj(json!({"text": "Did a big thing"})),
                    note: String::new(),
                },
            )
            .unwrap(),
    );
    let wider = json!({"fields": {"text": "x", "tags": ["y"]}});
    assert!(matches!(
        accept(&f.store, &id, Some(wider)),
        Err(StoreError::Invalid(_))
    ));
    let decided = accept(
        &f.store,
        &id,
        Some(json!({"fields": {"text": "Did a useful thing"}})),
    )
    .unwrap();
    assert!(decided.edited);
    assert_eq!(
        f.store.record(&bullet.id).unwrap().fields["text"],
        "Did a useful thing"
    );
    assert!(f.store.revisions("record", &bullet.id).unwrap()[0].edited);
}

#[test]
fn reviewed_content_and_stale_cards() {
    let f = Fixture::new();
    let item = applied(
        create(
            &f.store,
            &agent(),
            "status-report",
            "item",
            json!({"text": "A", "status": "done", "refs": ["!1"]}),
        )
        .unwrap(),
    );
    // Unreviewed agent-type records take direct agent edits.
    let item = applied(
        f.store
            .update_record(
                &agent(),
                &item.id,
                UpdateRecord {
                    version: item.version,
                    fields: obj(json!({"text": "B"})),
                    note: String::new(),
                },
            )
            .unwrap(),
    );
    let item = f
        .store
        .set_reviewed(&Actor::Person, &item.id, item.version, true)
        .unwrap();
    assert!(item.reviewed);
    // Reviewed ones need a card.
    let id = card(
        f.store
            .update_record(
                &agent(),
                &item.id,
                UpdateRecord {
                    version: item.version,
                    fields: obj(json!({"text": "C"})),
                    note: String::new(),
                },
            )
            .unwrap(),
    );
    // The person edits an untouched field: the card stays fresh.
    let item = applied(
        f.store
            .update_record(
                &Actor::Person,
                &item.id,
                UpdateRecord {
                    version: item.version,
                    fields: obj(json!({"project": "P"})),
                    note: String::new(),
                },
            )
            .unwrap(),
    );
    assert!(!item.reviewed, "any content change clears reviewed");
    assert!(!f.store.approval(&id).unwrap().stale);
    // Then the field the card touches: now it's stale and can't be accepted.
    applied(
        f.store
            .update_record(
                &Actor::Person,
                &item.id,
                UpdateRecord {
                    version: item.version,
                    fields: obj(json!({"text": "D"})),
                    note: String::new(),
                },
            )
            .unwrap(),
    );
    assert!(f.store.approval(&id).unwrap().stale);
    assert!(matches!(
        accept(&f.store, &id, None),
        Err(StoreError::Stale)
    ));
    let rejected = f
        .store
        .decide(
            &Actor::Person,
            &id,
            Decide {
                decision: Decision::RequestChanges,
                reason: Some("rebase on D".into()),
                payload: None,
            },
        )
        .unwrap();
    assert_eq!(rejected.state, "changes_requested");
    assert_eq!(rejected.reason.as_deref(), Some("rebase on D"));
    assert!(matches!(
        accept(&f.store, &id, None),
        Err(StoreError::Conflict)
    ));
}

#[test]
fn optimistic_versions_reject_lost_updates() {
    let f = Fixture::new();
    let role = applied(
        create(
            &f.store,
            &Actor::Person,
            "resume",
            "role",
            json!({"employer": "Acme"}),
        )
        .unwrap(),
    );
    let update = |version| UpdateRecord {
        version,
        fields: obj(json!({"employer": "Beta"})),
        note: String::new(),
    };
    applied(
        f.store
            .update_record(&Actor::Person, &role.id, update(role.version))
            .unwrap(),
    );
    assert!(matches!(
        f.store
            .update_record(&Actor::Person, &role.id, update(role.version)),
        Err(StoreError::Conflict)
    ));
}

#[test]
fn approval_follows_content_and_lints_gate_it() {
    let f = Fixture::new();
    let a = applied(
        create(
            &f.store,
            &agent(),
            "status-report",
            "item",
            json!({"text": "Shipped", "status": "done", "refs": ["!1"]}),
        )
        .unwrap(),
    );
    let b = applied(
        create(
            &f.store,
            &agent(),
            "status-report",
            "item",
            json!({"text": "Planned", "status": "next", "refs": ["nope"]}),
        )
        .unwrap(),
    );
    let doc = applied(
        f.store
            .create_document(
                &agent(),
                CreateDocument {
                    type_name: "status-report".into(),
                    title: "October".into(),
                    fields: obj(json!({"period": "2026-10"})),
                    note: String::new(),
                },
            )
            .unwrap(),
    );
    // Wrong section for the item's status.
    let bad = SelectSection {
        version: doc.version,
        record_ids: vec![b.id.clone()],
        note: String::new(),
    };
    assert!(matches!(
        f.store.select(&agent(), &doc.id, "done", bad),
        Err(StoreError::Invalid(_))
    ));
    let doc = applied(
        f.store
            .select(
                &agent(),
                &doc.id,
                "done",
                SelectSection {
                    version: doc.version,
                    record_ids: vec![a.id.clone()],
                    note: String::new(),
                },
            )
            .unwrap(),
    );
    let doc = applied(
        f.store
            .select(
                &agent(),
                &doc.id,
                "next",
                SelectSection {
                    version: doc.version,
                    record_ids: vec![b.id.clone()],
                    note: String::new(),
                },
            )
            .unwrap(),
    );

    let findings = lint::lint(&f.store.resolve(&doc.id).unwrap());
    let messages: Vec<&str> = findings.iter().map(|x| x.message.as_str()).collect();
    assert_eq!(lint::errors(&findings), 2, "{messages:?}");
    assert!(messages.iter().any(|m| m.contains("cites a commit")));
    assert!(messages.iter().any(|m| m.contains("summary")));

    let doc = applied(
        f.store
            .update_document(
                &Actor::Person,
                &doc.id,
                UpdateDocument {
                    version: doc.version,
                    title: None,
                    fields: obj(json!({"summary": "A good month."})),
                    note: String::new(),
                },
            )
            .unwrap(),
    );
    let b = applied(
        f.store
            .update_record(
                &agent(),
                &b.id,
                UpdateRecord {
                    version: b.version,
                    fields: obj(json!({"refs": ["APP-9"]})),
                    note: String::new(),
                },
            )
            .unwrap(),
    );
    let findings = lint::lint(&f.store.resolve(&doc.id).unwrap());
    assert_eq!(lint::errors(&findings), 0, "{findings:?}");

    assert!(matches!(
        f.store
            .approve_document(&Actor::Person, &doc.id, doc.version, "not what was shown"),
        Err(StoreError::Conflict)
    ));
    let doc = f
        .store
        .approve_document(
            &Actor::Person,
            &doc.id,
            doc.version,
            &hash(&f.store, &doc.id),
        )
        .unwrap();
    assert!(doc.approved);

    // After approval, the agent's selection changes become cards...
    let id = card(
        f.store
            .select(
                &agent(),
                &doc.id,
                "next",
                SelectSection {
                    version: doc.version,
                    record_ids: vec![],
                    note: String::new(),
                },
            )
            .unwrap(),
    );
    assert!(f.store.document(&doc.id).unwrap().approved);
    // ...and an agent edit to a selected (unreviewed) record drops the approval.
    applied(
        f.store
            .update_record(
                &agent(),
                &b.id,
                UpdateRecord {
                    version: b.version,
                    fields: obj(json!({"text": "Planned more"})),
                    note: String::new(),
                },
            )
            .unwrap(),
    );
    let doc = f.store.document(&doc.id).unwrap();
    assert!(!doc.approved);
    assert!(doc.approved_at.is_some());
    accept(&f.store, &id, None).unwrap();
    let doc = f.store.document(&doc.id).unwrap();
    assert!(
        doc.sections
            .iter()
            .all(|s| s.name != "next" || s.record_ids.is_empty())
    );
    assert_eq!(doc.updated_by.unwrap().author, Author::AgentAccepted);
}

#[test]
fn agent_direct_false_routes_creates_through_cards() {
    let f = Fixture::new();
    let strict = REPORT.replace(
        "first_draft = \"agent\"",
        "first_draft = \"agent\"\nagent_direct = false",
    );
    std::fs::write(f.root.join("types/status-report.toml"), strict).unwrap();
    let files = f.files();
    let hash = files
        .iter()
        .find(|t| t.name == "status-report")
        .unwrap()
        .hash
        .clone();
    f.store
        .accept_type(&Actor::Person, "status-report", &hash, &files)
        .unwrap();
    let id = card(
        create(
            &f.store,
            &agent(),
            "status-report",
            "item",
            json!({"text": "A", "status": "done", "refs": ["!1"]}),
        )
        .unwrap(),
    );
    assert!(
        f.store
            .records(Some("status-report"), None)
            .unwrap()
            .is_empty()
    );
    let decided = accept(&f.store, &id, None).unwrap();
    let record_id = decided.result.unwrap()["record_id"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(
        f.store
            .record(&record_id)
            .unwrap()
            .created_by
            .unwrap()
            .author,
        Author::AgentAccepted
    );
}

#[test]
fn refs_must_name_live_records_of_the_right_kind() {
    let f = Fixture::new();
    let role = applied(
        create(
            &f.store,
            &Actor::Person,
            "resume",
            "role",
            json!({"employer": "Acme"}),
        )
        .unwrap(),
    );
    let bullet = applied(
        create(
            &f.store,
            &Actor::Person,
            "resume",
            "bullet",
            json!({"text": "x"}),
        )
        .unwrap(),
    );
    assert!(matches!(
        create(
            &f.store,
            &Actor::Person,
            "resume",
            "bullet",
            json!({"text": "y", "role": bullet.id})
        ),
        Err(StoreError::Invalid(_))
    ));
    f.store
        .delete_record(&Actor::Person, &role.id, role.version)
        .unwrap();
    assert!(matches!(
        create(
            &f.store,
            &Actor::Person,
            "resume",
            "bullet",
            json!({"text": "y", "role": role.id})
        ),
        Err(StoreError::Invalid(_))
    ));
}

#[test]
fn newer_schemas_are_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("hoja.sqlite3");
    drop(Store::init(&path).unwrap());
    let connection = rusqlite::Connection::open(&path).unwrap();
    connection.pragma_update(None, "user_version", 99).unwrap();
    drop(connection);
    assert!(Store::init(&path).is_err());
}

#[test]
fn reviewed_and_unique_lints() {
    let f = Fixture::new();
    let body = format!(
        "{RESUME}\n[kinds.bullet.fields.claim]\ntype = \"string\"\n\n[[lints]]\nrule = \"reviewed\"\nkind = \"bullet\"\n\n[[lints]]\nrule = \"unique\"\nkind = \"bullet\"\nfield = \"claim\"\n"
    );
    std::fs::write(f.root.join("types/resume.toml"), body).unwrap();
    let files = f.files();
    let hash = files
        .iter()
        .find(|t| t.name == "resume")
        .unwrap()
        .hash
        .clone();
    f.store
        .accept_type(&Actor::Person, "resume", &hash, &files)
        .unwrap();

    let a = applied(
        create(
            &f.store,
            &Actor::Person,
            "resume",
            "bullet",
            json!({"text": "Led it", "claim": "migration"}),
        )
        .unwrap(),
    );
    let b = applied(
        create(
            &f.store,
            &Actor::Person,
            "resume",
            "bullet",
            json!({"text": "Ran it", "claim": "migration"}),
        )
        .unwrap(),
    );
    let a = f
        .store
        .set_reviewed(&Actor::Person, &a.id, a.version, true)
        .unwrap();
    let doc = applied(
        f.store
            .create_document(
                &Actor::Person,
                CreateDocument {
                    type_name: "resume".into(),
                    title: "Acme".into(),
                    fields: Map::new(),
                    note: String::new(),
                },
            )
            .unwrap(),
    );
    let ids = vec![a.id.clone(), b.id.clone()];
    applied(
        f.store
            .select(
                &Actor::Person,
                &doc.id,
                "experience",
                SelectSection {
                    version: doc.version,
                    record_ids: ids,
                    note: String::new(),
                },
            )
            .unwrap(),
    );
    let findings = lint::lint(&f.store.resolve(&doc.id).unwrap());
    let messages: Vec<&str> = findings.iter().map(|x| x.message.as_str()).collect();
    assert_eq!(findings.len(), 2, "{messages:?}");
    assert!(
        messages
            .iter()
            .any(|m| m.contains("\"Ran it\": not reviewed"))
    );
    assert!(
        messages
            .iter()
            .any(|m| m.contains("shares its claim with bullet \"Led it\""))
    );
}

fn edit(store: &Store, actor: &Actor, id: &str, fields: Value) -> Outcome<hoja::model::Record> {
    let version = store.record(id).unwrap().version;
    store
        .update_record(
            actor,
            id,
            UpdateRecord {
                version,
                fields: obj(fields),
                note: String::new(),
            },
        )
        .unwrap()
}

#[test]
fn approval_refuses_content_the_person_did_not_see() {
    let f = Fixture::new();
    let (item, doc) = f.report();
    let shown = hash(&f.store, &doc.id);

    // An agent edits the selected record after the page loaded. Record
    // edits don't move the document's version, so only the hash catches it.
    applied(edit(
        &f.store,
        &agent(),
        &item.id,
        json!({"text": "Shipped more"}),
    ));
    assert_eq!(f.store.document(&doc.id).unwrap().version, doc.version);
    assert!(matches!(
        f.store
            .approve_document(&Actor::Person, &doc.id, doc.version, &shown),
        Err(StoreError::Conflict)
    ));

    // Lints are checked against the content being approved, in the same transaction.
    applied(edit(
        &f.store,
        &agent(),
        &item.id,
        json!({"refs": ["nope"]}),
    ));
    assert!(matches!(
        f.store.approve_document(
            &Actor::Person,
            &doc.id,
            doc.version,
            &hash(&f.store, &doc.id)
        ),
        Err(StoreError::Invalid(_))
    ));
    applied(edit(&f.store, &agent(), &item.id, json!({"refs": ["!2"]})));
    let approved = f
        .store
        .approve_document(
            &Actor::Person,
            &doc.id,
            doc.version,
            &hash(&f.store, &doc.id),
        )
        .unwrap();
    assert!(approved.approved);
}

#[test]
fn content_hash_ignores_stored_key_order() {
    let f = Fixture::new();
    let (item, doc) = f.report();
    let before = hash(&f.store, &doc.id);
    f.store
        .approve_document(&Actor::Person, &doc.id, doc.version, &before)
        .unwrap();

    // Store the same fields in reverse order, as a type file that reorders
    // its fields would leave them after the next write.
    let db = rusqlite::Connection::open(f.root.join("hoja.sqlite3")).unwrap();
    let raw: String = db
        .query_row(
            "SELECT fields_json FROM records WHERE id=?1",
            [&item.id],
            |r| r.get(0),
        )
        .unwrap();
    let fields: Map<String, Value> = serde_json::from_str(&raw).unwrap();
    let reversed: Map<String, Value> = fields.into_iter().rev().collect();
    let reordered = Value::Object(reversed).to_string();
    assert_ne!(raw, reordered);
    db.execute(
        "UPDATE records SET fields_json=?2 WHERE id=?1",
        rusqlite::params![item.id, reordered],
    )
    .unwrap();

    assert_eq!(hash(&f.store, &doc.id), before);
    assert!(f.store.document(&doc.id).unwrap().approved);
}

#[test]
fn templates_take_effect_only_once_accepted_and_gate_approval() {
    let f = Fixture::new();
    f.write_template(
        "status-report.typ",
        "#import \"parts/style.typ\": *\nreport",
    );
    f.write_template("parts/style.typ", "#let accent = red");
    f.write_template("resume.typ", "resume");
    let states: Vec<(String, String)> = f
        .store
        .template_statuses(&f.templates())
        .unwrap()
        .into_iter()
        .map(|t| (t.path, t.state))
        .collect();
    assert!(states.iter().all(|(_, s)| s == "new"), "{states:?}");

    let config = f.store.config("status-report").unwrap();
    assert!(
        f.store.template_closure(&config).is_err(),
        "nothing accepted yet"
    );
    for path in ["status-report.typ", "parts/style.typ", "resume.typ"] {
        f.accept_template(path).unwrap();
    }
    let (_, files) = f.store.template_closure(&config).unwrap();
    assert_eq!(
        files.keys().map(String::as_str).collect::<Vec<_>>(),
        vec!["parts/style.typ", "status-report.typ"]
    );
    let statuses = f.store.template_statuses(&f.templates()).unwrap();
    let style = statuses
        .iter()
        .find(|t| t.path == "parts/style.typ")
        .unwrap();
    assert_eq!(style.used_by, vec!["status-report".to_string()]);

    let (_, doc) = f.report();
    f.store
        .approve_document(
            &Actor::Person,
            &doc.id,
            doc.version,
            &hash(&f.store, &doc.id),
        )
        .unwrap();

    // Editing a file on disk changes nothing until the person accepts it.
    f.write_template("parts/style.typ", "#let accent = blue");
    let statuses = f.store.template_statuses(&f.templates()).unwrap();
    assert_eq!(
        statuses
            .iter()
            .find(|t| t.path == "parts/style.typ")
            .unwrap()
            .state,
        "changed"
    );
    assert!(f.store.document(&doc.id).unwrap().approved);
    let (_, files) = f.store.template_closure(&config).unwrap();
    assert_eq!(
        files["parts/style.typ"].body.as_slice(),
        b"#let accent = red"
    );

    // Another type's template doesn't touch this document's approval...
    f.write_template("resume.typ", "resume v2");
    f.accept_template("resume.typ").unwrap();
    assert!(f.store.document(&doc.id).unwrap().approved);
    // ...but accepting a change to a file its template reaches returns it to draft.
    f.accept_template("parts/style.typ").unwrap();
    let doc = f.store.document(&doc.id).unwrap();
    assert!(!doc.approved);
    assert!(doc.approved_at.is_some());

    // Only the person accepts, only the exact contents shown, and never a reserved name.
    let files = f.templates();
    let resume = files.iter().find(|t| t.path == "resume.typ").unwrap();
    assert!(matches!(
        f.store
            .accept_template(&agent(), "resume.typ", &resume.file.hash, &files),
        Err(StoreError::Refused(_))
    ));
    assert!(matches!(
        f.store
            .accept_template(&Actor::Person, "resume.typ", "stale", &files),
        Err(StoreError::Conflict)
    ));
    f.write_template("hoja.typ", "#let md(..args) = []");
    let files = f.templates();
    let shadow = files.iter().find(|t| t.path == "hoja.typ").unwrap();
    assert!(shadow.error.is_some());
    assert!(matches!(
        f.store
            .accept_template(&Actor::Person, "hoja.typ", &shadow.file.hash, &files),
        Err(StoreError::Invalid(_))
    ));
}

#[test]
fn accepted_templates_survive_a_restart() {
    let f = Fixture::new();
    f.write_template("status-report.typ", "report");
    f.accept_template("status-report.typ").unwrap();
    let reopened = Store::init(&f.root.join("hoja.sqlite3")).unwrap();
    let config = reopened.config("status-report").unwrap();
    let (entry, files) = reopened.template_closure(&config).unwrap();
    assert_eq!(entry, "status-report.typ");
    assert_eq!(files[&entry].body.as_slice(), b"report");
}

#[test]
fn provenance_follows_revisions_cards_and_approval() {
    use hoja::provenance::Origin;
    let f = Fixture::new();
    let role = applied(
        create(
            &f.store,
            &Actor::Person,
            "resume",
            "role",
            json!({"employer": "Acme"}),
        )
        .unwrap(),
    );
    let bullet = applied(
        create(
            &f.store,
            &Actor::Person,
            "resume",
            "bullet",
            json!({"text": "Led the migration to Postgres", "role": role.id}),
        )
        .unwrap(),
    );
    let doc = applied(
        f.store
            .create_document(
                &Actor::Person,
                CreateDocument {
                    type_name: "resume".into(),
                    title: "Platform roles".into(),
                    fields: Map::new(),
                    note: String::new(),
                },
            )
            .unwrap(),
    );
    let doc = applied(
        f.store
            .select(
                &Actor::Person,
                &doc.id,
                "experience",
                SelectSection {
                    version: doc.version,
                    record_ids: vec![bullet.id.clone()],
                    note: String::new(),
                },
            )
            .unwrap(),
    );
    // The agent rewords the person's bullet; the person accepts the card.
    let id = card(edit(
        &f.store,
        &agent(),
        &bullet.id,
        json!({"text": "Led the zero-downtime migration to Postgres"}),
    ));
    accept(&f.store, &id, None).unwrap();

    let (_, p) = f.store.inspect(&doc.id).unwrap();
    assert!(!p.baseline);
    let group = &p.sections[0].groups[0];
    let heading: String = group
        .heading
        .as_ref()
        .unwrap()
        .iter()
        .map(|s| s.text.as_str())
        .collect();
    assert_eq!(heading, "Acme");
    let label = &group.items[0].label;
    let accepted: Vec<&str> = label
        .iter()
        .filter(|s| s.origin == Origin::Accepted)
        .map(|s| s.text.as_str())
        .collect();
    assert_eq!(accepted, vec!["zero-downtime"]);
    assert!(label.iter().all(|s| s.origin != Origin::Agent));
    assert_eq!(p.summary.accepted_words, 1);
    // The ref field shows the employer, not an id.
    let role_field = group.items[0]
        .fields
        .iter()
        .find(|f| f.name == "role")
        .unwrap();
    assert_eq!(role_field.spans[0].text, "Acme");

    // After approval, a later edit is marked against what was approved.
    f.store
        .approve_document(
            &Actor::Person,
            &doc.id,
            doc.version,
            &hash(&f.store, &doc.id),
        )
        .unwrap();
    applied(edit(
        &f.store,
        &Actor::Person,
        &bullet.id,
        json!({"text": "Led the migration to Postgres 16"}),
    ));
    let (_, p) = f.store.inspect(&doc.id).unwrap();
    assert!(p.baseline);
    let label = &p.sections[0].groups[0].items[0].label;
    let removed: Vec<&str> = label
        .iter()
        .filter(|s| s.removed)
        .map(|s| s.text.trim())
        .collect();
    let changed: Vec<&str> = label
        .iter()
        .filter(|s| s.changed)
        .map(|s| s.text.as_str())
        .collect();
    assert_eq!(removed, vec!["zero-downtime"]);
    assert_eq!(changed, vec!["16"]);
    assert_eq!((p.summary.changed_words, p.summary.removed_words), (1, 1));
}

/// Every file under `dir`, with its length, modification time and contents,
/// to show nothing in it changed or appeared.
fn tree(dir: &std::path::Path) -> Vec<(String, u64, std::time::SystemTime, Vec<u8>)> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(path) = stack.pop() {
        for entry in std::fs::read_dir(&path).unwrap() {
            let entry = entry.unwrap();
            let meta = entry.metadata().unwrap();
            if meta.is_dir() {
                stack.push(entry.path());
            } else {
                out.push((
                    entry.path().display().to_string(),
                    meta.len(),
                    meta.modified().unwrap(),
                    std::fs::read(entry.path()).unwrap(),
                ));
            }
        }
    }
    out.sort();
    out
}

#[test]
fn an_export_is_one_consistent_file_a_read_copy_opens_as_it_was() {
    let f = Fixture::new();
    let (item, doc) = f.report();
    let out = tempfile::tempdir().unwrap();
    let copy = out.path().join("hoja.sqlite3");
    // Taken while the store is open, as `serve` holds it.
    let schema = Store::export(&f.root.join("hoja.sqlite3"), &copy).unwrap();
    assert_eq!(schema, hoja::store::SCHEMA);
    let names: Vec<String> = std::fs::read_dir(out.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
        .collect();
    assert_eq!(names, ["hoja.sqlite3"], "no sidecars");

    let before = tree(out.path());
    let read = Store::open_read_only(&copy).unwrap();
    assert!(read.read_only());
    assert!(!f.store.read_only());
    assert_eq!(read.record(&item.id).unwrap().fields, item.fields);
    assert_eq!(
        read.resolve(&doc.id).unwrap().content_hash(),
        f.store.resolve(&doc.id).unwrap().content_hash()
    );
    assert_eq!(
        read.revisions("document", &doc.id).unwrap().len(),
        f.store.revisions("document", &doc.id).unwrap().len()
    );
    assert_eq!(
        read.accepted_types().unwrap().len(),
        f.store.accepted_types().unwrap().len()
    );
    // A write that got past every check above the store still fails here.
    assert!(matches!(
        create(
            &read,
            &Actor::Person,
            "status-report",
            "item",
            json!({"text": "No", "status": "done", "refs": ["!2"]})
        ),
        Err(StoreError::Internal(_))
    ));
    drop(read);
    assert_eq!(tree(out.path()), before, "the read copy was not touched");
}

#[test]
fn a_database_never_served_exports_empty() {
    let dir = tempfile::tempdir().unwrap();
    let copy = dir.path().join("out.sqlite3");
    let schema = Store::export(&dir.path().join("hoja.sqlite3"), &copy).unwrap();
    assert_eq!(schema, hoja::store::SCHEMA);
    assert!(!dir.path().join("hoja.sqlite3").exists());
    let read = Store::open_read_only(&copy).unwrap();
    assert!(read.records(None, None).unwrap().is_empty());
}

#[test]
fn an_older_read_copy_reads_and_a_newer_one_is_refused() {
    let f = Fixture::new();
    let (item, _) = f.report();
    let out = tempfile::tempdir().unwrap();
    let copy = out.path().join("hoja.sqlite3");
    Store::export(&f.root.join("hoja.sqlite3"), &copy).unwrap();

    // As the release before the provenance columns exported it.
    let old = rusqlite::Connection::open(&copy).unwrap();
    old.execute_batch(
        "ALTER TABLE revisions DROP COLUMN via_node; ALTER TABLE revisions DROP COLUMN called_at;
         ALTER TABLE approvals DROP COLUMN via_node; ALTER TABLE approvals DROP COLUMN called_at;
         PRAGMA user_version=4;",
    )
    .unwrap();
    drop(old);
    let before = tree(out.path());
    let read = Store::open_read_only(&copy).unwrap();
    let revisions = read.revisions("record", &item.id).unwrap();
    assert_eq!(revisions.len(), 1);
    assert!(revisions[0].via.is_none());
    drop(read);
    assert_eq!(tree(out.path()), before, "migrated in memory only");

    let newer = rusqlite::Connection::open(&copy).unwrap();
    newer.pragma_update(None, "user_version", 99).unwrap();
    drop(newer);
    let error = Store::open_read_only(&copy).err().unwrap().to_string();
    assert!(error.contains("newer"), "{error}");
}

/// A WAL database without its `-shm` would make SQLite create one even for
/// a read-only connection; a read copy is opened so that it does not.
#[test]
fn a_wal_database_opens_read_only_without_sidecars() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("hoja.sqlite3");
    drop(Store::init(&path).unwrap());
    let header = std::fs::read(&path).unwrap();
    assert_eq!(header[18], 2, "the database is in WAL mode");
    let before = tree(dir.path());
    assert_eq!(before.len(), 1);
    let read = Store::open_read_only(&path).unwrap();
    assert!(read.records(None, None).unwrap().is_empty());
    drop(read);
    assert_eq!(tree(dir.path()), before);
}

/// A write another node sent the owner records where it was called and
/// when, beside the revision or card it makes, and a card accepted later
/// passes that on to the revision it lands as.
#[test]
fn a_write_sent_from_another_node_records_the_node_and_the_call_time() {
    let f = Fixture::new();
    let via = hoja::gates::Via {
        node: "ab".repeat(32),
        called_at: "2026-11-17T07:20:00.123Z".into(),
    };
    let forwarded = Actor::Agent("claude".into(), Some(via.clone()));
    let item = applied(
        create(
            &f.store,
            &forwarded,
            "status-report",
            "item",
            json!({"text": "Queued", "status": "done", "refs": ["!3"]}),
        )
        .unwrap(),
    );
    let revisions = f.store.revisions("record", &item.id).unwrap();
    assert_eq!(revisions[0].via.as_ref(), Some(&via));
    assert_eq!(revisions[0].agent.as_deref(), Some("claude"));

    // A resume bullet is the person's to write first: the agent's create is
    // refused, but a suggestion to the person's record is a card.
    let bullet = applied(
        create(
            &f.store,
            &Actor::Person,
            "resume",
            "bullet",
            json!({"text": "Mine"}),
        )
        .unwrap(),
    );
    let card = match f
        .store
        .update_record(
            &forwarded,
            &bullet.id,
            UpdateRecord {
                version: bullet.version,
                fields: obj(json!({"text": "Better"})),
                note: String::new(),
            },
        )
        .unwrap()
    {
        Outcome::AwaitingPerson { approval_id } => approval_id,
        Outcome::Applied { .. } => panic!("expected a card"),
    };
    assert_eq!(f.store.approval(&card).unwrap().via.as_ref(), Some(&via));
    f.store
        .decide(
            &Actor::Person,
            &card,
            Decide {
                decision: Decision::Accept,
                reason: None,
                payload: None,
            },
        )
        .unwrap();
    let revisions = f.store.revisions("record", &bullet.id).unwrap();
    assert_eq!(revisions[0].author, Author::AgentAccepted);
    assert_eq!(revisions[0].via.as_ref(), Some(&via));
    assert!(revisions[1].via.is_none(), "the person's own create");
}
