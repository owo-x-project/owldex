use owldex_plugin_batch::{GUIDE, SUMMARY, WHEN, model::*};
use std::collections::BTreeSet;

fn example() -> &'static str {
    GUIDE
        .split("```yaml\n")
        .nth(1)
        .unwrap()
        .split("```")
        .next()
        .unwrap()
}

// owldex-test: plugins.batch.contract
// owldex-test: plugins.batch.guide
#[test]
fn guide_example() {
    let jobs = parse(ROOT, "docs/specs/maintenance.batch.yaml", example()).unwrap();
    assert_eq!(jobs[0].id, "expire-sessions");
    assert_eq!(jobs[0].interval(), "0 3 * * *");
    for trigger in [
        "{type: manual}",
        "{type: queue, source: q}",
        "{type: event, source: e}",
        "{type: after, source: x}",
    ] {
        let job = Job {
            node: String::new(),
            path: String::new(),
            id: "a".into(),
            data: serde_yaml_ng::from_str(&format!("trigger: {trigger}")).unwrap(),
            line: 1,
        };
        assert_eq!(job.interval(), "なし", "{trigger}");
    }
    let mut cron = jobs[0].clone();
    cron.data["trigger"]
        .as_object_mut()
        .unwrap()
        .remove("expression");
    assert_eq!(cron.interval(), "未記載");
    assert!(SUMMARY.chars().count() + WHEN.chars().count() + 80 < 300);
    for invalid in [
        example().replace("version: 1", "version: 2"),
        example().replace("0 3 * * *", "61 3 * * *"),
        example().replace("Asia/Tokyo", "Asia/Invalid"),
        example().replace("maxAttempts: 3", "maxAttempts: 0"),
        example().replace("300s", "300"),
    ] {
        assert!(parse(ROOT, "a.batch.yaml", &invalid).is_err());
    }
}

// owldex-test: plugins.batch.dependencies
#[test]
fn missing_and_cycle() {
    let one = "version: 1\njobs:\n- id: a\n  name: A\n  description: A\n  trigger: {type: manual}\n  dependsOn: [b]\n";
    let jobs = parse(ROOT, "a.batch.yaml", one).unwrap();
    assert_eq!(check_dependencies(&jobs).len(), 1);
    let two = format!(
        "{one}- id: b\n  name: B\n  description: B\n  trigger: {{type: after, source: a}}\n"
    );
    let jobs = parse(ROOT, "a.batch.yaml", &two).unwrap();
    assert_eq!(check_dependencies(&jobs).len(), 2);
    assert!(parse(ROOT, "a.batch.yaml", &two.replace("id: b", "id: a")).is_err());
}

// owldex-test: plugins.batch.scope
#[test]
fn node_boundaries_and_empty() {
    let nodes = BTreeSet::from([
        ROOT.into(),
        "docs/specs/platform".into(),
        "docs/specs/platform/a".into(),
        "docs/specs/platform-tools".into(),
    ]);
    let mut jobs = parse("docs/specs/platform/a", "a.batch.yaml", example()).unwrap();
    jobs.extend(parse("docs/specs/platform-tools", "b.batch.yaml", example()).unwrap());
    assert_eq!(
        scope(jobs.clone(), &nodes, Some("docs/specs/platform"))
            .unwrap()
            .len(),
        1
    );
    assert!(
        scope(vec![], &nodes, Some("docs/specs/platform"))
            .unwrap()
            .is_empty()
    );
    assert!(scope(jobs, &nodes, Some("docs/specs/missing")).is_err());
    assert_eq!(
        resolve("docs/specs/a/index.adoc", "../../../project/a.batch.yaml").unwrap(),
        "project/a.batch.yaml"
    );
    assert!(resolve("docs/specs/index.adoc", "../../../outside.batch.yaml").is_err());
}
