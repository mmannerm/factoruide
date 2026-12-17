//! The last tidying of a route: what can be done in a place before leaving it is not left for
//! the way back.

use super::Planner;
use super::state::{Kind, Stop};

/// How many stops back a stop is looked to be done earlier.
const BACK: usize = 40;

impl Planner<'_> {
    /// The optimizer treats every stop inside a dungeon as the same place.
    /// Keep the entrance conversation together before the group moves on.
    pub(crate) fn entry_quests(&self, mut route: Vec<Stop>) -> Vec<Stop> {
        for def in &self.profile.dungeons {
            let Some(&i) = def.entry_quest.and_then(|id| self.model.index.get(&id)) else {
                continue;
            };
            let quest = &self.model.quests[i];
            let Some(d) = quest.start_dungeon else { continue };
            if self.model.dungeons[d].area != def.area
                || !quest.objectives.is_empty()
                || self.model.initial.turned.contains(&i)
            {
                continue;
            }
            let mut candidate = route.clone();
            candidate.retain(|s| !s.is_quest() || s.index as usize != i);
            let Some(at) = candidate.iter().position(|&s| self.places().usual_inside(s) == Some(d)) else {
                continue;
            };
            // The first interior action can also enter the dungeon implicitly.
            let at = at + usize::from(candidate[at].kind == Kind::Dungeon);
            candidate.insert(at, Stop::quest(i as u32, Kind::TurnIn));
            if !self.model.initial.accepted.contains(&i) {
                candidate.insert(at, Stop::quest(i as u32, Kind::Accept));
            }
            if candidate != route
                && self.end_of(&candidate).is_some_and(|end| end.turned.contains(&i))
                && self.validate_required(&candidate).is_ok()
            {
                route = candidate;
            }
        }
        route
    }

    /// `route` with each stop done at the first visit of its place among the `BACK` stops before
    /// it, when the route went elsewhere in between (within `tidy_radius` of the stop is its
    /// place) and it costs at most `tidy_slack` seconds: the search sees no gain in it, the
    /// player sees a quest taken or the hearthstone bound on the way back where it could have
    /// been in passing. The route and its score, or None when nothing moved.
    pub(crate) fn tidy(&self, route: &[Stop]) -> Option<(Vec<Stop>, f64)> {
        let (slack, radius) = (self.params.tidy_slack, self.params.tidy_radius);
        if slack < 0.0 {
            return None;
        }
        let mut run = self.run(route)?;
        let mut route = route.to_vec();
        let mut moved = false;
        // The stops done: `states[k]` is where the character stands before stop `k`.
        let mut j = 1;
        while j + 1 < run.states.len() && !self.aborted() {
            if matches!(route[j].kind, Kind::Hearth | Kind::Dungeon) {
                j += 1;
                continue;
            }
            let at = run.states[j + 1].pos;
            // Pick up a stack near its hand-in (e.g. Giant Eggs near Dirge) on
            // the return rather than carrying it for levels, if replay costs no more.
            if route[j].kind == Kind::TurnIn
                && let Some(i) = (0..j - 1).rev().find(|&i| {
                    let Kind::Objective(k) = route[i].kind else {
                        return false;
                    };
                    if route[i].index != route[j].index {
                        return false;
                    }
                    let obj = &self.quest(route[i].index).objectives[k as usize];
                    obj.loc.kind == crate::model::EntityKind::Item
                        && obj.count > 1.0
                        && run.states[i + 1].pos.dist(&at) <= VISIT_RADIUS
                        && (i + 2..=j).any(|m| run.states[m].pos.dist(&at) > VISIT_RADIUS)
                })
            {
                let mut candidate = route.clone();
                candidate[i..j].rotate_left(1);
                if let Some((cost, _)) = self.evaluate_within(&run, &candidate, i, j, true, None)
                    && cost <= run.total
                    && let Some(new) = self.replace_run(&mut run, &route, &candidate)
                {
                    (route, run, moved) = (candidate, new, true);
                    j += 1;
                    continue;
                }
            }
            let here = |k: usize| run.states[k].pos.dist(&at) <= radius;
            let mut found = None;
            // A hand-in by the entrance (Lothos outside BRD) can otherwise wait
            // until another dungeon brings us back to the mountain levels later.
            let exit = (route[j].kind == Kind::TurnIn && run.states[j + 1].inside.is_none())
                .then(|| self.quest(route[j].index).dungeon())
                .flatten()
                .and_then(|d| {
                    (1..j).find(|&i| {
                        run.states[i].inside.map(usize::from) == Some(d)
                            && run.states[i + 1].inside != run.states[i].inside
                            && run.states[i].pos.dist(&at) <= VISIT_RADIUS
                    })
                });
            for i in exit.into_iter().chain(j.saturating_sub(BACK).max(1)..j) {
                // Standing there before stop `i`, and going elsewhere before stop `j`.
                if Some(i) != exit && (!here(i) || (i + 1..=j).all(here)) {
                    continue;
                }
                let mut candidate = route.clone();
                let stop = candidate.remove(j);
                candidate.insert(i, stop);
                if let Some((cost, _)) = self.evaluate_within(&run, &candidate, i, j, true, None)
                    && cost <= run.total + slack
                {
                    found = Some(candidate);
                    break;
                }
            }
            if let Some(candidate) = found
                && let Some(new) = self.replace_run(&mut run, &route, &candidate)
            {
                (route, run, moved) = (candidate, new, true);
            }
            j += 1;
        }
        moved.then_some((route, run.total))
    }
}

