//! Where the guide has the character grind: planned grinds and checkpoints are moved back to the
//! last place of the route where mobs of its level live (a city has none), as an XP target
//! there, rather than a trip to grind and back.

use super::types::{Checkpoint, Step, StepKind};
use super::writer::StepWriter;
use crate::world::Pos;

/// A step is a place to grind when this many mobs of the character's level live within
/// `RADIUS` yards of it.
const RADIUS: f64 = 250.0;
const MIN_MOBS: usize = 8;
/// Between checkpoints, every level has its own step too, letting the character be this share
/// of a level behind the route before it asks to grind.
const LEVEL_SLACK: f64 = 0.1;

/// Steps of the guide with the XP the route has after each one (in its level).
pub(super) struct Guide<'s> {
    pub(super) steps: &'s mut Vec<Step>,
    pub(super) xps: &'s mut Vec<i64>,
    pub(super) checkpoints: &'s mut Vec<Checkpoint>,
}

impl Guide<'_> {
    fn insert(&mut self, at: usize, step: Step, xp: i64) {
        self.steps.insert(at, step);
        self.xps.insert(at, xp);
        for c in self.checkpoints.iter_mut().filter(|c| c.step >= at) {
            c.step += 1;
        }
    }

    fn remove(&mut self, at: usize) {
        self.steps.remove(at);
        self.xps.remove(at);
        for c in self.checkpoints.iter_mut().filter(|c| c.step > at) {
            c.step -= 1;
        }
    }

    /// First step after the last grind before `at`: grinds are not moved past another one.
    fn floor(&self, at: usize) -> usize {
        self.steps[..at]
            .iter()
            .rposition(|s| s.kind == StepKind::Grind)
            .map_or(0, |k| k + 1)
    }
}

/// Planned grinds and checkpoints placed where mobs of the character's level live, and a step at
/// every other level.
pub(super) fn place(writer: &StepWriter<'_>, guide: &mut Guide<'_>) {
    move_grinds(writer, guide);
    let checkpoints: Vec<i64> = guide.checkpoints.iter().map(|c| c.level).collect();
    for n in 0..guide.checkpoints.len() {
        let (at, level) = (guide.checkpoints[n].step, guide.checkpoints[n].level);
        // Be where the route is at the last place to grind before the level.
        if let Some(k) = spot(writer, guide.steps, guide.floor(at), at, level - 1) {
            let xp = guide.xps[k];
            let step = writer.checkpoint(&guide.steps[k], level, level - 1, xp);
            guide.insert(k + 1, step, xp);
        } else {
            // Before the run when the level is reached inside a dungeon.
            let mut at = at;
            while at > 1 && guide.steps[at].inside {
                at -= 1;
            }
            let step = writer.checkpoint(&guide.steps[at - 1], level, level, 0);
            guide.insert(at, step, 0);
            guide.checkpoints[n].step = at;
        }
    }
    levels(writer, guide, &checkpoints);
}

/// A step before each level the route reaches (but the checkpoints'): a character more than
/// `LEVEL_SLACK` of a level behind grinds at the last place of the level where its mobs live,
/// instead of going on into content made for a higher level. None where no such place is (the
/// next level's step catches up).
fn levels(writer: &StepWriter<'_>, guide: &mut Guide<'_>, checkpoints: &[i64]) {
    let rules = writer.planner.rules();
    let profile = writer.planner.profile;
    for level in profile.from_level + 2..profile.to_level {
        if checkpoints.contains(&level) {
            continue;
        }
        let Some(at) = guide.steps.iter().position(|s| s.level >= level) else {
            break;
        };
        let Some(k) = spot(writer, guide.steps, guide.floor(at), at, level - 1) else {
            continue;
        };
        let xp = guide.xps[k] - (LEVEL_SLACK * rules.to_next_level(level - 1) as f64) as i64;
        if xp <= 0 {
            continue;
        }
        let step = writer.catch_up(&guide.steps[k], level, level - 1, xp);
        guide.insert(k + 1, step, guide.xps[k]);
    }
}

