//! Timbermaw's Neutral pickup gate now comes from the bundled Forever database.

use crate::common::{database_of, repo};
use fg_route::job::{self, Overrides, PlanRequest, Standing, StartState};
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
                    faction: 576, points, ..
                } => Some((at, points)),
                _ => None,
            })
            .collect();
        assert_eq!(grinds.len(), usize::from(standing < 0), "standing {standing}");
        for (at, points) in grinds {
            assert!(at < pickup && points >= 0.0, "Neutral is reached before pickup");
        }
    }
}
