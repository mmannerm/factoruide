//! Where a quest is taken and turned in: its NPCs and objects, or the item that starts it
//! (looted from an object or a mob, or the reward of another quest).

use super::builder::{QuestBuilder, Skip};
use super::entities::best_cluster;
use super::sources::{LinkKind, ObjectiveKind, QuestRow, Role, SourceKind};
use super::types::{EntityKind, GuideObjective, Loc, Spots};

pub(super) struct Givers {
    pub(super) starts: Vec<Loc>,
    pub(super) mailboxes: Vec<Loc>,
    pub(super) log_only: bool,
    pub(super) ends: Vec<Loc>,
    pub(super) start_copies: f64,
    /// Work per starter copy: kills, mob level, object uses.
    pub(super) start_work: (f64, f64, f64),
    /// The mob dropping that item (ID, name), when it is looted from one, and its spawns.
    pub(super) start_mob: Option<(i64, String)>,
    pub(super) start_spots: Option<Spots>,
    /// The dungeon whose boss drops that item: taken during the run.
    pub(super) start_dungeon: Option<usize>,
    /// Quests that must be done first to hold the item that starts this one.
    pub(super) item_pre: Vec<i64>,
    /// The item an NPC offers the quest for: looting it is the accept.
    pub(super) held: Option<i64>,
    /// The verified starter item already obtained before accepting the quest.
    pub(super) starter: Option<i64>,
    pub(super) auction_start: Option<super::types::AuctionStart>,
}

/// How the item starting a quest is got.
#[expect(clippy::large_enum_variant, reason = "one a quest, read at once")]
enum ItemStart {
    Looted {
        at: Loc,
        work: (f64, f64, f64),
        /// The mob it drops from (ID, name) and its spawns; none from an object.
        mob: Option<(i64, String)>,
        spots: Option<Spots>,
        /// Looted during this dungeon's run.
        dungeon: Option<usize>,
    },
    /// The reward of another quest (a tome handed by the class trainer): got from whoever turns
    /// that quest in, after it (unless it can be asked again).
    Rewarded(Vec<(Loc, Option<i64>)>),
    /// Dropping so rarely that farming it is luck, not a plan.
    Rare,
    Nowhere,
}