/// Planned grinds where no mob of the character's level lives (a city, a flight path) are
/// done earlier at the last place of the route where some do, to the XP that leaves the route
/// on schedule.
fn move_grinds(writer: &StepWriter<'_>, guide: &mut Guide<'_>) {
    let rules = writer.planner.rules();
    let total = |level: i64, xp: i64| (1..level).map(|l| rules.to_next_level(l)).sum::<i64>() + xp;
    let split = |mut xp: i64| {
        let mut level = 1;
        while level < rules.max_level && xp >= rules.to_next_level(level) {
            xp -= rules.to_next_level(level);
            level += 1;
        }
        (level, xp)
    };
    let mut i = 1;
    while i < guide.steps.len() {
        let (grind, before) = (&guide.steps[i], &guide.steps[i - 1]);
        let level = before.level;
        // A group's players catching up stay where they are (the others wait there).
        if grind.kind != StepKind::Grind
            || grind.reputation.is_some()
            || grind.xp.is_some()
            || grind.members.is_some()
            || grindable(writer, grind, level)
        {
            i += 1;
            continue;
        }
        let Some(k) = spot(writer, guide.steps, guide.floor(i), i, level) else {
            i += 1;
            continue;
        };
        let gained = total(grind.level, guide.xps[i]) - total(level, guide.xps[i - 1]);
        let (to, xp) = split(total(guide.steps[k].level, guide.xps[k]) + gained);
        // Step times are when each ends: the grind ends its length after step `k`, the steps it
        // now comes before end that much later.
        let length = grind.time - before.time;
        let minutes = (length / 60.0).ceil();
        let mut step = writer.grind_before(grind, &guide.steps[k], to, xp, minutes);
        step.time = guide.steps[k].time + length;
        guide.remove(i);
        for later in &mut guide.steps[k + 1..i] {
            later.time += length;
        }
        guide.insert(k + 1, step, xp);
        // The steps it now comes before have that XP too (above their level when it crosses one).
        for x in &mut guide.xps[k + 2..=i] {
            *x += gained;
        }
        i += 1;
    }
}

/// Last step of `floor..at` still at `level` where mobs of that level live (not a flight, a
/// boat, the hearthstone or a teleport: the character is no longer where they start; nor a
/// dungeon run or a quest done in it before another: the run's steps stay together).
fn spot(writer: &StepWriter<'_>, steps: &[Step], floor: usize, at: usize, level: i64) -> Option<usize> {
    (floor..at).rev().take_while(|&k| steps[k].level == level).find(|&k| {
        !matches!(
            steps[k].kind,
            StepKind::Fly | StepKind::Link | StepKind::Hearth | StepKind::Teleport
        ) && !steps.get(k + 1).is_some_and(|s| s.inside)
            && !in_escort(steps, k)
            && grindable(writer, &steps[k], level)
    })
}

/// Whether step `k` is taken by an escort under way: its accept or a step after it, before its
/// last outdoor objective (dungeon escorts wait for their run).
fn in_escort(steps: &[Step], k: usize) -> bool {
    // Shared objective credit and travel instructions can add any number of rendered steps.
    // Only the latest escort can still be under way: taking another would leave it behind.
    steps[..=k]
        .iter()
        .rev()
        .find(|s| s.kind == StepKind::Accept && s.escort)
        .is_some_and(|accept| {
            steps[k + 1..]
                .iter()
                .any(|s| s.kind == StepKind::Objective && s.quest == accept.quest && !s.inside)
        })
}

/// Whether mobs a character of `level` grinds live around a step.
fn grindable(writer: &StepWriter<'_>, step: &Step, level: i64) -> bool {
    let params = writer.planner.params;
    step.world.is_some_and(|[continent, x, y]| {
        let p = Pos {
            continent: continent as i64,
            x,
            y,
            zone: 0,
            z: step.height,
        };
        writer
            .planner
            .model
            .farm
            .around(&p, RADIUS, level - params.farm_below..=level + params.farm_above)
            >= MIN_MOBS
    })
}

#[cfg(test)]
mod tests {
    use crate::{
        export,
        model::testing::{At, Obj, Q, Scenario},
        plan::{Edit, Event, Kind, Planner, Stop},
    };

