//! The Stock look's star shell on the map: the stars of the match, and their other detail row when the player moves
//! the `graphics_detail` setting while the map is up.

use bevy::prelude::*;
use sta_content::Profile;

use crate::render::space;
use crate::render::sprites::SpriteTables;
use crate::render::textures::{Loader, LoaderParams};
use crate::shared::settings::Settings;

/// The root of the star shell, with what its stars are made from: only the detail row changes during a match.
#[derive(Component)]
pub(super) struct StarShell {
    profile: Profile,
    /// The map's stars as authored, before the detail row cuts their numbers.
    entries: Vec<(String, u32, f32)>,
    seed: u64,
    row: u8,
}

/// The `ART_CFG.h` detail row of a game's stars.
fn detail_row(profile: Profile, settings: Option<&Settings>) -> u8 {
    match profile {
        // The row of the current detail level (read from the executable, static).
        Profile::Sta1Classic | Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => {
            space::star_detail_level(settings.and_then(|s| s.graphics_detail))
        }
        // STA64's own choice.
        Profile::Native => space::STAR_DETAIL_LEVEL,
    }
}

impl StarShell {
    pub(super) fn new(profile: Profile, entries: Vec<(String, u32, f32)>, seed: u64, settings: Option<&Settings>) -> Self {
        Self { profile, entries, seed, row: detail_row(profile, settings) }
    }

    /// Draws the stars of the shell's detail row under `root`; answers with how many.
    pub(super) fn draw(&self, commands: &mut Commands, meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>, loader: &mut Loader, tables: &SpriteTables, root: Entity) -> usize {
        let cfg = sta_content::layered::cfg_h(loader.vfs, "ART_CFG.h");
        let entries = space::stock_counts(self.profile, self.entries.clone(), cfg.as_ref(), self.row);
        let layers = space::layer_sizings(self.profile, cfg.as_ref(), self.row);
        space::starfield_shell(commands, meshes, materials, loader, &tables.0, &entries, &layers, self.seed, root)
    }
}

/// Draws the shell again when the setting asks for another detail row.
pub(super) fn follow_detail(
    mut commands: Commands,
    settings: Option<Res<Settings>>,
    mut shells: Query<(Entity, &mut StarShell)>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut loader: LoaderParams,
    tables: Res<SpriteTables>,
) {
    if !settings.as_ref().is_some_and(|s| s.is_changed()) {
        return;
    }
    for (root, mut shell) in &mut shells {
        let row = detail_row(shell.profile, settings.as_deref());
        if row == shell.row {
            continue;
        }
        shell.row = row;
        commands.entity(root).despawn_children();
        shell.draw(&mut commands, &mut meshes, &mut materials, &mut loader.loader(), &tables, root);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    use crate::render::textures::TextureCache;
    use crate::shared::mounted::Mounted;

    /// How many stars the meshes under the shell hold.
    fn stars(app: &mut App) -> usize {
        let meshes: Vec<Handle<Mesh>> = app.world_mut().query_filtered::<&Mesh3d, With<ChildOf>>().iter(app.world()).map(|m| m.0.clone()).collect();
        let store = app.world().resource::<Assets<Mesh>>();
        meshes.iter().map(|m| store.get(m).expect("a mesh").count_vertices() / 4).sum()
    }

    /// An invented mount: one star sprite with its texture, and star counts that rise with the detail row (a limit for
    /// the ODF's counts, and Armada I's own layer count).
    fn app(profile: Profile) -> (App, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("sta64-star-shell-{profile:?}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("misc")).unwrap();
        std::fs::create_dir_all(dir.join("textures/RGB")).unwrap();
        // An uncompressed 2x2 TGA.
        let mut tga = vec![0u8, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 2, 0, 24, 0];
        tga.extend([200u8; 12]);
        std::fs::write(dir.join("textures/RGB/fxstar.tga"), tga).unwrap();
        let mut cfg = String::new();
        for (row, max) in [(0, 10), (1, 20), (2, 30), (3, 40), (4, 50)] {
            cfg += &format!(
                "float DETAIL_{row}_STARFIELD_MIN_STAR_COUNT = 1.0;\nfloat DETAIL_{row}_STARFIELD_MAX_STAR_COUNT = {max}.0;\n\
                 float DETAIL_{row}_STARFIELD_STAR_COUNT_SCALE = 1.0;\nint DETAIL_{row}_STARFIELD_BACKGROUND_STAR_COUNT = {max};\n\
                 float DETAIL_{row}_STARFIELD_BACKGROUND_STAR_MAX_SIZE = 20.0;\nfloat DETAIL_{row}_STARFIELD_BACKGROUND_STAR_SIZE_VARIATION = 5.0;\n\
                 float DETAIL_{row}_STARFIELD_BACKGROUND_STAR_MAX_DISTANCE = 9000.0;\nfloat DETAIL_{row}_STARFIELD_BACKGROUND_STAR_DISTANCE_VARIATION = 900.0;\n"
            );
        }
        std::fs::write(dir.join("misc/ART_CFG.h"), cfg).unwrap();
        let mut vfs = sta_vfs::Vfs::default();
        vfs.push_dir("made".into(), dir.clone()).unwrap();
        let table = sta_assets::a2fmt::spr::SpriteTable::load("sprites.spr", |_| Some(b"sprite_table\n@tmaterial=additive\n@reference=128\nbstar.0 fxstar 0 0 16 16\n".to_vec()));
        assert!(table.sprite("bstar.0").is_some(), "the made-up sprite table reads");
        let mut app = App::new();
        app.insert_resource(Mounted(vfs))
            .init_resource::<TextureCache>()
            .init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<Image>>()
            .init_resource::<Assets<StandardMaterial>>()
            .insert_resource(SpriteTables(Arc::new(table)))
            .insert_resource(Settings { graphics_detail: Some(0), ..default() })
            .add_systems(Update, follow_detail);
        let shell = StarShell::new(profile, vec![("bstar.0".into(), 1000, 1.0)], 7, app.world().get_resource::<Settings>());
        app.world_mut().spawn(shell);
        app.world_mut().run_system_once(first_draw).unwrap();
        (app, dir)
    }

    use bevy::ecs::system::RunSystemOnce;

    fn first_draw(mut commands: Commands, shells: Query<(Entity, &StarShell)>, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>, mut loader: LoaderParams, tables: Res<SpriteTables>) {
        let (root, shell) = shells.single().unwrap();
        shell.draw(&mut commands, &mut meshes, &mut materials, &mut loader.loader(), &tables, root);
    }

    #[test]
    fn the_stars_follow_the_detail_setting_during_a_match_in_the_original_games_only() {
        for (profile, follows) in [(Profile::Sta1Classic, true), (Profile::Sta2Classic, true), (Profile::Fo4, true), (Profile::Native, false)] {
            let (mut app, dir) = app(profile);
            app.update();
            let first = stars(&mut app);
            assert!(first > 0, "{profile:?}: stars are drawn");
            app.world_mut().resource_mut::<Settings>().graphics_detail = Some(4);
            app.update();
            let more = stars(&mut app);
            assert_eq!(more > first, follows, "{profile:?}: {first} then {more}");
            // The same setting again leaves the drawn stars alone.
            let drawn: Vec<Entity> = app.world_mut().query_filtered::<Entity, With<Mesh3d>>().iter(app.world()).collect();
            app.world_mut().resource_mut::<Settings>().show_fps = true;
            app.update();
            assert_eq!(app.world_mut().query_filtered::<Entity, With<Mesh3d>>().iter(app.world()).collect::<Vec<_>>(), drawn);
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}
