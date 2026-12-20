-- English landmarks for selected indoor quests. These are local directions, not
-- a required boss order. Show the short cue on the task and the rest on hover.
local FG = Factoruide

FG.DungeonRooms = {
    -- Blackrock Depths. https://www.wowhead.com/classic/guide/blackrock-depths-detention-block-dungeon-strategy-wow-classic
    [82062] = {
        "Instance entrance",
        "Stop just inside the portal. Speak to the Rugged Traveler. If you have Commander Gor'shak, select his task and do the prison loop before the arena.",
    },
    [3981] = {
        "Detention Block",
        "From the entrance, take the prison loop. Get the cell key from High Interrogator Gerstahn and open Gor'shak's cell.",
    },
    [3982] = {
        "Gor'shak's cell",
        "Bring the group into the cleared cell before starting the defense. Speak to Gor'shak again once the waves stop.",
    },
    [4001] = {
        "Prison cells",
        "Take the follow-up from Gor'shak. Stay in the Detention Block and open Kharan's cell nearby. Finish his dialogue before leaving for the arena.",
    },
    [3802] = {
        "Crafting hall / shrine",
        "Exit the arena west into East Garrison. Go up the ramp and around the stands. Cross the left bridge through the Domicile to Shadowforge City. Take the far right door down to Fineous. Bring Ironfel back to the fork above the arena and take the shrine branch.",
    },
    [3907] = {
        "Black Anvil",
        "Continue down the Hall of Crafting past Fineous to the Black Anvil on the lava platform. Kill Incendius at the anvil and loot the tablet.",
    },
    [4024] = {
        "Black Iron Highway",
        "From the anvil follow the highway past the dwarves to Bael'Gar at the dead end. Use the molt on his corpse before leaving.",
    },
    [4063] = {
        "The Manufactory",
        "From East Garrison use the Shadowforge Lock. Go upstairs toward Angerforge, then take the branch into the golem workshops. Clear the constructs and loot Argelmach before the bar.",
    },
    [4081] = {
        "Highway / garrison",
        "Clear Anvilrage packs on the Black Iron Highway and in East Garrison. Check each required rank before moving on.",
    },
    [4123] = {
        "Black Vault",
        "Collect coffer keys from dwarves. From the Domicile cross into Shadowforge City and take the vault side room. Open all 12 coffers as a group and kill Doomgrip to loot the Heart.",
    },
    [4134] = {
        "Grim Guzzler cellar",
        "Cross from the Manufactory into the bar. Find the Thunderbrew kegs in the lower storage room. Break the kegs together and loot the recipe from the guards.",
    },
    [4136] = {
        "Grim Guzzler",
        "From the workshop cross the bridge to the bar. Find Ribbly with his cronies on the lower level and clear space before talking to him.",
    },
    [7201] = {
        "Foundry and anvil",
        "Check elemental kills on the descent from the Hall of Crafting to the Black Anvil. Keep collecting essences beyond the bar if needed.",
    },
    -- https://www.wowhead.com/forever/item=277129/fragment-of-the-firelands
    [97197] = {
        "Lyceum to Magmus",
        "Beyond the bar and the Seven, light both Lyceum braziers. Go through the opened doors into the statue hall and loot Magmus before the throne room.",
    },

    -- Lower Blackrock Spire. https://www.wowhead.com/classic/guide/lower-blackrock-spire-lbrs-dungeon-strategy-wow-classic
    [4903] = {
        "Lower Spire",
        "Take the lower route to the ogre platforms for Omokk, descend through the trolls to Voone, then climb past the spiders and worgs to Wyrmthalak. Search each boss area for the Important Documents.",
    },
    [4981] = {
        "Troll platforms",
        "After Omokk descend into the troll area. Look on the ledge above the lower troll packs for Bijou before continuing to Voone.",
    },
    [4982] = {
        "Bijou to Voone",
        "Speak to Bijou on the ledge, then descend into the troll rooms toward Voone. Search for her belongings and return to the ledge.",
    },
    [4983] = {
        "Bijou's ledge",
        "After returning the belongings, take Bijou's report before leaving the troll section.",
    },
    [4867] = {
        "Warosh / Urok's pile",
        "Speak to Warosh on the early patrol route. Keep a Roughshod Pike and Omokk's head. Beyond the spider section use the tribute pile to summon Urok. Return to Warosh with the mojo.",
    },
    [4862] = {
        "Spider tunnels",
        "After the troll and orc rooms, enter the webbed passages. Collect eggs near Mother Smolderweb before climbing out.",
    },
    [4866] = {
        "Mother Smolderweb",
        "In the spider tunnels get Mother's Milk from Smolderweb. Keep the debuff for Ragged John outside. Warn the group against cleansing it.",
    },
    [4729] = {
        "Worg pens",
        "Continue from the spider tunnels past the Urok area to the worg pens. Cage a live pup before the group clears the packs.",
    },
    [4724] = {
        "Worg pens",
        "Beyond the spider tunnels follow the worg packs into Halycon's den. Be ready for Gizrul after the kill.",
    },

    -- Blackmaw Hold. https://www.method.gg/wow-forever/dungeons/blackmaw-hold
    [92069] = {
        "Opening patrols",
        "Sweep the outdoor area for Bonesnout's patrol and loot the tusks. Get the claws from Withermaw. Check both drops before leaving.",
    },
    [92343] = {
        "Root cap sweep",
        "Scan the ground for Nordrassil Root Caps between pulls. Check for ten before leaving the instance.",
    },
    [97198] = {
        "Bloodmane's room",
        "Look for the room full of Blackmaw Devotees. Clear them before pulling Elder Shaman Bloodmane and loot his ritual totem.",
    },
    [97327] = {
        "Boss loot",
        "Loot bosses from the opening patrols onward. Check the pouch count before moving from Bloodmane to the later fights.",
    },

    -- Dire Maul. https://www.icy-veins.com/wow-classic/dire-maul-east-dungeon-guide
    [7441] = {
        "East entrance",
        "Speak to Pusillin at the start of East. Follow the imp along the upper walkway and down the ramp. Talk at each stop until he fights, then loot the book.",
    },
    [7489] = {
        "East, upper platform",
        "Retrace the ramp from Pusillin to the room passed on the chase. Take the rising ramp inside to Lethtendris and loot the web.",
    },
    [7481] = {
        "Library",
        "Leave East for the north wing. From the courtyard take the library passage to the Athenaeum. Search the skeletal remains near the Lorekeepers.",
    },

    -- Stratholme. https://www.wowhead.com/classic/guide/classic-wow-stratholme-dungeon-quests
    [5214] = {
        "Live side, smoke shop",
        "From the main gate search the street shops for Grimm's sign. Open the tobacco box and be ready for Ezra.",
    },
    [5212] = {
        "Undead streets",
        "Collect flesh samples as you clear undead packs on the way to the ziggurats. Check the count before the slaughterhouse.",
    },
    [5243] = {
        "Street supply crates",
        "Check supply crates in the streets between gates. Open one at a time away from patrols and loot the holy water.",
    },
    [5251] = {
        "Scarlet Bastion",
        "Follow the live side through the Scarlet defenses into the Bastion. Take the archive side room near the end. Kill Galford and burn the archive before leaving.",
    },
    [5122] = {
        "Chapel / Bastion",
        "Speak to Aurius in the chapel by the service entrance. In the live wing open the chest behind Malor in the Scarlet Bastion. Return to the chapel before fighting the Baron.",
    },
    [5125] = {
        "Baron's room",
        "After the ziggurats go through Slaughter Square and the abomination fight. Defeat Rivendare with Aurius present. Speak to dying Aurius here, not back at the chapel.",
    },

    -- Scholomance. https://www.icy-veins.com/wow-classic/scholomance-quests-guide
    [5341] = {
        "Four deed stops",
        "Search the first large room for Southshore, the room before the whelps for Tarren Mill, Ras's laboratory for Brill and Alexei's vault for Caer Darrow. Check tables and shelves.",
    },
    [5529] = {
        "Whelp room",
        "Take the route toward Rattlegore. Clear the hatchlings above the Great Ossuary before descending.",
    },
    [8258] = {
        "Great Ossuary",
        "Go downstairs from the whelps and clear Rattlegore's basement. Use the Divination Scryer in the center, survive the waves and loot Darkreaver.",
    },
    [5382] = {
        "Upper study rooms",
        "From the central study check the upper side rooms for Krastinov. Kill him and burn both sets of remains before leaving his room.",
    },
}

-- Elven Legends has a second faction pickup for the same remains.
FG.DungeonRooms[7482] = FG.DungeonRooms[7481]
