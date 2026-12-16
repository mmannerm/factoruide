//! Restore deployed reminders once, then carry them with the editable action.
use super::{Editor, PlanOutcome, RouteStep};
use crate::export::{self, Arg, Phrase, Step, StepKind};
use crate::plan::{Event, Kind};
use anyhow::{Result, bail};

/// Reminders on generated lines which have no independently editable action.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "at", rename_all = "snake_case")]
pub enum GuideNote {
    Start { text: String },
    Dungeon { dungeon: i64, text: String },
}

pub(super) fn append(step: &mut Step, notes: &[String]) {
    step.manual.extend_from_slice(notes);
    for text in notes {
        step.say
            .push(Phrase::new("objective.text").arg("text", Arg::Text(text.clone())));
        if !step.text.is_empty() {
            step.text.push(' ');
        }
        step.text.push_str(text);
    }
}

fn dungeon_id(step: &Step) -> Option<i64> {
    step.say.iter().find_map(|p| {
        if p.key != "dungeon.run" {
            return None;
        }
        match p.args.get("dungeon") {
            Some(Arg::Zone(id, _)) => Some(*id),
            _ => None,
        }
    })
}

fn same(a: &Step, b: &Step) -> bool {
    a.kind == b.kind
        && a.quest == b.quest
        && a.objective == b.objective
        && a.bg == b.bg
        && a.from_taxi == b.from_taxi
        && a.line == b.line
        && (a.quest.is_some() || a.target.as_ref().map(|t| (t.kind, t.id)) == b.target.as_ref().map(|t| (t.kind, t.id)))
}

impl Editor {
    /// Open notes from released rendered-only exports without changing the saved file.
    /// Once migrated, notes belong to plan actions and survive arbitrary editor movement.
    /// Ambiguous legacy text is refused rather than silently discarded or frozen as an instruction.
    pub fn annotated_steps(&mut self, outcome: &PlanOutcome) -> Result<(Vec<RouteStep>, bool)> {
        self.manual.clone_from(&outcome.manual);
        let (mut steps, rebuilt) = self.steps(outcome);
        if outcome.plan.iter().any(|s| !s.manual().is_empty()) {
            let mut plain = outcome.clone();
            plain.plan = outcome.plan.iter().map(|s| s.action().clone()).collect();
            if self.steps_plain(&plain).0 != plain.plan {
                bail!(
                    "This annotated guide needs a data migration and cannot be safely edited. Keep the original guide; its notes must be reviewed when migrating the route."
                );
            }
            return Ok((steps, rebuilt));
        }
        if !outcome.manual.is_empty()
            || !outcome.route.steps.iter().any(|s| {
                !s.manual.is_empty() || s.say.len() > 1 && s.say.last().is_some_and(|p| p.key == "objective.text")
            })
        {
            return Ok((steps, rebuilt));
        }
        let planner = self.planner();
        let resolved: Vec<_> = steps.iter().map(|s| s.resolve(&planner)).collect();
        let edits: Vec<_> = resolved.iter().filter_map(|s| s.ok()).collect();
        let edited = planner.edit(&edits);
        let generated = export::build_traced(
            &planner,
            &self.prepared.profile,
            &edited.route,
            &edited.trace,
            edited.breakdown.total,
            edited.breakdown,
        );
        let indices: Vec<_> = resolved
            .iter()
            .enumerate()
            .filter_map(|(i, r)| r.is_ok().then_some(i))
            .collect();
        let mut used = vec![false; generated.steps.len()];
        let mut global = Vec::new();
        for old in &outcome.route.steps {
            let base = generated
                .steps
                .iter()
                .enumerate()
                .find(|(i, s)| !used[*i] && same(old, s));
            let candidate = !old.manual.is_empty()
                || old.say.len() > 1 && old.say.last().is_some_and(|p| p.key == "objective.text");
            let Some((j, base)) = base else {
                if candidate {
                    bail!(
                        "Cannot place manual reminder for {}. Keep the original guide and restore its owning step before saving.",
                        old.text
                    );
                }
                continue;
            };
            used[j] = true;
            // Older exports predate generated source and preparation guidance. Compare
            // the prefix they had, still refusing changes to their original instructions.
            let base_say: Vec<_> = base
                .say
                .iter()
                .filter(|p| {
                    !matches!(p.key.as_str(), "objective.sources" | "objective.advisory")
                        || old.say.iter().any(|old| old.key == p.key)
                })
                .cloned()
                .collect();
            let mut notes = old.manual.clone();
            if notes.is_empty() {
                if !base_say.is_empty() && old.say.starts_with(&base_say) {
                    for p in &old.say[base_say.len()..] {
                        if p.key == "objective.text"
                            && let Some(Arg::Text(text)) = p.args.get("text")
                        {
                            notes.push(text.clone());
                        }
                    }
                } else if candidate && old.say != base_say {
                    bail!(
                        "Cannot safely migrate a manual reminder after its generated instructions changed: {}. Keep the original guide.",
                        old.text
                    );
                }
            }
            if notes.is_empty() {
                continue;
            }
            let owner = base
                .event
                .and_then(|n| edited.steps.iter().position(|s| s.event == Some(n)))
                .map(|i| indices[i]);
            if let Some(i) = owner {
                let mut all = steps[i].manual().to_vec();
                all.extend(notes);
                steps[i] = steps[i].clone().with_notes(all);
            } else if let Some(dungeon) = base
                .event
                .and_then(|n| match &edited.trace[n].event {
                    Event::Enter { dungeon } => Some(self.prepared.model.dungeons[*dungeon].area),
                    Event::Stop { stop, .. } if stop.kind == Kind::Dungeon => {
                        Some(self.prepared.model.dungeons[stop.index as usize].area)
                    }
                    _ => None,
                })
                .or_else(|| dungeon_id(base))
            {
                global.extend(notes.into_iter().map(|text| GuideNote::Dungeon { dungeon, text }));
            } else {
                global.extend(notes.into_iter().map(|text| GuideNote::Start { text }));
            }
        }
        self.manual.extend(global);
        Ok((steps, rebuilt))
    }
}

impl Editor {
    pub(super) fn apply_guide_notes(&self, route: &mut export::Route) -> Vec<GuideNote> {
        let mut kept = Vec::new();
        for note in &self.manual {
            let at = match note {
                GuideNote::Start { .. } => route.steps.first_mut(),
                GuideNote::Dungeon { dungeon, .. } => route
                    .steps
                    .iter_mut()
                    .find(|s| s.kind == StepKind::Dungeon && dungeon_id(s) == Some(*dungeon)),
            };
            if let Some(step) = at {
                let (GuideNote::Start { text } | GuideNote::Dungeon { text, .. }) = note;
                append(step, std::slice::from_ref(text));
                kept.push(note.clone());
            } else if matches!(note, GuideNote::Start { .. }) {
                kept.push(note.clone());
            }
        }
        kept
    }
}
