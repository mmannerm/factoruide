//! Quest items that need a conversation, a trade, or a second action.

use crate::common::{database_of, repo};
use fg_route::export::StepKind;
use fg_route::job::{self, LogQuest, Overrides, PlanRequest, QuestId};
use fg_route::model::GuideObjective;
use fg_route::xp::Edition;
use serde_json::json;

fn request(race: &str, level: i64, quests: &[i64]) -> PlanRequest {
    let mut req: PlanRequest = serde_json::from_value(json!({
        "race": race, "class": "rogue", "from_level": level, "to_level": 60,
        "required_class_quests": [],
        "start": {
            "level": level, "race": if race == "orc" { 2 } else { 1 }, "class": "ROGUE",
            "position": {"map": 1424, "x": 62.8, "y": 19.0}
        }
    }))
    .unwrap();
    req.objectives = quests.iter().copied().map(GuideObjective::Quest).collect();
    req
}

#[test]
fn infiltration_trades_stout_at_valik_before_returning_to_krusk() {
    let conn = database_of("forever");
    let overrides = Overrides::load_edition(&repo().join("overrides"), Edition::Forever).unwrap();
    let mut req = request("orc", 34, &[533]);
    req.start.as_mut().unwrap().completed = vec![QuestId(498)];
    let outcome = job::plan(&conn, &overrides, &req, &|_| {}).unwrap();
    let steps = &outcome.route.steps;
    let find = |id, kind| {
        steps
            .iter()
            .position(|s| s.quest == Some(id) && s.kind == kind)
            .unwrap()
    };
    let buy = find(535, StepKind::Accept);
    let trade = find(535, StepKind::TurnIn);
    assert!(find(533, StepKind::Accept) < buy && buy < trade && trade < find(533, StepKind::TurnIn));
    assert!(steps[buy].held, "{:?}", steps[buy]);
    assert!(steps[buy].buy);
    assert!(steps[buy].text.contains("Innkeeper Shay"), "{}", steps[buy].text);
    assert_eq!(steps[buy].target.as_ref().unwrap().id, 3703);
    assert_eq!(steps[trade].target.as_ref().unwrap().id, 2333);
    assert!(!steps.iter().any(|s| s.quest == Some(533) && !s.mob_ids.is_empty()));

    // The missive can also drop from a Syndicate mob. A ready log needs no detour.
    req.start.as_mut().unwrap().log = vec![LogQuest {
        id: QuestId(533),
        complete: true,
        ..Default::default()
    }];
    let ready = job::plan(&conn, &overrides, &req, &|_| {}).unwrap();
    assert!(!ready.route.steps.iter().any(|s| s.quest == Some(535)));
    assert!(
        ready
            .route
            .steps
            .iter()
            .any(|s| s.quest == Some(533) && s.kind == StepKind::TurnIn)
    );
}

#[test]
fn ravenholdt_letter_comes_from_the_friendly_rogue_trainer() {
    let conn = database_of("forever");
    let overrides = Overrides::load_edition(&repo().join("overrides"), Edition::Forever).unwrap();
    for (race, trainer) in [("orc", 3401), ("human", 332)] {
        let req = request(race, 24, &[6681]);
        let prepared = job::prepare(&conn, &overrides, &req, &|_| {}).unwrap();
        let quest = &prepared.model.quests[prepared.model.index[&6681]];
        assert_eq!(quest.starts.iter().map(|s| s.id).collect::<Vec<_>>(), [trainer]);
        assert_eq!(quest.start_kills, 0.0);
        assert!(quest.objectives[0].text.contains("Detect Traps"));
    }
}

#[test]
fn quest_items_keep_the_required_actions_and_game_slots() {
    let conn = database_of("forever");
    let overrides = Overrides::load_edition(&repo().join("overrides"), Edition::Forever).unwrap();
    let req = request("orc", 52, &[1195, 1197, 3845, 8234]);
    let prepared = job::prepare(&conn, &overrides, &req, &|_| {}).unwrap();
    let objectives = |id| &prepared.model.quests[prepared.model.index[&id]].objectives;

    let flame = objectives(1195);
    assert_eq!((flame[0].loc.id, flame[1].loc.id), (5867, 5868));
    assert_eq!(flame[1].after, 1);
    assert!(flame[1].text.contains("Moonwell"));
    let hoof = &objectives(1197)[0];
    assert!(hoof.text.contains("Loot the Cloven Hoof"));

    let pack = objectives(3845);
    assert_eq!(pack.len(), 1);
    assert_eq!(pack[0].slot, Some(1));
    assert!(pack[0].text.contains("Open A Small Pack"));

    let bag = &objectives(8234)[0];
    assert_eq!(bag.kills, 0.0);
    assert!(bag.text.contains("Pickpocket Timbermaw Shaman"));
}
