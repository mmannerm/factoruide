-- Called by scripts/hybrid-guide.py. Parse both inputs with the addon's data-only reader.
Factoruide = { On = function() end, T = function(s) return s end }
StaticPopupDialogs = {}
dofile("addon/Factoruide_Guide/Import.lua")
local import = Factoruide.Import
local function read(path, name)
    local file = assert(io.open(path, "rb"))
    local data = assert(import.Run(file:read("*a")))
    file:close()
    local r = assert(data.Routes[name])
    assert(not r.players and not r.branches and not import.TooNew(r), "need ordinary single-player routes")
    return r
end
local solo, dungeons = read(arg[1], arg[2]), read(arg[3], arg[4])
for _, key in ipairs({ "class", "race", "faction", "fromLevel", "toLevel" }) do
    assert(solo[key] == dungeons[key], "different " .. key)
end

local leaf = {}
for line in io.lines() do
    local q, l = line:match("^(%d+) (%d+)$")
    leaf[tonumber(q)] = tonumber(l)
end
local function dependencies(step, visit)
    for _, id in ipairs(step.pre or {}) do
        visit(id)
    end
    for _, id in ipairs(step.pa or {}) do
        visit(id)
    end
end
for _, r in ipairs({ solo, dungeons }) do
    for _, step in ipairs(r.steps) do
        if step.q and (step.kp or step.rw) then leaf[step.q] = nil end
        dependencies(step, function(id) leaf[id] = nil end)
    end
end
for _, step in ipairs(solo.steps) do
    assert(step.k ~= "dungeon" and not step.di, "base must be solo")
    if step.k == "accept" and leaf[step.q] then
        for level = step.lvl + 1, 59 do
            local grey = level < 40 and level - 5 - math.floor(level / 10) or level - 1 - math.floor(level / 5)
            if leaf[step.q] <= grey + 2 then
                step.retire = level
                break
            end
        end
    end
end

local steps, pickups = dungeons.steps, {}
solo.branches = {}
for i, entrance in ipairs(steps) do
    if entrance.k == "accept" then pickups[entrance.q] = entrance end
    if entrance.k == "dungeon" then
        local b = { name = entrance.n, level = entrance.lvl, prep = {}, run = { entrance }, finish = {} }
        local inside, needed = {}, {}
        local function requirePickup(q)
            if not pickups[q] or needed[q] then return end
            needed[q] = true
            dependencies(pickups[q], requirePickup)
        end
        local j = i + 1
        while steps[j] and steps[j].di do
            local s = steps[j]
            if s.q then
                inside[s.q] = true
                requirePickup(s.q)
                if pickups[s.q] then s.external = true end
            end
            b.run[#b.run + 1] = s
            j = j + 1
        end
        assert(#b.run > 1, "missing indoor objectives for " .. entrance.n)
        for k = 1, i - 1 do
            local s = steps[k]
            if needed[s.q] then
                assert(not s.di, "prerequisite in another dungeon: " .. s.q)
                b.prep[#b.prep + 1] = s
            end
        end
        for k = j, #steps do
            local s = steps[k]
            if inside[s.q] and not s.di then b.finish[#b.finish + 1] = s end
        end
        -- A branch starts anywhere. Never replay a path from the original approach.
        for _, list in ipairs({ b.prep, b.run, b.finish }) do
            for _, s in ipairs(list) do
                s.wp = nil
            end
        end
        solo.branches[#solo.branches + 1] = b
    end
end
assert(#solo.branches > 0, "no dungeons")
dofile("addon/tools/hybrid-prep.lua")(solo)
solo.created = os.time()
local text = "local FG=Factoruide\nFG.Routes=FG.Routes or {}\nFG.Routes["
    .. string.format("%q", arg[5])
    .. "]="
    .. assert(import.Serialize(solo)):sub(8)
assert(import.Run(text))
print(text)
