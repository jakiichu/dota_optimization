-- Run from native with lua benchmark/tests/scenario.lua. No game files needed.
local time, tick, camera, nextId = 0, nil, nil, 0
local spells, markers, casts = {}, {}, 0
local function nothing() end
local vec = {}
function Vector(x,y,z) return setmetatable({x,y,z}, vec) end
function vec.__add(a,b) return Vector(a[1]+b[1],a[2]+b[2],a[3]+b[3]) end
function vec.__sub(a,b) return Vector(a[1]-b[1],a[2]-b[2],a[3]-b[3]) end

DOTA_TEAM_GOODGUYS, DOTA_TEAM_BADGUYS = 2, 3
DOTA_GAMERULES_STATE_GAME_IN_PROGRESS = 7
DOTA_UNIT_ORDER_ATTACK_TARGET, DOTA_UNIT_ORDER_CAST_NO_TARGET = 4, 8
local function mock(t) return setmetatable(t,{__index=function() return nothing end}) end
function CreateUnitByName(name,pos,_,_,_,team)
    nextId=nextId+1
    local id=nextId
    local ready=true
    spells[id]=function() ready=false end
    return mock({
        GetUnitName=function() return name end, GetTeamNumber=function() return team end,
        GetAbsOrigin=function(self) return self.pos end, IsAlive=function() return true end,
        IsNull=function() return false end, entindex=function() return id end,
        FindAbilityByName=function() return mock({
            EndCooldown=function() ready=true end, IsCooldownReady=function() return ready end,
            entindex=function() return id end
        }) end
    })
end
function ExecuteOrderFromTable(order)
    if order.OrderType==DOTA_UNIT_ORDER_CAST_NO_TARGET then
        spells[order.AbilityIndex]()
        casts=casts+1
    end
end
function FindClearSpaceForUnit(h,p) h.pos=p end
UTIL_Remove=nothing
local axe=CreateUnitByName("npc_dota_hero_axe",nil,true,nil,nil,2)
GameRules=mock({
    GetGameModeEntity=function(self) return self end,
    SetContextThink=function(_,_,fn) tick=fn end,
    GetGameTime=function() return time end, State_Get=function() return 7 end
})
PlayerResource=mock({
    GetSelectedHeroEntity=function() return axe end,
    SetCameraTarget=function(_,_,h) camera=h end
})
function print(s,detail)
    assert(s~="KAD5_ERROR", tostring(detail))
    if s~="KAD5_CAST" then markers[#markers+1]=s.."@"..string.format("%.1f",time) end
end
dofile("benchmark/scripts/vscripts/addon_game_mode.lua")
Activate()
for i=0,650 do
    time=i/10
    if not tick() then break end
end
local actual=table.concat(markers,",")
io.write(actual,"\n")
assert(actual=="KAD5_WARM@0.0,KAD5_BEGIN@11.0,KAD5_PAUSE@19.0,KAD5_FOREST@21.5,KAD5_PAUSE@29.5,KAD5_FIGHT@32.0,KAD5_PAUSE@40.0,KAD5_EFFECTS@42.5,KAD5_END 10@62.5")
assert(casts==40 and nextId==21 and camera==nil)
