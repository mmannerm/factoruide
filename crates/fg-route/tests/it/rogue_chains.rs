//! Forever's solo rogue jobs use capital mail, then an actual quest giver.
use crate::common::{database_of, repo};
use fg_route::export::{StepKind, polestar, to_lua};
use fg_route::job::{self, Editor, Overrides, PlanRequest, RouteStep};
use fg_route::model::{GuideObjective, Names};
use fg_route::xp::Edition;
use serde_json::json;

#[test]
fn rogue_jobs_read_mail_before_pickup_and_replay_the_solo_objectives() {
    let conn = database_of("forever");
    let mut ov = Overrides::load_edition(&repo().join("overrides"), Edition::Forever).unwrap();
    ov.params.effort = 0.0;
    ov.params.candidates = 1;
    ov.params.threads = 1;
    let mut req: PlanRequest = serde_json::from_value(json!({
        "race":"orc", "class":"rogue", "from_level":50, "to_level":50, "required_class_quests":[],
        "start":{"level":50, "position":{"map":1421, "x":47.1, "y":71.1}, "completed":[6681]}
    }))
    .unwrap();
    req.objectives = vec![GuideObjective::Quest(80411)];
    let out = job::plan(&conn, &ov, &req, &|_| {}).unwrap();
    let editor = Editor::open(&conn, &ov, &req, None).unwrap();
    let saved = editor.save(&out.plan, out.notes).unwrap();
    let steps = &saved.route.steps;
    let pack = polestar::guide_lua("rogue", &saved.route);
    assert!(!pack.contains("Right-click this step once read."));
    let mut previous = 0;
    for id in [78261, 78307, 78676, 78699, 80526] {
        let mail = steps
            .iter()
            .position(|s| s.quest == Some(id) && s.kind == StepKind::Objective && s.objective.is_none())
            .unwrap();
        let pickup = steps
            .iter()
            .position(|s| s.quest == Some(id) && s.kind == StepKind::Accept)
            .unwrap();
        assert!(previous <= mail && mail < pickup, "mail out of order for {id}");
        assert!(matches!(steps[mail].zone_id, Some(1497 | 1637 | 1638)));
        let mailbox = steps[mail].target.as_ref().unwrap().id;
        let (letter, _) = steps[mail]
            .text
            .split_once(" Right-click this step once read.")
            .unwrap();
        let goal = pack.lines().find(|line| line.contains(letter)).unwrap();
        assert!(goal.contains(&format!("t = \"interact\", object = {mailbox},")) && !goal.contains("quest = "));
        assert_eq!(
            steps[pickup].target.as_ref().unwrap().id,
            if id == 80526 { 6707 } else { 410369 }
        );
        previous = steps
            .iter()
            .position(|s| s.quest == Some(id) && s.kind == StepKind::TurnIn)
            .unwrap()
            + 1;
    }
    assert!(!steps.iter().any(|s| s.kind == StepKind::Dungeon));
    for (id, zone) in [(78261, 130), (78676, 85), (80411, 440)] {
        let solo = steps
            .iter()
            .find(|s| s.quest == Some(id) && s.objective == Some(0))
            .unwrap();
        assert_eq!(solo.zone_id, Some(zone));
    }
    let lua = to_lua(std::slice::from_ref(&saved.route));
    for hint in [
        "Veenix",
        "Rethilgore",
        "Gemela",
        "Gefell",
        "Confidential Message",
        "both benches",
        "Ward of the Dead",
        "Hollow Emblem",
        "Spellbound War Chest",
    ] {
        assert!(lua.contains(hint), "missing {hint}");
    }
    let mut missing = saved.plan.clone();
    missing.retain(|s| !matches!(s, RouteStep::Mail { quest: 78676, .. }));
    assert!(editor.simulate(&missing, &Names::new("enUS")).errors > 0);

    // Legacy plans treated the Horn payment as accepted in the capital.
    let mut old = saved;
    old.plan.retain(|s| !matches!(s, RouteStep::Mail { .. }));
    let mailbox = old
        .route
        .steps
        .iter()
        .find(|s| s.quest == Some(78307) && s.kind == StepKind::Objective)
        .unwrap()
        .target
        .clone();
    old.route
        .steps
        .iter_mut()
        .find(|s| s.quest == Some(78307) && s.kind == StepKind::Accept)
        .unwrap()
        .target = mailbox;
    old.route
        .steps
        .retain(|s| s.kind != StepKind::Objective || s.objective.is_some());
    let (migrated, rebuilt) = editor.steps(&old);
    assert!(rebuilt);
    assert_eq!(editor.simulate(&migrated, &Names::new("enUS")).errors, 0);
}
