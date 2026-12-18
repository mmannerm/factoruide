//! The guide editor: a guide edited by hand is replayed like the optimizer's own routes, its
//! impossible steps reported. The guides are those of a small scenario built by hand (a valley, a
//! plain and a far barrens, a trainer, two flight masters).

use crate::common::leveling;
use fg_route::job::{Editor, PlanOutcome, RouteStep};
use fg_route::model::Names;
use fg_route::testing::{Q, Scenario};
use std::sync::OnceLock;

/// The scenario's guide to 10 (its first routes, no optimization).
fn guide() -> &'static PlanOutcome {
    static OUTCOME: OnceLock<PlanOutcome> = OnceLock::new();
    OUTCOME.get_or_init(|| leveling(10).guide().1)
}

fn editor() -> (Editor, Names) {
    (leveling(10).guide().0, Names::default())
}

fn first(steps: &[RouteStep], pick: impl Fn(&RouteStep) -> bool) -> usize {
    steps.iter().position(pick).expect("such a step in the guide")
}

/// The guide's route as it was computed replays to the guide's time, every step possible.
#[test]
fn unedited_guide_keeps_its_time() {
    let (editor, names) = editor();
    let (steps, rebuilt) = editor.steps(guide());
    assert!(!rebuilt, "the route is saved with the guide");
    let report = editor.simulate(&steps, &names);
    assert_eq!(report.errors, 0);
    assert_eq!(report.total_time, guide().route.total_time);
}

/// Each step of a guide does one thing, its own: training, a trip's flights and boats, flight
/// paths learned in passing are steps of their own, so that each one can be moved or removed.
/// Replayed unchanged, the guide keeps its time.
#[test]
fn every_thing_done_is_a_step_of_its_own() {
    use fg_route::export::StepKind;
    let (editor, guide) = leveling(25).guide();
    let names = Names::default();
    let (steps, _) = editor.steps(&guide);
    let count = |pick: fn(&RouteStep) -> bool| steps.iter().filter(|s| pick(s)).count();
    assert!(count(|s| matches!(s, RouteStep::Fly { .. })) > 0, "a guide to 25 flies");
    assert!(
        count(|s| matches!(s, RouteStep::Train { .. })) > 0,
        "a guide to 25 trains"
    );
    let report = editor.simulate(&steps, &names);
    assert_eq!(report.errors, 0);
    assert!(
        (report.total_time - guide.route.total_time).abs() < 1.0,
        "{} replayed, {} computed",
        report.total_time,
        guide.route.total_time
    );
    for (k, (step, r)) in steps.iter().zip(&report.steps).enumerate() {
        let Some(line) = &r.line else {
            panic!("step {k} ({step:?}) did nothing: {r:?}");
        };
        let kind = match step {
            RouteStep::Annotated { .. } => panic!("fixture has no annotations"),
            RouteStep::Accept { .. } => StepKind::Accept,
            RouteStep::Objective { .. } | RouteStep::Mail { .. } => StepKind::Objective,
            RouteStep::TurnIn { .. } => StepKind::TurnIn,
            RouteStep::FlightMaster { .. } => StepKind::FlightMaster,
            RouteStep::Bind { .. } => StepKind::Bind,
            RouteStep::Hearth { .. } => StepKind::Hearth,
            RouteStep::Fly { .. } => StepKind::Fly,
            RouteStep::Link { .. } => StepKind::Link,
            RouteStep::Teleport { .. } => StepKind::Teleport,
            RouteStep::DeathSkip => StepKind::DeathSkip,
            RouteStep::Train { .. } => StepKind::Train,
            RouteStep::Profession { .. } => StepKind::Profession,
            RouteStep::Sell { .. } => StepKind::Sell,
            RouteStep::Dungeon { .. } => StepKind::Dungeon,
            RouteStep::Abandon { .. } => StepKind::Abandon,
            RouteStep::Grind { .. } | RouteStep::GrindReputation { .. } | RouteStep::GrindTo { .. } => StepKind::Grind,
        };
        assert_eq!(line.kind, kind, "step {k}: {step:?}");
    }
}

