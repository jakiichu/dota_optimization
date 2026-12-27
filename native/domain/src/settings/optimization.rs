#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Optimization {
    #[default]
    Off,
    Light,
    Aggressive,
}

impl Optimization {
    pub const MODELS: &'static str = "map_enable_portrait_worlds";

    pub fn commands_for(
        self,
        manual_models: bool,
    ) -> impl Iterator<Item = (&'static str, &'static str)> {
        self.commands()
            .filter(move |(key, _)| !manual_models || *key != Self::MODELS)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Выкл.",
            Self::Light => "Облегчённый",
            Self::Aggressive => "Агрессивный",
        }
    }

    pub fn commands(self) -> impl Iterator<Item = (&'static str, &'static str)> {
        self.legacy_commands().filter(|(key, _)| {
            !matches!(
                *key,
                "dota_selection_groups"
                    | "violence_ablood"
                    | "violence_agibs"
                    | "violence_hblood"
                    | "violence_hgibs"
                    | "dota_portrait_animate"
                    | "panorama_allow_transitions"
                    | "dota_disable_particle_lights"
                    | "r_draw_selected_ring"
                    | "con_enable"
                    | "dota_sf_hud_disable_fade"
                    | "dota_hero_auto_graball"
                    | "engine_enable_frametime_warnings"
            )
        })
    }

    pub fn legacy_commands(self) -> impl Iterator<Item = (&'static str, &'static str)> {
        COMMANDS.iter().filter_map(move |&(key, value, light)| {
            (self == Self::Aggressive || (self == Self::Light && light)).then_some((key, value))
        })
    }

    pub fn override_for(self, key: &str) -> Option<&'static str> {
        self.commands().find(|(k, _)| *k == key).map(|(_, v)| v)
    }
}

pub const TEAM_COLORS: &[(&str, &str)] = &[
    ("dota_unit_use_player_color", "1"),
    ("dota_friendly_color", "0 255 255"),
    ("dota_enemy_color", "255 0 255"),
];

// In tested order. The flag selects the four graphics groups shared by both modes.
// Keep this list stable: it also identifies existing managed blocks.
const COMMANDS: &[(&str, &str, bool)] = &[
    ("dota_selection_groups", "0", false),
    ("violence_ablood", "0", false),
    ("violence_agibs", "0", false),
    ("violence_hblood", "0", false),
    ("violence_hgibs", "0", false),
    ("dota_portrait_animate", "0", false),
    ("r_deferred_additive_pass", "0", true),
    ("r_deferred_simple_light", "0", true),
    ("r_ssao", "0", true),
    ("r_dota_normal_maps", "0", true),
    ("r_dota_allow_parallax_mapping", "0", true),
    ("dota_ambient_creatures", "0", true),
    ("dota_ambient_cloth", "0", true),
    ("r_grass_quality", "0", true),
    ("r_dota_fxaa", "1", true),
    ("r_deferred_specular", "0", true),
    ("r_deferred_specular_bloom", "0", true),
    ("dota_cheap_water", "1", true),
    ("r_deferred_height_fog", "0", true),
    ("r_dashboard_render_quality", "0", false),
    ("r_experimental_lag_limiter", "0", false),
    ("r_dota_allow_wind_on_trees", "0", true),
    ("r_dota_bloom_compute_shader", "1", true),
    ("r_texturefilteringquality", "0", true),
    ("cl_particle_fallback_base", "4", false),
    ("cl_globallight_shadow_mode", "0", true),
    ("panorama_allow_transitions", "0", false),
    ("cl_particle_fallback_multiplier", "4", false),
    ("cl_particle_sim_fallback_base_multiplier", "5", false),
    ("cl_particle_sim_fallback_threshold_ms", "2.5", false),
    ("cl_aggregate_particles", "1", false),
    ("cl_retire_low_priority_lights", "1", true),
    ("csm_viewmodel_shadows", "0", true),
    ("dota_allow_clientside_particles", "0", false),
    ("dota_disable_particle_lights", "1", false),
    ("lb_shadow_texture_height_override", "128", true),
    ("lb_shadow_texture_width_override", "128", true),
    ("lb_dynamic_shadow_resolution_base", "128", true),
    ("lb_dynamic_shadow_resolution_delay", "3", true),
    ("r_dota_spotlight_shadows_resolution", "128", true),
    ("r_character_decal_resolution", "256", true),
    ("r_aoproxy_cull_dist", "4", true),
    ("r_aoproxy_min_dist", "3", true),
    ("r_dota_shadow_ambient_light", "0", true),
    ("r_dota_local_light_compute", "0", true),
    ("r_light_flickering_enabled", "0", true),
    ("r_particle_max_detail_level", "0", false),
    ("r_particle_max_texture_layers", "2", false),
    ("r_particle_cables_cast_shadows", "0", false),
    ("r_dota_allow_spotlight_shadows", "0", true),
    ("r_dota_allow_desaturate_layers", "0", true),
    ("r_dota_color_correction", "0", true),
    ("r_dota_render_2d_skybox", "0", true),
    ("r_draw_selected_ring", "0", false),
    ("r_depth_of_field", "0", true),
    ("sc_clutter_density_full_size", "0.04", true),
    ("sc_shadow_depth_bias", "64", true),
    ("engine_enable_frametime_warnings", "0", false),
    ("dota_defer_panorama_on_sim_ticks", "0", false),
    ("con_enable", "1", false),
    ("dota_unit_fly_particle", "0", false),
    ("dota_sf_hud_disable_fade", "1", false),
    ("dota_building_destruction_effects", "0", false),
    ("r_decal_cullsize", "0", true),
    ("r_dynamiclighting", "0", true),
    ("r_dota_disable_weather_particles", "1", true),
    ("r_renderoverlayfragment", "0", true),
    ("dota_hero_auto_graball", "1", false),
    ("map_enable_portrait_worlds", "0", false),
];

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn modes_share_graphics_but_keep_the_fps_cap_independent() {
        use Optimization::*;
        assert_eq!(Off.commands().count(), 0);
        assert_eq!(Light.commands().count(), 41);
        assert_eq!(Aggressive.commands().count(), 56);
        for mode in [Light, Aggressive] {
            assert_eq!(mode.override_for("fps_max"), None);
            assert_eq!(mode.override_for("fps_max_ui"), None);
            assert_eq!(mode.override_for("r_dota_fxaa"), Some("1"));
            assert_eq!(mode.override_for("r_ssao"), Some("0"));
        }
        assert_eq!(Light.override_for("map_enable_portrait_worlds"), None);
        assert_eq!(
            Aggressive.override_for("map_enable_portrait_worlds"),
            Some("0")
        );
    }
}
