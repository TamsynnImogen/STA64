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
pub mod named_node;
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
pub mod replaced;
pub mod rock;
pub mod shader_shadow;
pub mod shadows;
pub mod shot_director;
pub mod space;
pub mod spin;
pub mod station_copies;
pub mod stock;
pub mod stored_blend;
pub mod stock_font;
pub mod sprite_font;
pub mod sprites;
pub mod strategic;
pub mod surfaces;
pub mod team_colour_option;
pub mod textures;
pub mod ui_font;
pub mod unbuild;
pub mod units;
mod turrets;
pub mod wireframe;

#[cfg(test)]
mod clock_guard;
#[cfg(test)]
mod gpu_shaders;
#[cfg(test)]
mod shadows_gpu;

/// A model an install-gated test draws: the one `STA64_TEST_MODEL` names, else `preferred`, else the first
/// of a priced unit of one of the `classes` of a playable race (mods keep unfinished ones for others). `None`, after
/// the skip line, when the install has none.
#[cfg(test)]
pub(crate) fn installed_model(vfs: &sta_vfs::Vfs, preferred: &str, classes: &[&str]) -> Option<(String, String, sta_assets::ModelFormat)> {
    let resolved = |name: &str| sta_assets::find_model(vfs, name).map(|(path, format)| (name.to_owned(), path, format));
    if let Some(name) = sta_testkit::var("STA64_TEST_MODEL") {
        return Some(resolved(&name).unwrap_or_else(|| panic!("the install has no model {name} (STA64_TEST_MODEL)")));
    }
    let found = resolved(preferred).or_else(|| {
        let (index, _) = sta_content::OdfIndex::build(vfs);
        let (db, _) = sta_content::ContentDb::load(vfs, &index).expect("the content of the install");
        let races = sta_content::race::skirmish_races(&sta_content::Races::load(vfs, &index).0, &db);
        db.units().filter(|d| classes.contains(&d.class.0.as_str()) && d.build.cost.iter().any(|&c| c > sta_content::Fixed::ZERO))
            .filter(|d| races.iter().any(|race| race.eq_ignore_ascii_case(&d.race)))
            .filter_map(|d| resolved(d.model.to_ascii_lowercase().trim_end_matches(".sod")))
            .find(|(_, path, format)| {
                // Not a stand-in of a few invisible faces, which mods give a unit whose parts are drawn otherwise.
                let faces = |m: &sta_assets::model::Model| -> usize {
                    m.nodes.iter().filter_map(|n| n.mesh()).flat_map(|m| &m.groups).map(|g| g.faces.len()).sum()
                };
                match sta_assets::load_model(vfs, path, *format) {
                    Ok(m) => faces(&m) >= 50,
                    Err(e) => { eprintln!("{path} does not load: {e:?}, passed over"); false }
                }
            })
    });
    if found.is_none() {
        sta_testkit::skip(&format!("no model of the classes {classes:?} in this install"));
    }
    found
}
