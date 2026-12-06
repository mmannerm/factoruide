use super::*;
use crate::testing::{At, Obj, Q, Scenario};

fn scenario(level: i64, mob: i64) -> Prepared {
    Scenario::new()
        .levels(level, level + 1)
        .quest(
            Q::new(900, "Flanks")
                .level(level)
                .kill("Crocolisk", mob, 8, 1, 50.0, 50.0),
        )
        .build()
}

#[test]
fn optional_combat_uses_mob_level_not_quest_level() {
    for (level, mob, allowed) in [
        (1, 1, true),
        (5, 1, true),
        (46, 36, false),
        (46, 39, false),
        (46, 40, false),
        (46, 41, true),
        (20, 14, false),
        (20, 15, true),
        (8, 2, false),
        (8, 3, false),
        (8, 4, false),
        (8, 5, true),
    ] {
        let p = scenario(level, mob);
        let planner = planner(&p);
        let s = planner.sim().initial_state();
        assert_eq!(
            planner.availability().can_accept(&s, 0),
            allowed,
            "character {level}, mob {mob}"
        );
    }
}

#[test]
fn alternative_item_source_avoids_low_mobs_even_when_they_are_closer() {
    let mut p = scenario(46, 39);
    let o = &mut p.model.quests[0].objectives[0];
    o.item = true;
    let mut alt = o.clone();
    alt.mob_level = 42.0;
    alt.loc.pos.x += 1000.0;
    o.alts.push(alt);
    let planner = planner(&p);
    let mut s = planner.sim().initial_state();
    assert!(planner.availability().can_accept(&s, 0));
    assert_eq!(planner.sim().spot(&s, 0, 0).mob_level, 42.0);
    s.spot = Some((0, 0, 0));
    assert_eq!(planner.sim().spot(&s, 0, 0).mob_level, 42.0);
}

#[test]
fn ready_objectives_are_retained_but_unfinished_outleveled_combat_is_abandoned() {
    let p = scenario(46, 41);
    let planner = planner(&p);
    let sim = planner.sim();
    let mut s = sim.initial_state();
    s.accepted.set(0, true);
    s.log = 1;
    s.level = 47;
    assert!(!sim.availability().valid(&s, Stop::quest(0, Kind::Objective(0))));
    let mut ready = s.clone();
    ready.objectives[0] = 1;
    sim.abandon_hopeless(&mut ready, &mut |_, _| {});
    assert!(sim.availability().valid(&ready, Stop::quest(0, Kind::TurnIn)));
    sim.abandon_hopeless(&mut s, &mut |_, _| {});
    assert!(!s.accepted[0]);
    assert_eq!(s.log, 0);
}

#[test]
fn explicit_replay_and_completionist_opt_out_preserve_old_guides() {
    let mut p = scenario(46, 39);
    let route = [
        Stop::quest(0, Kind::Accept),
        Stop::quest(0, Kind::Objective(0)),
        Stop::quest(0, Kind::TurnIn),
    ];
    assert!(planner(&p).simulate(&route, None).is_none());
    let mut old = planner(&p);
    old.mode = crate::plan::Mode::Replay;
    assert!(old.simulate(&route, None).is_some());
    p.params.keep_gray = true;
    assert!(planner(&p).simulate(&route, None).is_some());
}

#[test]
fn mandatory_dungeon_chains_keep_low_level_prerequisite_combat() {
    let p = Scenario::new()
        .levels(46, 47)
        .dungeon("Required dungeon", 1, 50.0, 50.0)
        .quest(
            Q::new(900, "Outside prerequisite")
                .level(46)
                .kill("Low mob", 39, 8, 1, 50.0, 50.0),
        )
        .quest(
            Q::new(901, "Dungeon quest").level(46).after(&[900]).objective(
                Obj::kill(
                    "Boss",
                    46,
                    1,
                    At {
                        zone: 1,
                        x: 50.0,
                        y: 50.0,
                    },
                )
                .inside(0),
            ),
        )
        .required(901)
        .build();
    assert!(p.model.quests[0].mandatory);
    assert!(p.model.quests[1].mandatory);
    let plan = planner(&p);
    let s = plan.sim().initial_state();
    assert!(plan.availability().can_accept(&s, 0));
    assert!(plan.availability().enterable(&s, 0));
}