/// Stops this close (yards) to the first of a run of stops are one visit of a place.
const VISIT_RADIUS: f64 = 400.0;
/// How many visits back a visit is looked to be merged into.
const VISITS_BACK: usize = 12;

impl Planner<'_> {
    /// `route` with each visit of a place (a run of stops within `VISIT_RADIUS` of its first one)
    /// moved whole to the end of one of the `VISITS_BACK` visits of the same place before it, when
    /// that makes the route better: a return to a place for what could have been done there
    /// before (Gadgetzan's quests and inn after the water survey at its gates). The search moves
    /// a stop or a few: a return held by several quests stays. The route and its score, or None
    /// when nothing moved.
    pub(crate) fn merge_visits(&self, route: &[Stop]) -> Option<(Vec<Stop>, f64)> {
        let mut run = self.run(route)?;
        let mut route = route.to_vec();
        let mut merged = false;
        let mut v = 1;
        while !self.aborted() {
            // Where the character stands after each stop done, and the visits: (first, last).
            let pos = |k: usize| run.states[k + 1].pos;
            let mut visits: Vec<(usize, usize)> = Vec::new();
            for k in 0..run.states.len() - 1 {
                match visits.last_mut() {
                    Some(last) if pos(last.0).dist(&pos(k)) <= VISIT_RADIUS => last.1 = k,
                    _ => visits.push((k, k)),
                }
            }
            let Some(&(a, b)) = visits.get(v) else { break };
            // Not into the visit right before: that is moving nothing.
            // For a detour just to take quests, also try the last visit farther
            // back (e.g. Grom'gol before the zeppelin). Replay checks log space,
            // prerequisites and level limits before we keep the move.
            let recent = v.saturating_sub(VISITS_BACK);
            let earlier = (0..recent)
                .rev()
                .filter(|&w| pos(visits[w].0).dist(&pos(a)) <= VISIT_RADIUS)
                .take(usize::from(route[a..=b].iter().all(|s| s.kind == Kind::Accept)));
            let found = (recent..v.saturating_sub(1)).chain(earlier).find_map(|w| {
                let (c, d) = visits[w];
                if pos(c).dist(&pos(a)) > VISIT_RADIUS {
                    return None;
                }
                let mut candidate = route.clone();
                let visit: Vec<Stop> = candidate.drain(a..=b).collect();
                candidate.splice((d + 1)..=d, visit);
                let (cost, _) = self.evaluate_within(&run, &candidate, c, b, true, None)?;
                (cost < run.total - 0.5).then_some(candidate)
            });
            match found.and_then(|candidate| Some((self.replace_run(&mut run, &route, &candidate)?, candidate))) {
                // The visits are counted again: the same index is the next visit now.
                Some((new, candidate)) => (route, run, merged) = (candidate, new, true),
                None => v += 1,
            }
        }
        merged.then_some((route, run.total))
    }
}
