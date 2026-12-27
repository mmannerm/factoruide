//! Recorded turn-ins and work outside an instance survive route and editor export.
use crate::common::{database_of, repo};
use fg_route::export::StepKind;
use fg_route::job::{self, Editor, Overrides, PlanOutcome, PlanRequest, RequiredQuest, RouteStep};
use fg_route::model::{GuideObjective, Names};
use fg_route::xp::Edition;
use serde_json::json;

fn setup(class: &str, level: i64, quests: &[i64]) -> (Overrides, PlanRequest) {
    let mut ov = Overrides::load_edition(&repo().join("overrides"), Edition::Forever).unwrap();
    ov.params.effort = 0.0;
    ov.params.candidates = 1;
    ov.params.threads = 1;
    let mut req: PlanRequest = serde_json::from_value(json!({
        "race":"orc","class":class,"from_level":level,"to_level":60,"required_class_quests":[]
    }))
    .unwrap();
    req.objectives = quests.iter().copied().map(GuideObjective::Quest).collect();
    (ov, req)
}

#[test]
fn unknown_exploration_only_allows_recorded_turnins() {
    let conn = database_of("forever");
    let (ov, mut req) = setup("rogue", 22, &[92401]);
    for complete in [false, true] {
        req.start = Some(
            serde_json::from_value(json!({
                "level":22,"position":{"map":1421,"x":44.5,"y":43.0},
                "log":[{"id":92401,"complete":complete}]
            }))
            .unwrap(),
        );
        let out = job::plan(&conn, &ov, &req, &|_| {});
        if !complete {
            assert!(out.is_err());
            continue;
        }
        let out = out.unwrap();
        let ed = Editor::open(&conn, &ov, &req, None).unwrap();
        let saved = ed.save(&out.plan, out.notes).unwrap();
        assert_eq!(ed.simulate(&saved.plan, &Names::new("enUS")).errors, 0);
        let steps: Vec<_> = saved.route.steps.iter().filter(|s| s.quest == Some(92401)).collect();
        assert_eq!(steps.len(), 1);
        assert_eq!(steps[0].kind, StepKind::TurnIn);
        assert_eq!(steps[0].target.as_ref().unwrap().id, 250686);
    }
}

#[test]
fn warlords_command_starts_in_kargath_before_lower_spire() {
    let conn = database_of("forever");
    let (ov, req) = setup("warrior", 57, &[4903]);
    let out = job::plan(&conn, &ov, &req, &|_| {}).unwrap();
    let steps = &out.route.steps;
    let start = steps
        .iter()
        .position(|s| s.quest == Some(4903) && s.kind == StepKind::Accept)
        .unwrap();
    assert!(start < steps.iter().position(|s| s.kind == StepKind::Dungeon).unwrap());
    assert_eq!(steps[start].target.as_ref().unwrap().id, 9077);
    assert_eq!(steps[start].zone_id, Some(3));
    assert!(!steps[start].inside && steps[start].text.contains("dialogue"));
    let lua = job::guides_lua(&conn, &ov, Edition::Forever, vec![(out.route, 1, 1)]).unwrap();
    assert!(lua.contains("Goretooth") && lua.contains("dialogue"));
    assert!(lua.contains("Right-click the letter (Warlord Goretooth's Command) in your bags"));
}

#[test]
fn grim_message_uses_a_full_stack_of_skulls_before_the_pike() {
    let conn = database_of("forever");
    let (ov, req) = setup("rogue", 43, &[2932]);
    let out = job::plan(&conn, &ov, &req, &|_| {}).unwrap();
    let mut objectives = out
        .route
        .steps
        .iter()
        .filter(|s| s.quest == Some(2932) && s.kind == StepKind::Objective);
    assert!(objectives.next().unwrap().text.contains("Skull x20"));
    assert!(objectives.next().unwrap().text.contains("laden pike"));
}

