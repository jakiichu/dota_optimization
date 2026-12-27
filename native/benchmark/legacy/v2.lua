-- Kadroskop, local workload v2. No network or console commands.
local roster = {
    {"axe", "axe_berserkers_call"},
    {"earthshaker", "earthshaker_echo_slam"},
    {"crystal_maiden", "crystal_maiden_freezing_field"},
    {"zuus", "zuus_thundergods_wrath"},
    {"sven", "sven_warcry"},
    {"tidehunter", "tidehunter_ravage"},
    {"queenofpain", "queenofpain_scream_of_pain"},
    {"slardar", "slardar_slithereen_crush"},
    {"centaur", "centaur_hoof_stomp"},
    {"omniknight", "omniknight_guardian_angel"},
}

local creeps = {"npc_dota_creep_goodguys_melee", "npc_dota_creep_badguys_melee",
    "npc_dota_creep_goodguys_ranged", "npc_dota_creep_badguys_ranged",
    "npc_dota_neutral_centaur_khan", "npc_dota_neutral_centaur_outrunner"}

function Precache(context)
    for _, name in ipairs(creeps) do PrecacheUnitByNameSync(name, context) end
    for _, spec in ipairs(roster) do
        PrecacheUnitByNameSync("npc_dota_hero_" .. spec[1], context)
    end
end