/// A guide saved before each thing done was a step (its plan only has the route's stops) opens
/// with its training as steps of their own, every step possible.
#[test]
fn older_guide_opens_with_its_training_as_steps() {
    let (editor, names) = editor();
    let mut older = guide().clone();
    older.plan.retain(|s| {
        matches!(
            s,
            RouteStep::Accept { .. }
                | RouteStep::Objective { .. }
                | RouteStep::TurnIn { .. }
                | RouteStep::Bind { .. }
                | RouteStep::Hearth { .. }
                | RouteStep::Dungeon { .. }
        )
    });
    older.explicit = false;
    let (steps, rebuilt) = editor.steps(&older);
    assert!(!rebuilt);
    assert!(steps.iter().any(|s| matches!(s, RouteStep::Train { .. })), "{steps:?}");
    let report = editor.simulate(&steps, &names);
    assert_eq!(report.errors, 0);
}

/// A turn-in moved before its quest is taken is not possible: reported there, and the guide
/// cannot be saved.
#[test]
fn turn_in_before_accept_is_an_error() {
    let (editor, names) = editor();
    let mut steps = guide().plan.clone();
    let turn_in = first(&steps, |s| matches!(s, RouteStep::TurnIn { .. }));
    let RouteStep::TurnIn { quest } = steps[turn_in] else {
        unreachable!()
    };
    let accept = first(&steps, |s| *s == RouteStep::Accept { quest });
    let moved = steps.remove(turn_in);
    steps.insert(accept, moved);
    let report = editor.simulate(&steps, &names);
    assert_eq!(report.steps[accept].status, "error");
    assert_eq!(report.steps[accept].reason, Some("quest not accepted"));
    assert!(editor.save(&steps, vec![]).is_err());
}

/// A turn-in removed (of a quest no other one needs) leaves the quest unfinished: a warning, the
/// guide can still be saved.
#[test]
fn removed_turn_in_leaves_the_quest_unfinished() {
    let (editor, names) = editor();
    let before = editor.simulate(&guide().plan, &names);
    let (steps, quest, report) = (0..guide().plan.len())
        .find_map(|k| {
            let RouteStep::TurnIn { quest } = guide().plan[k] else {
                return None;
            };
            if before.steps[k].status != "done" {
                return None;
            }
            let mut steps = guide().plan.clone();
            steps.remove(k);
            let report = editor.simulate(&steps, &names);
            (report.errors == 0).then_some((steps, quest, report))
        })
        .expect("a turn-in no other quest needs");
    assert!(
        report.unfinished.iter().any(|q| q.id == quest),
        "{:?}",
        report.unfinished
    );
    // The same steps, objectives at one place possibly brought together.
    let sorted = |steps: &[RouteStep]| {
        let mut v: Vec<String> = steps.iter().map(|s| format!("{s:?}")).collect();
        v.sort();
        v
    };
    let saved = editor.save(&steps, vec![]).unwrap();
    assert_eq!(sorted(&saved.plan), sorted(&steps));
}

/// Mobs killed where the character stands give their XP and take their time, and the guide
/// gets a step for them.
#[test]
fn grind_step_kills_its_mobs() {
    let (editor, names) = editor();
    let mut steps = guide().plan.clone();
    steps.insert(1, RouteStep::Grind { mobs: 10 });
    let report = editor.simulate(&steps, &names);
    let grind = &report.steps[1];
    assert_eq!(grind.status, "done");
    assert!(grind.xp > 0 && grind.end > grind.start, "{grind:?}");
    assert!(grind.line.as_ref().unwrap().text.starts_with("Kill 10 mobs"));
    let saved = editor.save(&steps, vec![]).unwrap();
    assert!(saved.route.steps.iter().any(|s| s.text.starts_with("Kill 10 mobs")));
}

