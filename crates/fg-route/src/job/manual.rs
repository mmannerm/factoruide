//! Restore deployed reminders once, then carry them with the editable action.
use super::{Editor, PlanOutcome, RouteStep};
use crate::export::{self, Arg, Phrase, Step, StepKind};
use anyhow::{Result, bail};

/// Plain notes follow an action's main event. Legacy notes on automatically generated
/// lines retain their placement within that action's trace, never across other visits.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(untagged)]
pub enum ManualNote {
    Text(String),
    Placed { text: String, at: NoteAt },
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct NoteAt {
    kind: StepKind,
    quest: Option<i64>,
    objective: Option<u8>,
    target: Option<(export::TargetKind, i64)>,
    from: Option<i64>,
    line: Option<i64>,
    background: bool,
}
impl NoteAt {
    fn of(s: &Step) -> Self {
        Self {
            kind: s.kind,
            quest: s.quest,
            objective: s.objective,
            target: s.target.as_ref().map(|t| (t.kind, t.id)),
            from: s.from_taxi,
            line: s.line,
            background: s.bg,
        }
    }
    fn matches(&self, s: &Step) -> bool {
        self.kind == s.kind
            && self.quest == s.quest
            && self.background == s.bg
            && self.from == s.from_taxi
            && self.line == s.line
            && (self.objective.is_none() || self.objective == s.objective)
            && (self.quest.is_some() || self.target == s.target.as_ref().map(|t| (t.kind, t.id)))
    }
}
impl ManualNote {
    pub(super) fn text(&self) -> &str {
        match self {
            Self::Text(s) | Self::Placed { text: s, .. } => s,
        }
    }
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
    pub fn annotated_steps(&self, outcome: &PlanOutcome) -> Result<(Vec<RouteStep>, bool)> {
        let (mut steps, rebuilt) = self.steps(outcome);
        if steps.iter().any(|s| !s.manual().is_empty())
            || !outcome.route.steps.iter().any(|s| {
                !s.manual.is_empty()
                    || s.say.len() > 1 && s.say.last().is_some_and(|p| p.key == "objective.text")
                    || s.say.is_empty() && !s.text.is_empty()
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
            let mut notes = old.manual.clone();
            if notes.is_empty() {
                if old.say.is_empty() && !old.text.is_empty() && old.text != base.text {
                    bail!(
                        "Cannot distinguish manual text from old instructions for {}. Keep the original guide.",
                        old.text
                    );
                }
                if !base.say.is_empty() && old.say.starts_with(&base.say) {
                    for p in &old.say[base.say.len()..] {
                        if p.key == "objective.text"
                            && let Some(Arg::Text(text)) = p.args.get("text")
                        {
                            notes.push(text.clone());
                        }
                    }
                } else if candidate && old.say != base.say {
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
                .and_then(|n| edited.steps.iter().position(|s| s.event.is_some_and(|end| end >= n)))
                .map(|i| indices[i])
                .or_else(|| (!steps.is_empty() && base.event.is_none()).then_some(0));
            let Some(i) = owner else {
                bail!(
                    "Manual reminder has no editable owner: {}. Keep the original guide.",
                    old.text
                );
            };
            let mut all = steps[i].manual().to_vec();
            all.extend(notes.into_iter().map(|text| ManualNote::Placed {
                text,
                at: NoteAt::of(base),
            }));
            steps[i] = steps[i].clone().with_notes(all);
        }
        Ok((steps, rebuilt))
    }
}

impl Editor {
    pub(super) fn place_manual_notes(
        steps: &[RouteStep],
        edited: &crate::plan::Edited,
        route: &mut export::Route,
    ) -> Result<()> {
        let mut before = None;
        for (i, (action, report)) in steps.iter().zip(&edited.steps).enumerate() {
            for note in action.manual() {
                let ManualNote::Placed { text, at } = note else {
                    continue;
                };
                let matches: Vec<_> = route
                    .steps
                    .iter_mut()
                    .filter(|s| {
                        at.matches(s)
                            && match s.event {
                                Some(n) => before.is_none_or(|lo| n > lo) && report.event.is_some_and(|hi| n <= hi),
                                None => i == 0 && s.kind == StepKind::Abandon,
                            }
                    })
                    .collect();
                if matches.len() != 1 {
                    bail!(
                        "Manual reminder could not be placed after this edit: {text}. Keep its owning action or remove that action explicitly."
                    );
                }
                append(
                    matches.into_iter().next().expect("one checked placement"),
                    std::slice::from_ref(text),
                );
            }
            if report.event.is_some() {
                before = report.event;
            }
        }
        Ok(())
    }
}
