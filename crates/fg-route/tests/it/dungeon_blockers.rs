//! Dungeon encounters and the work that must happen outside the instance.
use crate::common::{database_of, repo};
use fg_route::export::StepKind;
use fg_route::job::{self, Editor, Overrides, PlanRequest, QuestId, RouteStep, StartState};
use fg_route::model::{GuideObjective, Names};
use fg_route::xp::Edition;
use serde_json::json;

fn overrides() -> Overrides {
    let mut ov = Overrides::load_edition(&repo().join("overrides"), Edition::Forever).unwrap();
    ov.params.effort = 0.0;
    ov.params.candidates = 1;
    ov.params.threads = 1;
    ov
}

fn request(level: i64, quests: &[i64]) -> PlanRequest {
    let mut req: PlanRequest = serde_json::from_value(json!({
        "race": "orc", "class": "warrior", "from_level": level, "to_level": 60,
        "required_class_quests": []
    }))
    .unwrap();
    req.objectives = quests.iter().copied().map(GuideObjective::Quest).collect();
    req
}

#[test]
fn vorrels_ring_is_looted_in_alterac_after_the_monastery() {
    let conn = database_of("forever");
    let out = job::plan(&conn, &overrides(), &request(35, &[1051]), &|_| {}).unwrap();
    let steps = &out.route.steps;
    assert_eq!(steps.iter().filter(|s| s.kind == StepKind::Dungeon).count(), 1);
    let mut stops = steps.iter().filter(|s| s.quest == Some(1051));
    let pickup = stops.next().unwrap();
    assert!(pickup.inside && pickup.kind == StepKind::Accept);
    let ring = stops.next().unwrap();
    assert!(ring.kind == StepKind::Objective && !ring.inside);
    assert_eq!(ring.zone_id, Some(36));
    assert!(ring.mob_ids.contains(&3984));
    assert!(ring.text.contains("Nancy Vishas"));
    assert_eq!(stops.next().unwrap().kind, StepKind::TurnIn);
}

#[test]
fn dungeon_pickups_follow_their_encounter_when_the_quest_is_active() {
    let conn = database_of("forever");
    let ov = overrides();
    for (level, trigger, pickup, hint) in [
        (27, 6921, 6922, "Strange Water Globe"),
        (51, 7064, 7066, "Princess Theradras"),
    ] {
        let req = request(level, &[trigger, pickup]);
        let out = job::plan(&conn, &ov, &req, &|_| {}).unwrap();
        let steps = &out.route.steps;
        let killed = steps
            .iter()
            .position(|s| s.quest == Some(trigger) && s.kind == StepKind::Objective)
            .unwrap();
        let taken = steps
            .iter()
            .position(|s| s.quest == Some(pickup) && s.kind == StepKind::Accept)
            .unwrap();
        assert!(killed < taken && steps[taken].inside && steps[taken].text.contains(hint));
        let editor = Editor::open(&conn, &ov, &req, None).unwrap();
        let names = Names::new("enUS");
        let mut plan = out.plan;
        assert_eq!(editor.simulate(&plan, &names).errors, 0);
        let encounter = plan
            .iter()
            .position(|s| matches!(s, RouteStep::Objective { quest, .. } if *quest == trigger))
            .unwrap();
        let next = plan
            .iter()
            .position(|s| *s == RouteStep::Accept { quest: pickup })
            .unwrap();
        plan.swap(encounter, next);
        assert!(editor.simulate(&plan, &names).errors > 0);
    }
    // Another party member can use the Fathom Stone without us taking Amongst the Ruins.
    let globe = job::plan(&conn, &ov, &request(27, &[6922]), &|_| {}).unwrap();
    assert!(!globe.route.steps.iter().any(|s| s.quest == Some(6921)));
    assert!(
        globe
            .route
            .steps
            .iter()
            .any(|s| s.quest == Some(6922) && s.kind == StepKind::Accept)
    );
}