/// Killing every mob on the way to an objective gives what the editor announced for it.
#[test]
fn farm_on_the_way_gives_its_estimate() {
    let (editor, names) = editor();
    let mut steps = guide().plan.clone();
    let report = editor.simulate(&steps, &names);
    let (k, estimate) = report
        .steps
        .iter()
        .enumerate()
        .find_map(|(k, s)| s.farm_all.filter(|f| f.xp > 0).map(|f| (k, f)))
        .expect("an objective with mobs on the way");
    let RouteStep::Objective { farm, .. } = &mut steps[k] else {
        panic!("{:?}", steps[k])
    };
    *farm = true;
    let farmed = editor.simulate(&steps, &names).steps[k].farm;
    assert_eq!(farmed, Some(estimate));
}

/// A flight from a flight path the character does not know is not possible.
#[test]
fn flight_needs_known_flight_paths() {
    let (editor, names) = editor();
    let mut steps = guide().plan.clone();
    // The Crossroads to Orgrimmar (the orc knows Orgrimmar's from the start).
    steps.insert(0, RouteStep::Fly { from: 25, to: 23 });
    let report = editor.simulate(&steps, &names);
    assert_eq!(report.steps[0].status, "error");
    assert_eq!(report.steps[0].reason, Some("flight path not known"));
}

/// A guide created by hand starts with no step: the character grinds from its start to the
/// target level, and the guide is watched, replayed and exported like any other. Its steps added
/// one by one in the editor, the grinding left at the end shrinks, and the guide saved has them.
#[test]
fn manual_guide_starts_empty_and_takes_its_steps() {
    let names = Names::default();
    let (editor, _) = editor();
    let manual = editor.blank_guide();
    assert!(manual.plan.is_empty() && manual.explicit);
    let route = &manual.route;
    assert_eq!((route.from_level, route.to_level, route.quests), (1, 10, 0));
    assert!(route.total_time.is_finite() && route.total_time > 0.0);

    let (steps, rebuilt) = editor.steps(&manual);
    assert!(steps.is_empty() && !rebuilt);
    let empty = editor.simulate(&steps, &names);
    assert_eq!((empty.errors, empty.steps.len()), (0, 0));
    assert_eq!(empty.total_time, route.total_time);
    assert!(empty.final_grind > 0.0, "the target level reached by grinding");
    assert!(
        !editor.timeline(&manual, &names).legs.is_empty(),
        "the grind on the map"
    );
    assert!(fg_route::export::polestar::guide_lua("manual", route).contains("RegisterGuide"));

    // The computed guide's first steps, added one by one: less grinding at the end.
    let end = first(&guide().plan, |s| matches!(s, RouteStep::TurnIn { .. })) + 1;
    let added = &guide().plan[..end];
    let report = editor.simulate(added, &names);
    assert_eq!(report.errors, 0);
    assert!(report.final_grind < empty.final_grind);
    let saved = editor.save(added, vec![]).unwrap();
    assert_eq!(saved.plan, added);
    assert!(saved.route.quests > 0);
}

/// A guide with a quest whose child is handed in on the way (The Videre Elixir) replays in the
/// editor as it was computed (GitHub #86).
#[test]
fn a_guide_with_a_child_quest_replays_in_the_editor() {
    use fg_route::testing::{At, Obj};
    let (editor, outcome) = Scenario::new()
        .levels(45, 50)
        .quest(
            Q::new(3909, "The Videre Elixir")
                .level(48)
                .giver(1, 40.0, 40.0)
                .objective(
                    Obj::visit(
                        "Videre Elixir",
                        At {
                            zone: 1,
                            x: 40.0,
                            y: 40.0,
                        },
                    )
                    .handed_by(&[4041]),
                ),
        )
        .quest(
            Q::new(4041, "The Videre Elixir")
                .level(48)
                .while_in_log(&[3909])
                .giver(1, 60.0, 60.0)
                .kill("Imp", 48, 4, 1, 62.0, 62.0),
        )
        .quest(
            Q::new(3912, "Meet at the Grave")
                .level(48)
                .after(&[3909])
                .giver(1, 41.0, 41.0)
                .kill("Ghoul", 48, 4, 1, 45.0, 45.0),
        )
        .required(3912)
        .guide();
    let (steps, _) = editor.steps(&outcome);
    let report = editor.simulate(&steps, &Names::default());
    let broken: Vec<_> = steps
        .iter()
        .zip(&report.steps)
        .filter(|(_, r)| r.status == "error")
        .map(|(s, r)| (s, r.reason))
        .collect();
    assert_eq!(report.errors, 0, "{broken:?}");
}