function Activate()
    local mode = GameRules:GetGameModeEntity()
    GameRules:SetHeroSelectionTime(2)
    GameRules:SetStrategyTime(0)
    GameRules:SetShowcaseTime(0)
    GameRules:SetPreGameTime(3)
    PlayerResource:SetCustomTeamAssignment(0, DOTA_TEAM_GOODGUYS)
    mode:SetCustomGameForceHero("npc_dota_hero_axe")
    GameRules:SetCustomGameSetupTimeout(0)
    mode:SetDaynightCycleDisabled(true)
    GameRules:SetTimeOfDay(0.3)
    local heroes, spells, casts = {}, {}, {}
    local center = Vector(0,0,0)
    local function prepare(axe)
        for i, spec in ipairs(roster) do
            local team = i <= 5 and DOTA_TEAM_GOODGUYS or DOTA_TEAM_BADGUYS
            local pos = center + Vector(i <= 5 and -155 or 155, ((i-1)%5-2)*115,0)
            local name = "npc_dota_hero_" .. spec[1]
            local h = i == 1 and axe or CreateUnitByName(name,pos,true,nil,nil,team)
            assert(h and h:GetUnitName()==name and h:GetTeamNumber()==team,name)
            h:SetIdleAcquire(false)
            FindClearSpaceForUnit(h,pos,true)
            h:SetForwardVector(Vector(i<=5 and 1 or -1,0,0))
            h:SetBaseHealthRegen(5000)
            h:SetBaseStrength(500)
            h:SetBaseManaRegen(1000)
            local spell = h:FindAbilityByName(spec[2])
            assert(spell,spec[2])
            spell:SetLevel(1)
            heroes[i], spells[i], casts[i] = h, spell, 0
        end
        PlayerResource:SetCameraTarget(0,axe)
    end
    local units = {}
    local function spawn(id, pos, team)
        local unit = assert(CreateUnitByName(creeps[id],pos,true,nil,nil,team))
        unit:SetBaseHealthRegen(1000)
        units[#units+1] = unit
        return unit
    end
    local function attack(unit, target)
        ExecuteOrderFromTable({UnitIndex=unit:entindex(), OrderType=DOTA_UNIT_ORDER_ATTACK_TARGET,
            TargetIndex=target:entindex(), Queue=false})
    end
    local function clear()
        for _, u in ipairs(units) do
            if not u:IsNull() then UTIL_Remove(u) end
        end
        units = {}
    end
    local function lane(axe)
        FindClearSpaceForUnit(axe, Vector(-360,-360,0),true)
        axe:SetBaseHealthRegen(5000)
        for i=1,4 do
            local offset = Vector((i-2)*90,(2-i)*90,0)
            local dist = i==4 and 420 or 200
            local a = spawn(i==4 and 3 or 1,offset-Vector(dist,dist,0),DOTA_TEAM_GOODGUYS)
            local b = spawn(i==4 and 4 or 2,offset+Vector(dist,dist,0),DOTA_TEAM_BADGUYS)
            attack(a,b)
            attack(b,a)
            if i==1 then attack(axe,b) end
        end
    end
    local function forest(axe)
        clear()
        local camp = Vector(-3100,-1900,256)
        FindClearSpaceForUnit(axe,camp,true)
        for i=-1,1 do
            local creep = spawn(i==0 and 5 or 6,axe:GetAbsOrigin()+Vector(190,120*i,0),DOTA_TEAM_BADGUYS)
            attack(creep,axe)
            if i==0 then attack(axe,creep) end
        end
    end
    local axe, ready, start, wave, pending = nil,nil,nil,0,{}
    local phase = 0
    local function tick()
        local t=GameRules:GetGameTime()
        if not ready then
            axe=PlayerResource:GetSelectedHeroEntity(0)
            if not axe or GameRules:State_Get()~=DOTA_GAMERULES_STATE_GAME_IN_PROGRESS then return 0.25 end
            FindClearSpaceForUnit(axe,Vector(-360,-360,0),true)
            ready=t
            print("KAD5_WARM")
        end
        PlayerResource:SetCameraTarget(0,axe)
        if not start then
            if t-ready<9 then return 0.1 end
            lane(axe)
            phase=1
            start=t
            print("KAD5_BEGIN")
        end
        local elapsed=t-start
        assert(axe:IsAlive(),"axe")
        if phase==1 and elapsed>=8 then
            forest(axe)
            phase=2
            print("KAD5_FOREST")
        elseif phase==2 and elapsed>=16 then
            clear()
            prepare(axe)
            for i,h in ipairs(heroes) do attack(h,heroes[(i+4)%10+1]) end
            phase=3
            print("KAD5_FIGHT")
        elseif phase==3 and elapsed>=24 then
            phase=4
            print("KAD5_EFFECTS")
        end
        if phase<3 then return 0.1 end
        for i,h in ipairs(heroes) do
            assert(h:IsAlive(),h:GetUnitName())
            h:SetHealth(h:GetMaxHealth())
            if pending[i] and not spells[i]:IsCooldownReady() then
                pending[i]=false
                casts[i]=casts[i]+1
            end
        end
        if elapsed>=44 then
            local active=0
            for i,n in ipairs(casts) do
                print("KAD5_CAST",roster[i][1],n)
                if n>0 then active=active+1 end
            end
            print("KAD5_END "..active)
            PlayerResource:SetCameraTarget(0,nil)
            return nil
        end
        if phase==4 and wave<4 and elapsed>=24+wave*5 then
            wave=wave+1
            for i,h in ipairs(heroes) do
                local spell=spells[i]
                h:Interrupt()
                spell:EndCooldown()
                h:GiveMana(1000)
                pending[i]=true
                ExecuteOrderFromTable({UnitIndex=h:entindex(),OrderType=DOTA_UNIT_ORDER_CAST_NO_TARGET,AbilityIndex=spell:entindex(),Queue=false})
                ExecuteOrderFromTable({UnitIndex=h:entindex(),OrderType=DOTA_UNIT_ORDER_ATTACK_TARGET,TargetIndex=heroes[(i+4)%10+1]:entindex(),Queue=true})
            end
        end
        return 0.1
    end
    mode:SetContextThink("kad5",function()
        local ok,delay=pcall(tick)
        if not ok then PlayerResource:SetCameraTarget(0,nil) print("KAD5_ERROR",delay) return nil end
        return delay
    end,0.5)
end