impl QuestBuilder<'_> {
    fn capital_mailboxes(&self) -> Vec<Loc> {
        use crate::faction::Faction;
        // Object 142075 also has an Elwynn spawn. Only the one in Stormwind triggers the letter.
        let capitals = match self.profile.faction {
            Faction::Alliance => [(142075, 1519), (32349, 1537), (142110, 1657)],
            Faction::Horde => [(173047, 1637), (143985, 1638), (177044, 1497)],
        };
        capitals
            .into_iter()
            .filter(|(_, zone)| !self.params.excluded_zones.contains(zone))
            .filter_map(|(id, zone)| {
                let kind = EntityKind::Object;
                let (pos, _) = self
                    .sources
                    .entities
                    .points(self.world, kind, id)
                    .into_iter()
                    .find(|(_, z)| *z == zone)?;
                Some(Loc {
                    kind,
                    id,
                    zone,
                    pos,
                    name: self.sources.entities.name(kind, id),
                    inside: None,
                    floor: None,
                })
            })
            .collect()
    }

    pub(super) fn givers(&self, r: &QuestRow) -> Result<Givers, Skip> {
        let start = &self.sources.start;
        let mut givers = Givers {
            starts: Vec::new(),
            mailboxes: Vec::new(),
            log_only: false,
            ends: Vec::new(),
            start_copies: 1.0,
            start_work: (0.0, 0.0, 0.0),
            start_mob: None,
            start_spots: None,
            start_dungeon: None,
            item_pre: Vec::new(),
            held: None,
            starter: None,
            auction_start: None,
        };
        let mut rare_start = false;
        let relations = self.sources.relations.get(&r.id).map(Vec::as_slice).unwrap_or_default();
        // The trade happens when visiting the giver. Fetch its item first, unless
        // the quest is already in the log and still needs its ordinary buy objective.
        if let Some(vendor) = self
            .profile
            .quest_overrides
            .iter()
            .rev()
            .filter(|q| q.id == r.id)
            .find_map(|q| q.buy_before_pickup)
            && !self.starts.iter().any(|s| s.log.iter().any(|q| q.id.0 == r.id))
        {
            let Some([(ObjectiveKind::Item, Some(item), _, _, Some(1))]) =
                self.sources.objectives.get(&r.id).map(Vec::as_slice)
            else {
                return Err("advance purchase needs a single item");
            };
            if !self
                .sources
                .item_origins
                .get(item)
                .is_some_and(|o| o.contains(&(SourceKind::Vendor, vendor)))
            {
                return Err("advance purchase vendor does not sell this item");
            }
            let shop = self
                .locate(EntityKind::Npc, vendor, Some(&start.pos))
                .ok_or("advance purchase vendor unavailable")?;
            givers.starts.push(Loc {
                kind: EntityKind::Item,
                id: *item,
                name: self.sources.entities.name(EntityKind::Item, *item),
                ..shop
            });
            givers.start_work.2 = 1.0;
            givers.held = Some(*item);
        } else if let Some(item) = self.held_item(r.id, relations)
            && let ItemStart::Looted { at, work, .. } = self.item_start(r, item)
        {
            givers.starts.push(at);
            givers.start_work = work;
            givers.start_copies = self.loot_copies(r, item, true);
            givers.held = Some(item);
        }
        let inside_npc = self
            .profile
            .quest_overrides
            .iter()
            .rev()
            .filter(|q| q.id == r.id)
            .find_map(|q| q.inside_npc);
        for (role, kind, id) in relations {
            if givers.held.is_some() && *role == Role::Start {
                continue;
            }
            if *kind != EntityKind::Item {
                let location = if *kind == EntityKind::Npc && inside_npc == Some(*id) {
                    let dungeon = r
                        .sort
                        .and_then(|area| self.sources.dungeon_by_area.get(&area))
                        .ok_or("quest giver's dungeon unavailable")?;
                    Some(Loc {
                        kind: *kind,
                        id: *id,
                        name: self.sources.entities.name(*kind, *id),
                        ..self.inside_at(*dungeon, *kind, *id)
                    })
                } else {
                    self.locate(*kind, *id, Some(&start.pos))
                };
                if let Some(loc) = location {
                    if *role == Role::Start {
                        givers.starts.push(loc);
                    } else {
                        givers.ends.push(loc);
                    }
                }
                continue;
            }
            if *role != Role::Start {
                continue;
            }
            match self.item_start(r, *id) {
                ItemStart::Looted {
                    at,
                    work,
                    mob,
                    spots,
                    dungeon,
                } => {
                    givers.starts.push(at);
                    givers.start_work = work;
                    givers.start_copies = self.loot_copies(r, *id, true);
                    givers.start_dungeon = dungeon;
                    givers.start_mob = mob;
                    givers.start_spots = spots;
                }
                ItemStart::Rewarded(places) => {
                    for (loc, pre) in places {
                        givers.starts.push(loc);
                        givers.item_pre.extend(pre);
                    }
                }
                ItemStart::Rare => rare_start = true,
                ItemStart::Nowhere => {}
            }
        }
        if self
            .profile
            .quest_overrides
            .iter()
            .any(|q| q.id == r.id && q.mail_before_pickup.is_some())
        {
            givers.mailboxes = self.capital_mailboxes();
            if givers.mailboxes.is_empty() && !self.starts.iter().any(|s| s.log.iter().any(|q| q.id.0 == r.id)) {
                return Err("no reachable capital mailbox");
            }
        }
        // Only an individually selected quest authorizes buying its starter's inputs.
        if givers.starts.is_empty()
            && (self.profile.required_quests.iter().any(|q| q.id == r.id)
                || self.profile.objectives.contains(&GuideObjective::Quest(r.id)))
            && let Some(purchase) = self
                .profile
                .quest_overrides
                .iter()
                .find(|q| q.id == r.id)
                .and_then(|q| q.auction_start.as_ref())
            && let Some(item) = relations
                .iter()
                .find_map(|(role, kind, id)| (*role == Role::Start && *kind == EntityKind::Item).then_some(*id))
        {
            let members = self.profile.members_of(r.races, r.classes);
            let participants: Vec<_> = self
                .starts
                .iter()
                .enumerate()
                .filter(|(i, _)| members & (1 << i) != 0)
                .map(|(_, s)| *s)
                .collect();
            let ready = !participants.is_empty()
                && participants.iter().all(|s| {
                    s.completed.iter().any(|q| q.0 == r.id) || s.log.iter().any(|q| q.id.0 == r.id && q.complete)
                });
            // A recorded unready label quest cannot be made ready just by assuming its
            // starter is still in the bags. Recover the item and import the character again.
            let starter_only = self.sources.objectives.get(&r.id).is_some_and(|objectives| {
                !objectives.is_empty()
                    && objectives
                        .iter()
                        .all(|o| o.0 == ObjectiveKind::Item && o.1 == Some(item))
            });
            if starter_only
                && participants
                    .iter()
                    .any(|s| s.log.iter().any(|q| q.id.0 == r.id && !q.complete))
            {
                return Err("active item quest is not ready to turn in");
            }
            let at = if ready {
                givers.ends.first().map(|end| (end.pos, end.zone))
            } else {
                let near = givers.ends.first().map_or(start.pos, |end| end.pos);
                self.auction_houses()
                    .into_iter()
                    .filter(|(_, zone, _)| !self.params.excluded_zones.contains(zone))
                    .min_by(|a, b| a.0.dist(&near).total_cmp(&b.0.dist(&near)))
                    .map(|(pos, zone, _)| (pos, zone))
            };
            if let Some((pos, zone)) = at {
                givers.starts.push(Loc {
                    pos,
                    zone,
                    kind: EntityKind::Item,
                    id: item,
                    name: self.sources.entities.name(EntityKind::Item, item),
                    inside: None,
                    floor: None,
                });
                givers.starter = Some(item);
                givers.auction_start = (!ready).then(|| purchase.clone());
            }
        }
        if !givers.starts.is_empty() {
            givers.starter = givers.starter.or_else(|| {
                self.profile
                    .quest_overrides
                    .iter()
                    .rev()
                    .filter(|q| q.id == r.id)
                    .find_map(|q| q.start_item)
            });
        }
        givers.starts.retain(|l| !self.params.excluded_zones.contains(&l.zone));
        givers.ends.retain(|l| !self.params.excluded_zones.contains(&l.zone));
        if givers.starts.is_empty()
            && !givers.ends.is_empty()
            && self
                .profile
                .quest_overrides
                .iter()
                .rev()
                .filter(|q| q.id == r.id)
                .find_map(|q| q.allow_log_only)
                .unwrap_or(false)
        {
            let members = self.profile.members_of(r.races, r.classes);
            let participants: Vec<_> = self
                .starts
                .iter()
                .enumerate()
                .filter(|(i, _)| members & (1 << i) != 0)
                .map(|(_, s)| *s)
                .collect();
            if !participants.is_empty()
                && participants
                    .iter()
                    .all(|s| s.log.iter().any(|q| q.id.0 == r.id) || s.completed.iter().any(|q| q.0 == r.id))
                && participants.iter().any(|s| s.log.iter().any(|q| q.id.0 == r.id))
            {
                // Only a model anchor: initial log state suppresses its Accept step.
                givers.starts.clone_from(&givers.ends);
                givers.log_only = true;
            }
        }
        if givers.starts.is_empty() && rare_start {
            return Err("started by a rare drop");
        }
        if givers.starts.is_empty() {
            return Err("no reachable quest giver");
        }
        if givers.ends.is_empty() {
            return Err("no reachable turn-in");
        }
        // Aurius moves from the chapel to Rivendare's room. Keep the NPC as the
        // interaction target, but use the encounter's floor marker for both visits.
        if let Some(boss) = self
            .profile
            .quest_overrides
            .iter()
            .rev()
            .filter(|q| q.id == r.id)
            .find_map(|q| q.giver_at_boss)
        {
            let d = self
                .dungeon_of(EntityKind::Npc, boss)
                .ok_or("quest giver's boss unavailable")?;
            for loc in givers.starts.iter_mut().chain(&mut givers.ends) {
                if loc.kind != EntityKind::Npc || loc.inside.map(usize::from) != Some(d) {
                    return Err("quest giver and boss in different dungeons");
                }
                loc.floor = self.sources.floors.get(&(EntityKind::Npc, boss)).copied();
            }
        }
        Ok(givers)
    }

    /// The item quest `quest`'s NPC offers it for: one of its objectives that the data also
    /// gives as a starter, itself or the object it is looted from (the library's books, "The
    /// Dalaran Digest": the librarian offers it only while the book is in the bags, GitHub #29).
    /// The book is looted first, then the quest is taken and turned in at once at the librarian.
    fn held_item(&self, quest: i64, relations: &[(Role, EntityKind, i64)]) -> Option<i64> {
        let starts = |k: EntityKind| {
            relations
                .iter()
                .filter(move |(r, kind, _)| *r == Role::Start && *kind == k)
                .map(|(_, _, id)| *id)
        };
        starts(EntityKind::Npc).next()?;
        let objects: Vec<i64> = starts(EntityKind::Object).collect();
        let items: Vec<i64> = starts(EntityKind::Item).collect();
        self.sources
            .objectives
            .get(&quest)?
            .iter()
            .filter(|o| o.0 == ObjectiveKind::Item)
            .find_map(|o| {
                let item = o.1?;
                let origins = self.sources.item_origins.get(&item)?;
                let from_starter = (origins.iter()).any(|(t, id)| *t == SourceKind::Object && objects.contains(id));
                (from_starter || items.contains(&item)).then_some(item)
            })
    }

    /// Where the item starting quest `quest` is got: objects first, then the mob dropping it
    /// best (unknown rate: see `assumed_start_chance`; each copy costs 1 / chance kills).
    fn item_start(&self, r: &QuestRow, item: i64) -> ItemStart {
        let quest = r.id;
        let (entities, world, params) = (&self.sources.entities, self.world, self.params);
        let start = &self.sources.start;
        let sources = self.sources.item_origins.get(&item).cloned().unwrap_or_default();
        let objects: Vec<_> = sources
            .iter()
            .filter(|(t, _)| *t == SourceKind::Object)
            .flat_map(|(_, o)| entities.points(world, EntityKind::Object, *o))
            .collect();
        // A boss's drop, or an object's inside (Hall of Thanes' Treaty of Understanding): looted
        // inside, with the group: taken there.
        let boss = sources.iter().find_map(|(t, n)| {
            (*t == SourceKind::Npc).then(|| self.dungeon_of(EntityKind::Npc, *n).map(|d| (*n, d)))?
        });
        let found_inside = sources
            .iter()
            .find_map(|(t, o)| (*t == SourceKind::Object).then(|| self.dungeon_of(EntityKind::Object, *o))?);
        let in_run = |d: usize, mob: Option<(i64, String)>| ItemStart::Looted {
            at: Loc {
                kind: EntityKind::Item,
                id: item,
                name: entities.name(EntityKind::Item, item),
                // At the boss dropping it.
                ..match &mob {
                    Some((npc, _)) => self.inside_at(d, EntityKind::Npc, *npc),
                    None => self.inside(d),
                }
            },
            work: (0.0, 0.0, 0.0),
            mob,
            spots: None,
            dungeon: Some(d),
        };
        if let Some((npc, d)) = boss {
            return in_run(d, Some((npc, entities.name(EntityKind::Npc, npc))));
        }
        if let Some(d) = found_inside.filter(|_| objects.is_empty()) {
            return in_run(d, None);
        }
        let rank = |n: &i64| entities.npc.get(n).map_or(0, |e| e.3);
        let droppers: Vec<Dropper> = sources
            .iter()
            .filter(|(t, _)| *t == SourceKind::Npc)
            .map(|(_, n)| Dropper {
                rank: rank(n),
                spawns: entities.spawns.get(&(EntityKind::Npc, *n)).map_or(0, Vec::len),
            })
            .collect();
        let unknown = assumed_start_chance(&droppers);
        let mobs: Vec<(i64, f64)> = sources
            .iter()
            .filter(|(t, n)| *t == SourceKind::Npc && reliable_dropper(rank(n)))
            .filter(|(_, n)| params.allow_elite || !entities.is_elite(*n))
            .map(|(_, n)| {
                (
                    *n,
                    self.sources.drop_chance.get(&(item, *n)).copied().unwrap_or(unknown),
                )
            })
            .collect();
        let rare = objects.is_empty()
            && (!mobs.is_empty() || droppers.iter().any(|d| !reliable_dropper(d.rank)))
            && mobs.iter().all(|(_, c)| *c < params.min_start_chance)
            && !self.sources.reward_of.contains_key(&item);
        if rare {
            return ItemStart::Rare;
        }
        let looted = |pos, zone| Loc {
            pos,
            zone,
            kind: EntityKind::Item,
            id: item,
            name: entities.name(EntityKind::Item, item),
            inside: None,
            floor: None,
        };
        if let Some((pos, zone, _)) = best_cluster(&objects, Some(&start.pos)) {
            return ItemStart::Looted {
                at: looted(pos, zone),
                work: (0.0, 0.0, 1.0),
                mob: None,
                spots: None,
                dungeon: None,
            };
        }
        if let Some((npc, chance)) = mobs.iter().copied().max_by(|a, b| a.1.total_cmp(&b.1)) {
            let points = entities.points(world, EntityKind::Npc, npc);
            return match best_cluster(&points, Some(&start.pos)) {
                Some((pos, zone, _)) => ItemStart::Looted {
                    at: looted(pos, zone),
                    work: (1.0 / chance, entities.npc_level(npc), 0.0),
                    mob: Some((npc, entities.name(EntityKind::Npc, npc))),
                    spots: Spots::new(&points, &pos),
                    dungeon: None,
                },
                None => ItemStart::Nowhere,
            };
        }
        match self.item_rewarded(quest, item) {
            // Got nowhere known, for a quest filed under a dungeon: in the run (Forever's Crest
            // of Lordaeron, from an object of Ruins of Lordaeron no source places).
            ItemStart::Rewarded(places) if places.is_empty() => {
                match r.sort.and_then(|s| self.sources.dungeon_by_area.get(&s).copied()) {
                    Some(d) => in_run(d, None),
                    None => ItemStart::Rewarded(places),
                }
            }
            start => start,
        }
    }

    /// Where quest `quest` is turned in (its first ender found), None when nowhere known.
    pub(super) fn ender(&self, quest: i64) -> Option<Loc> {
        self.sources
            .relations
            .get(&quest)?
            .iter()
            .filter(|(role, kind, _)| *role == Role::End && *kind != EntityKind::Item)
            .find_map(|(_, kind, id)| self.locate(*kind, *id, Some(&self.sources.start.pos)))
    }

    /// Quests handing out the item are prerequisites, except one exclusive with this quest: taking
    /// it closes this one (Another Power Source? hands the Power Source of Tanaris Field Sampling
    /// again, for those who lost it).
    fn item_rewarded(&self, quest: i64, item: i64) -> ItemStart {
        let closes = |giver: i64| {
            self.links(quest, LinkKind::Exclusive).contains(&giver)
                || self.links(giver, LinkKind::Exclusive).contains(&quest)
        };
        let mut places = Vec::new();
        for &giver in self
            .sources
            .reward_of
            .get(&item)
            .into_iter()
            .flatten()
            .filter(|g| **g != quest && !closes(**g))
        {
            for (role, kind, eid) in self.sources.relations.get(&giver).into_iter().flatten() {
                if *role == Role::End
                    && *kind != EntityKind::Item
                    && let Some(loc) = self.locate(*kind, *eid, Some(&self.sources.start.pos))
                {
                    let pre = Some(giver);
                    places.push((loc, pre));
                }
            }
        }
        ItemStart::Rewarded(places)
    }
}