/// Deployed appended notes migrate once, survive edited timings, serialization and a second save.
#[test]
fn manual_notes_survive_editor_round_trips() {
    use fg_route::export::{Arg, Phrase, StepKind};
    let (base_editor, _) = editor();
    let (plan, _) = base_editor.steps(guide());
    let mut original = base_editor.save(&plan, vec!["Guide-wide reminder".into()]).unwrap();
    let at = original
        .route
        .steps
        .iter()
        .position(|s| s.kind == StepKind::Accept)
        .unwrap();
    let quest = original.route.steps[at].quest;
    let note = "Before entering the dungeon, pick up the manual quests.";
    original.route.steps[at]
        .say
        .push(Phrase::new("objective.text").arg("text", Arg::Text(note.into())));
    original.route.steps[at].text.push(' ');
    original.route.steps[at].text.push_str(note);
    let mut saved = original;
    for _ in 0..2 {
        let mut e = editor().0;
        let (mut plan, _) = e.annotated_steps(&saved).unwrap();
        plan.insert(0, RouteStep::Grind { mobs: 1 });
        let requests = fg_route::job::Requests::default();
        let view = e.view(&plan, &Names::default(), &requests.next()).unwrap();
        assert_eq!(view.report.errors, 0);
        assert!(view.lines.iter().any(|s| s.quest == quest && s.text.contains(note)));
        let mut plain = serde_json::to_value(&plan).unwrap();
        for s in plain.as_array_mut().unwrap() {
            s.as_object_mut().unwrap().remove("manual");
        }
        let plain: Vec<RouteStep> = serde_json::from_value(plain).unwrap();
        let without_notes = editor().0.save(&plain, vec![]).unwrap();
        saved = e.save(&plan, saved.notes.clone()).unwrap();
        let mut saved_plain = serde_json::to_value(&saved.plan).unwrap();
        for s in saved_plain.as_array_mut().unwrap() {
            s.as_object_mut().unwrap().remove("manual");
        }
        assert_eq!(saved_plain, serde_json::to_value(&without_notes.plan).unwrap());
        assert_eq!(saved.route.total_time, without_notes.route.total_time);
        assert_eq!(saved.route.quests, without_notes.route.quests);
        assert_eq!(saved.notes, ["Guide-wide reminder"]);
        let step = saved
            .route
            .steps
            .iter()
            .find(|s| s.kind == StepKind::Accept && s.quest == quest)
            .unwrap();
        assert_eq!(step.manual, [note]);
        assert_eq!(step.text.matches(note).count(), 1);
        let rendered = fg_route::export::render(&saved.route, &Names::default());
        assert_eq!(rendered.steps.iter().filter(|s| s.text.contains(note)).count(), 1);
        assert!(fg_route::export::polestar::guide_lua("manual", &rendered).contains(note));
        saved = serde_json::from_str(&serde_json::to_string(&saved).unwrap()).unwrap();
    }
}