fn held(quest: i64) -> PlanRequest {
    let mut req = request(58, &[quest]);
    req.start = Some(StartState {
        name: "Tester".into(),
        level: 58,
        race: 2,
        class: "WARRIOR".into(),
        position: Some(job::MapPos {
            map: 1428,
            x: 27.54,
            y: 33.9,
        }),
        log: vec![job::LogQuest {
            id: QuestId(quest),
            ..Default::default()
        }],
        ..StartState::default()
    });
    req
}

#[test]
fn brd_entry_checks_the_partys_keys_for_a_quest_in_the_log() {
    let conn = database_of("forever");
    let ov = overrides();
    let req = held(4123);
    let out = job::plan(&conn, &ov, &req, &|_| {}).unwrap();
    let entry = out.route.steps.iter().find(|s| s.kind == StepKind::Dungeon).unwrap();
    assert!(entry.text.contains("12 Relic Coffer Keys"));
    let lua = job::guides_lua(&conn, &ov, Edition::Forever, vec![(out.route, 1, 1)]).unwrap();
    assert!(lua.contains("12 Relic Coffer Keys") && lua.contains("Watchman Doomgrip"));
}

#[test]
fn one_run_cannot_cover_a_return_trip_from_an_outdoor_objective() {
    let conn = database_of("forever");
    let mut ov = overrides();
    ov.params.allow_elite = true;
    let p = job::prepare(&conn, &ov, &request(50, &[]), &|_| {}).unwrap();
    for id in [4201, 4743] {
        assert!(!p.model.index.contains_key(&id));
        let (_, _, reason) = p.model.skipped.iter().find(|(q, _, _)| *q == id).unwrap();
        assert!(reason.contains("second dungeon visit"), "{id}: {reason}");
    }
}

#[test]
fn carried_quests_keep_outdoor_work_before_the_return_trip() {
    let conn = database_of("forever");
    let mut ov = overrides();
    ov.params.allow_elite = true;
    for (quest, zones) in [(4201, &[16, 490][..]), (4743, &[15][..]), (4903, &[][..])] {
        let mut req = held(quest);
        if quest == 4743 {
            req.start.as_mut().unwrap().completed.push(QuestId(4742));
        }
        let out = job::plan(&conn, &ov, &req, &|_| {}).unwrap();
        let steps = &out.route.steps;
        let entry = steps.iter().position(|s| s.kind == StepKind::Dungeon).unwrap();
        assert!(
            !steps
                .iter()
                .any(|s| s.quest == Some(quest) && s.kind == StepKind::Accept)
        );
        for &zone in zones {
            assert!(
                steps[..entry]
                    .iter()
                    .any(|s| s.quest == Some(quest) && s.zone_id == Some(zone) && !s.inside),
                "{quest} missing zone {zone} before returning to the dungeon"
            );
        }
        if quest == 4201 {
            assert!(
                steps[..entry]
                    .iter()
                    .any(|s| s.buy && s.text.contains("Gromsblood") && s.text.contains("x4") && !s.inside)
            );
        }
        assert!(
            steps[entry..]
                .iter()
                .any(|s| s.quest == Some(quest) && s.kind == StepKind::TurnIn)
        );
    }
}

