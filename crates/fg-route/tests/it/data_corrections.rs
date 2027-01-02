//! Edition corrections through requests, edited guides and generated routes.

use crate::common::{database_of, repo};
use fg_route::job::{self, Editor, Overrides, PlanRequest, QuestId, RouteStep, StartState};
use fg_route::model::Names;
use fg_route::xp::Edition;
use serde_json::json;

fn request(quests: &serde_json::Value) -> PlanRequest {
    serde_json::from_value(json!({
        "race":"human", "class":"warrior", "from_level":20, "to_level":40,
        "required_class_quests":[], "required_quests":quests
    }))
    .unwrap()
}

#[test]
fn glowing_shard_only_enters_wailing_caverns_for_the_pickup() {
    use fg_route::export::StepKind;
    use fg_route::model::GuideObjective;

    for (db, edition) in [
        ("forever", Edition::Forever),
        ("classic", Edition::Classic),
        ("tbc", Edition::Tbc),
    ] {
        let conn = database_of(db);
        let overrides = overrides(edition);
        let mut req = request(&json!([]));
        req.race = "orc".into();
        req.objectives = vec![GuideObjective::Quest(6981)];
        req.start = Some(StartState {
            name: "Tester".into(),
            level: 26,
            position: Some(job::MapPos {
                map: 1413,
                x: 62.98,
                y: 37.22,
            }),
            ..StartState::default()
        });
        for (accepted, talked) in [(true, false), (false, false), (true, true)] {
            req.start.as_mut().unwrap().log = if accepted {
                vec![job::LogQuest {
                    id: QuestId(6981),
                    complete: talked,
                    objectives: vec![],
                }]
            } else {
                vec![]
            };
            let outcome = job::plan(&conn, &overrides, &req, &|_| {}).unwrap();
            let steps = &outcome.route.steps;
            let pickup = |step: &&fg_route::export::Step| step.kind == StepKind::Accept && step.quest == Some(6981);
            let dungeons = steps.iter().filter(|s| s.kind == StepKind::Dungeon).count();
            assert_eq!(dungeons, usize::from(!accepted), "{db}, accepted={accepted}");
            assert_eq!(steps.iter().filter(pickup).count(), usize::from(!accepted), "{db}");
            if !accepted {
                let start = steps.iter().find(pickup).unwrap();
                assert!(start.inside && start.mob_ids.contains(&3654), "{db}");
            }
            let talk = steps
                .iter()
                .find(|s| s.kind == StepKind::Objective && s.quest == Some(6981));
            assert_eq!(talk.is_some(), !talked, "{db}");
            if let Some(talk) = talk {
                assert!(
                    !talk.inside
                        && talk.zone_id == Some(17)
                        && talk.target.as_ref().is_some_and(|p| p.id == 3442)
                        && talk.text.contains("Talk to Sputtervalve"),
                    "{db}"
                );
            }
            assert!(
                steps.iter().any(|s| s.kind == StepKind::TurnIn
                    && s.quest == Some(6981)
                    && s.target.as_ref().is_some_and(|p| p.id == 8418)),
                "{db}"
            );
        }
    }
}

#[test]
fn forever_glowing_shard_conversation_needs_no_extra_levels() {
    shard_conversation_at_twenty(Edition::Forever);
}

#[test]
fn classic_glowing_shard_conversation_needs_no_extra_levels() {
    shard_conversation_at_twenty(Edition::Classic);
}

#[test]
fn tbc_glowing_shard_conversation_needs_no_extra_levels() {
    shard_conversation_at_twenty(Edition::Tbc);
}

fn shard_conversation_at_twenty(edition: Edition) {
    use fg_route::export::StepKind;
    use fg_route::model::Guard;
    use fg_route::params::Progression;
    use fg_route::plan::Planner;

    let conn = database_of(edition.key());
    let mut o = overrides(edition);
    o.params.progression = Progression::Normal;
    o.params.dungeons = false;
    let mut req = request(&json!([6981]));
    req.race = "orc".into();
    req.to_level = 21;
    req.start = Some(StartState {
        name: "Tester".into(),
        level: 20,
        position: Some(job::MapPos {
            map: 1413,
            x: 62.98,
            y: 37.22,
        }),
        log: vec![job::LogQuest {
            id: QuestId(6981),
            ..Default::default()
        }],
        ..StartState::default()
    });
    let outcome = job::plan(&conn, &o, &req, &|_| {}).unwrap();
    assert!(!outcome.route.steps.iter().any(|s| s.kind == StepKind::Dungeon));
    assert!(
        !outcome
            .route
            .steps
            .iter()
            .any(|s| s.quest == Some(6981) && matches!(s.kind, StepKind::Abandon | StepKind::Accept))
    );
    let is_talk = |s: &&fg_route::export::Step| {
        s.quest == Some(6981) && s.kind == StepKind::Objective && s.target.as_ref().is_some_and(|t| t.id == 3442)
    };
    let talk = outcome.route.steps.iter().find(is_talk).unwrap();
    assert_eq!(talk.level, 20, "{}: {}", edition.key(), talk.text);
    assert!(!talk.inside);
    assert!(
        outcome
            .route
            .steps
            .iter()
            .any(|s| s.quest == Some(6981) && s.kind == StepKind::TurnIn)
    );
    let french = fg_route::export::render(&outcome.route, &Names::load(&conn, "frFR").unwrap());
    let translated = french.steps.iter().find(is_talk).unwrap();
    assert!(translated.text.starts_with("Parler à "), "{}", translated.text);

    let prepared = job::prepare(&conn, &o, &req, &|_| {}).unwrap();
    let quest = &prepared.model.quests[prepared.model.index[&6981]];
    let conversation = quest.objectives.iter().find(|o| o.loc.id == 3442).unwrap();
    assert_eq!((conversation.kills, conversation.uses), (0.0, 0.0));
    let mut guarded = conversation.clone();
    guarded.guard = Guard {
        level: 40,
        count: 3,
        elite: false,
    };
    let planner = Planner::new(&prepared.model, &prepared.world, &prepared.params, &prepared.profile);
    assert!(
        planner.combat().need(quest, &guarded) >= 40.0,
        "talking must not bypass nearby enemies"
    );
}

#[test]
fn a_group_needs_the_shard_pickup_until_all_its_members_have_the_quest() {
    let conn = database_of("forever");
    let mut overrides = overrides(Edition::Forever);
    overrides.params.dungeons = false;
    let mut req = request(&json!([6981]));
    req.race = "orc".into();
    req.to_level = 27;
    let leader = StartState {
        name: "Leader".into(),
        race: 2,
        class: "WARRIOR".into(),
        faction: Some(fg_route::faction::Faction::Horde),
        level: 26,
        log: vec![job::LogQuest {
            id: QuestId(6981),
            complete: true,
            objectives: vec![],
        }],
        ..StartState::default()
    };
    req.start = Some(leader.clone());
    req.mates = vec![StartState {
        name: "Partner".into(),
        log: vec![],
        ..leader
    }];

    for (partner_has_quest, needs_run) in [(false, true), (true, false)] {
        if partner_has_quest {
            req.mates[0].log = vec![job::LogQuest {
                id: QuestId(6981),
                ..Default::default()
            }];
        }
        let prepared = job::prepare(&conn, &overrides, &req, &|_| {}).unwrap();
        let wc = prepared.model.dungeons.iter().find(|d| d.area == 718).unwrap();
        assert_eq!(wc.needed, needs_run, "partner has quest = {partner_has_quest}");
    }
}