    /// Shared kill credit adds visible steps without ending the escort. A grind after it
    /// must not move back into that longer sequence of instructions.
    #[test]
    fn a_grind_does_not_interrupt_an_escort_with_shared_credit() {
        let camp = At {
            zone: 1,
            x: 70.0,
            y: 50.0,
        };
        let town = At {
            zone: 1,
            x: 10.0,
            y: 50.0,
        };
        let mut escort = Q::new(1, "Escort")
            .level(10)
            .giver(1, 10.0, 50.0)
            .escort()
            .objective(Obj::kill("Wolf", 10, 1, camp));
        for k in 1..7 {
            escort = escort.objective(Obj::visit("Follow the escort", camp).after(&[k - 1]));
        }
        escort = escort.objective(Obj::visit("Arrive in town", town).after(&[6]));
        let mut p = Scenario::new()
            .levels(10, 12)
            .mobs(1, 70.0, 50.0, 10, 20)
            .quest(escort)
            .quest(
                Q::new(2, "Wolf bounty")
                    .level(10)
                    .giver(1, 10.0, 50.0)
                    .objective(Obj::kill("Wolf", 10, 1, camp)),
            )
            .quest(Q::new(3, "Earlier camp").level(10).giver(1, 70.0, 50.0))
            .build();
        for id in [1, 2] {
            let objective = &mut p.model.quests[p.model.index[&id]].objectives[0];
            objective.mobs = vec![(100, "Wolf".into())];
            objective.credit = vec![(100, 1.0)];
        }
        let planner = Planner::new(&p.model, &p.world, &p.params, &p.profile).explicit();
        let stop = |id, kind| Edit::Stop {
            stop: Stop::quest(p.model.index[&id] as u32, kind),
            farm: false,
            spot: None,
        };
        let mut edits = vec![stop(3, Kind::Accept), stop(2, Kind::Accept), stop(1, Kind::Accept)];
        edits.extend((0..8).map(|k| stop(1, Kind::Objective(k))));
        edits.extend([
            stop(1, Kind::TurnIn),
            stop(2, Kind::TurnIn),
            Edit::GrindTo { level: 11 },
        ]);
        let mut edited = planner.edit(&edits);
        assert_eq!(edited.errors(), 0);
        assert!(
            edited
                .trace
                .iter()
                .any(|t| matches!(t.event, Event::SharedObjective { .. }))
        );
        // As with a grind planned in a town, there are no mobs at the recorded grind location.
        let town = &p.model.quests[p.model.index[&1]].ends[0];
        let grind = edited
            .trace
            .iter_mut()
            .find(|t| matches!(t.event, Event::Grind { .. }))
            .unwrap();
        let Event::Grind { near, zone, .. } = &mut grind.event else {
            unreachable!()
        };
        *near = town.pos;
        *zone = town.zone;
        let guide = export::build_traced(
            &planner,
            &p.profile,
            &edited.route,
            &edited.trace,
            edited.breakdown.total,
            edited.breakdown,
        );
        let accept = guide
            .steps
            .iter()
            .position(|s| s.quest == Some(1) && s.kind == export::StepKind::Accept)
            .unwrap();
        let last = guide
            .steps
            .iter()
            .rposition(|s| s.quest == Some(1) && s.kind == export::StepKind::Objective)
            .unwrap();
        assert!(last - accept > 8, "shared credit adds instructions to the escort");
        assert!(
            guide.steps[accept..last]
                .iter()
                .any(|s| s.quest == Some(2) && s.kind == export::StepKind::Objective),
            "the shared bounty stays visible at its kill location"
        );
        assert!(
            !guide.steps[accept..last]
                .iter()
                .any(|s| s.kind == export::StepKind::Grind),
            "no grind may interrupt the escort: {:?}",
            guide.steps.iter().map(|s| (&s.kind, s.quest)).collect::<Vec<_>>()
        );
        assert!(
            guide.steps.iter().any(|s| s.kind == export::StepKind::Grind),
            "the grind is retained"
        );
    }