#[test]
fn manual_notes_stay_with_repeated_steps_when_earlier_visits_are_removed() {
    let e = editor().0;
    let annotated: RouteStep = serde_json::from_value(serde_json::json!({
        "kind": "grind", "mobs": 2, "manual": ["Second visit"]
    }))
    .unwrap();
    let mut plan = vec![RouteStep::Grind { mobs: 2 }, annotated];
    plan.remove(0);
    plan.insert(0, RouteStep::Grind { mobs: 3 });
    let saved = e.save(&plan, vec![]).unwrap();
    let json = serde_json::to_value(&saved.plan).unwrap();
    assert!(json[0].get("manual").is_none());
    assert_eq!(json[1]["manual"], serde_json::json!(["Second visit"]));
    let mut e = editor().0;
    let (mut opened, _) = e.annotated_steps(&saved).unwrap();
    opened.swap(0, 1);
    let saved = e.save(&opened, vec![]).unwrap();
    assert_eq!(
        serde_json::to_value(&saved.plan).unwrap()[0]["manual"],
        serde_json::json!(["Second visit"])
    );
    opened.remove(0);
    let removed = e.save(&opened, vec![]).unwrap();
    assert!(!serde_json::to_string(&removed).unwrap().contains("Second visit"));
}

#[test]
fn manual_notes_on_dungeon_and_inside_objectives_survive_save_and_translation() {
    use fg_route::export::{Arg, Phrase, StepKind};
    use fg_route::testing::{At, Obj};
    let (mut e, outcome) = Scenario::new()
        .levels(48, 58)
        .dungeon("The Temple", 1, 70.0, 50.0)
        .quest(
            Q::new(8422, "Trolls of a Feather")
                .level(52)
                .giver(1, 40.0, 40.0)
                .objective(
                    Obj::kill(
                        "Troll",
                        50,
                        6,
                        At {
                            zone: 1,
                            x: 70.0,
                            y: 50.0,
                        },
                    )
                    .inside(0),
                )
                .objective(
                    Obj::kill(
                        "Snake",
                        50,
                        3,
                        At {
                            zone: 1,
                            x: 70.0,
                            y: 50.0,
                        },
                    )
                    .inside(0),
                ),
        )
        .required(8422)
        .guide();
    let mut saved = e.save(&e.steps(&outcome).0, vec![]).unwrap();
    let step = saved
        .route
        .steps
        .iter_mut()
        .find(|s| s.kind == StepKind::Dungeon)
        .unwrap();
    step.say
        .push(Phrase::new("objective.text").arg("text", Arg::Text("Pick up dungeon quests".into())));
    for _ in 0..2 {
        let (plan, _) = e.annotated_steps(&saved).unwrap();
        let request = fg_route::job::Requests::default();
        let view = e.view(&plan, &Names::default(), &request.next()).unwrap();
        assert!(view.lines.iter().any(|s| s.text.contains("Pick up dungeon quests")));
        saved = e.save(&plan, vec![]).unwrap();
        assert_eq!(
            saved
                .route
                .steps
                .iter()
                .filter(|s| s.text.contains("Pick up dungeon quests"))
                .count(),
            1
        );
        let mut names = Names::default();
        names.locale = "frFR".into();
        let rendered = fg_route::export::render(&saved.route, &names);
        assert!(fg_route::export::to_lua(&[rendered]).contains("Pick up dungeon quests"));
        saved = serde_json::from_value(serde_json::to_value(&saved).unwrap()).unwrap();
    }
    let (mut plan, _) = e.annotated_steps(&saved).unwrap();
    let inside: Vec<_> = plan
        .iter()
        .enumerate()
        .filter_map(|(i, s)| matches!(s, RouteStep::Objective { .. }).then_some(i))
        .collect();
    assert_eq!(inside.len(), 2);
    plan.swap(inside[0], inside[1]);
    let reordered = e.save(&plan, vec![]).unwrap();
    assert_eq!(
        reordered
            .route
            .steps
            .iter()
            .filter(|s| s.text.contains("Pick up dungeon quests"))
            .count(),
        1
    );
    let i = plan
        .iter()
        .position(|s| matches!(s, RouteStep::Objective { .. }))
        .unwrap();
    let mut value = serde_json::to_value(&plan[i]).unwrap();
    value["manual"] = serde_json::json!(["Inside objective reminder"]);
    plan[i] = serde_json::from_value(value).unwrap();
    let mut value = serde_json::to_value(&plan[i + 1]).unwrap();
    assert_eq!(value["kind"], "objective");
    value["manual"] = serde_json::json!(["Second objective reminder"]);
    plan[i + 1] = serde_json::from_value(value).unwrap();
    let saved = e.save(&plan, vec![]).unwrap();
    assert!(
        saved
            .route
            .steps
            .iter()
            .any(|s| s.manual.contains(&"Inside objective reminder".to_owned()))
    );
    assert!(
        saved
            .route
            .steps
            .iter()
            .any(|s| s.manual.contains(&"Second objective reminder".into()))
    );
    let dungeon: RouteStep = serde_json::from_value(serde_json::json!({
        "kind": "dungeon", "dungeon": 900, "manual": ["Explicit run reminder"]
    }))
    .unwrap();
    plan.insert(i, dungeon);
    let saved = e.save(&plan, vec![]).unwrap();
    assert_eq!(
        saved
            .route
            .steps
            .iter()
            .filter(|s| s.manual.contains(&"Explicit run reminder".to_owned()))
            .count(),
        1
    );
    assert_eq!(
        saved
            .route
            .steps
            .iter()
            .filter(|s| s.text.contains("Explicit run reminder"))
            .count(),
        1
    );
}