fn saved_dungeon_guide(
    conn: &rusqlite::Connection,
    ov: &Overrides,
    req: &PlanRequest,
    out: &PlanOutcome,
    ids: &[i64],
) -> String {
    let editor = Editor::open(conn, ov, req, None).unwrap();
    let saved = editor.save(&out.plan, out.notes.clone()).unwrap();
    let reopened = PlanOutcome::from_value(serde_json::to_value(saved).unwrap()).unwrap();
    let mut editor = Editor::open(conn, ov, req, None).unwrap();
    let (plan, _) = editor.annotated_steps(&reopened).unwrap();
    assert_eq!(editor.simulate(&plan, &Names::default()).errors, 0);
    let saved = editor.save(&plan, reopened.notes).unwrap();
    let order = |guide: &PlanOutcome| {
        guide
            .route
            .steps
            .iter()
            .filter(|s| s.kind == StepKind::Dungeon || s.quest.is_some_and(|q| ids.contains(&q)))
            .map(|s| (s.kind, s.quest, s.target.as_ref().map(|t| t.id)))
            .collect::<Vec<_>>()
    };
    assert_eq!(order(&saved), order(out));
    job::guides_lua(conn, ov, Edition::Forever, vec![(saved.route, 1, 1)]).unwrap()
}

#[test]
fn logged_outdoor_prerequisites_unlock_one_blackrock_depths_visit() {
    let conn = database_of("forever");
    let (mut ov, mut req) = setup("shaman", 53, &[]);
    ov.params.dungeons = false;
    ov.params.forced_dungeons = vec![1584];
    ov.params.solo_elite_kills = 2.0;
    req.required_quests = [3907, 4063, 7201].map(RequiredQuest::Id).into();
    req.start = Some(
        serde_json::from_value(json!({
            "level":53, "position":{"map":1446,"x":52.0,"y":28.0},
            "log":[{"id":3906},{"id":4061}]
        }))
        .unwrap(),
    );
    let out = job::plan(&conn, &ov, &req, &|_| {}).unwrap();
    let steps = &out.route.steps;
    let at = |quest, kind| {
        steps
            .iter()
            .position(|s| s.quest == Some(quest) && s.kind == kind)
            .unwrap()
    };
    let mut runs = steps.iter().enumerate().filter(|(_, s)| s.kind == StepKind::Dungeon);
    let (entry, run) = runs.next().unwrap();
    assert_eq!(run.target.as_ref().unwrap().id, 1584);
    assert!(runs.next().is_none());
    for (q, target) in [(3906, 9026), (4061, 11266)] {
        let i = at(q, StepKind::Objective);
        assert_eq!(steps[i].target.as_ref().unwrap().id, target);
        assert!(!steps[i].inside && i < at(q, StepKind::TurnIn));
        assert_eq!(steps[at(q, StepKind::TurnIn)].zone_id, Some(3));
    }
    let pyron = &steps[at(3906, StepKind::Objective)];
    assert!(pyron.text.contains("lower chain") && pyron.text.contains("quarry"));
    assert!(!steps[at(4061, StepKind::Objective)].text.contains("quarry"));
    assert!(at(4061, StepKind::TurnIn) < at(4062, StepKind::Accept));
    assert_eq!(steps[at(4062, StepKind::TurnIn)].target.as_ref().unwrap().id, 2921);
    assert_eq!(at(82062, StepKind::Accept), entry + 1);
    assert_eq!(at(82062, StepKind::TurnIn), entry + 2);
    for (parent, q) in [(3906, 3907), (3906, 7201), (4062, 4063)] {
        let pickup = at(q, StepKind::Accept);
        assert!(at(parent, StepKind::TurnIn) < pickup && pickup < entry);
        let objective = at(q, StepKind::Objective);
        assert!(steps[objective].inside && entry < objective && objective < at(q, StepKind::TurnIn));
    }
    let lua = saved_dungeon_guide(&conn, &ov, &req, &out, &[3906, 3907, 4061, 4062, 4063, 7201, 82062]);
    assert!(lua.contains("central island") && lua.contains("Stay outside the instance"));
    assert!(lua.contains("Overmaster Pyron") && lua.contains("Ever After") && lua.contains("The Last Element"));
    let entrance = lua.lines().find(|line| line.contains("k = \"dungeon\"")).unwrap();
    assert!(entrance.contains("m = 1427,") && !entrance.contains("di = true"));
    let inside = |id| {
        lua.lines()
            .find(|line| line.contains(&format!("q = {id},")) && line.contains("di = true"))
            .unwrap()
    };
    assert!(inside(3907).contains("m = 242, x = 56.1, y = 31.25"));
    assert!(
        !inside(82062).contains(" m = "),
        "no outdoor entrance pin for the Traveler"
    );
}