    /// An escort done during a dungeon run does not prevent outdoor grinding before the run.
    #[test]
    fn a_dungeon_escort_keeps_outdoor_grind_spots_available() {
        let p = Scenario::new()
            .levels(10, 12)
            .mobs(1, 70.0, 50.0, 10, 20)
            .dungeon("Cave", 1, 90.0, 50.0)
            .quest(
                Q::new(1, "Dungeon escort")
                    .level(10)
                    .giver(1, 10.0, 50.0)
                    .escort()
                    .objective(
                        Obj::visit(
                            "Escort the prisoner",
                            At {
                                zone: 1,
                                x: 90.0,
                                y: 50.0,
                            },
                        )
                        .inside(0),
                    ),
            )
            .quest(Q::new(2, "Outdoor camp").level(10).giver(1, 70.0, 50.0))
            .quest(Q::new(3, "Town").level(10).giver(1, 10.0, 50.0))
            .build();
        let planner = Planner::new(&p.model, &p.world, &p.params, &p.profile).explicit();
        let edit = |stop| Edit::Stop {
            stop,
            farm: false,
            spot: None,
        };
        let quest = |id, kind| edit(Stop::quest(p.model.index[&id] as u32, kind));
        let edits = [
            quest(1, Kind::Accept),
            quest(2, Kind::Accept),
            quest(3, Kind::Accept),
            Edit::GrindTo { level: 11 },
            edit(Stop {
                kind: Kind::Dungeon,
                index: 0,
            }),
            quest(1, Kind::Objective(0)),
            quest(1, Kind::TurnIn),
        ];
        let mut edited = planner.edit(&edits);
        assert_eq!(edited.errors(), 0, "{:?}", edited.steps);
        let n = edited.steps[3].event.unwrap();
        let town = &p.model.quests[p.model.index[&3]].starts[0];
        let Event::Grind { near, zone, .. } = &mut edited.trace[n].event else {
            panic!("planned grind")
        };
        *near = town.pos;
        *zone = town.zone;
        let guide = export::build_traced(
            &planner,
            &p.profile,
            &edited.route,
            &edited.trace,
            edited.breakdown.total,
            edited.breakdown,
        );
        let camp = guide
            .steps
            .iter()
            .position(|s| s.quest == Some(2) && s.kind == export::StepKind::Accept)
            .unwrap();
        let grind = guide
            .steps
            .iter()
            .position(|s| s.kind == export::StepKind::Grind)
            .unwrap();
        let objective = guide
            .steps
            .iter()
            .position(|s| s.quest == Some(1) && s.kind == export::StepKind::Objective)
            .unwrap();
        assert!(
            guide.steps[objective].inside,
            "the escort is done inside the dungeon run"
        );
        assert_eq!(
            guide.steps[grind].world, guide.steps[camp].world,
            "the town grind moves to outdoor mobs"
        );
        assert_eq!(grind, camp + 1, "grinding stays with the earlier outdoor camp");
        assert!(grind < objective, "the character grinds before the dungeon");
    }

    #[test]
    fn manual_notes_on_moved_grind_stay_in_export() {
        let p = Scenario::new()
            .levels(10, 12)
            .mobs(1, 70.0, 50.0, 10, 20)
            .quest(Q::new(1, "Camp").level(10).giver(1, 70.0, 50.0))
            .quest(Q::new(2, "Town").level(10).giver(1, 10.0, 50.0))
            .build();
        let planner = Planner::new(&p.model, &p.world, &p.params, &p.profile).explicit();
        let accept = |id| Edit::Stop {
            stop: Stop {
                kind: Kind::Accept,
                index: p.model.index[&id] as u32,
            },
            farm: false,
            spot: None,
        };
        let edits = [accept(1), accept(2), Edit::GrindTo { level: 11 }];
        let mut edited = planner.edit(&edits);
        let n = edited.steps[2].event.unwrap();
        // A recorded planned grind at a town without mobs: the exporter relocates it.
        let town = &p.model.quests[p.model.index[&2]].starts[0];
        let Event::Grind { near, zone, .. } = &mut edited.trace[n].event else {
            panic!("planned grind");
        };
        *near = town.pos;
        *zone = town.zone;
        let mut notes = vec![Vec::new(); edited.trace.len()];
        notes[n].push("Camp grind reminder".into());
        let route = export::build_annotated(
            &planner,
            &p.profile,
            &edited.route,
            &edited.trace,
            edited.breakdown.total,
            edited.breakdown,
            &notes,
        );
        let camp = route.steps.iter().find(|s| s.quest == Some(1)).unwrap();
        let town = route.steps.iter().find(|s| s.quest == Some(2)).unwrap();
        let noted: Vec<_> = route
            .steps
            .iter()
            .filter(|s| s.manual.contains(&"Camp grind reminder".into()))
            .collect();
        assert_eq!(noted.len(), 1);
        assert_eq!(noted[0].world, camp.world);
        assert_ne!(noted[0].world, town.world);
        assert_eq!(noted[0].text.matches("Camp grind reminder").count(), 1);
        assert!(export::to_lua(&[route]).contains("Camp grind reminder"));
    }
}