#[test]
fn manual_notes_migrate_computed_guides_and_refuse_unrecognized_old_text() {
    use fg_route::export::{Arg, Phrase, StepKind};
    let mut e = editor().0;
    let mut old = guide().clone();
    old.explicit = false;
    let step = old.route.steps.iter_mut().find(|s| s.kind == StepKind::Accept).unwrap();
    step.say
        .push(Phrase::new("objective.text").arg("text", Arg::Text("Manual pickup reminder".into())));
    let (steps, _) = e.annotated_steps(&old).unwrap();
    let saved = e.save(&steps, vec![]).unwrap();
    assert!(
        serde_json::to_string(&saved.plan)
            .unwrap()
            .contains("Manual pickup reminder")
    );
    let step = old.route.steps.iter_mut().find(|s| s.kind == StepKind::Accept).unwrap();
    step.say[0] = Phrase::new("changed.unknown.instruction");
    assert!(
        e.annotated_steps(&old)
            .unwrap_err()
            .to_string()
            .contains("Cannot safely migrate")
    );
}

#[test]
fn manual_notes_retained_ready_quests_use_log_space_without_granting_turn_ins() {
    use fg_route::export::StepKind;
    use fg_route::job::{LogQuest, StartState};
    fn setup() -> Editor {
        Editor::from_prepared(
            Scenario::new()
                .levels(10, 11)
                .start(StartState {
                    level: 10,
                    log: vec![LogQuest {
                        id: 1.into(),
                        complete: true,
                        ..Default::default()
                    }],
                    ..Default::default()
                })
                .quest(Q::new(1, "Ready quest").level(10).giver(1, 50.0, 50.0))
                .quest(Q::new(2, "Another quest").level(10).giver(1, 50.0, 50.0))
                .quest(
                    Q::new(3, "After the turn-in")
                        .level(10)
                        .after(&[1])
                        .giver(1, 50.0, 50.0),
                )
                .params(|p| p.quest_log_size = 1)
                .build(),
        )
    }
    let e = setup();
    let mut old = e.blank_guide();
    assert!(
        old.route
            .steps
            .iter()
            .any(|s| s.kind == StepKind::Abandon && s.quest == Some(1))
    );
    let normal = setup().with_retained_ready(&old).unwrap().save(&[], vec![]).unwrap();
    assert!(
        normal
            .route
            .steps
            .iter()
            .any(|s| s.kind == StepKind::Abandon && s.quest == Some(1))
    );
    old.route
        .steps
        .retain(|s| !(s.kind == StepKind::Abandon && s.quest == Some(1)));
    for _ in 0..2 {
        let e = setup().with_retained_ready(&old).unwrap();
        let blocked = [RouteStep::Accept { quest: 2 }];
        assert_eq!(e.simulate(&blocked, &Names::default()).errors, 1);
        assert!(e.save(&blocked, vec![]).is_err());
        assert!(e.save(&[RouteStep::Accept { quest: 3 }], vec![]).is_err());
        let report = e.simulate(
            &[RouteStep::Abandon { quest: 1 }, RouteStep::Accept { quest: 2 }],
            &Names::default(),
        );
        assert_eq!(report.errors, 0, "{report:?}");
        let explicit = e
            .save(
                &[RouteStep::Abandon { quest: 1 }, RouteStep::Accept { quest: 2 }],
                vec![],
            )
            .unwrap();
        assert!(
            explicit
                .route
                .steps
                .iter()
                .any(|s| s.kind == StepKind::Abandon && s.quest == Some(1))
        );
        old = e.save(&[], vec![]).unwrap();
        assert!(
            !old.route
                .steps
                .iter()
                .any(|s| s.kind == StepKind::Abandon && s.quest == Some(1))
        );
        assert_eq!(old.route.quests, 0);
    }
}