#[test]
fn group_shard_steps_follow_the_members_who_still_need_it() {
    use fg_route::export::StepKind;
    use fg_route::model::GuideObjective;

    let conn = database_of("forever");
    let mut req = request(&json!([]));
    req.race = "orc".into();
    let leader = StartState {
        name: "Leader".into(),
        race: 2,
        class: "WARRIOR".into(),
        faction: Some(fg_route::faction::Faction::Horde),
        level: 26,
        // Every other Wailing Caverns quest in the frozen Forever snapshot is already done.
        completed: [914, 959, 962, 999, 1486, 1487, 1489, 1490, 1491, 1500, 3366]
            .into_iter()
            .map(QuestId)
            .collect(),
        position: Some(job::MapPos {
            map: 1413,
            x: 62.98,
            y: 37.22,
        }),
        ..StartState::default()
    };
    for objective in [GuideObjective::Quest(6981), GuideObjective::Dungeon(718)] {
        req.objectives = vec![objective];
        for (leader_turned_in, partner_accepted, partner_ready) in [
            (true, true, false),
            (true, false, false),
            (false, true, false),
            (true, true, true),
        ] {
            let mut start = leader.clone();
            if leader_turned_in {
                start.completed.push(QuestId(6981));
            } else {
                start.log = vec![job::LogQuest {
                    id: QuestId(6981),
                    complete: true,
                    objectives: vec![],
                }];
            }
            req.start = Some(start);
            req.mates = vec![StartState {
                name: "Partner".into(),
                log: if partner_accepted {
                    vec![job::LogQuest {
                        id: QuestId(6981),
                        complete: partner_ready,
                        objectives: vec![],
                    }]
                } else {
                    vec![]
                },
                ..leader.clone()
            }];
            let outcome = job::plan(&conn, &overrides(Edition::Forever), &req, &|_| {}).unwrap();
            let steps = &outcome.route.steps;
            let label = format!(
                "{objective:?}: leader turned in={leader_turned_in}, partner accepted={partner_accepted}, ready={partner_ready}"
            );
            assert_eq!(
                steps.iter().filter(|s| s.kind == StepKind::Dungeon).count(),
                usize::from(!partner_accepted),
                "{label}"
            );
            assert_eq!(
                steps
                    .iter()
                    .filter(|s| s.kind == StepKind::Accept && s.quest == Some(6981))
                    .count(),
                usize::from(!partner_accepted),
                "{label}"
            );
            assert_eq!(
                steps
                    .iter()
                    .filter(|s| s.kind == StepKind::Objective
                        && s.quest == Some(6981)
                        && s.target.as_ref().is_some_and(|p| p.id == 3442)
                        && !s.inside)
                    .count(),
                usize::from(!partner_ready),
                "{label}"
            );
            assert!(
                steps
                    .iter()
                    .any(|s| s.kind == StepKind::TurnIn && s.quest == Some(6981)),
                "{label}"
            );
        }
    }
}

#[test]
fn mothers_milk_still_requires_blackrock_spire() {
    use fg_route::model::GuideObjective;

    let conn = database_of("forever");
    let mut req = request(&json!([]));
    req.objectives = vec![GuideObjective::Quest(4866)];
    req.start = Some(StartState {
        level: 60,
        ..StartState::default()
    });
    let prepared = job::prepare(&conn, &overrides(Edition::Forever), &req, &|_| {}).unwrap();
    let spire = prepared.model.dungeons.iter().find(|d| d.area == 1583).unwrap();
    assert!(spire.needed);
}

fn druid_at_twenty() -> PlanRequest {
    let mut req = request(&json!([]));
    req.race = "skyborne_horde".into();
    req.class = "druid".into();
    req.to_level = 21;
    req.start = Some(StartState {
        level: 20,
        spells: vec![768],
        ..StartState::default()
    });
    req
}

#[test]
fn forever_trains_shred_at_twenty_after_learning_cat_form() {
    let conn = database_of("forever");
    let p = job::prepare(&conn, &overrides(Edition::Forever), &druid_at_twenty(), &|_| {}).unwrap();
    let book = &p.model.abilities;
    let shred = book.bit(5221).unwrap();
    assert_eq!(book.trained(0, 20) & shred, 0, "Cat Form still gates Shred");
    let trained = book.trained(p.model.initial.abilities, 20);
    assert_ne!(trained & shred, 0);
}

#[test]
fn forever_no_longer_plans_training_for_tigers_fury() {
    let conn = database_of("forever");
    let p = job::prepare(&conn, &overrides(Edition::Forever), &druid_at_twenty(), &|_| {}).unwrap();
    let planner = fg_route::plan::Planner::new(&p.model, &p.world, &p.params, &p.profile);
    let guide = fg_route::export::build(&planner, &p.profile, &[]);
    assert!(!guide.spells.iter().any(|id| matches!(id, 5217 | 6793 | 9845 | 9846)));
}

#[test]
fn the_skyborne_wind_bridge_is_open_during_confront_lorthuna() {
    let conn = database_of("forever");
    let o = overrides(Edition::Forever);
    let names = Names::load(&conn, "enUS").unwrap();
    for (race, quest) in [("skyborne_horde", 92646), ("skyborne", 93835)] {
        for state in 0..3 {
            let mut req = request(&json!([]));
            req.race = race.into();
            req.from_level = 12;
            req.to_level = 13;
            req.start = Some(StartState {
                level: 12,
                position: Some(job::MapPos {
                    map: 2665,
                    x: 71.614068,
                    y: 50.665884,
                }),
                log: if state == 1 {
                    vec![job::LogQuest {
                        id: QuestId(quest),
                        complete: true,
                        ..Default::default()
                    }]
                } else {
                    vec![]
                },
                completed: if state == 2 { vec![QuestId(quest)] } else { vec![] },
                ..StartState::default()
            });
            let editor = Editor::open(&conn, &o, &req, None).unwrap();
            let link = editor
                .catalog(&names)
                .links
                .into_iter()
                .find(|l| l.link.name.starts_with("Wind bridge to Rohashi Spires"))
                .unwrap()
                .link;
            let report = editor.simulate(
                &[
                    RouteStep::Link {
                        first: link.clone(),
                        last: link,
                    },
                    RouteStep::TurnIn { quest },
                ],
                &names,
            );
            assert_eq!(
                report.steps[0].status,
                if state == 1 { "done" } else { "error" },
                "{race}, quest state {state}: {:?}",
                report.steps[0]
            );
            if state == 1 {
                assert!(
                    report.steps[0]
                        .line
                        .as_ref()
                        .unwrap()
                        .text
                        .contains("wait for the wind")
                );
            }
        }
    }
}

fn overrides(edition: Edition) -> Overrides {
    let mut o = Overrides::load_edition(&repo().join("overrides"), edition).unwrap();
    o.params.effort = 0.0;
    o.params.candidates = 1;
    o.params.threads = 1;
    o
}

#[test]
fn lightforge_ingots_follows_the_lost_ingots_in_forever_only() {
    for edition in Edition::ALL {
        let conn = database_of(edition.key());
        let o = overrides(edition);
        let names = Names::load(&conn, "enUS").unwrap();
        let mut req = request(&json!([526]));
        req.start = Some(StartState {
            level: 25,
            completed: vec![QuestId(321)],
            ..StartState::default()
        });
        let editor = Editor::open(&conn, &o, &req, None).unwrap();
        let report = editor.simulate(&[RouteStep::Accept { quest: 526 }], &names);
        assert_eq!(report.errors, 1, "{}: before The Lost Ingots", edition.key());

        req.start.as_mut().unwrap().completed.push(QuestId(324));
        if edition == Edition::Forever {
            let editor = Editor::open(&conn, &o, &req, None).unwrap();
            let report = editor.simulate(&[RouteStep::Accept { quest: 526 }], &names);
            assert_eq!(report.errors, 0, "after The Lost Ingots");
        } else {
            let error = job::prepare(&conn, &o, &req, &|_| {}).err().unwrap();
            assert!(format!("{error:#}").contains("conflicts with quest 324"));
        }
    }
}

#[test]
fn forever_can_require_both_lost_ingots_and_lightforge_ingots() {
    let conn = database_of("forever");
    let o = overrides(Edition::Forever);
    let mut req = request(&json!([324, 526]));
    req.start = Some(StartState {
        level: 25,
        completed: vec![QuestId(321)],
        ..StartState::default()
    });
    let p = job::prepare(&conn, &o, &req, &|_| {}).unwrap();
    for id in [324, 526] {
        assert!(p.model.quests[p.model.index[&id]].required, "quest {id}");
    }
}

#[test]
fn the_black_shield_waits_for_both_reports() {
    let conn = database_of("forever");
    let o = overrides(Edition::Forever);
    for (completed, errors) in [(vec![1273], 1), (vec![1323], 1), (vec![1273, 1323], 0)] {
        let mut req = request(&json!([1276]));
        req.race = "orc".into();
        req.start = Some(StartState {
            level: 35,
            completed: completed.into_iter().map(QuestId).collect(),
            ..StartState::default()
        });
        let editor = Editor::open(&conn, &o, &req, None).unwrap();
        let report = editor.simulate(
            &[RouteStep::Accept { quest: 1276 }],
            &Names::load(&conn, "enUS").unwrap(),
        );
        assert_eq!(report.errors, errors);
    }
}

