//! Parsing, validation and migration of untrusted preset documents.

use voxform_dsp::{
    library,
    preset::{Kind, Preset},
};

fn doc(chain: &str) -> String {
    format!(
        r#"{{"schema":1,"kind":"voice","id":"test.x","version":"1.0.0","name":"X","description":"","category":"custom","engine":1,"author":"T","license":"CC0-1.0","chain":{chain}}}"#
    )
}
fn errs(json: &str) -> String {
    Preset::parse(json).unwrap_err().iter().map(|i| i.to_string()).collect::<Vec<_>>().join("; ")
}

#[test]
fn round_trips() {
    for j in library::bundled_json() {
        let p = Preset::parse(j).unwrap();
        assert_eq!(Preset::parse(&p.to_json()).unwrap(), p);
    }
}

#[test]
fn rejects_what_it_should() {
    let cases = [
        (doc(r#"[{"stage":"exec","params":{}}]"#), "unknown stage"),
        (doc(r#"[{"stage":"eq","params":{"low_db":99}}]"#), "outside"),
        (doc(r#"[{"stage":"eq","params":{"volume":1}}]"#), "no parameter"),
        (doc(r#"[{"stage":"drive","params":{"shape":"melt"}}]"#), "must be one of"),
        (doc(r#"[{"stage":"drive","params":{"drive":"soft"}}]"#), "must be a number"),
        (doc(r#"[{"stage":"voice"},{"stage":"voice"}]"#), "only one voice stage"),
        (doc(r#"[{"stage":"eq","url":"https://example.com/x.dll"}]"#), "unknown field"),
        (doc(&format!("[{}]", vec![r#"{"stage":"eq"}"#; 13].join(","))), "at most 12"),
        (doc("[]").replace("test.x", "../../etc/passwd"), "namespace"),
        (doc("[]").replace(r#""engine":1"#, r#""engine":99"#), "engine level"),
        (doc("[]").replace(r#""schema":1"#, r#""schema":7"#), "unsupported schema"),
        (doc("[]").replace("1.0.0", "latest"), "MAJOR.MINOR.PATCH"),
        ("{".into(), "not valid JSON"),
        (format!("{}{}", doc("[]"), " ".repeat(70_000)), "larger than"),
    ];
    for (json, want) in cases {
        let got = errs(&json);
        assert!(got.contains(want), "expected \"{want}\", got \"{got}\"");
    }
    assert!(errs(&doc(r#"[{"stage":"eq","params":{"low_db":1e999}}]"#)).len() > 1);
}

#[test]
fn reports_every_problem_at_once() {
    let j = doc(r#"[{"stage":"eq","params":{"low_db":99,"nope":1}},{"stage":"zap"}]"#);
    assert_eq!(Preset::parse(&j).unwrap_err().len(), 3);
}

#[test]
fn migrates_the_pre_release_format() {
    let old = r#"{"schema":0,"id":"me.old","name":"Old","modules":[{"type":"voice","params":{"pitch":-3}}]}"#;
    let p = Preset::parse(old).unwrap();
    assert_eq!((p.schema, p.chain[0].stage.as_str(), p.kind), (1, "voice", Kind::Voice));
}

#[test]
fn timeline_passes_through_anchors_without_overshoot() {
    let t = library::bundled().into_iter().find(|p| p.kind == Kind::Timeline).unwrap();
    let pitch = |age: f32| t.at_age(age).resolve(1.0)[0].values[0];
    for a in &t.anchors {
        assert!((pitch(a.age) - a.params["voice.pitch"]).abs() < 1e-3);
    }
    let mut prev = pitch(10.0);
    for i in 100..=1000 {
        let v = pitch(i as f32 / 10.0);
        assert!((v - prev).abs() < 0.12, "jump at age {}", i as f32 / 10.0);
        prev = v;
    }
    // Between youthful and natural the pitch only ever falls.
    assert!((100..300).all(|i| pitch(i as f32 / 10.0) >= pitch(i as f32 / 10.0 + 0.1) - 1e-4));
    assert_eq!(t.at_age(-50.0), t.at_age(10.0));
    assert!(t.at_age(55.0).validate().is_empty());
}