#[test]
fn manual_notes_on_generated_grind_remain_guide_level() {
    use fg_route::export::{Arg, Phrase};
    let mut e = editor().0;
    let mut old = e.blank_guide();
    old.route
        .steps
        .last_mut()
        .unwrap()
        .say
        .push(Phrase::new("objective.text").arg("text", Arg::Text("Final grind reminder".into())));
    let (plan, _) = e.annotated_steps(&old).unwrap();
    assert_eq!(plan, [] as [RouteStep; 0]);
    let requests = fg_route::job::Requests::default();
    assert_eq!(
        e.view(&plan, &Names::default(), &requests.next()).unwrap().manual,
        ["Final grind reminder"]
    );
    let saved = e.save(&[RouteStep::Grind { mobs: 1 }], vec![]).unwrap();
    assert_eq!(
        saved.manual,
        [fg_route::job::GuideNote::Start {
            text: "Final grind reminder".into()
        }]
    );
    let saved = e.save(&[], vec![]).unwrap();
    assert_eq!(saved.manual.len(), 1);
    assert_eq!(
        saved
            .route
            .steps
            .iter()
            .filter(|s| s.text.contains("Final grind reminder"))
            .count(),
        1
    );
}

#[test]
fn manual_notes_do_not_block_unannotated_format_one_or_reinterpret_objective_guides() {
    use fg_route::job::{LogQuest, StartState};
    let mut e = editor().0;
    let mut old = guide().clone();
    old.route.format = 1;
    for step in &mut old.route.steps {
        step.say.clear();
        step.text = "Ancienne instruction traduite".into();
    }
    assert!(e.annotated_steps(&old).is_ok());

    let setup = || {
        Editor::from_prepared(
            Scenario::new()
                .levels(10, 11)
                .start(StartState {
                    level: 10,
                    log: vec![LogQuest {
                        id: 1.into(),
                        complete: true,
                        ..Default::default()
                    }],
                    ..Default::default()
                })
                .quest(Q::new(1, "Ready").level(10).giver(1, 50.0, 50.0))
                .quest(Q::new(2, "Target").level(10).giver(1, 50.0, 50.0))
                .objectives(&[fg_route::model::GuideObjective::Quest(2)])
                .build(),
        )
    };
    let e = setup();
    let old = e.blank_guide();
    let plan = [RouteStep::Accept { quest: 2 }, RouteStep::TurnIn { quest: 2 }];
    let expected = e.save(&plan, vec![]).unwrap();
    let actual = setup().with_retained_ready(&old).unwrap().save(&plan, vec![]).unwrap();
    assert_eq!(
        serde_json::to_value(&actual.route).unwrap(),
        serde_json::to_value(&expected.route).unwrap()
    );
}