#[test]
fn the_blacklisted_fools_stout_cannot_be_required() {
    let conn = database_of("forever");
    let o = overrides(Edition::Forever);
    let error = job::prepare(&conn, &o, &request(&json!([1127])), &|_| {})
        .err()
        .unwrap();
    assert!(format!("{error:#}").contains("missing, unavailable, or restricted to another race/class"));
    let p = job::prepare(&conn, &o, &request(&json!([1119])), &|_| {}).unwrap();
    assert!(p.model.quests[p.model.index[&1119]].required);
    assert!(!p.model.index.contains_key(&1127));
}

#[test]
fn each_forever_druid_can_complete_the_cat_trial_at_twenty_with_the_statues_blessing() {
    let conn = database_of("forever");
    let o = overrides(Edition::Forever);
    for (race, reward, trial) in [
        ("skyborne_horde", 98362, 98404),
        ("skyborne", 98397, 98404),
        ("tauren", 98362, 98342),
        ("nightelf", 98397, 98396),
    ] {
        let mut req = request(&json!([{"quest":reward,"min_level":20,"max_level":20}]));
        req.race = race.into();
        req.class = "druid".into();
        req.to_level = 21;
        let guide = job::plan(&conn, &o, &req, &|_| {}).unwrap();
        let objectives: Vec<_> = guide
            .route
            .steps
            .iter()
            .filter(|s| s.quest == Some(trial) && s.kind == fg_route::export::StepKind::Objective)
            .collect();
        let statue = objectives
            .iter()
            .position(|s| s.text.contains("Great Cat Spirit Statue"))
            .unwrap();
        assert!(objectives[statue].text.contains("renew it as needed"));
        let relics: Vec<_> = objectives
            .iter()
            .enumerate()
            .filter(|(_, s)| s.text.contains("Relic of the"))
            .collect();
        assert_eq!(relics.len(), 3, "{race}");
        assert!(
            relics.iter().all(|(at, _)| *at > statue),
            "{race}: blessing precedes the relics"
        );
        assert!(
            guide
                .route
                .steps
                .iter()
                .any(|s| s.quest == Some(reward) && s.kind == fg_route::export::StepKind::TurnIn)
        );
        let editor = Editor::open(&conn, &o, &req, None).unwrap();
        editor.save(&guide.plan, vec![]).unwrap();
        let at: Vec<_> = guide
            .plan
            .iter()
            .enumerate()
            .filter_map(|(at, s)| matches!(s,RouteStep::Objective{quest,..} if *quest==trial).then_some(at))
            .collect();
        let mut reordered = guide.plan.clone();
        reordered.swap(at[0], at[1]);
        let invalid = editor.simulate(&reordered, &Names::load(&conn, "enUS").unwrap());
        assert!(invalid.errors > 0, "{race}: a relic cannot precede the blessing");
        assert!(editor.save(&reordered, vec![]).is_err());
    }
}

#[test]
fn a_new_horde_skyborne_druid_finishes_cat_form_by_twenty_one() {
    let conn = database_of("forever");
    let o = overrides(Edition::Forever);
    let mut req = request(&json!([{"quest":98362,"min_level":20,"max_level":21}]));
    req.race = "skyborne_horde".into();
    req.class = "druid".into();
    req.from_level = 1;
    req.to_level = 22;
    req.required_class_quests = None;
    let guide = job::plan(&conn, &o, &req, &|_| {}).unwrap();
    let at = guide
        .plan
        .iter()
        .position(|s| matches!(s, RouteStep::TurnIn { quest: 98362 }))
        .unwrap();
    let report = Editor::open(&conn, &o, &req, None)
        .unwrap()
        .simulate(&guide.plan, &Names::load(&conn, "enUS").unwrap());
    assert_eq!(report.errors, 0);
    assert!((20..=21).contains(&report.steps[at - 1].level));
}

#[test]
fn trial_blessings_preserve_the_original_relic_objective_indices() {
    let conn = database_of("forever");
    let mut old = overrides(Edition::Forever);
    old.quest_overrides.iter_mut().for_each(|q| q.stealth_object = None);
    let mut req = druid_at_twenty();
    req.start = None;
    let before = job::prepare(&conn, &old, &req, &|_| {}).unwrap();
    let after = job::prepare(&conn, &overrides(Edition::Forever), &req, &|_| {}).unwrap();
    let original = &before.model.quests[before.model.index[&98404]].objectives;
    let current = &after.model.quests[after.model.index[&98404]].objectives;
    assert_eq!(current.len(), original.len() + 1);
    for (a, b) in original.iter().zip(current) {
        assert_eq!((a.loc.kind, a.loc.id, &a.text), (b.loc.kind, b.loc.id, &b.text));
    }
    assert_eq!(current.last().unwrap().loc.id, 673394);
}

#[test]
fn data_audits_reject_unknown_override_quests_and_prerequisites() {
    for edition in Edition::ALL {
        let conn = database_of(edition.key());
        let mut baseline = overrides(edition);
        // Only the graph audit is needed here, not a model for every race.
        baseline.races.clear();
        let checks = ["exclusive-prerequisites".to_owned()];
        fg_route::audit::audit(&conn, &baseline, &checks, &|_| {}).unwrap();
        for (id, pre) in [(21, 999_999_999), (999_999_999, 783)] {
            let mut o = baseline.clone();
            o.quest_overrides
                .push(serde_json::from_value(json!({"id":id,"pre_all":[pre]})).unwrap());
            let error = fg_route::audit::audit(&conn, &o, &checks, &|_| {}).err().unwrap();
            assert!(format!("{error:#}").contains("999999999"), "{error:#}");
        }
    }
}

#[test]
fn present_quest_corrections_reject_unknown_prerequisites() {
    for edition in Edition::ALL {
        let conn = database_of(edition.key());
        let mut o = overrides(edition);
        o.quest_overrides
            .push(serde_json::from_value(json!({"id":21,"pre_all":[999_999_999]})).unwrap());
        let error = job::prepare(&conn, &o, &request(&json!([])), &|_| {}).err().unwrap();
        assert!(
            format!("{error:#}").contains("references unknown quest 999999999"),
            "{error:#}"
        );
    }
}

#[test]
fn forever_call_of_fire_keeps_braziers_as_interactions() {
    let conn = database_of("forever");
    let o = overrides(Edition::Forever);
    let mut req = request(&json!([97257]));
    req.race = "skyborne_horde".into();
    req.class = "shaman".into();
    req.from_level = 10;
    req.to_level = 60;
    req.start = Some(StartState {
        level: 10,
        completed: vec![QuestId(97245)],
        ..StartState::default()
    });
    let p = job::prepare(&conn, &o, &req, &|_| {}).unwrap();
    let q = &p.model.quests[p.model.index[&97257]];
    assert_eq!(q.time_limit, Some(360.0));
    assert_eq!(q.objectives.len(), 2);
    for (o, (npc, slot)) in q.objectives.iter().zip([(268762, 1), (268679, 2)]) {
        assert_eq!((o.loc.id, o.kills, o.uses, o.slot), (npc, 0.0, 1.0, Some(slot)));
    }
    assert!(q.objectives[0].text.contains("ritual with Olariaan"));
    assert!(q.objectives[1].text.contains("Torch of Eternal Flame"));
    let lightning = &p.model.quests[p.model.index[&92550]];
    assert!(
        lightning
            .objectives
            .iter()
            .any(|o| o.loc.id == 251662 && (o.kills - 4.0).abs() < f64::EPSILON),
        "neutral combat objectives remain kills"
    );
    let mut stale = o;
    stale
        .quest_overrides
        .iter_mut()
        .find(|q| q.id == 97257)
        .unwrap()
        .interactions
        .as_mut()
        .unwrap()[0]
        .npc = 999_999_999;
    let error = job::prepare(&conn, &stale, &req, &|_| {}).err().unwrap();
    assert!(
        format!("{error:#}").contains("interaction target is not an NPC objective"),
        "{error:#}"
    );
}

