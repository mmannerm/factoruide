//! The planner's integration tests, one binary (one link, one unpacking of the databases).
//! `cargo test --profile fast -p fg-route --test it <name>`.

#![expect(clippy::unwrap_used, reason = "fixtures that cannot be read fail the test")]
mod abilities;
mod acquisition;
mod addon;
mod broken_alliances;
mod class_unlocks;
mod common;
mod completion;
mod connery;
mod cooking;
mod data_corrections;
mod draft;
mod dungeon_blockers;
mod edit;
mod mage_events;
mod profession_trips;
mod quest_item_blockers;
mod required;
mod riverglades_locations;
mod riverglades_objectives;
mod riverglades_starters;
mod rogue_chains;
mod route_preparation;
mod routes;
mod timbermaw;
mod timeline;