#[test]
fn manual_notes_on_generated_dungeon_quest_stay_with_dungeon() {
    use fg_route::export::{Arg, Phrase, StepKind};
    use fg_route::testing::{At, Obj};
    let mut p = Scenario::new()
        .levels(48, 58)
        .dungeon("Temple", 1, 70.0, 50.0)
        .quest(
            Q::new(1, "Enter Temple").level(48).giver(1, 40.0, 40.0).objective(
                Obj::kill(
                    "Troll",
                    48,
                    2,
                    At {
                        zone: 1,
                        x: 70.0,
                        y: 50.0,
                    },
                )
                .inside(0),
            ),
        )
        .quest(
            Q::new(2, "Boss loot").level(48).giver(1, 40.0, 40.0).objective(
                Obj::kill(
                    "Boss",
                    48,
                    1,
                    At {
                        zone: 1,
                        x: 70.0,
                        y: 50.0,
                    },
                )
                .inside(0),
            ),
        )
        .build();
    p.model.quests[p.model.index[&2]].objectives[0].dungeon = Some(0);
    let mut e = Editor::from_prepared(p);
    let plan = vec![
        RouteStep::Accept { quest: 1 },
        RouteStep::Accept { quest: 2 },
        RouteStep::Objective {
            quest: 1,
            objective: 0,
            farm: false,
            spot: None,
        },
        RouteStep::TurnIn { quest: 1 },
        RouteStep::TurnIn { quest: 2 },
    ];
    let mut old = e.save(&plan, vec![]).unwrap();
    let line = old
        .route
        .steps
        .iter_mut()
        .find(|s| s.quest == Some(2) && s.kind == StepKind::Objective)
        .unwrap();
    assert_eq!(line.say[0].key, "dungeon.quest");
    line.say
        .push(Phrase::new("objective.text").arg("text", Arg::Text("Loot the boss".into())));
    let (plan, _) = e.annotated_steps(&old).unwrap();
    let saved = e.save(&plan, vec![]).unwrap();
    assert_eq!(
        saved.manual,
        [fg_route::job::GuideNote::Dungeon {
            dungeon: 900,
            text: "Loot the boss".into()
        }]
    );
    assert!(
        saved
            .route
            .steps
            .iter()
            .any(|s| s.kind == StepKind::Dungeon && s.manual == ["Loot the boss"])
    );
    let mut plan = plan;
    plan.insert(
        2,
        serde_json::from_value(serde_json::json!({"kind":"dungeon", "dungeon":900,"manual":["Run checklist"]}))
            .unwrap(),
    );
    let saved = e.save(&plan, vec![]).unwrap();
    assert_eq!(
        saved
            .route
            .steps
            .iter()
            .filter(|s| s.text.contains("Run checklist"))
            .count(),
        1
    );
}

#[test]
fn manual_notes_refuse_a_required_data_migration() {
    let (mut e, mut old) = leveling(25).guide();
    old.explicit = false;
    old.plan.retain(|s| !matches!(s, RouteStep::Train { .. }));
    let i = old
        .plan
        .iter()
        .position(|s| matches!(s, RouteStep::Accept { .. }))
        .unwrap();
    let mut action = serde_json::to_value(&old.plan[i]).unwrap();
    action["manual"] = serde_json::json!(["Keep this reminder"]);
    old.plan[i] = serde_json::from_value(action).unwrap();
    assert!(
        e.annotated_steps(&old)
            .unwrap_err()
            .to_string()
            .contains("data migration")
    );
    assert!(serde_json::to_string(&old).unwrap().contains("Keep this reminder"));
}