#[test]
fn what_we_lost_buries_mementos_only_after_looting_them() {
    let conn = database_of("forever");
    let o = overrides(Edition::Forever);
    let mut req = request(&json!([94829]));
    req.from_level = 40;
    req.to_level = 41;
    let editor = Editor::open(&conn, &o, &req, None).unwrap();
    let names = Names::load(&conn, "enUS").unwrap();
    let accept = RouteStep::Accept { quest: 94829 };
    let collect = RouteStep::Objective {
        quest: 94829,
        objective: 0,
        farm: false,
        spot: None,
    };
    let bury = RouteStep::Objective {
        quest: 94829,
        objective: 1,
        farm: false,
        spot: None,
    };
    let turn_in = RouteStep::TurnIn { quest: 94829 };
    let direct = vec![accept.clone(), collect.clone(), bury.clone(), turn_in.clone()];
    // Saving Sunnyglade kills the same Twilight Raiders: its kills can supply the mementos
    // while both quests are accepted, without a separate collection stop for What We Lost.
    let shared = vec![
        accept.clone(),
        RouteStep::Accept { quest: 94877 },
        RouteStep::Objective {
            quest: 94877,
            objective: 0,
            farm: false,
            spot: None,
        },
        bury.clone(),
        turn_in.clone(),
    ];
    for route in [direct, shared] {
        let report = editor.simulate(&route, &names);
        assert_eq!(report.errors, 0, "{:?}", report.steps);
        editor.save(&route, vec![]).unwrap();
    }
    let before_loot = vec![accept, bury, collect, turn_in];
    let invalid = editor.simulate(&before_loot, &names);
    assert!(invalid.errors > 0, "burial cannot precede collecting the mementos");
    assert!(editor.save(&before_loot, vec![]).is_err());
}

#[test]
fn gnomeregan_calibration_is_finished_in_booty_bay() {
    use fg_route::export::StepKind;
    use fg_route::model::GuideObjective;
    let conn = database_of("forever");
    let ov = overrides(Edition::Forever);
    let mut req = request(&json!([]));
    req.race = "orc".into();
    req.from_level = 30;
    req.objectives = vec![GuideObjective::Quest(2843)];
    req.start = Some(StartState {
        level: 30,
        completed: vec![QuestId(2842)],
        position: Some(job::MapPos {
            map: 1434,
            x: 27.63,
            y: 77.55,
        }),
        ..StartState::default()
    });
    let result = job::plan(&conn, &ov, &req, &|_| {}).unwrap();
    assert!(!result.route.steps.iter().any(|s| s.kind == StepKind::Dungeon));
    let calibration = result
        .route
        .steps
        .iter()
        .find(|s| s.quest == Some(2843) && s.kind == StepKind::Objective)
        .unwrap();
    assert_eq!(calibration.zone_id, Some(33));
    assert!(!calibration.inside);
    assert!(calibration.text.contains("Wait for Scooty"));
    let turnin = result
        .route
        .steps
        .iter()
        .find(|s| s.quest == Some(2843) && s.kind == StepKind::TurnIn)
        .unwrap();
    assert_eq!(turnin.target.as_ref().unwrap().id, 7853);
    assert_eq!(turnin.zone_id, Some(33));
    let prepared = job::prepare(&conn, &ov, &req, &|_| {}).unwrap();
    assert!(
        prepared
            .world
            .link_quests
            .contains(&(2843, fg_route::world::LinkQuestState::TurnedIn)),
        "the real Horde world's gate must fit in the trip-cache key"
    );
    let links: Vec<_> = ov.links.iter().filter(|l| l.after_turnin == Some(2843)).collect();
    assert_eq!(links.len(), 1);
    assert_eq!(links[0].faction, Some(fg_route::faction::Faction::Horde));
    assert!(!links[0].one_way);
    assert_eq!((links[0].from.zone, links[0].to.zone), (33, 1));
    let editor = Editor::open(&conn, &ov, &req, None).unwrap();
    assert_eq!(editor.simulate(&result.plan, &Names::new("enUS")).errors, 0);
}

#[test]
fn gnomeregan_visit_uses_transponder_after_calibration_and_replays() {
    use fg_route::export::StepKind;
    use fg_route::model::GuideObjective;
    let conn = database_of("forever");
    let ov = overrides(Edition::Forever);
    let mut req = request(&json!([]));
    req.race = "orc".into();
    req.from_level = 30;
    req.objectives = vec![GuideObjective::Quest(2843), GuideObjective::Quest(2841)];
    req.start = Some(StartState {
        level: 30,
        completed: vec![QuestId(2842)],
        log: vec![job::LogQuest {
            id: QuestId(2841),
            complete: false,
            objectives: vec![],
        }],
        position: Some(job::MapPos {
            map: 1434,
            x: 27.63,
            y: 77.55,
        }),
        ..StartState::default()
    });
    let result = job::plan(&conn, &ov, &req, &|_| {}).unwrap();
    let steps = &result.route.steps;
    let unlock = steps
        .iter()
        .position(|s| s.kind == StepKind::TurnIn && s.quest == Some(2843))
        .unwrap();
    let teleport = steps
        .iter()
        .position(|s| s.kind == StepKind::Link && s.text.contains("Goblin Transponder"))
        .unwrap();
    let dungeon = steps
        .iter()
        .position(|s| s.kind == StepKind::Dungeon && s.target.as_ref().is_some_and(|t| t.id == 721))
        .unwrap();
    assert!(unlock < teleport && teleport < dungeon);
    assert!(
        !steps
            .iter()
            .any(|s| s.kind == StepKind::Accept && s.quest == Some(2841))
    );
    let editor = Editor::open(&conn, &ov, &req, None).unwrap();
    assert_eq!(editor.simulate(&result.plan, &Names::new("enUS")).errors, 0);
}

#[test]
fn held_gnomeregan_calibration_does_not_grant_the_teleporter() {
    use fg_route::export::StepKind;
    use fg_route::model::GuideObjective;
    let conn = database_of("forever");
    let ov = overrides(Edition::Forever);
    let mut req = request(&json!([]));
    req.race = "orc".into();
    req.from_level = 30;
    req.objectives = vec![GuideObjective::Quest(2841)];
    req.start = Some(StartState {
        level: 30,
        completed: vec![QuestId(2842)],
        log: vec![
            job::LogQuest {
                id: QuestId(2841),
                complete: false,
                objectives: vec![],
            },
            job::LogQuest {
                id: QuestId(2843),
                complete: false,
                objectives: vec![],
            },
        ],
        position: Some(job::MapPos {
            map: 1434,
            x: 27.63,
            y: 77.55,
        }),
        ..StartState::default()
    });
    let result = job::plan(&conn, &ov, &req, &|_| {}).unwrap();
    let mut unlocked = false;
    for step in &result.route.steps {
        if step.quest == Some(2843) && step.kind == StepKind::TurnIn {
            unlocked = true;
        }
        if step.kind == StepKind::Link && step.text.contains("Goblin Transponder") {
            assert!(unlocked, "a held or abandoned calibration grants no transponder");
        }
    }
}

#[test]
fn gnomeregan_group_unlock_waits_for_the_member_without_the_reward() {
    use fg_route::export::StepKind;
    use fg_route::model::GuideObjective;
    let conn = database_of("forever");
    let ov = overrides(Edition::Forever);
    let mut req = request(&json!([]));
    req.race = "orc".into();
    req.from_level = 30;
    req.objectives = vec![GuideObjective::Quest(2843), GuideObjective::Quest(2841)];
    let leader = StartState {
        name: "Leader".into(),
        race: 2,
        class: "WARRIOR".into(),
        faction: Some(fg_route::faction::Faction::Horde),
        level: 30,
        completed: vec![QuestId(2842), QuestId(2843)],
        log: vec![job::LogQuest {
            id: QuestId(2841),
            complete: false,
            objectives: vec![],
        }],
        position: Some(job::MapPos {
            map: 1434,
            x: 27.63,
            y: 77.55,
        }),
        ..StartState::default()
    };
    req.start = Some(leader.clone());
    req.mates = vec![StartState {
        name: "Partner".into(),
        completed: vec![QuestId(2842)],
        ..leader
    }];
    let result = job::plan(&conn, &ov, &req, &|_| {}).unwrap();
    let steps = &result.route.steps;
    let turnin = steps
        .iter()
        .position(|s| s.kind == StepKind::TurnIn && s.quest == Some(2843))
        .unwrap();
    let teleport = steps
        .iter()
        .position(|s| s.kind == StepKind::Link && s.text.contains("Goblin Transponder"))
        .unwrap();
    assert!(
        turnin < teleport,
        "the leader's reward alone cannot transport the party"
    );
    let editor = Editor::open(&conn, &ov, &req, None).unwrap();
    assert_eq!(editor.simulate(&result.plan, &Names::new("enUS")).errors, 0);
}