#[test]
fn aurius_moves_to_the_boss_room_only_after_the_medallion() {
    let conn = database_of("forever");
    let ov = overrides();
    let req = request(59, &[5125]);
    let out = job::plan(&conn, &ov, &req, &|_| {}).unwrap();
    let ed = Editor::open(&conn, &ov, &req, None).unwrap();
    let premature = [RouteStep::Dungeon { dungeon: 2017 }, RouteStep::Accept { quest: 5125 }];
    assert!(ed.simulate(&premature, &Names::new("enUS")).errors > 0);
    let saved = ed.save(&out.plan, vec![]).unwrap();
    let steps = &saved.route.steps;
    let medallion = steps
        .iter()
        .position(|s| s.quest == Some(5122) && s.kind == StepKind::TurnIn)
        .unwrap();
    assert!(steps[medallion].text.contains("Baron Rivendare"));
    assert!((steps[medallion].floor.as_ref().unwrap().x - 67.8).abs() < 0.1);
    let mut meetings = steps[medallion + 1..].iter().filter(|s| s.quest == Some(5125));
    for kind in [StepKind::Accept, StepKind::TurnIn] {
        let step = meetings.next().unwrap();
        assert_eq!(step.kind, kind);
        assert_eq!(step.target.as_ref().unwrap().id, 10917);
        let floor = step.floor.as_ref().unwrap();
        assert_eq!(floor.ui_map, 318);
        assert!((floor.x - 37.22).abs() < 0.1 && (floor.y - 19.93).abs() < 0.1);
    }
    let lua = job::guides_lua(&conn, &ov, Edition::Forever, vec![(saved.route, 1, 1)]).unwrap();
    assert!(lua.contains("dying Aurius in the boss room"));
}

#[test]
fn an_entrance_marker_for_an_inside_event_does_not_require_reentry() {
    let conn = database_of("forever");
    let out = job::plan(&conn, &overrides(), &request(40, &[3525]), &|_| {}).unwrap();
    assert_eq!(
        out.route.steps.iter().filter(|s| s.kind == StepKind::Dungeon).count(),
        1
    );
    let mut idol = out.route.steps.iter().filter(|s| s.quest == Some(3525));
    for kind in [StepKind::Accept, StepKind::Objective, StepKind::TurnIn] {
        let step = idol.next().unwrap();
        assert_eq!(step.kind, kind);
        assert!(step.inside);
    }
}

#[test]
fn changing_dungeon_guidance_does_not_create_or_erase_player_notes() {
    use fg_route::export::{Arg, Phrase};
    let conn = database_of("forever");
    let mut ov = overrides();
    let req = held(4123);
    let mut old = job::plan(&conn, &ov, &req, &|_| {}).unwrap();
    let access = "Check the BRD shortcuts with the group.";
    ov.dungeons.iter_mut().find(|d| d.area == 1584).unwrap().access = Some(access.into());
    let mut editor = Editor::open(&conn, &ov, &req, None).unwrap();
    let (plan, _) = editor.annotated_steps(&old).unwrap();
    let saved = editor.save(&plan, vec![]).unwrap();
    assert!(saved.manual.is_empty() && saved.route.steps.iter().all(|s| s.manual.is_empty()));
    let entry = saved.route.steps.iter().find(|s| s.kind == StepKind::Dungeon).unwrap();
    assert!(entry.text.contains(access) && !entry.text.contains("Shadowforge Key"));

    // Earlier exports had no generated access or quest guidance, just a player note.
    let entry = old
        .route
        .steps
        .iter_mut()
        .find(|s| s.kind == StepKind::Dungeon)
        .unwrap();
    entry.say.retain(|p| p.key != "objective.advisory");
    let note = "Meet at the summoning stone.";
    entry
        .say
        .push(Phrase::new("objective.text").arg("text", Arg::Text(note.into())));
    let (plan, _) = editor.annotated_steps(&old).unwrap();
    let saved = editor.save(&plan, vec![]).unwrap();
    let entry = saved.route.steps.iter().find(|s| s.kind == StepKind::Dungeon).unwrap();
    assert_eq!(entry.manual, [note]);
    assert!(entry.text.contains(access));
}

#[test]
fn scheduled_darkreaver_does_not_duplicate_the_optional_errand() {
    let conn = database_of("forever");
    let mut req = request(58, &[8258]);
    req.class = "shaman".into();
    let out = job::plan(&conn, &overrides(), &req, &|_| {}).unwrap();
    let steps = &out.route.steps;
    assert!(
        steps
            .iter()
            .any(|s| s.quest == Some(8258) && s.kind == StepKind::Accept)
    );
    assert!(!steps.iter().any(|s| s.text.contains("Optional Shaman errand")));
}
