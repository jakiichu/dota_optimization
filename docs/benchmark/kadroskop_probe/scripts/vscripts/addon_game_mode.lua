function Activate()
    print("KADRO_V2_ACTIVATE")
    local mode = GameRules:GetGameModeEntity()
    GameRules:SetHeroSelectionTime(2)
    GameRules:SetStrategyTime(0)
    GameRules:SetShowcaseTime(0)
    GameRules:SetPreGameTime(3)
    PlayerResource:SetCustomTeamAssignment(0, DOTA_TEAM_GOODGUYS)
    mode:SetCustomGameForceHero("npc_dota_hero_axe")
    GameRules:SetCustomGameSetupTimeout(0)
    local n = 0
    local start = nil
    mode:SetContextThink("kad_probe", function()
        n = n + 1
        local t = GameRules:GetGameTime()
        local hero = PlayerResource:GetSelectedHeroEntity(0)
        if n % 5 == 1 then print("KADRO_V2_STATE", GameRules:State_Get(), t) end
        if n > 120 then print("KADRO_V2_TIMEOUT") return nil end
        if not hero or GameRules:State_Get() ~= DOTA_GAMERULES_STATE_GAME_IN_PROGRESS then return 1 end
        if not start then
            PlayerResource:SetCameraTarget(0, hero)
            start = t
            print("KADRO_V2_BEGIN", hero:GetUnitName(), t)
        elseif t - start >= 10 then
            PlayerResource:SetCameraTarget(0, nil)
            print("KADRO_V2_END", t)
            return nil
        end
        return 1
    end, 1)
end