/// A creature dropping an item that starts a quest: its rank (0 normal, 1 elite, 2 rare elite,
/// 3 boss, 4 rare) and how many places it is known at.
#[derive(Debug, Clone, Copy)]
pub struct Dropper {
    pub rank: i64,
    pub spawns: usize,
}

/// The chance per kill assumed for an item starting a quest when no source knows its rate.
/// Dropped by one creature, or only by unique ones (a rare elite, a boss, an NPC standing at one to
/// three places: the rogues' Elegant Letter on each trainer), it is that creature's item, looted
/// on the kill or nearly: a modest 10%. Dropped by several kinds of common mobs, it is a rare
/// find on all of them (Precessive Autocognition Assembly: about one in 900 Harvest Golems):
/// 0, below `min_start_chance`, so the quest is not planned (looted anyway when it drops).
/// Rares are not counted (`reliable_dropper`): dropped only by them, it is not planned either.
pub fn assumed_start_chance(droppers: &[Dropper]) -> f64 {
    let droppers: Vec<&Dropper> = droppers.iter().filter(|d| reliable_dropper(d.rank)).collect();
    let unique = |d: &&Dropper| matches!(d.rank, 2..=3) || (1..=3).contains(&d.spawns);
    if droppers.is_empty() {
        0.0
    } else if droppers.len() == 1 || droppers.iter().all(unique) {
        UNKNOWN_START_CHANCE
    } else {
        0.0
    }
}