#[test]
fn forever_skyborne_hunters_keep_their_pet_unlock_chain() {
    let conn = database_of("forever");
    let o = overrides(Edition::Forever);
    for (race, race_id) in [("skyborne", 95), ("skyborne_horde", 96)] {
        let mut req = request(&json!([94978, 94979, 94013, 94050]));
        req.race = race.into();
        req.class = "hunter".into();
        req.from_level = 10;
        req.to_level = 20;
        req.required_class_quests = None;
        let prepared = job::prepare(&conn, &o, &req, &|_| {}).unwrap();
        for id in [94978, 94979, 94013, 94050] {
            let quest = &prepared.model.quests[prepared.model.index[&id]];
            assert!(quest.required, "{race}: quest {id}");
        }
        for (quest, spell) in [(94013, 1515), (94050, 5149)] {
            let bit = prepared.model.abilities.bit(spell).unwrap();
            assert_ne!(prepared.model.abilities.quest(quest) & bit, 0, "{race}: spell {spell}");
        }
        let choices = job::quest_choices(&conn, &o, race, "hunter", "94050", None).unwrap();
        assert_eq!(choices.iter().map(|q| q.id).collect::<Vec<_>>(), [94050]);

        let mut excluded = o.clone();
        excluded.params.excluded_quests.push(94013);
        req.required_quests.clear();
        req.objectives = vec![
            fg_route::model::GuideObjective::Quest(94978),
            fg_route::model::GuideObjective::Quest(94050),
        ];
        req.start = Some(StartState {
            race: race_id,
            class: "hunter".into(),
            level: 10,
            ..StartState::default()
        });
        let preview = job::objective_preview(&conn, &excluded, &req).unwrap();
        assert!(
            preview
                .excluded
                .iter()
                .any(|q| q.id == 94050 && q.reason.contains("94013")),
            "{race}: {:?}",
            preview.excluded
        );
    }
}

#[test]
fn forever_pet_unlock_correction_keeps_other_races_and_classes_out() {
    let conn = database_of("forever");
    let o = overrides(Edition::Forever);
    for (race, class) in [("orc", "hunter"), ("skyborne_horde", "warrior"), ("skyborne", "mage")] {
        let mut req = request(&json!([94050]));
        req.race = race.into();
        req.class = class.into();
        let error = job::prepare(&conn, &o, &req, &|_| {}).err().unwrap();
        assert!(
            format!("{error:#}").contains("race or class"),
            "{race} {class}: {error:#}"
        );
        assert!(
            job::quest_choices(&conn, &o, race, class, "94050", None)
                .unwrap()
                .is_empty()
        );
    }
}

#[test]
fn strange_pylons_keeps_live_objective_slots_and_remaining_visits() {
    use fg_route::export::StepKind;
    use fg_route::model::GuideObjective;
    let conn = database_of("forever");
    let ov = overrides(Edition::Forever);
    let mut req = request(&json!([]));
    req.race = "skyborne_horde".into();
    req.class = "shaman".into();
    req.from_level = 46;
    req.to_level = 46;
    req.objectives = vec![GuideObjective::Quest(92914)];
    req.start = Some(
        serde_json::from_value(json!({
            "level":46, "position":{"map":2652,"x":43.6,"y":34.8},
            "log":[{"id":92914,"complete":false,"objectives":[
                {"text":"Western pylon found","done":1,"need":1,"finished":true},
                {"text":"Eastern pylon found","done":0,"need":1,"finished":false},
                {"text":"Temple pylon found","done":0,"need":1,"finished":false}
            ]}]
        }))
        .unwrap(),
    );
    let p = job::prepare(&conn, &ov, &req, &|_| {}).unwrap();
    let q = &p.model.quests[p.model.index[&92914]];
    assert_eq!(q.objectives.len(), 3);
    for (i, name) in ["Western", "Eastern", "Temple"].iter().enumerate() {
        assert_eq!(q.objectives[i].slot, Some((i + 1) as u8));
        assert!(q.objectives[i].text.contains(name));
    }
    let out = job::plan(&conn, &ov, &req, &|_| {}).unwrap();
    let steps: Vec<_> = out.route.steps.iter().filter(|s| s.quest == Some(92914)).collect();
    let visits: Vec<_> = steps.iter().filter(|s| s.kind == StepKind::Objective).collect();
    assert_eq!(visits.len(), 2);
    assert!(visits.iter().any(|s| s.text.contains("Eastern")));
    assert!(visits.iter().any(|s| s.text.contains("Temple")));
    assert!(!visits.iter().any(|s| s.text.contains("Western")));
    for (name, x, y) in [("Eastern", 73.5, 23.0), ("Temple", 47.4, 77.7)] {
        let visit = visits.iter().find(|s| s.text.contains(name)).unwrap();
        let map = visit.map.as_ref().unwrap();
        assert_eq!(map.ui_map, 2652);
        assert!((map.x - x).abs() < 0.1 && (map.y - y).abs() < 0.1);
    }
    assert_eq!(steps.iter().filter(|s| s.kind == StepKind::TurnIn).count(), 1);
    assert_eq!(steps.last().unwrap().kind, StepKind::TurnIn);
}

#[test]
fn pylon_unlock_keeps_logged_collar_through_planning_and_editor_save() {
    use fg_route::{export::StepKind, model::GuideObjective};
    let conn = database_of("forever");
    let ov = overrides(Edition::Forever);
    for unlocked in [false, true] {
        let mut req = request(&json!([]));
        req.race = "skyborne_horde".into();
        req.class = "shaman".into();
        req.from_level = 47;
        req.to_level = 47;
        req.objectives = vec![GuideObjective::Quest(93568)];
        req.start = Some(
            serde_json::from_value(json!({
                "level":47, "position":{"map":2652,"x":47.46,"y":65.63},
                "completed": if unlocked {vec![92914,96010,96018,93016,93394]} else {vec![92914]},
                "log":[{"id":93568,"complete":true}, {"id":96010,"complete":true}]
            }))
            .unwrap(),
        );
        let out = job::plan(&conn, &ov, &req, &|_| {}).unwrap();
        let editor = Editor::open(&conn, &ov, &req, None).unwrap();
        let saved = editor.save(&out.plan, vec![]).unwrap();
        // The installed workaround had a rendered collar turn-in but no editable plan
        // step, and its hidden plan still abandoned the unsupported quest.
        let mut legacy = saved.clone();
        legacy.plan.retain(|s| !matches!(s, RouteStep::TurnIn { quest: 93568 }));
        legacy.plan.insert(0, RouteStep::Abandon { quest: 93568 });
        let (restored, rebuilt) = editor.steps(&legacy);
        assert!(rebuilt);
        assert_eq!(
            restored
                .iter()
                .filter(|s| matches!(s, RouteStep::TurnIn { quest: 93568 }))
                .count(),
            1
        );
        assert!(
            !restored
                .iter()
                .any(|s| matches!(s, RouteStep::Abandon { quest: 93568 }))
        );
        let migrated = editor.save(&restored, vec![]).unwrap();
        assert!(
            migrated
                .route
                .steps
                .iter()
                .any(|s| s.quest == Some(93568) && s.kind == StepKind::TurnIn)
        );
        // Intentionally removing the rendered step as well must stay removed.
        let mut removed = legacy.clone();
        removed.route.steps.retain(|s| s.quest != Some(93568));
        assert!(
            !editor
                .steps(&removed)
                .0
                .iter()
                .any(|s| matches!(s, RouteStep::TurnIn { quest: 93568 }))
        );
        let reopened: Vec<RouteStep> = serde_json::from_value(serde_json::to_value(&saved.plan).unwrap()).unwrap();
        let again = editor.save(&reopened, vec![]).unwrap();
        let steps = &again.route.steps;
        let collar = steps
            .iter()
            .position(|s| s.quest == Some(93568) && s.kind == StepKind::TurnIn)
            .unwrap();
        assert_eq!(steps[collar].target.as_ref().unwrap().id, 255385);
        assert!(
            !steps.iter().any(|s| s.quest == Some(93568)
                && matches!(s.kind, StepKind::Accept | StepKind::Abandon | StepKind::Objective))
        );
        if unlocked {
            assert!(!steps.iter().any(|s| s.quest == Some(93394)));
        } else {
            let ends: Vec<_> = [96010, 96018, 93016, 93394, 93568]
                .iter()
                .map(|id| {
                    steps
                        .iter()
                        .position(|s| s.quest == Some(*id) && s.kind == StepKind::TurnIn)
                        .unwrap()
                })
                .collect();
            assert!(ends.windows(2).all(|w| w[0] < w[1]));
            let slots: Vec<_> = steps
                .iter()
                .filter(|s| s.quest == Some(96018) && s.kind == StepKind::Objective)
                .map(|s| s.slot.unwrap())
                .collect();
            assert_eq!(slots.len(), 3);
            assert_eq!(slots[0], 1);
            let mut early = out.plan.clone();
            let i = early
                .iter()
                .position(|s| matches!(s, RouteStep::TurnIn { quest: 93568 }))
                .unwrap();
            let turnin = early.remove(i);
            early.insert(0, turnin);
            let report = editor.simulate(&early, &Names::new("enUS"));
            assert!(report.errors > 0);
            assert_eq!(report.steps[0].reason, Some("turn-in NPC not unlocked"));
            assert!(editor.save(&early, vec![]).is_err());
            for wrong in [1, 2] {
                let mut repairs = out.plan.clone();
                let objectives: Vec<_> = repairs
                    .iter()
                    .enumerate()
                    .filter_map(|(i, s)| matches!(s, RouteStep::Objective { quest: 96018, .. }).then_some(i))
                    .collect();
                repairs.swap(objectives[0], objectives[wrong]);
                assert!(editor.save(&repairs, vec![]).is_err());
            }
        }
    }
}

