//! Broken Alliances uses three unnumbered runestones for a single summon.
use crate::common::{database_of, repo};
use fg_route::export::StepKind;
use fg_route::job::{self, Editor, Overrides, PlanRequest, RouteStep};
use fg_route::model::{GuideObjective, Names};
use fg_route::xp::Edition;
use serde_json::json;

fn active() -> (Overrides, PlanRequest) {
    let mut ov = Overrides::load_edition(&repo().join("overrides"), Edition::Forever).unwrap();
    ov.params.effort = 0.0;
    ov.params.candidates = 1;
    ov.params.threads = 1;
    ov.params.dungeons = false;
    ov.params.solo_elite_kills = 2.0;
    let req = serde_json::from_value(json!({
        "race": "orc", "class": "shaman", "from_level": 54, "to_level": 55,
        "required_class_quests": [],
        "start": {
            "name": "Tester", "race": 2, "class": "SHAMAN", "level": 54,
            "position": {"map": 1418, "x": 72.0, "y": 67.0},
            "completed": [782], "log": [{"id": 793, "objectives": [
                {"text": "0/1 Blacklash's Bindings", "need": 1},
                {"text": "0/1 Chains of Hematus", "need": 1}
            ]}]
        }
    }))
    .unwrap();
    (ov, req)
}

#[test]
fn leveling_keeps_the_summon_and_editor_requires_every_stone_before_either_dragon() {
    let conn = database_of("forever");
    let (ov, req) = active();
    let out = job::plan(&conn, &ov, &req, &|_| {}).unwrap();
    let mut editor = Editor::open(&conn, &ov, &req, None).unwrap();
    let saved = editor.save(&out.plan, out.notes).unwrap();
    let (steps, _) = editor.annotated_steps(&saved).unwrap();
    assert_eq!(editor.simulate(&steps, &Names::default()).errors, 0);
    for route in [&out.route, &saved.route] {
        let quest: Vec<_> = route.steps.iter().filter(|s| s.quest == Some(793)).collect();
        assert_eq!(quest.len(), 6);
        assert_eq!(quest[5].kind, StepKind::TurnIn);
        let mut ids: Vec<_> = quest[..5]
            .iter()
            .map(|s| (s.target.as_ref().unwrap().id, s.slot))
            .collect();
        ids[..3].sort_unstable();
        ids[3..].sort_unstable();
        assert_eq!(
            ids,
            [
                (4843, Some(0)),
                (4844, Some(0)),
                (4845, Some(0)),
                (4615, Some(1)),
                (4645, Some(2))
            ]
        );
        assert!(
            quest[3..5]
                .iter()
                .all(|s| s.elite && s.text.contains("Seal of the Earth"))
        );
    }
    let lua = job::guides_lua(&conn, &ov, Edition::Forever, vec![(saved.route, 1, 1)]).unwrap();
    assert!(lua.contains("Seal of the Earth") && lua.contains("o = 4, slot = 1") && lua.contains("o = 5, slot = 2"));

    let edits = |order: [u8; 5]| {
        let mut steps = order
            .map(|objective| RouteStep::Objective {
                quest: 793,
                objective,
                farm: false,
                spot: None,
            })
            .to_vec();
        steps.push(RouteStep::TurnIn { quest: 793 });
        steps
    };
    let bad = edits([1, 0, 3, 4, 2]);
    let report = editor.simulate(&bad, &Names::default());
    assert!(report.steps[2..4].iter().all(|s| s.status == "error"));
    assert!(editor.save(&bad, vec![]).is_err());
    for order in [[1, 0, 2, 3, 4], [2, 0, 1, 4, 3]] {
        editor.save(&edits(order), vec![]).unwrap();
    }
}

#[test]
fn native_loot_progress_skips_spent_stones_and_the_completed_dragon() {
    let conn = database_of("forever");
    let (ov, mut req) = active();
    req.objectives = vec![GuideObjective::Quest(793)];
    for done in [0, 1] {
        let log = &mut req.start.as_mut().unwrap().log[0];
        log.objectives[done].finished = true;
        log.objectives[1 - done].finished = false;
        let out = job::plan(&conn, &ov, &req, &|_| {}).unwrap();
        let steps: Vec<_> = out.route.steps.iter().filter(|s| s.quest == Some(793)).collect();
        assert_eq!(steps.len(), 2);
        assert_eq!(steps[0].slot, Some([2, 1][done]));
        assert!(steps[0].text.contains("Seal of the Earth"));
        assert_eq!(steps[1].kind, StepKind::TurnIn);
    }
}
