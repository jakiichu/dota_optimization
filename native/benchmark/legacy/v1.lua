-- Kadroskop, local 5v5 workload. No network or console commands.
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

function Precache(context)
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
    local ready, start, wave, pending = nil,nil,0,{}
    local function tick()
        local t=GameRules:GetGameTime()
        if not ready then
            local axe=PlayerResource:GetSelectedHeroEntity(0)
            if not axe or GameRules:State_Get()~=DOTA_GAMERULES_STATE_GAME_IN_PROGRESS then return 0.25 end
            prepare(axe)
            ready=t
            print("KAD5_WARM")
            return 0.1
        end
        PlayerResource:SetCameraTarget(0,heroes[1])
        if not start then
            if t-ready<9 then return 0.1 end
            start=t
            print("KAD5_BEGIN")
        end
        local elapsed=t-start
        for i,h in ipairs(heroes) do
            assert(h:IsAlive(),h:GetUnitName())
            h:SetHealth(h:GetMaxHealth())
            if pending[i] and not spells[i]:IsCooldownReady() then
                pending[i]=false
                casts[i]=casts[i]+1
            end
        end
        if elapsed>=20 then
            local active=0
            for i,n in ipairs(casts) do
                print("KAD5_CAST",roster[i][1],n)
                if n>0 then active=active+1 end
            end
            print("KAD5_END "..active)
            PlayerResource:SetCameraTarget(0,nil)
            return nil
        end
        if wave<4 and elapsed>=wave*5 then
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
        if not ok then print("KAD5_ERROR",delay) return nil end
        return delay
    end,0.5)
end
