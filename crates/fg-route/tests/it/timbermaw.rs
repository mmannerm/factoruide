//! Timbermaw's Neutral pickup gate now comes from the bundled Forever database.

use crate::common::{database_of, repo};
use fg_route::job::{self, Editor, Overrides, PlanRequest, RouteStep, Standing, StartState};
use fg_route::model::{GuideObjective, Names};
use fg_route::plan::{Event, Kind, Planner, Stop};
use fg_route::xp::Edition;

const GATED: [i64; 15] = [
    86752, 86777, 86791, 86792, 86796, 86797, 86798, 86799, 86804, 86812, 86813, 86814, 86927, 87346, 92065,
];
const EKKAL: [i64; 4] = [86746, 86747, 96246, 97327];

#[test]
fn bundled_timbermaw_quests_require_neutral_but_ekkals_do_not() {
    let conn = database_of("forever");
    for id in GATED.into_iter().chain(EKKAL) {
        let requirement: (Option<i64>, Option<i64>) = conn
            .query_row(
                "SELECT required_min_rep_faction, required_min_rep_value FROM m_quest WHERE id = ?1",
                [id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        let expected = if GATED.contains(&id) {
            (Some(576), Some(0))
        } else {
            (None, None)
        };
        assert_eq!(requirement, expected, "quest {id}");
    }
}

#[test]
fn timbermaw_quest_grinds_before_pickup_only_below_neutral() {
    let conn = database_of("forever");
    let overrides = Overrides::load_edition(&repo().join("overrides"), Edition::Forever).unwrap();
    for standing in [-3500, -1, 0] {
        let request = PlanRequest {
            start: Some(StartState {
                name: "Tester".into(),
                race: 2,
                class: "WARRIOR".into(),
                level: 55,
                reputation: vec![Standing {
                    id: 576,
                    value: standing,
                }],
                ..StartState::default()
            }),
            ..serde_json::from_value(serde_json::json!({
                "race": "orc", "class": "warrior", "from_level": 55, "to_level": 56,
                "required_class_quests": [], "required_quests": [86799]
            }))
            .unwrap()
        };
        let p = job::prepare(&conn, &overrides, &request, &|_| {}).unwrap();
        let i = p.model.index[&86799]; // Encroaching Corruption, offered by Furze.
        assert_eq!(p.model.quests[i].required_reputation, Some((576, 0.0)));
        let planner = Planner::new(&p.model, &p.world, &p.params, &p.profile);
        let accept = Stop::quest(i as u32, Kind::Accept);
        let mut trace = Vec::new();
        assert!(planner.simulate(&[accept], Some(&mut trace)).is_some());
        let pickup = trace
            .iter()
            .position(|t| matches!(t.event, Event::Stop { stop, .. } if stop == accept))
            .unwrap();
        let grinds: Vec<_> = trace
            .iter()
            .enumerate()
            .filter_map(|(at, t)| match t.event {
                Event::GrindReputation {
                    faction: 576,
                    points,
                    kills,
                    camp,
                    seconds,
                    zone,
                    ..
                } => {
                    let source = &p.model.reputation_camps[&576][camp];
                    assert!(matches!(zone, 361 | 618));
                    assert!(matches!(source.npc, 7153..=7158 | 7438..=7442 | 10916));
                    assert!(seconds.is_finite() && seconds > 0.0);
                    assert!((source.gain.value - 5.0).abs() < f64::EPSILON);
                    assert_eq!(kills, (-standing as f64 / 5.0).ceil() as u32);
                    Some((at, points))
                }
                _ => None,
            })
            .collect();
        assert_eq!(grinds.len(), usize::from(standing < 0), "standing {standing}");
        if standing == -3500 {
            let deadwood = p.model.index[&8461] as u32;
            let mut trace = Vec::new();
            let stops = [
                Kind::Accept,
                Kind::Objective(0),
                Kind::Objective(1),
                Kind::Objective(2),
                Kind::TurnIn,
            ];
            let mut stops = stops.map(|kind| Stop::quest(deadwood, kind)).to_vec();
            stops.push(accept);
            assert!(planner.simulate(&stops, Some(&mut trace)).is_some());
            // 18 Deadwood at five each and 150 for handing in Deadwood of the North.
            assert!(trace.iter().any(|t| matches!(
                t.event,
                Event::GrindReputation {
                    faction: 576,
                    kills: 652,
                    zone: 361,
                    ..
                }
            )));
        }
        for (at, points) in grinds {
            assert!(at < pickup && points >= 0.0, "Neutral is reached before pickup");
        }
    }
}

#[test]
fn timbermaw_standing_survives_editing_and_is_required_at_the_right_stop() {
    let conn = database_of("forever");
    let mut ov = Overrides::load_edition(&repo().join("overrides"), Edition::Forever).unwrap();
    ov.params.effort = 0.0;
    ov.params.candidates = 1;
    ov.params.threads = 1;
    let mut req: PlanRequest = serde_json::from_value(serde_json::json!({
        "race": "orc", "class": "shaman", "from_level": 54, "to_level": 60,
        "required_class_quests": [],
        "start": {"name":"Tester","race":2,"class":"SHAMAN","level":54,
                  "reputation":[{"id":76,"value":3000}]}
    }))
    .unwrap();
    let p = job::prepare(&conn, &ov, &req, &|_| {}).unwrap();
    assert!(
        p.notes
            .iter()
            .any(|n| n.contains("Timbermaw Hold standing unknown") && n.contains("-3500"))
    );
    let q = |id| &p.model.quests[p.model.index[&id]];
    assert_eq!(q(92066).required_reputation, Some((576, 0.0)));
    assert_eq!(q(92070).required_reputation, None);
    assert_eq!(q(92070).turn_in_reputation, Some((576, 0.0)));

    let mut held = req.clone();
    held.start
        .as_mut()
        .unwrap()
        .log
        .push(serde_json::from_value(serde_json::json!({"id":92070,"complete":true})).unwrap());
    let hand_in = [RouteStep::TurnIn { quest: 92070 }];
    let editor = Editor::open(&conn, &ov, &held, None).unwrap();
    assert_eq!(editor.simulate(&hand_in, &Names::default()).errors, 1);
    held.start
        .as_mut()
        .unwrap()
        .reputation
        .push(Standing { id: 576, value: 0 });
    let editor = Editor::open(&conn, &ov, &held, None).unwrap();
    assert_eq!(editor.simulate(&hand_in, &Names::default()).errors, 0);

    req.objectives = vec![GuideObjective::Quest(86799)];
    req.start
        .as_mut()
        .unwrap()
        .reputation
        .push(Standing { id: 576, value: -25 });
    let out = job::plan(&conn, &ov, &req, &|_| {}).unwrap();
    let mut editor = Editor::open(&conn, &ov, &req, None).unwrap();
    let mut plan = out.plan.clone();
    let i = plan
        .iter()
        .position(|s| matches!(s, RouteStep::GrindReputation { for_quest: 86799, .. }))
        .unwrap();
    let saved = editor.save(&plan, out.notes).unwrap();
    let opened = job::PlanOutcome::from_value(serde_json::to_value(&saved).unwrap()).unwrap();
    let (steps, _) = editor.annotated_steps(&opened).unwrap();
    assert_eq!(editor.simulate(&steps, &Names::default()).errors, 0);
    let reopened = editor.save(&steps, opened.notes).unwrap();
    for route in [&out.route, &reopened.route] {
        let step = route.steps.iter().find(|s| s.reputation.is_some()).unwrap();
        assert!(step.text.contains("Neutral") && step.text.contains("Timbermaw"));
        assert!(matches!(step.zone_id, Some(361 | 618)), "{step:?}");
    }
    let lua = job::guides_lua(&conn, &ov, Edition::Forever, vec![(reopened.route, 1, 1)]).unwrap();
    assert!(lua.contains("rf = 576, rep = 0"));
    plan.remove(i);
    assert!(
        editor.save(&plan, vec![]).is_err(),
        "editing away the standing must block pickup"
    );
    plan.insert(i, RouteStep::Grind { mobs: 5 });
    assert!(
        editor.save(&plan, vec![]).is_err(),
        "ordinary XP grinding gives no credit"
    );
}