#[test]
fn a_planned_clear_can_include_darkreaver_from_level_57() {
    let conn = database_of("forever");
    let (mut ov, mut req) = setup("shaman", 57, &[]);
    ov.params.dungeons = false;
    ov.params.forced_dungeons = vec![2057];
    req.start = Some(
        serde_json::from_value(json!({
            "level":57, "position":{"map":1446,"x":52.0,"y":28.0}
        }))
        .unwrap(),
    );
    // A custom class selection can leave the optional visit at its ordinary level.
    let prepared = job::prepare(&conn, &ov, &req, &|_| {}).unwrap();
    assert!(!prepared.model.quests[prepared.model.index[&8258]].mandatory);
    let mut defaults = job::class_quests(&conn, &ov).unwrap()["shaman"].clone();
    defaults.reverse();
    req.required_class_quests = Some(defaults);
    let out = job::plan(&conn, &ov, &req, &|_| {}).unwrap();
    let steps = &out.route.steps;
    let entry = steps.iter().position(|s| s.kind == StepKind::Dungeon).unwrap();
    let pickup = steps
        .iter()
        .position(|s| s.kind == StepKind::Accept && s.quest == Some(8258))
        .unwrap();
    assert!(pickup < entry && steps[pickup].level >= 58);
    assert_eq!(steps[pickup].target.as_ref().unwrap().id, 13417);
    assert!(steps[pickup].text.contains("Divination Scryer"));
    for item in [12800, 18335] {
        assert!(steps[..pickup].iter().any(|s| s.quest == Some(7667)
            && s.zone_id == Some(1637)
            && s.target.as_ref().is_some_and(|t| t.id == item)));
    }
    assert!(
        steps[entry..]
            .iter()
            .any(|s| s.quest == Some(8258) && s.kind == StepKind::TurnIn)
    );
    let lua = saved_dungeon_guide(&conn, &ov, &req, &out, &[7667, 8258]);
    assert!(lua.contains("Pristine Black Diamond") && lua.contains("Divination Scryer"));
}

#[test]
fn material_assistance_in_the_log_keeps_the_chain_with_custom_class_quests() {
    let conn = database_of("forever");
    let (mut ov, mut req) = setup("shaman", 58, &[]);
    ov.params.dungeons = false;
    ov.params.forced_dungeons = vec![2057];
    req.start = Some(
        serde_json::from_value(json!({
            "level":58, "position":{"map":1446,"x":52.0,"y":28.0},
            "log":[{"id":7667,"complete":true}]
        }))
        .unwrap(),
    );
    let out = job::plan(&conn, &ov, &req, &|_| {}).unwrap();
    let steps = &out.route.steps;
    assert_eq!(
        steps
            .iter()
            .filter(|s| s.quest == Some(7667))
            .map(|s| s.kind)
            .collect::<Vec<_>>(),
        [StepKind::TurnIn]
    );
    let entry = steps.iter().position(|s| s.kind == StepKind::Dungeon).unwrap();
    assert!(
        steps[..entry]
            .iter()
            .any(|s| s.quest == Some(8258) && s.kind == StepKind::Accept)
    );
    assert!(
        steps[entry..]
            .iter()
            .any(|s| s.quest == Some(8258) && s.kind == StepKind::TurnIn)
    );
}