#[test]
fn pylon_collar_native_pickup_comes_from_prowler() {
    use fg_route::export::StepKind;
    let conn = database_of("forever");
    let ov = overrides(Edition::Forever);
    let mut req = request(&json!([]));
    req.race = "skyborne_horde".into();
    req.class = "shaman".into();
    req.from_level = 47;
    req.to_level = 47;
    req.objectives = vec![fg_route::model::GuideObjective::Quest(93568)];
    req.start = Some(
        serde_json::from_value(json!({
            "level":47, "position":{"map":2652,"x":47.46,"y":65.63},
            "completed":[92914,96010,96018,93016,93394]
        }))
        .unwrap(),
    );
    let prepared = job::prepare(&conn, &ov, &req, &|_| {}).unwrap();
    let q = &prepared.model.quests[prepared.model.index[&93568]];
    assert!(!q.log_only);
    assert!(
        q.starts
            .iter()
            .any(|l| l.kind == fg_route::model::EntityKind::Item && l.id == 259461)
    );
    assert_eq!(q.start_mob.as_ref().map(|m| m.0), Some(255207));
    assert!(q.start_kills > 0.0);
    assert!(q.objectives.is_empty(), "the starting collar must not be farmed twice");
    assert_eq!(q.turn_in_after, [93394]);
    let out = job::plan(&conn, &ov, &req, &|_| {}).unwrap();
    let pickups: Vec<_> = out
        .route
        .steps
        .iter()
        .filter(|s| s.quest == Some(93568) && s.kind == StepKind::Accept)
        .collect();
    assert_eq!(pickups.len(), 1);
    assert_eq!(pickups[0].target.as_ref().unwrap().id, 259461);
    assert!(pickups[0].mob_ids.contains(&255207));
    assert!(out.route.steps.iter().any(|s| s.quest == Some(93568)
        && s.kind == StepKind::TurnIn
        && s.target.as_ref().is_some_and(|t| t.id == 255385)));
    // A rendered turn-in alone does not authorize recovery without saved-log evidence.
    let editor = Editor::from_prepared(prepared);
    let mut removed = editor.save(&out.plan, vec![]).unwrap();
    removed
        .plan
        .retain(|s| !matches!(s, RouteStep::TurnIn { quest: 93568 }));
    assert!(
        !editor
            .steps(&removed)
            .0
            .iter()
            .any(|s| matches!(s, RouteStep::TurnIn { quest: 93568 }))
    );
}

fn database_without_collar_pickup() -> (rusqlite::Connection, Overrides) {
    // Preserve the missing-source regression after the bundled data gains a real pickup.
    let mut source = database_of("forever");
    let data = source.serialize(rusqlite::MAIN_DB).unwrap();
    let mut conn = rusqlite::Connection::open_in_memory().unwrap();
    conn.deserialize_read_exact(rusqlite::MAIN_DB, &*data, data.len(), false)
        .unwrap();
    conn.execute("DELETE FROM m_quest_relation WHERE quest_id=93568 AND role='start'", [])
        .unwrap();
    let mut ov = overrides(Edition::Forever);
    for q in ov.quest_overrides.iter_mut().filter(|q| q.id == 93568) {
        q.start_item = None;
    }
    (conn, ov)
}

#[test]
fn pylon_collar_missing_pickup_is_not_invented_for_a_fresh_character() {
    let (conn, ov) = database_without_collar_pickup();
    let mut req = request(&json!([93568]));
    req.race = "skyborne_horde".into();
    req.class = "shaman".into();
    req.from_level = 47;
    req.to_level = 48;
    let error = job::prepare(&conn, &ov, &req, &|_| {}).err().unwrap();
    assert!(format!("{error:#}").contains("no reachable quest giver"));
}

#[test]
fn pylon_temple_quest_access_is_covered_by_pickup_or_turnin_dependencies() {
    let conn = database_of("forever");
    let ov = overrides(Edition::Forever);
    // Actual temple quest NPCs; Mordent is outside, Kirandis receives the unlock itself.
    let ids:Vec<i64>=conn.prepare("SELECT DISTINCT quest_id FROM m_quest_relation WHERE entity_type='npc' AND entity_id IN (254578,254656,254717,255385,255486)").unwrap().query_map([],|r|r.get(0)).unwrap().collect::<Result<_,_>>().unwrap();
    assert!(ids.contains(&93568) && ids.contains(&93594));
    for id in ids.into_iter().filter(|id| *id != 93394) {
        let ancestors:Vec<i64>=conn.prepare("WITH RECURSIVE deps(id) AS (SELECT other_id FROM m_quest_link WHERE quest_id=?1 AND kind IN ('pre_all','pre_any') UNION SELECT l.other_id FROM m_quest_link l JOIN deps d ON l.quest_id=d.id WHERE l.kind IN ('pre_all','pre_any')) SELECT id FROM deps").unwrap().query_map([id],|r|r.get(0)).unwrap().collect::<Result<_,_>>().unwrap();
        let turnin = ov
            .quest_overrides
            .iter()
            .filter(|q| q.id == id)
            .any(|q| q.turn_in_after.as_ref().is_some_and(|p| p.contains(&93394)));
        assert!(
            ancestors.contains(&93394) || turnin,
            "Temple quest {id} has no unlock dependency"
        );
    }
}

#[test]
fn pylon_collar_log_evidence_cannot_authorize_reaccepting_after_abandon() {
    let (conn, ov) = database_without_collar_pickup();
    let mut req = request(&json!([]));
    req.race = "skyborne_horde".into();
    req.class = "shaman".into();
    req.from_level = 47;
    req.to_level = 48;
    req.start = Some(
        serde_json::from_value(json!({"level":47,"completed":[93394],"log":[{"id":93568,"complete":true}]})).unwrap(),
    );
    let ed = Editor::open(&conn, &ov, &req, None).unwrap();
    let plan: Vec<RouteStep> =
        serde_json::from_value(json!([{"kind":"abandon","quest":93568},{"kind":"accept","quest":93568}])).unwrap();
    assert!(ed.simulate(&plan, &Names::new("enUS")).errors > 0);
}

