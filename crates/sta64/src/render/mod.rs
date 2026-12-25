//! Everything drawn: models, sprites, particles, planets, nebulae, the sky and
//! the ships on the map (docs/WORKPLAN.md, RND lane).

pub mod action_camera;
pub mod anim;
pub mod build_visuals;
pub mod appearance;
pub mod asteroid_field;
pub mod belts;
pub mod decals;
pub mod construction;
pub mod cull;
pub mod fog;
pub mod fog_objects;
pub mod fog_pattern;
pub mod fx;
pub mod safe_mode;
pub mod seat_colours;
pub mod ghost;
pub mod gui_sprites;
pub mod hulls;
pub mod lod_switch;
pub mod map_grid;
pub mod mapped;
pub mod marks;
pub mod materials;
pub mod mining;
pub mod orbital_beam;
pub mod model_scene;
pub mod moons;
pub mod nebula;
pub mod nebula_lowres;
pub mod overlays;
pub mod particles;
pub mod path_debug;
pub mod planet;
pub mod planet_rules;
pub mod post;
pub mod profile;
pub mod quality;
pub mod race_colours;
pub mod render_scale;
pub mod shared_team_colour;
pub mod reveal;
pub mod rock;
pub mod shader_shadow;
pub mod shadows;
pub mod shot_director;
pub mod space;
pub mod spin;
pub mod station_copies;
pub mod stock;
pub mod stock_font;
pub mod sprite_font;
pub mod sprites;
pub mod strategic;
pub mod surfaces;
pub mod team_colour_option;
pub mod textures;
#[expect(dead_code, reason = "the baked font waits for its text material; until then only tests read parts of it")]
pub mod ui_font;
pub mod units;
mod turrets;
pub mod wireframe;

#[cfg(test)]
mod clock_guard;
#[cfg(test)]
mod gpu_shaders;
#[cfg(test)]
mod shadows_gpu;
