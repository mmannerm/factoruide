-- Horde sewer key. https://www.icy-veins.com/wow-forever/city-of-dalaran-guide
local function has(steps, q)
    for _, s in ipairs(steps) do
        if s.q == q then return true end
    end
end

local function dalaran(b)
    local lvl = math.max(30, b.level)
    local function npc(kind, q, name, modera, pre)
        local who = modera and "Image of Archmage Modera" or "Magus Wordeen Voidglare"
        local label = kind == "accept" and ("Accept " .. name .. " from ") or ("Turn in " .. name .. " to ")
        return {
            k = kind,
            q = q,
            t = label .. who,
            e = "npc",
            ic = "npc",
            n = who,
            id = modera and 269127 or 2410,
            m = modera and 1421 or 1424,
            x = modera and 68.62 or 61.6,
            y = modera and 45.13 or 20.85,
            lvl = lvl,
            min = 30,
            pre = pre,
            kp = true,
        }
    end
    local function field(q, slot, id, name, text, x, y)
        local kill = q == 545
        return {
            k = "objective",
            q = q,
            slot = slot,
            o = slot,
            e = kill and "npc" or "item",
            id = id,
            min = 30,
            n = name,
            t = text,
            m = 1416,
            x = x,
            y = y,
            ic = kill and "kill" or "get",
            lvl = lvl,
            kp = true,
        }
    end
    local key = {
        npc("accept", 544, "Prison Break In"),
        npc("accept", 93680, "Key to the City"),
        field(544, 2, 3689, "Bloodstone Marble", "Loot Ricter for the Bloodstone Marble", 19.74, 87.25),
        field(544, 1, 3691, "Bloodstone Wedge", "Loot Dermot for the Bloodstone Wedge", 19.34, 88.69),
        field(544, 3, 3690, "Bloodstone Shard", "Loot Alina for the Bloodstone Shard", 19.83, 89.08),
        field(
            544,
            4,
            3688,
            "Bloodstone Oval",
            "Loot Kegan Darkmar upstairs. Watch for Warden Belamoore and clear the stairs first.",
            17.19,
            86.12
        ),
        field(93680, 1, 279469, "Grimy Key", "Open the Warden's Footlocker for the Grimy Key", 16.35, 89.31),
        npc("turnin", 544, "Prison Break In"),
        npc("turnin", 93680, "Key to the City"),
        npc("accept", 545, "Dalaran Patrols", false, { 544, 93680 }),
        field(
            545,
            2,
            2359,
            "Elemental Slave",
            "Kill Elemental Slaves until the quest log credits the objective",
            16.1,
            76.42
        ),
        field(
            545,
            1,
            2358,
            "Dalaran Summoner",
            "Kill Dalaran Summoners until the quest log credits the objective",
            15.92,
            75.52
        ),
        npc("turnin", 545, "Dalaran Patrols"),
        npc("accept", 92434, "Blood in the Streets", false, { 545, 93680 }),
        npc("turnin", 92434, "Blood in the Streets", true),
        npc("accept", 96984, "Heart of Disruption (keep the Dalaran Sewer Key)", true, { 92434 }),
    }
    local chain, prep = {}, {}
    for _, s in ipairs(key) do
        chain[s.q] = true
    end
    for _, s in ipairs(b.prep) do
        if not chain[s.q] then prep[#prep + 1] = s end
    end
    for _, s in ipairs(key) do
        s.batch = 96984
        prep[#prep + 1] = s
    end
    b.prep = prep
    if not has(b.run, 96984) then
        local objective = {
            k = "objective",
            q = 96984,
            di = true,
            external = true,
            e = "dungeon",
            id = b.run[1].id,
            lvl = b.level,
            slot = 1,
            o = 1,
            n = "Arcane Mote",
            t = "Heart of Disruption: speak to Modera at the Violet Citadel, follow her portal with the group and loot the final boss for the Arcane Mote",
        }
        local at = #b.run + 1
        while at > 2 and b.run[at - 1].k == "turnin" do
            at = at - 1
        end
        table.insert(b.run, at, objective)
    end
    if not has(b.finish, 96984) then b.finish[#b.finish + 1] = npc("turnin", 96984, "Heart of Disruption") end
end

-- https://www.warcrafttavern.com/forever/guides/razorfen-kraul-quests
local function kraul(b)
    local prep, insertAt = {}, 1
    for _, s in ipairs(b.prep) do
        if s.q ~= 1221 or s.k ~= "objective" or (s.id ~= 5897 and s.id ~= 5880 and s.id ~= 6684) then
            prep[#prep + 1] = s
        end
        if s.q == 1221 and s.k == "accept" then
            insertAt = #prep + 1
            s.t =
                "Accept Blueleaf Tubers from Mebok Mizzyrix. Check for the Command Stick and take the manual and crate beside him."
        end
    end
    if has(prep, 1221) or has(b.run, 1221) then
        local function tool(id, name, text, x, y)
            table.insert(prep, insertAt, {
                k = "objective",
                q = 1221,
                batch = 1221,
                e = "item",
                ic = "get",
                slot = 0,
                id = id,
                c = 1,
                n = name,
                t = text,
                m = 1413,
                x = x,
                y = y,
                lvl = b.level,
            })
            insertAt = insertAt + 1
        end
        tool(
            5897,
            "Snufflenose Owner's Manual",
            "Take and read the Snufflenose Owner's Manual beside Mebok",
            62.33,
            37.64
        )
        tool(5880, "Crate With Holes", "Take the Crate With Holes beside Mebok", 62.32, 37.63)
        tool(
            6684,
            "Snufflenose Command Stick",
            "Check your bags for the Snufflenose Command Stick from Mebok before leaving Ratchet",
            62.37,
            37.63
        )
    end
    b.prep = prep
    for _, s in ipairs(b.run) do
        if s.q == 1221 and s.k == "objective" then
            s.t = "Blueleaf Tubers: summon the gopher with the crate, use the Command Stick and collect 6 tubers"
        end
        if s.q == 6522 and s.k == "accept" then s.t = "Loot Charlga's Small Scroll to start An Unholy Alliance." end
    end
    -- Willix starts the escort immediately. Keep all three rows on the same
    -- quest so skipping the offer also skips the escort and hand-in.
    if not has(b.run, 1144) and not has(b.finish, 1144) then
        local function willix(kind, text)
            b.run[#b.run + 1] = {
                k = kind,
                q = 1144,
                lvl = b.level,
                di = true,
                e = "npc",
                id = 4508,
                n = "Willix the Importer",
                t = text,
                es = kind == "accept",
                min = 22,
            }
        end
        willix(
            "accept",
            "Optional: after Charlga, accept Willix the Importer in the nearby tent only when ready. Skip this pickup to pass."
        )
        willix("objective", "Protect Willix on the way to the entrance. Wait for quest credit before leaving.")
        willix("turnin", "Turn in Willix the Importer to Willix at the entrance portal.")
    end
end

-- Camp Gev'rek is outside Thunder Bluff on the Mulgore map.
local camp = { [96774] = true, [97196] = true, [96776] = true, [96775] = true, [97197] = true, [97198] = true }

-- Keep the original solo indexes and the full dungeon plan. An optional
-- visit borrows only the indicated steps of this particular export.
local function visits(b, class)
    b.visits = nil
    local function add(label, anchor, ids, opts)
        local stop = opts or {}
        local wanted = {}
        for _, q in ipairs(ids) do
            wanted[q] = true
        end
        local rows = {}
        for i, s in ipairs(b.prep) do
            if
                wanted[s.q]
                and (not stop.map or s.m == stop.map)
                and not (s.q == stop.untilPickup and s.k == "turnin")
                and not (s.q == stop.returnFirst and s.k == "accept")
            then
                if s.k ~= "accept" then stop.chain = true end
                rows[#rows + 1] = i
                wanted[s.q] = "found"
                if s.k == "accept" and s.q == anchor then stop.anchor = i end
            end
        end
        for _, found in pairs(wanted) do
            if found ~= "found" then return end
        end
        if not (stop.anchor or stop.m or stop.approach) then return end
        if stop.pair then
            -- Both pickups, then both sets of objectives, then both hand-ins.
            local ordered = {}
            for _, kind in ipairs({ "accept", "objective", "turnin" }) do
                for _, index in ipairs(rows) do
                    local s = b.prep[index]
                    if (s.q == anchor or s.q == stop.pair) and s.k == kind then table.insert(ordered, index) end
                end
            end
            for _, index in ipairs(rows) do
                local q = b.prep[index].q
                if q ~= anchor and q ~= stop.pair then table.insert(ordered, index) end
            end
            rows = ordered
        end
        stop.rows, stop.label = rows, label
        b.visits = b.visits or {}
        table.insert(b.visits, stop)
    end
    add("Grom'gol", 629, { 629, 95748, 95770, 95773, 95776, 95775 }, { min = 37 })
    add(
        "Da'grosh",
        94748,
        { 94748, 94745, 94768, 94975, 95278 },
        { map = 2548, after = 94744, pair = 94745, untilPickup = 95278 }
    )
    add("Rog'mar", 94968, { 95278, 94968, 94972 }, { requires = 95278, min = 40, returnFirst = 95278 })
    add("Gadgetzan", 2865, { 2865 })
    add("Kargath", 4081, { 4081 })
    add("Camp Mojache", 7489, { 7489, 7441, 7481 })
    add("Flame Crest", nil, { 4862, 4729, 4866 }, { m = 1428, x = 79.95, y = 45.4 })
    add("Blackmaw", 97327, { 97327 }, { seconds = 145 })
    if class == 4 then
        add("Ravenholdt", 8234, { 8234 }, { map = 1416 })
        add("Xylem", nil, { 8234, 8235, 8236 }, { map = 1447, m = 1447, x = 22.56, y = 51.42, requires = 8234 })
    end
    -- A guide made mid-leveling can have only some of the chapel quests left.
    -- Anchor on the first exported giver and reuse these rows on the approach.
    local function hub(label, minimum, quests)
        local rows = {}
        for i, s in ipairs(b.prep) do
            if s.k == "accept" and quests[s.q] then
                s.min = math.max(s.min or 0, minimum)
                rows[#rows + 1] = i
            end
        end
        if #rows == 0 then return end
        b.visits = b.visits or {}
        b.visits[#b.visits + 1] = { label = label, anchor = rows[1], rows = rows, approach = true }
    end
    if b.run[1].id == 2017 then
        hub("Light's Hope Chapel", 55, { [5212] = true, [5214] = true, [5243] = true, [5251] = true })
    elseif b.run[1].id == 1583 then
        hub("Darkstone Tablet", 57, { [4768] = true })
    end
    add("Razorfen Downs", nil, { 6626 }, { approach = true })
    add("Maraudon", nil, { 7029, 7064, 7044 }, { approach = true })
end

return function(guide)
    for _, b in ipairs(guide.branches) do
        if guide.faction == "Horde" then
            for _, s in ipairs(b.prep) do
                if s.k == "accept" and s.q == 4081 then
                    s.t = "Click the WANTED notice in Kargath for KILL ON SIGHT: Dark Iron Dwarves."
                end
                if s.k == "accept" and s.m == 1412 and camp[s.q] then s.via = 1456 end
            end
        end
        local id = b.run[1].id
        if id == 16544 and guide.faction == "Horde" then dalaran(b) end
        if id == 491 then kraul(b) end
        if guide.faction == "Horde" then visits(b, guide.class) end
    end
end