#[test]
fn shaman_preparation_precedes_scholomance() {
    let conn = database_of("forever");
    let (ov, req) = setup("shaman", 58, &[8258]);
    let out = job::plan(&conn, &ov, &req, &|_| {}).unwrap();
    let steps = &out.route.steps;
    let scholo = steps
        .iter()
        .position(|s| s.kind == StepKind::Dungeon && s.target.as_ref().unwrap().id == 2057)
        .unwrap();
    let index = |quest, kind| {
        steps
            .iter()
            .position(|s| s.quest == Some(quest) && s.kind == kind)
            .unwrap()
    };
    assert!(index(7667, StepKind::TurnIn) < index(8258, StepKind::Accept));
    assert!(index(8258, StepKind::Accept) < scholo && scholo < index(8258, StepKind::TurnIn));
    assert!(steps[scholo].text.contains("Divination Scryer"));
    assert!(
        steps[..scholo]
            .iter()
            .any(|s| s.text.contains("Pristine Black Diamond"))
    );
}

#[test]
fn an_optional_scholo_errand_appears_early_only_for_shamans() {
    let conn = database_of("forever");
    let steps = [
        RouteStep::Dungeon { dungeon: 1583 },
        RouteStep::Dungeon { dungeon: 2057 },
    ];
    for class in ["shaman", "warrior"] {
        let (ov, mut req) = setup(class, 58, &[]);
        req.start = Some(
            serde_json::from_value(json!({
                "level":58,"position":{"map":1418,"x":5.8,"y":47.7}
            }))
            .unwrap(),
        );
        let ed = Editor::open(&conn, &ov, &req, None).unwrap();
        let replay = ed.simulate(&steps, &Names::default());
        assert_eq!(replay.errors, 0, "{replay:?}");
        let first = &replay.steps[0].line.as_ref().unwrap().text;
        assert_eq!(first.contains("Pristine Black Diamond"), class == "shaman");
        let saved = ed.save(&steps, vec![]).unwrap();
        let lua = job::guides_lua(&conn, &ov, Edition::Forever, vec![(saved.route, 1, 1)]).unwrap();
        assert_eq!(lua.contains("Pristine Black Diamond"), class == "shaman");
    }
}

#[test]
fn cooking_milestones_do_not_bypass_a_required_artisan_unlock() {
    let conn = database_of("forever");
    let (ov, mut req) = setup("shaman", 58, &[]);
    req.professions = serde_json::from_value(json!([{"key":"cooking","target":300,"milestones":[[55,285]]}])).unwrap();
    for required in [false, true] {
        if required {
            req.required_quests = serde_json::from_value(json!([6610, 8307])).unwrap();
        }
        let ed = Editor::open(&conn, &ov, &req, None).unwrap();
        let replay = ed.simulate(&[RouteStep::Accept { quest: 8307 }], &Names::default());
        assert_eq!(replay.errors != 0, required, "{replay:?}");
    }
}

#[test]
fn a_material_cap_is_not_a_collection_goal() {
    let conn = database_of("forever");
    let (ov, req) = setup("rogue", 1, &[]);
    let p = job::prepare(&conn, &ov, &req, &|_| {}).unwrap();
    let hive = &p.model.quests[p.model.index[&1126]];
    let goo = hive.objectives.iter().find(|o| o.loc.id == 17345).unwrap();
    assert_eq!(goo.count, 1.0);
}