#[test]
fn unstable_magic_requires_real_mote_collection_and_survives_editor_save() {
    use fg_route::{export::StepKind, model::GuideObjective};
    let conn = database_of("forever");
    let ov = overrides(Edition::Forever);
    for (id, race) in [(98477, "skyborne_horde"), (96603, "human")] {
        for complete in [false, true] {
            let mut req = request(&json!([]));
            req.race = race.into();
            req.class = "warrior".into();
            req.from_level = 60;
            req.to_level = 60;
            req.objectives = vec![GuideObjective::Quest(id)];
            req.start = Some(
                serde_json::from_value(json!({
                    "level":60, "position":{"map":1412,"x":33.5,"y":22.7},
                    "log":[{"id":id,"complete":complete}]
                }))
                .unwrap(),
            );
            let prepared = job::prepare(&conn, &ov, &req, &|_| {}).unwrap();
            let quest = &prepared.model.quests[prepared.model.index[&id]];
            let mote = quest.objectives.iter().find(|o| o.loc.id == 274964).unwrap();
            assert!(mote.stock.is_none(), "motes are not generic common loot");
            assert!(
                mote.credit.is_empty(),
                "unrelated kills cannot assume an active collection buff"
            );
            assert!(mote.auction.is_empty(), "motes are soulbound");
            assert!(mote.kills > 0.0 && !mote.mobs.is_empty());
            assert_eq!(mote.count, 10.0);
            assert!(mote.text.contains("renew the buff"));
            assert!(mote.text.contains(if id == 98477 {
                "Elemental Attractor"
            } else {
                "Arcane Censer"
            }));
            let out = job::plan(&conn, &ov, &req, &|_| {}).unwrap();
            let editor = Editor::open(&conn, &ov, &req, None).unwrap();
            let saved = editor.save(&out.plan, out.notes.clone()).unwrap();
            let again = editor.save(&saved.plan, saved.notes.clone()).unwrap();
            assert_eq!(editor.simulate(&again.plan, &Names::new("enUS")).errors, 0);
            let steps = &again.route.steps;
            let turnin = steps
                .iter()
                .position(|s| s.quest == Some(id) && s.kind == StepKind::TurnIn)
                .unwrap();
            let collect = steps.iter().position(|s| {
                s.quest == Some(id) && s.kind == StepKind::Objective && s.text.contains("Mote of Unstable Magic")
            });
            if complete {
                assert!(collect.is_none());
            } else {
                assert!(collect.unwrap() < turnin);
            }
        }
    }
}

#[test]
fn ungoro_soil_requires_collection_without_torwas_pouch() {
    use fg_route::{export::StepKind, model::GuideObjective};
    let conn = database_of("forever");
    let ov = overrides(Edition::Forever);
    for (id, race) in [(3761, "skyborne_horde"), (3764, "human")] {
        for complete in [false, true] {
            let mut req = request(&json!([]));
            req.race = race.into();
            req.from_level = 60;
            req.to_level = 60;
            req.objectives = vec![GuideObjective::Quest(id)];
            req.start = Some(
                serde_json::from_value(json!({
                    "level":60,"position":{"map":1456,"x":76.6,"y":23.22},
                    "log":[{"id":id,"complete":complete}]
                }))
                .unwrap(),
            );
            let p = job::prepare(&conn, &ov, &req, &|_| {}).unwrap();
            let q = &p.model.quests[p.model.index[&id]];
            let soil = q.objectives.iter().find(|o| o.loc.id == 11018).unwrap();
            assert_eq!(soil.count, 20.0);
            assert_eq!(soil.loc.zone, 490);
            assert!(soil.uses > 0.0 || soil.kills > 0.0);
            assert!(soil.stock.is_none());
            let out = job::plan(&conn, &ov, &req, &|_| {}).unwrap();
            let ed = Editor::open(&conn, &ov, &req, None).unwrap();
            let saved = ed.save(&out.plan, out.notes.clone()).unwrap();
            let saved = ed.save(&saved.plan, saved.notes.clone()).unwrap();
            let steps = &saved.route.steps;
            assert!(
                !steps.iter().any(|s| s.quest == Some(4292)),
                "soil must not require the bait quest"
            );
            let turnin = steps
                .iter()
                .position(|s| s.quest == Some(id) && s.kind == StepKind::TurnIn)
                .unwrap();
            let collect = steps.iter().position(|s| {
                s.quest == Some(id) && s.kind == StepKind::Objective && s.target.as_ref().is_some_and(|t| t.id == 11018)
            });
            if complete {
                assert!(collect.is_none());
            } else {
                assert!(collect.unwrap() < turnin);
            }
        }
    }
}

#[test]
fn plucky_johnson_dialogue_survives_planning_editor_and_addon_export() {
    use fg_route::{export::StepKind, model::GuideObjective};
    let conn = database_of("forever");
    let ov = overrides(Edition::Forever);
    for (accepted, complete) in [(false, false), (true, false), (true, true)] {
        let mut req = request(&json!([]));
        req.race = "orc".into();
        req.class = "mage".into();
        req.from_level = 35;
        req.to_level = 35;
        req.objectives = vec![GuideObjective::Quest(1950)];
        req.start = Some(
            serde_json::from_value(json!({
                "level":35, "completed":[1949],
                "position":{"map":1441,"x":78.3,"y":75.7},
                "log": if accepted {json!([{"id":1950,"complete":complete}])} else {json!([])}
            }))
            .unwrap(),
        );
        let prepared = job::prepare(&conn, &ov, &req, &|_| {}).unwrap();
        let quest = &prepared.model.quests[prepared.model.index[&1950]];
        assert_eq!(quest.objectives.len(), 1);
        let talk = &quest.objectives[0];
        assert_eq!(talk.loc.id, 6626);
        assert_eq!(talk.count, 1.0);
        assert_eq!(talk.kills, 0.0);
        assert!(talk.credit.is_empty() && talk.mobs.is_empty());
        let out = job::plan(&conn, &ov, &req, &|_| {}).unwrap();
        let editor = Editor::open(&conn, &ov, &req, None).unwrap();
        let saved = editor.save(&out.plan, out.notes.clone()).unwrap();
        let again = editor.save(&saved.plan, saved.notes.clone()).unwrap();
        assert_eq!(editor.simulate(&again.plan, &Names::new("enUS")).errors, 0);
        let steps = &again.route.steps;
        assert_eq!(
            steps
                .iter()
                .filter(|s| s.quest == Some(1950) && s.kind == StepKind::Accept)
                .count(),
            usize::from(!accepted)
        );
        let objectives: Vec<_> = steps
            .iter()
            .filter(|s| s.quest == Some(1950) && s.kind == StepKind::Objective)
            .collect();
        assert_eq!(objectives.len(), usize::from(!complete));
        if let Some(step) = objectives.first() {
            assert_eq!(step.slot, Some(1));
            assert_eq!(step.target.as_ref().unwrap().id, 6626);
            assert!(step.text.contains("/beckon") && step.text.contains("secret phrase"));
            assert!(!step.text.contains("Kill") && step.mob_ids.is_empty());
            assert!(
                step.time
                    < steps
                        .iter()
                        .find(|s| s.quest == Some(1950) && s.kind == StepKind::TurnIn)
                        .unwrap()
                        .time
            );
        }
        let lua = job::guides_lua(&conn, &ov, Edition::Forever, vec![(again.route.clone(), 1, 1)]).unwrap();
        assert_eq!(lua.contains("/beckon"), !complete);
        assert!(!lua.contains("Kill \"Plucky\" Johnson"));
        if accepted && !complete {
            let premature: Vec<RouteStep> = serde_json::from_value(json!([{"kind":"turn_in","quest":1950}])).unwrap();
            assert!(editor.simulate(&premature, &Names::new("enUS")).errors > 0);
        }
    }
}

#[test]
fn ever_after_meets_the_traveler_inside_blackrock_depths() {
    use fg_route::export::StepKind;
    use fg_route::model::GuideObjective;
    let conn = database_of("forever");
    let ov = overrides(Edition::Forever);
    let mut req = request(&json!([]));
    req.race = "orc".into();
    req.from_level = 52;
    req.to_level = 60;
    req.objectives = vec![GuideObjective::Quest(82062)];
    req.start = Some(StartState {
        name: "Tester".into(),
        level: 52,
        race: 2,
        class: "WARRIOR".into(),
        position: Some(job::MapPos {
            map: 1428,
            x: 27.54,
            y: 33.9,
        }),
        ..StartState::default()
    });
    let ed = Editor::open(&conn, &ov, &req, None).unwrap();
    let actions = [
        RouteStep::Dungeon { dungeon: 1584 },
        RouteStep::Accept { quest: 82062 },
        RouteStep::TurnIn { quest: 82062 },
    ];
    let out = ed.save(&actions, vec![]).unwrap();
    let steps = &out.route.steps;
    let visits: Vec<_> = steps.iter().filter(|s| s.kind == StepKind::Dungeon).collect();
    assert_eq!(visits.len(), 1);
    assert_eq!(visits[0].target.as_ref().unwrap().id, 1584);
    let meetings: Vec<_> = steps.iter().filter(|s| s.quest == Some(82062)).collect();
    assert_eq!(meetings.len(), 2);
    assert_eq!(meetings[0].kind, StepKind::Accept);
    assert_eq!(meetings[1].kind, StepKind::TurnIn);
    for step in meetings {
        assert!(step.inside);
        assert_eq!(step.zone.as_deref(), Some("Blackrock Depths"));
        assert!(step.text.contains("Rugged Traveler"));
    }
    // A plan saved before this correction has only the two outdoor actions.
    // Replaying it must automatically enter BRD before either one.
    let migrated = ed.save(&actions[1..], vec![]).unwrap();
    let ordered: Vec<_> = migrated
        .route
        .steps
        .iter()
        .filter(|s| s.kind == StepKind::Dungeon || s.quest == Some(82062))
        .map(|s| (s.kind, s.inside))
        .collect();
    assert_eq!(
        ordered,
        [
            (StepKind::Dungeon, false),
            (StepKind::Accept, true),
            (StepKind::TurnIn, true)
        ]
    );
}