/// Whether a creature of this rank is a source of an item starting a quest. Not a rare (4): one
/// spawn, a long respawn, often camped or dead (Gruff Swiftbite's Gold Pickup Schedule): its
/// common droppers are farmed instead at their own chance, if any.
pub(crate) fn reliable_dropper(rank: i64) -> bool {
    rank != 4
}

/// The chance assumed for an item starting a quest that its own creature drops (rate unknown).
pub const UNKNOWN_START_CHANCE: f64 = 0.1;

#[cfg(test)]
mod tests {
    use super::*;

    fn d(rank: i64, spawns: usize) -> Dropper {
        Dropper { rank, spawns }
    }

    #[test]
    fn an_item_of_common_mobs_is_rare() {
        // Harvesting the Harvesters: four kinds of golems and scarecrows, many of each.
        assert_eq!(assumed_start_chance(&[d(0, 29), d(0, 35), d(0, 10), d(0, 16)]), 0.0);
        // A named NPC among common ones does not make the item his (Captain Beld, Dark Iron Spies).
        assert_eq!(assumed_start_chance(&[d(0, 12), d(0, 1)]), 0.0);
        // Creatures of unknown places are not unique ones.
        assert_eq!(assumed_start_chance(&[d(1, 0), d(1, 0)]), 0.0);
    }

    #[test]
    fn an_item_of_one_creature_or_unique_ones_keeps_the_default() {
        assert_eq!(assumed_start_chance(&[d(1, 149)]), UNKNOWN_START_CHANCE);
        assert_eq!(assumed_start_chance(&[d(0, 1)]), UNKNOWN_START_CHANCE);
        // The rogues' Elegant Letter: one trainer at each place.
        assert_eq!(assumed_start_chance(&[d(0, 1); 14]), UNKNOWN_START_CHANCE);
        assert_eq!(assumed_start_chance(&[d(4, 3), d(2, 40)]), UNKNOWN_START_CHANCE);
    }

    /// Ghost Howl's Demon Dust, Blackmoss the Fetid's Fetid Skull: a rare's item is luck.
    #[test]
    fn an_item_of_rares_only_is_rare() {
        assert_eq!(assumed_start_chance(&[d(4, 57)]), 0.0);
        assert_eq!(assumed_start_chance(&[d(4, 7), d(4, 1)]), 0.0);
        // A common creature beside the rare: its own item.
        assert_eq!(assumed_start_chance(&[d(4, 7), d(0, 26)]), UNKNOWN_START_CHANCE);
    }
}
