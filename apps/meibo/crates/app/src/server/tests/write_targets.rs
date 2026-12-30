use super::{Engine, OpenOptions, PORT, company, dispatch, input};
use meibo_core::{
    RemoteIdentity,
    types::{CompanyId, ContactId, ContactInput, DataOrigin, Field, Industry, Status, UserId},
};
use serde_json::{Value, json};

#[allow(dead_code)]
#[path = "../../../../db/tests/support/sqld.rs"]
mod sqld;

fn post(
    engine: &mut Engine,
    id: CompanyId,
    suffix: &str,
    body: &Value,
    status: u16,
    expected: &Value,
) {
    let target = format!("/api/companies/{}{suffix}", id.0);
    let reply = dispatch(engine, &input("POST", &target, body), PORT);
    assert_eq!(reply.status, status, "{target}");
    assert_eq!(reply.body, expected.to_string().as_bytes(), "{target}");
}

fn check_edits(engine: &mut Engine, id: CompanyId) {
    let fields = vec![Field::Name, Field::Phone, Field::Website];
    let mut expected = engine.company_detail(id, &fields).unwrap().company;
    let saved = json!({"id":id.0});
    post(
        engine,
        id,
        "",
        &json!({"name":"合成変更","prefecture":13}),
        200,
        &saved,
    );
    expected.name = Some("合成変更".into());
    assert_eq!(
        engine.company_detail(id, &fields).unwrap().company,
        expected
    );

    post(
        engine,
        id,
        "",
        &json!({"name":"合成変更","prefecture":27,"municipality":null,
        "corporate_number":null,"phone":null,"website":null}),
        200,
        &saved,
    );
    expected.prefecture = 27;
    expected.municipality = None;
    expected.corporate_number = None;
    expected.phone = None;
    expected.website = None;
    assert_eq!(
        engine.company_detail(id, &fields).unwrap().company,
        expected
    );

    let number = meibo_core::houjin::generate(2).unwrap();
    post(
        engine,
        id,
        "",
        &json!({"name":"合成変更","prefecture":27,"municipality":"27100",
        "corporate_number":number,"phone":"06-1234","website":"synthetic-updated"}),
        200,
        &saved,
    );
    expected.corporate_number = Some(number);
    expected.municipality = Some("27100".into());
    expected.phone = Some("06-1234".into());
    expected.website = Some("synthetic-updated".into());
    assert_eq!(
        engine.company_detail(id, &fields).unwrap().company,
        expected
    );
}

fn check_targets(engine: &mut Engine) {
    let mut original = company("合成営業所");
    original.corporate_number = Some(meibo_core::houjin::generate(1).unwrap());
    original.website = Some("synthetic".into());
    original.owner = Some(UserId(7));
    original.status = Status::Negotiating;
    original.industry = Some(Industry::A);
    original.source_id = Some("synthetic-source".into());
    original.source_as_of = Some("2026-01-01".into());
    let active = engine.register_company(&original).unwrap();
    check_edits(engine, active);
    let other = engine.register_company(&company("合成支店")).unwrap();
    let mut sole = company("合成個人事業");
    sole.is_sole_proprietor = true;
    let erased = engine.register_company(&sole).unwrap();
    post(
        engine,
        erased,
        "",
        &json!({"name":"合成個人事業変更","prefecture":13}),
        200,
        &json!({"id":erased.0}),
    );
    let edited = engine.company_detail(erased, &vec![Field::Name]).unwrap();
    assert_eq!(edited.company.name.as_deref(), Some("合成個人事業変更"));
    assert!(edited.company.is_sole_proprietor);
    engine.erase_company(erased).unwrap();
    let contact = |company| ContactInput {
        company,
        name: "合成担当".into(),
        phone: None,
        email: None,
    };
    let valid = engine.add_contact(&contact(active)).unwrap();
    let foreign = engine.add_contact(&contact(other)).unwrap();
    let removed = engine.add_contact(&contact(active)).unwrap();
    engine.erase_contact(removed, false).unwrap();

    let missing = json!({"error":"対象が見つかりません。"});
    let invalid = json!({"error":"この取引先の未消去の担当者を選択してください。"});
    for company in [CompanyId(999), erased] {
        for (suffix, body) in [
            ("", json!({"name":"合成","prefecture":13})),
            ("/activities", json!({"note":"合成"})),
            ("/activities", json!({"note":"合成","contact_id":foreign.0})),
            ("/contacts", json!({"name":"合成担当"})),
            ("/activities/1/cancel", json!({})),
        ] {
            post(engine, company, suffix, &body, 404, &missing);
        }
    }
    for id in [foreign, removed, ContactId(999)] {
        let suffix = format!("/contacts/{}", id.0);
        post(
            engine,
            active,
            &suffix,
            &json!({"name":"合成担当"}),
            404,
            &missing,
        );
        post(
            engine,
            active,
            &format!("{suffix}/erase"),
            &json!({"wipe_notes":false}),
            404,
            &missing,
        );
        post(
            engine,
            active,
            "/activities",
            &json!({"note":"合成","contact_id":id.0}),
            400,
            &invalid,
        );
    }
    post(
        engine,
        active,
        "/activities",
        &json!({"note":"合成","contact_id":valid.0}),
        200,
        &json!({"ok":true}),
    );
    assert_eq!(
        engine
            .company_detail(active, &vec![])
            .unwrap()
            .activities
            .len(),
        1
    );
}

#[test]
fn write_replies_match_sqlite() {
    let directory = tempfile::tempdir().unwrap();
    let options = OpenOptions::default();
    let mut local = Engine::create(
        &directory.path().join("local.db"),
        DataOrigin::Synthetic,
        &options,
    )
    .unwrap();
    check_targets(&mut local);
    let server = sqld::Sqld::start().unwrap();
    let endpoint = meibo_db::RemoteOptions::new(server.endpoint(), env!("CARGO_PKG_NAME"))
        .allow_loopback_http_for_tests();
    let mut remote = Engine::create_remote(
        endpoint,
        &RemoteIdentity::new("write-targets", "crm").unwrap(),
        DataOrigin::Synthetic,
        &options,
    )
    .unwrap();
    check_targets(&mut remote);
}