#[test]
fn forever_triage_keeps_patients_with_the_correct_faction_doctor() {
    use fg_route::export::StepKind;
    let conn = database_of("forever");
    let ov = overrides(Edition::Forever);
    for (race, race_id, quest, map, x, y) in [
        ("troll", 8, 6622, 1417, 73.41, 36.89),
        ("human", 1, 6624, 1445, 67.79, 49.06),
    ] {
        let mut req = request(&json!([quest]));
        req.race = race.into();
        req.from_level = 45;
        req.to_level = 60;
        req.professions = serde_json::from_value(json!([{"key":"first_aid", "target":300}])).unwrap();
        req.start = Some(
            serde_json::from_value(json!({
                "name":"Tester", "race":race_id, "class":"WARRIOR", "level":45,
                "position":{"map":map,"x":x,"y":y},
                "professions":[{"line":129,"rank":225,"cap":225}]
            }))
            .unwrap(),
        );
        let ed = Editor::open(&conn, &ov, &req, None).unwrap();
        let actions = [
            RouteStep::Accept { quest },
            RouteStep::Objective {
                quest,
                objective: 0,
                farm: false,
                spot: Some(0),
            },
            RouteStep::TurnIn { quest },
        ];
        let out = ed.save(&actions, vec![]).unwrap();
        let steps: Vec<_> = out.route.steps.iter().filter(|s| s.quest == Some(quest)).collect();
        assert_eq!(steps.len(), 3);
        assert_eq!(steps[1].kind, StepKind::Objective);
        assert!(steps[1].text.contains("15 Patients Saved!"));
        for step in steps {
            let pos = step.map.as_ref().unwrap();
            assert_eq!(pos.ui_map, map);
            assert!((pos.x - x).abs() < 1.0 && (pos.y - y).abs() < 1.0);
        }
    }
}

#[test]
fn bark_bite_uses_the_poultice_through_editor_save_and_export() {
    use fg_route::{export::StepKind, model::GuideObjective};
    let conn = database_of("forever");
    let ov = overrides(Edition::Forever);
    let mut req = request(&json!([]));
    req.race = "skyborne_horde".into();
    req.class = "shaman".into();
    req.from_level = 56;
    req.to_level = 56;
    req.objectives = vec![GuideObjective::Quest(91770)];
    req.start = Some(
        serde_json::from_value(json!({
            "level":56, "completed":[91754,91755],
            "position":{"map":2482,"x":54.12,"y":84.2}
        }))
        .unwrap(),
    );
    let out = job::plan(&conn, &ov, &req, &|_| {}).unwrap();
    let editor = Editor::open(&conn, &ov, &req, None).unwrap();
    let saved = editor.save(&out.plan, out.notes.clone()).unwrap();
    for route in [&out.route, &saved.route] {
        let mut steps = route.steps.iter().filter(|s| s.quest == Some(91770));
        assert_eq!(steps.next().unwrap().kind, StepKind::Accept);
        let use_item = steps.next().unwrap();
        assert_eq!(use_item.kind, StepKind::Objective);
        assert_eq!(use_item.slot, Some(1));
        assert_eq!(use_item.target.as_ref().unwrap().id, 248366);
        assert!(use_item.text.contains("Use the Herbal Soil Poultice on Fraxinus"));
        assert_eq!(use_item.mob_ids, [] as [i64; 0]);
        assert_eq!(steps.next().unwrap().kind, StepKind::TurnIn);
    }
    let lua = job::guides_lua(&conn, &ov, Edition::Forever, vec![(saved.route, 1, 1)]).unwrap();
    assert!(lua.contains("Use the Herbal Soil Poultice on Fraxinus"));
    assert!(!lua.contains("Kill Fraxinus"));
}

#[test]
fn forever_chillwind_contacts_are_alliance_only() {
    let conn = database_of("forever");
    let ov = overrides(Edition::Forever);
    for race in ["skyborne_horde", "orc", "human", "skyborne"] {
        let mut req = request(&json!([]));
        req.race = race.into();
        req.from_level = 54;
        req.to_level = 60;
        let alliance = matches!(race, "human" | "skyborne");
        let position = if alliance {
            json!({"map":1422,"x":42.97,"y":83.55})
        } else {
            json!({"map":1420,"x":83.19,"y":68.45})
        };
        req.start = Some(serde_json::from_value(json!({"level":54, "position":position})).unwrap());
        let prepared = job::prepare(&conn, &ov, &req, &|_| {}).unwrap();
        let model = &prepared.model;
        assert_eq!(model.index.contains_key(&5401), alliance, "{race}");
        assert_eq!(model.vendors.iter().any(|v| v.id == 10857), alliance, "{race}");
        for id in [5401, 5402, 5403, 5404, 92842] {
            let choices = job::quest_choices(&conn, &ov, race, "warrior", &id.to_string(), None).unwrap();
            assert_eq!(choices.iter().any(|q| q.id == id), alliance, "{race} quest {id}");
        }
        if !alliance {
            assert!(model.vendors.iter().any(|v| v.id == 10856));
            assert!(model.index.contains_key(&5503));
        }
        let (quest, officer, vendor) = if alliance {
            (5401, 10840, 10857)
        } else {
            (5405, 10839, 10856)
        };
        let editor = Editor::open(&conn, &ov, &req, None).unwrap();
        let steps = [
            RouteStep::Accept { quest },
            RouteStep::TurnIn { quest },
            RouteStep::Sell { vendor },
        ];
        let replay = editor.simulate(&steps, &Names::default());
        for s in &replay.steps {
            assert_ne!(s.status, "error", "{race}: {:?}", s.reason);
        }
        let saved = editor.save(&steps, vec![]).unwrap();
        let targets: Vec<_> = saved
            .route
            .steps
            .iter()
            .filter_map(|s| s.target.as_ref().map(|t| t.id))
            .collect();
        assert_eq!(targets, [officer, officer, vendor]);
        let places = job::places(&conn, &prepared.world, Edition::Forever, &Names::default()).unwrap();
        assert!(places.iter().any(|p| p.npc == 10857 && p.factions == "A"));
        assert!(!places.iter().any(|p| p.npc == 10857 && p.factions.contains('H')));
    }
}

#[test]
fn secure_the_mountain_finds_cornelius_in_the_grizzled_den() {
    use fg_route::{export::StepKind, model::GuideObjective};
    let conn = database_of("forever");
    let ov = overrides(Edition::Forever);
    let mut req = request(&json!([]));
    req.race = "gnome".into();
    req.class = "rogue".into();
    req.from_level = 7;
    req.to_level = 7;
    req.objectives = vec![GuideObjective::Quest(98319)];
    req.start = Some(
        serde_json::from_value(json!({
            "level":7, "completed":[98322], "log":[{"id":98319,"complete":false}],
            "position":{"map":1426,"x":44.1,"y":57.07}
        }))
        .unwrap(),
    );
    let out = job::plan(&conn, &ov, &req, &|_| {}).unwrap();
    let editor = Editor::open(&conn, &ov, &req, None).unwrap();
    let saved = editor.save(&out.plan, out.notes.clone()).unwrap();
    for route in [&out.route, &saved.route] {
        let mut steps = route.steps.iter().filter(|s| s.quest == Some(98319));
        let find = steps.next().unwrap();
        assert_eq!(find.kind, StepKind::Objective);
        assert_eq!(find.slot, Some(1));
        assert!(find.text.contains("Find Mountaineer Cornelius in the Grizzled Den"));
        let pin = find.map.as_ref().unwrap();
        assert_eq!(pin.ui_map, 1426);
        assert!((pin.x - 42.9).abs() < 0.3 && (pin.y - 49.6).abs() < 0.3);
        assert_eq!(steps.next().unwrap().kind, StepKind::TurnIn);
        assert!(steps.next().is_none());
    }
}
