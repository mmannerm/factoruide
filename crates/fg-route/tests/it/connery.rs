//! A quest taken inside Alcaz that continues after leaving the dungeon.
use crate::common::{database_of, repo};
use fg_route::export::StepKind;
use fg_route::job::{self, Editor, Overrides, PlanRequest, RequiredQuest};
use fg_route::model::{GuideObjective, Names};
use fg_route::xp::Edition;
use serde_json::json;

fn held_treasure() -> (Overrides, PlanRequest) {
    let mut ov = Overrides::load_edition(&repo().join("overrides"), Edition::Forever).unwrap();
    ov.params.effort = 0.0;
    ov.params.candidates = 1;
    ov.params.threads = 1;
    ov.params.excluded_dungeons.push(16620);
    let req = serde_json::from_value(json!({
        "race": "orc", "class": "shaman", "from_level": 53, "to_level": 54,
        "required_class_quests": [],
        "start": {
            "name": "Tester", "race": 2, "class": "SHAMAN", "level": 53,
            "position": {"map": 1446, "x": 52.0, "y": 28.0},
            "completed": [96335], "log": [{"id": 96337}]
        }
    }))
    .unwrap();
    (ov, req)
}

#[test]
fn leveling_keeps_the_held_treasure_and_respects_the_chosen_recipient() {
    let conn = database_of("forever");
    let (mut ov, mut req) = held_treasure();
    ov.params.excluded_dungeons.clear();
    let out = job::plan(&conn, &ov, &req, &|_| {}).unwrap();
    assert!(
        !out.route
            .steps
            .iter()
            .any(|s| s.kind == StepKind::Dungeon && s.target.as_ref().unwrap().id == 16620)
    );
    let turned: Vec<_> = out
        .route
        .steps
        .iter()
        .filter(|s| s.kind == StepKind::TurnIn)
        .filter_map(|s| s.quest)
        .filter(|&q| matches!(q, 96337 | 96376 | 96377 | 96379))
        .collect();
    assert_eq!(turned, [96337, 96379]);

    req.required_quests.push(RequiredQuest::Id(96376));
    let prepared = job::prepare(&conn, &ov, &req, &|_| {}).unwrap();
    assert!(prepared.model.quests.iter().any(|q| q.id == 96376 && q.required));
    assert!(!prepared.model.quests.iter().any(|q| q.id == 96379));
}

#[test]
fn connerys_treasure_and_the_document_box_are_both_outdoors() {
    let conn = database_of("forever");
    let (ov, mut req) = held_treasure();
    req.objectives = vec![GuideObjective::Quest(96379)];
    let out = job::plan(&conn, &ov, &req, &|_| {}).unwrap();
    let mut editor = Editor::open(&conn, &ov, &req, None).unwrap();
    let saved = editor.save(&out.plan, out.notes).unwrap();
    let (plan, _) = editor.annotated_steps(&saved).unwrap();
    assert_eq!(editor.simulate(&plan, &Names::default()).errors, 0);

    let steps = &saved.route.steps;
    assert!(steps.iter().all(|s| s.kind != StepKind::Dungeon && !s.inside));
    let mut stops = steps.iter().filter(|s| matches!(s.quest, Some(96337 | 96379)));
    for (quest, kind, zone, target) in [
        (96337, StepKind::Objective, 40, 653847),
        (96337, StepKind::TurnIn, 40, 611086),
        (96379, StepKind::Accept, 33, 214954),
        (96379, StepKind::Objective, 33, 274041),
        (96379, StepKind::TurnIn, 33, 214954),
    ] {
        let step = stops.next().unwrap();
        assert_eq!((step.quest, step.kind, step.zone_id), (Some(quest), kind, Some(zone)));
        assert_eq!(step.target.as_ref().unwrap().id, target);
        if kind == StepKind::Objective {
            assert_eq!(step.slot, Some(1));
        }
    }
    assert!(stops.next().is_none());
    let lua = job::guides_lua(&conn, &ov, Edition::Forever, vec![(saved.route, 1, 1)]).unwrap();
    assert!(lua.contains("Loose Floorboard") && lua.contains("Keep the Document Box"));
}