#[test]
fn noncombat_and_unknown_mob_levels_are_not_rejected() {
    for (kills, level) in [(0.0, 1.0), (8.0, 0.0)] {
        let mut p = scenario(46, 39);
        p.model.quests[0].objectives[0].kills = kills;
        p.model.quests[0].objectives[0].mob_level = level;
        let plan = planner(&p);
        assert!(plan.availability().can_accept(&plan.sim().initial_state(), 0));
    }
}

#[test]
fn low_level_drop_starters_are_rejected_only_before_acquisition() {
    let mut p = scenario(46, 46);
    p.model.quests[0].start_kills = 10.0;
    p.model.quests[0].start_mob_level = 39.0;
    let plan = planner(&p);
    let mut s = plan.sim().initial_state();
    assert!(!plan.availability().can_accept(&s, 0));
    s.accepted.set(0, true);
    s.log = 1;
    assert!(plan.availability().valid(&s, Stop::quest(0, Kind::Objective(0))));
}

#[test]
fn optional_dungeon_quests_survive_when_the_dungeon_is_still_eligible() {
    let p = Scenario::new()
        .levels(46, 48)
        .dungeon("Dungeon", 1, 50.0, 50.0)
        .quest(
            Q::new(900, "Dungeon drop").level(46).objective(
                Obj::kill(
                    "Low dungeon mob",
                    39,
                    8,
                    At {
                        zone: 1,
                        x: 50.0,
                        y: 50.0,
                    },
                )
                .inside(0),
            ),
        )
        .build();
    assert!(!p.model.quests[0].mandatory);
    let plan = planner(&p);
    let sim = plan.sim();
    let mut s = sim.initial_state();
    assert!(sim.availability().can_accept(&s, 0));
    s.accepted.set(0, true);
    s.log = 1;
    s.level = 47;
    sim.abandon_hopeless(&mut s, &mut |_, _| {});
    assert!(s.accepted[0]);
    assert_eq!(s.log, 1);
}

#[test]
fn saved_editor_guides_keep_explicit_low_level_combat() {
    use crate::job::{Editor, RouteStep};
    let ed = Editor::from_prepared(scenario(46, 39));
    let steps = [
        RouteStep::Accept { quest: 900 },
        RouteStep::Objective {
            quest: 900,
            objective: 0,
            farm: false,
            spot: None,
        },
        RouteStep::TurnIn { quest: 900 },
    ];
    let saved = ed.save(&steps, vec![]).expect("old guide remains editable");
    let (steps, _) = ed.steps(&saved);
    let reopened = ed.save(&steps, vec![]).expect("saved guide reopens");
    assert!(
        reopened
            .route
            .steps
            .iter()
            .any(|s| s.kind == crate::export::StepKind::Objective && s.quest == Some(900))
    );
}

#[test]
fn transport_unlock_prerequisites_remain_available_without_becoming_mandatory() {
    let mut p = Scenario::new()
        .levels(46, 47)
        .quest(
            Q::new(900, "Unlock prerequisite")
                .level(46)
                .kill("Low mob", 39, 8, 1, 50.0, 50.0),
        )
        .quest(Q::new(901, "Portal quest").level(46).after(&[900]))
        .quest(Q::new(902, "Unrelated").level(46).kill("Low mob", 39, 8, 1, 50.0, 50.0))
        .build();
    p.world.link_quests.push((901, crate::world::LinkQuestState::Taken));
    let plan = planner(&p);
    let s = plan.sim().initial_state();
    assert!(!p.model.quests[0].mandatory);
    assert!(plan.availability().can_accept(&s, 0));
    assert!(!plan.availability().can_accept(&s, 2));
}

#[test]
fn required_materials_prefer_reachable_non_low_sources_without_blocking_the_quest() {
    let mut p = scenario(46, 39);
    p.model.quests[0].mandatory = true;
    let o = &mut p.model.quests[0].objectives[0];
    let mut alt = o.clone();
    alt.mob_level = 42.0;
    alt.loc.pos.x += 1000.0;
    o.alts.push(alt);
    let plan = planner(&p);
    let mut s = plan.sim().initial_state();
    s.spot = Some((0, 0, 0));
    assert!(plan.availability().can_accept(&s, 0));
    assert_eq!(plan.sim().spot(&s, 0, 0).mob_level, 42.0);
    drop(plan);
    p.model.quests[0].objectives[0].alts.clear();
    let plan = planner(&p);
    assert!(plan.availability().can_accept(&plan.sim().initial_state(), 0));
    assert_eq!(plan.sim().spot(&plan.sim().initial_state(), 0, 0).mob_level, 39.0);
}