#[test]
fn grim_message_can_wait_during_the_undercity_visit() {
    let conn = database_of("forever");
    let (ov, mut req) = setup("rogue", 38, &[]);
    req.start = Some(
        serde_json::from_value(json!({
            "level":38,"position":{"map":1434,"x":32.0,"y":29.0},
            "log":[{"id":97884,"complete":true}]
        }))
        .unwrap(),
    );
    let ed = Editor::open(&conn, &ov, &req, None).unwrap();
    let steps = [
        RouteStep::Accept { quest: 2932 },
        RouteStep::TurnIn { quest: 97884 },
        RouteStep::Objective {
            quest: 2932,
            objective: 0,
            farm: false,
            spot: None,
        },
        RouteStep::Objective {
            quest: 2932,
            objective: 1,
            farm: false,
            spot: None,
        },
        RouteStep::TurnIn { quest: 2932 },
    ];
    let report = ed.simulate(&steps, &Names::default());
    assert_eq!(report.errors, 0, "{report:?}");
    assert_eq!(report.steps.last().unwrap().status, "done");
}

#[test]
fn attunement_is_a_brd_reminder_until_accepted() {
    let conn = database_of("forever");
    let (mut ov, mut req) = setup("shaman", 55, &[]);
    ov.params.dungeons = false;
    ov.params.forced_dungeons = vec![1584];
    req.required_quests = vec![RequiredQuest::Id(7848)];
    let out = job::plan(&conn, &ov, &req, &|_| {}).unwrap();
    assert!(out.notes.iter().any(|n| n.contains("7848")));
    assert!(out.route.steps.iter().all(|s| s.quest != Some(7848)));
    let lua = saved_dungeon_guide(&conn, &ov, &req, &out, &[7848]);
    assert!(lua.contains("Lothos Riftwaker") && lua.contains("Core Fragment"));

    let mut targeted = req.clone();
    targeted.objectives = vec![GuideObjective::Quest(7848)];
    let old = job::plan(&conn, &ov, &targeted, &|_| {}).unwrap();
    assert!(
        old.route
            .steps
            .iter()
            .any(|s| s.quest == Some(7848) && s.kind == StepKind::Accept)
    );
    saved_dungeon_guide(&conn, &ov, &req, &old, &[7848]);

    ov.params.forced_dungeon_quests = vec![1584];
    let prepared = job::prepare(&conn, &ov, &req, &|_| {}).unwrap();
    assert!(!prepared.model.quests.iter().any(|q| q.id == 7848));
    ov.params.forced_dungeon_quests.clear();
    let holder = job::StartState {
        name: "Leader".into(),
        class: "SHAMAN".into(),
        race: 2,
        faction: Some(fg_route::faction::Faction::Horde),
        level: 55,
        position: Some(job::MapPos {
            map: 1428,
            x: 27.35,
            y: 25.72,
        }),
        log: vec![job::LogQuest {
            id: job::QuestId(7848),
            complete: false,
            objectives: vec![],
        }],
        ..job::StartState::default()
    };
    let partner = job::StartState {
        name: "Partner".into(),
        log: vec![],
        ..holder.clone()
    };
    for (start, mates, expected) in [
        (holder.clone(), vec![], None),
        (holder.clone(), vec![partner.clone()], Some(1)),
        (partner, vec![holder], Some(2)),
    ] {
        req.start = Some(start);
        req.mates = mates;
        let held = job::plan(&conn, &ov, &req, &|_| {}).unwrap();
        let steps: Vec<_> = held
            .route
            .steps
            .iter()
            .filter(|s| s.quest == Some(7848))
            .map(|s| (s.kind, s.members))
            .collect();
        assert_eq!(steps, [(StepKind::Objective, expected), (StepKind::TurnIn, expected)]);
    }
}

#[test]
fn corrupted_sabers_visits_the_moonwell_before_returning_to_winna() {
    let conn = database_of("forever");
    let (ov, mut req) = setup("shaman", 55, &[4506]);
    for complete in [false, true] {
        req.start = Some(
            serde_json::from_value(json!({
              "level":55,"position":{"map":1448,"x":34.2,"y":52.3},
              "completed":[6605,4505],"log":[{"id":4506,"complete":complete}]
            }))
            .unwrap(),
        );
        let out = job::plan(&conn, &ov, &req, &|_| {}).unwrap();
        let mut steps = out.route.steps.iter().filter(|s| s.quest == Some(4506));
        if !complete {
            let well = steps.next().unwrap();
            assert_eq!(well.kind, StepKind::Objective);
            assert_eq!(well.slot, Some(1));
            let at = well.map.as_ref().unwrap();
            assert_eq!(at.ui_map, 1448);
            assert!((at.x - 32.32).abs() < 0.1 && (at.y - 66.56).abs() < 0.1);
            let lua = saved_dungeon_guide(&conn, &ov, &req, &out, &[4506]);
            assert!(lua.contains("Kitten Carrier") && lua.contains("release it"));
        }
        let winna = steps.next().unwrap();
        assert_eq!(winna.kind, StepKind::TurnIn);
        assert_eq!(winna.target.as_ref().unwrap().id, 9996);
        assert!(steps.next().is_none());
    }
}

#[test]
fn anywhere_but_here_explains_how_to_spawn_the_veteran_at_pickup() {
    let conn = database_of("forever");
    let (ov, req) = setup("shaman", 55, &[92100]);
    let out = job::plan(&conn, &ov, &req, &|_| {}).unwrap();
    let steps: Vec<_> = out.route.steps.iter().filter(|s| s.quest == Some(92100)).collect();
    let [pickup, turn_in] = steps.as_slice() else {
        panic!("expected pickup and hand-in")
    };
    assert_eq!(pickup.kind, StepKind::Accept);
    assert_eq!(pickup.target.as_ref().unwrap().id, 255009);
    assert!(pickup.text.contains("kill a Forgotten Soldier"));
    assert_eq!(turn_in.kind, StepKind::TurnIn);
    assert_eq!(turn_in.target.as_ref().unwrap().id, 654121);
    let lua = saved_dungeon_guide(&conn, &ov, &req, &out, &[92100]);
    assert!(lua.contains("kill a Forgotten Soldier"));
}

#[test]
fn scarlet_diversions_loots_the_bulwark_crate_before_burning_the_tent() {
    let conn = database_of("forever");
    let (ov, mut req) = setup("shaman", 58, &[5096]);
    for status in [None, Some(false), Some(true)] {
        let log: Vec<_> = status
            .map(|complete| json!({"id":5096,"complete":complete}))
            .into_iter()
            .collect();
        req.start = Some(
            serde_json::from_value(json!({
                "level":58,"position":{"map":1420,"x":83.2,"y":69.1},"log":log
            }))
            .unwrap(),
        );
        let out = job::plan(&conn, &ov, &req, &|_| {}).unwrap();
        let lua = saved_dungeon_guide(&conn, &ov, &req, &out, &[5096]);
        let mut steps = out.route.steps.iter().filter(|s| s.quest == Some(5096));
        if status.is_none() {
            assert_eq!(steps.next().unwrap().kind, StepKind::Accept);
            assert!(lua.contains("Box of Incendiaries"));
        }
        if status != Some(true) {
            let bottle = steps.next().unwrap();
            assert_eq!((bottle.kind, bottle.slot), (StepKind::Objective, Some(0)));
            assert_eq!(bottle.target.as_ref().unwrap().id, 12814);
            let at = bottle.map.as_ref().unwrap();
            assert_eq!(at.ui_map, 1420);
            assert!((at.x - 83.17).abs() < 0.1 && (at.y - 69.09).abs() < 0.1);
            let tent = steps.next().unwrap();
            assert_eq!((tent.kind, tent.slot), (StepKind::Objective, Some(1)));
            assert_eq!(tent.map.as_ref().unwrap().ui_map, 1422);
            assert!(lua.contains("plant the Scourge banner"));
        }
        assert_eq!(steps.next().unwrap().kind, StepKind::TurnIn);
        assert!(steps.next().is_none());
    }
}
