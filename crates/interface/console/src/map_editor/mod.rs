//! jmod's map editor: a traditional editor laid over a Sandbox match.
//!
//! `jmod-game editor [map]` (or F6 / `editor` in a Sandbox match) hands the view
//! to a free camera and docks editor panels around it: a menu bar and tool
//! bar, the outliner (every block, prop and spawn), the inspector (the
//! selection's numbers), the asset browser (props to place, block looks) and
//! a status bar. The scene in the middle is the game's own renderer.
//!
//! Hold the right mouse button to fly (WASD, Q/E down/up, Shift faster,
//! wheel changes speed). Left click selects (Shift adds), drag on empty
//! space box-selects, and the handles move (W), rotate (E) and scale (R) the
//! selection; Q is plain select. Props are the match's live props, so they
//! move in the scene as they are dragged. Blocks are built into the world
//! mesh: an edited block shows as a tinted box until Build (Ctrl+B) writes
//! the map file and rebuilds it. Ctrl+S saves without rebuilding; Play
//! saves, builds and hands the match back.

mod collision;
pub(crate) mod markers;
mod panels;
pub(crate) mod thumbs;
mod tools;
mod view;

use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollUnit};
use bevy::prelude::*;
use bevy_egui::{EguiGlobalSettings, PrimaryEguiContext};
use frame::{AppScreen, LaunchIdentity};
use net::{LocalPresentClient, PresentedSnapshot};
use render_frontend::prepare::scene::camera::SimCamera;

use assets::sandbox::host_models::{self as host, HostModel};
use assets::sandbox::in_place;
use assets::sandbox::layout::{self, Block, HostModelEdit, PlacedProp, Spawn};
use markers::{Marker, MarkerKind};

pub(crate) use panels::editor_ui;
pub(crate) use view::Tool;

use crate::{ConsoleCommand, ConsoleLine, ConsoleQueue};

/// Block looks offered first; any host material also works by name.
pub(crate) const LOOKS: &[&str] = &[
    "concrete", "grass", "plaster", "brick", "wood", "metal", "asphalt", "dirt", "stone", "tile",
    "sidewalk", "corrugated", "cinderblock", "container", "rust", "glass", "water",
];
pub(crate) const RAMPS: [Option<&str>; 5] = [None, Some("+x"), Some("+y"), Some("-x"), Some("-y")];
pub(crate) const GRIDS: [f32; 8] = [1.0, 4.0, 8.0, 16.0, 32.0, 64.0, 128.0, 256.0];
pub(crate) const ANGLE_STEPS: [f32; 4] = [5.0, 15.0, 45.0, 90.0];
/// A spawn's box as drawn and picked (a standing player).
pub(crate) const SPAWN_MINS: [f32; 3] = [-16.0, -16.0, 0.0];
pub(crate) const SPAWN_MAXS: [f32; 3] = [16.0, 16.0, 72.0];
const HISTORY: usize = 300;
/// How long a prop the editor just changed keeps its local pose over the
/// snapshot's (which lags the authority by a tick or two).
const TOUCH_SECONDS: f64 = 0.4;

/// One selectable thing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Sel {
    Block(usize),
    Spawn(usize),
    /// A live prop by its id.
    Prop(u32),
    /// One of a retail copy's own models, by its place in `Editor::host`.
    Host(usize),
    /// A gameplay piece, by its place in `Editor::markers`.
    Marker(usize),
}

/// A prop as the editor sees it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PropState {
    pub id: u32,
    pub def: u16,
    pub origin: [f32; 3],
    /// IW4 angles: pitch, yaw, roll.
    pub angles: [f32; 3],
    /// Index into `sim::SANDBOX_PROP_SCALES`.
    pub scale: u8,
}

impl PropState {
    pub(crate) fn rotation(&self) -> Quat {
        let [p, y, r] = self.angles.map(f32::to_radians);
        Quat::from_rotation_z(y) * Quat::from_rotation_y(p) * Quat::from_rotation_x(r)
    }

    pub(crate) fn scale_factor(&self) -> f32 {
        sim::SANDBOX_PROP_SCALES[usize::from(self.scale).min(sim::SANDBOX_PROP_SCALES.len() - 1)]
    }
}

/// A change for the authority's props, applied on the host.
#[derive(Clone, Copy, Debug)]
pub(crate) enum PropOp {
    Place { prop: PropState, select: bool, replaces: Option<u32> },
    Pose(PropState),
    Remove(u32),
}

/// What undo goes back to.
#[derive(Clone, PartialEq)]
struct Step {
    blocks: Vec<Block>,
    spawns: Vec<Spawn>,
    markers: Vec<Marker>,
    prop_groups: std::collections::HashMap<u32, String>,
    prop_movers: std::collections::HashMap<u32, layout::Mover>,
    settings: layout::MapSettings,
    prop_loose: std::collections::HashSet<u32>,
    props: Vec<PropState>,
    host_edits: Vec<HostModelEdit>,
    selection: Vec<Sel>,
}

/// What a click in the viewport places.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Placing {
    Prop(u16),
    Block,
    Spawn,
    Marker(MarkerKind),
    /// A saved prefab, by name.
    Prefab(String),
    /// A prop of another map's (the library), by model name.
    Library(String),
}

/// A drag of the handles in progress.
#[derive(Clone, Debug)]
pub(crate) struct Drag {
    pub handle: view::Handle,
    pub pivot: Vec3,
    /// The value the drag measures from (axis parameter, plane point, angle).
    pub start: Vec3,
    pub start_angle: f32,
    /// The selection as the drag began.
    pub blocks: Vec<(usize, Block)>,
    pub spawns: Vec<(usize, Spawn)>,
    pub markers: Vec<(usize, Marker)>,
    pub props: Vec<PropState>,
    /// Map models: index, and origin, angles and scale.
    pub hosts: Vec<(usize, ([f32; 3], [f32; 3], f32))>,
    pub screen_start: bevy_egui::egui::Pos2,
    /// A side handle dragged with Cmd/Ctrl: both sides move.
    pub symmetric: bool,
}

/// A terrain sculpting tool.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sculpt {
    Raise,
    Lower,
    Smooth,
    /// To the height where the stroke started.
    Flatten,
}

impl Sculpt {
    pub(crate) const ALL: [Self; 4] = [Self::Raise, Self::Lower, Self::Smooth, Self::Flatten];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Raise => "⬆ Raise",
            Self::Lower => "⬇ Lower",
            Self::Smooth => "〰 Smooth",
            Self::Flatten => "▭ Flatten",
        }
    }
}

/// How the map draws in the editor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ViewMode {
    /// As in play.
    Lit,
    /// Textures only, no lighting (the game's unlit technique).
    Unlit,
    /// Lighting only: every colour map a flat grey.
    Untextured,
    /// The game's debug technique: a checker with the surface normals as
    /// colour (texel density and bump direction), no textures.
    Shading,
}

impl ViewMode {
    pub(crate) const ALL: [Self; 4] = [Self::Lit, Self::Unlit, Self::Untextured, Self::Shading];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Lit => "Lit",
            Self::Unlit => "Unlit (textures only)",
            Self::Untextured => "Untextured (lighting only)",
            Self::Shading => "Surface debug (checker + normals)",
        }
    }

    pub(crate) fn draw_method(self) -> render_frontend::assemble::drawsurf::ColourDrawMethod {
        use render_frontend::assemble::drawsurf::ColourDrawMethod as M;
        match self {
            Self::Lit | Self::Untextured => M::Standard,
            Self::Unlit => M::Fullbright,
            Self::Shading => M::DebugMaterial,
        }
    }
}

/// The free camera.
#[derive(Clone, Copy, Debug)]
pub(crate) struct EditorCamera {
    pub position: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub speed: f32,
}

impl Default for EditorCamera {
    fn default() -> Self {
        Self { position: Vec3::new(0.0, 0.0, 256.0), yaw: 0.0, pitch: -0.3, speed: 600.0 }
    }
}

impl EditorCamera {
    pub(crate) fn transform(&self) -> Transform {
        let forward = Vec3::new(
            self.pitch.cos() * self.yaw.cos(),
            self.pitch.cos() * self.yaw.sin(),
            self.pitch.sin(),
        );
        Transform::from_translation(self.position).looking_to(forward, Vec3::Z)
    }

    fn look_from(transform: &Transform) -> Self {
        let f = *transform.forward();
        Self {
            position: transform.translation,
            yaw: f.y.atan2(f.x),
            pitch: f.z.clamp(-1.0, 1.0).asin(),
            ..default()
        }
    }
}

#[derive(Resource)]
pub(crate) struct Editor {
    pub active: bool,
    /// Asked for at launch (`jmod-game editor`): turn on once in the match.
    pub open_on_spawn: bool,
    /// The sandbox map being edited.
    pub map: Option<String>,
    pub blocks: Vec<Block>,
    pub spawns: Vec<Spawn>,
    /// Objectives, weapon pickups and volumes.
    pub markers: Vec<Marker>,
    /// The prop catalog's model names (a map model copies as the prop of
    /// its name).
    pub prop_names: Vec<String>,
    /// Asset browser: sort (name, size, type) and size filter (any, small,
    /// medium, large).
    pub asset_sort: u8,
    pub asset_size: u8,
    /// Starred props (kept in `Settings/Sandbox/favourites.txt`).
    pub favourites: std::collections::BTreeSet<String>,
    /// Props picked lately, last first.
    pub recent_props: Vec<String>,
    /// Props' outliner folders, by prop id.
    pub prop_groups: std::collections::HashMap<u32, String>,
    /// The map's match rules.
    pub settings: layout::MapSettings,
    /// Props that move (doors, gates, lifts), by prop id.
    pub prop_movers: std::collections::HashMap<u32, layout::Mover>,
    /// Props that start loose, by prop id.
    pub prop_loose: std::collections::HashSet<u32>,
    /// Authored props without a corresponding simulation entity.
    unresolved_props: Vec<PlacedProp>,
    check_map: bool,
    map_checks: Option<Vec<panels::MapIssue>>,
    /// Things that cannot be clicked in the scene (this session).
    pub locked: std::collections::HashSet<Sel>,
    /// The outliner lists map models by area of the map, not by type.
    pub outliner_by_area: bool,
    /// The outliner lists only what has been changed.
    pub outliner_edited: bool,
    /// The "Group selection" dialog's name.
    pub group_name: Option<String>,
    /// Library props placed but not loaded yet: written with the map, then
    /// the map rebuilds and borrows their models.
    pub pending_library: Vec<PlacedProp>,
    /// The prop library across maps (model, map it comes from), once the
    /// index is built.
    pub library: Option<Vec<(String, String)>>,
    /// Each other map's own props, and the one Other maps is showing (empty:
    /// all of them).
    pub library_zones: Vec<(String, Vec<String>)>,
    pub library_map: String,
    /// The match's effect names and sound aliases, for the pickers.
    pub fx_names: Vec<String>,
    pub sound_names: Vec<String>,
    /// What new effects and sounds play, and the pickers' search.
    pub new_fx: String,
    pub new_sound: String,
    pub picker_search: String,
    /// The weapon new pickups lie as.
    pub new_weapon: String,
    pub props: Vec<PropState>,
    /// The blocks the world was built with (what it shows and collides with).
    pub built: Vec<Block>,
    /// A retail copy's own models as the host placed them.
    pub host: Vec<HostModel>,
    /// Edits to them, and the edits the world was built with.
    pub host_edits: Vec<HostModelEdit>,
    pub host_built: Vec<HostModelEdit>,
    /// Hidden map models listed in the outliner.
    pub show_hidden: bool,
    /// A retail copy's world brushes, and the world objects found in them
    /// so far (at the end of `host`): each one's brushes, and which object
    /// owns a brush.
    pub world: Option<assets::sandbox::world_objects::WorldRef>,
    pub world_objects: std::collections::HashMap<usize, assets::sandbox::world_objects::Object>,
    pub face_owner: std::collections::HashMap<u32, usize>,
    /// Faces known to make no object (ground, long roads).
    pub no_object: std::collections::HashSet<u32>,
    /// How many of `host` are models (the rest are world objects).
    pub host_models: usize,
    /// The file's blocks, spawns and props as last saved.
    saved: Option<Step>,
    /// Mark the map saved once the match's props have arrived.
    saved_pending: bool,
    pub selection: Vec<Sel>,
    undo: Vec<Step>,
    redo: Vec<Step>,
    /// A change in progress (a drag, a typed number) pushes one undo step.
    pub(crate) grouping: bool,
    pub tool: Tool,
    pub snap: bool,
    pub grid: usize,
    pub angle_step: usize,
    pub camera: EditorCamera,
    pub flying: bool,
    pub pointer_over_ui: bool,
    pub drag: Option<Drag>,
    /// A rubber-band selection from this screen point.
    pub band: Option<bevy_egui::egui::Pos2>,
    pub placing: Option<Placing>,
    /// New blocks: size, look and ramp.
    pub new_size: [f32; 3],
    pub new_look: String,
    pub new_ramp: usize,
    pub new_shape: Option<layout::Shape>,
    /// Terrain sculpting: the tool held (None: not sculpting), its radius
    /// and strength (units a second at the middle).
    pub sculpt: Option<Sculpt>,
    pub sculpt_radius: f32,
    pub sculpt_strength: f32,
    /// Where the sculpt brush is over the terrain.
    pub sculpt_at: Option<Vec3>,
    pub ops: Vec<PropOp>,
    touched: Vec<(u32, f64)>,
    pub status: String,
    pub show_outlines: bool,
    pub show_spawns: bool,
    /// View → Bot paths, and the graph it draws.
    pub show_bot_paths: bool,
    /// Hosting a LAN game: players in it (with you), for the top bar.
    pub lan_players: Option<usize>,
    /// Where the other players stood (name, origin, view), kept fresh while
    /// hosting; held over a Build to put them back after it.
    watchers: Vec<([u8; 16], [f32; 3], [f32; 3])>,
    watchers_held: Option<(Vec<([u8; 16], [f32; 3], [f32; 3])>, f64)>,
    watchers_at: f64,
    /// When each player (by name) was first seen alive after a Build.
    watchers_alive: Vec<([u8; 16], f64)>,
    /// Measure (M): clicks set two points; their distance shows.
    pub measuring: bool,
    pub measure: (Option<Vec3>, Option<Vec3>),
    /// `editor trace x y z`: a point to trace straight down from (players'
    /// collision), for tests.
    pub trace_down: Option<Vec3>,
    /// A file action that throws work away, waiting on "are you sure".
    pub sure: Option<FileAction>,
    /// `editor cam` came before the editor was on.
    pub camera_scripted: bool,
    pub bot_graph: Option<std::sync::Arc<bots::NavGraph>>,
    /// View → how the map draws, and the collision overlay.
    pub view_mode: ViewMode,
    pub show_collision: bool,
    /// The draw method was changed for the view mode (put back on leaving).
    pub view_applied: bool,
    pub(crate) collision: collision::CollisionView,
    pub show_help: bool,
    pub asset_search: String,
    pub asset_category: String,
    pub outliner_search: String,
    pub new_dialog: Option<NewMap>,
    pub save_as: Option<String>,
    /// The "Save selection as prefab" dialog's name.
    pub prefab_name: Option<String>,
    /// The 3D view's rect on screen (egui points), for thumbnails.
    pub viewport: bevy_egui::egui::Rect,
    /// The whole window (egui points).
    pub screen: bevy_egui::egui::Rect,
    /// Asset browser pictures loaded so far.
    pub thumbs: thumbs::ThumbCache,
    /// Ask the thumbnail run to start (true: redo every picture).
    pub make_thumbs: Option<bool>,
    /// Ask for a run over every MW2 map.
    pub make_thumbs_every: bool,
    /// Which maps it opens: `nx1` (Future Warfare multiplayer), `nx1sp`
    /// (its campaign), else MW2's (or NX1's when editing an NX1 map).
    pub thumbs_set: String,
    /// Asset browser shows pictures instead of names.
    pub show_thumbs: bool,
    /// Play's mode (into `PLAY_MODES`) and bots.
    pub play_mode: usize,
    pub play_bots: u8,
    /// A right click on the scene: where it was, and the world point under it.
    pub context: Option<(bevy_egui::egui::Pos2, Option<Vec3>)>,
    /// Where the right button went down (screen point, time), to tell a
    /// click from a fly.
    pub right_press: Option<(bevy_egui::egui::Pos2, f64)>,
    /// A file action chosen from a menu drawn outside the panels.
    pub pending_action: Option<FileAction>,
    /// A thumbnail run is going.
    pub thumbs_running: bool,
    /// A saved prefab's picture being taken.
    pub prefab_shot: Option<thumbs::PrefabShot>,
    /// The prefabs on disk (read again when one is saved).
    pub prefab_list: Option<Vec<String>>,
    /// The prefab being placed, loaded once.
    pub prefab_cache: Option<(String, layout::Prefab)>,
    /// The time, for prop touches.
    pub now: f64,
    /// Turn off after this build lands (Play).
    pub play_after_build: bool,
    /// A rebuild asked for: 1 waits for the match to go, 2 for it to return.
    rebuild: u8,
    /// When unsaved work was last autosaved.
    last_autosave: f64,
    /// Show the undo history window.
    pub show_history: bool,
    /// Whether this map has an autosave newer than its file (checked once
    /// per map), and the offer was not dismissed.
    pub autosave_offer: Option<bool>,
    /// Keep unsaved work in an autosave every minute.
    pub autosave_on: bool,
    /// Horizontal field of view, degrees.
    pub fov: f32,
    /// The map's ambience level while editing (0 to 1).
    pub ambience: f32,
    /// The editor plays the map's ambience at all.
    pub editor_sound: bool,
    /// Test and Play windows have sound (off: they start muted).
    pub test_sound: bool,
    /// Right mouse orbits the selection instead of flying.
    pub orbit_mode: bool,
    pub orbit: Option<Orbit>,
    /// What orbiting turns around: the selection, else the point in the
    /// middle of the view.
    pub focus_point: Option<Vec3>,
    /// Mouse frames still ignored after taking hold of the view.
    settle: u8,
    /// A play test running in its own window.
    pub playtest: Option<std::process::Child>,
    playtest_draft: Option<std::path::PathBuf>,
    /// Whether the editor hid the game's HUD (and so shows it again).
    hid_hud: bool,
    /// The preferences as last written.
    prefs_saved: Option<Prefs>,
    pub clipboard: Option<Clipboard>,
    /// After a rebuild of the same map: the props before it (to give the
    /// undo history their new ids), and the world objects found before it.
    rebuilt_props: Option<Vec<PropState>>,
    found_world: Vec<usize>,
    reselect: Vec<usize>,
    /// Where `editor findgeo` goes on from.
    find_after: u32,
    /// The world point under the mouse this frame (paste goes here).
    pub cursor_point: Option<Vec3>,
    /// `editor pick`: click whatever is in the middle of the view next frame.
    pub pick_center: bool,
    /// `editor click <x> <y>`: synthetic clicks for scripted tests, one
    /// step (move, press, release) a frame.
    pub clicks: std::collections::VecDeque<(Vec2, u8)>,
    /// A prop being dragged from the asset browser.
    pub asset_drag: bool,
    /// An action waiting on "unsaved changes" to be answered.
    pub confirm: Option<FileAction>,
    /// Save the map before running the confirmed action.
    pub save_then: bool,
    /// Since when the world has been up with no spawn.
    stuck_since: Option<f64>,
}

/// Copied things, relative to the bottom centre of their box.
#[derive(Clone, Debug, Default)]
pub(crate) struct Clipboard {
    blocks: Vec<Block>,
    spawns: Vec<Spawn>,
    markers: Vec<Marker>,
    props: Vec<PropState>,
    base: Vec3,
}

impl Editor {
    pub(crate) fn copy_selection(&mut self, catalog: Option<&assets::sandbox::SandboxPropCatalog>) -> bool {
        let Some((min, max)) = selection_bounds(self, catalog) else {
            return false;
        };
        let mut clip = Clipboard {
            base: Vec3::new((min[0] + max[0]) * 0.5, (min[1] + max[1]) * 0.5, min[2]),
            ..default()
        };
        let mut skipped = 0;
        for sel in &self.selection {
            match *sel {
                Sel::Block(i) => clip.blocks.extend(self.blocks.get(i).cloned()),
                Sel::Spawn(i) => clip.spawns.extend(self.spawns.get(i).cloned()),
                Sel::Marker(i) => clip.markers.extend(self.markers.get(i).cloned()),
                Sel::Prop(id) => clip.props.extend(self.props.iter().find(|p| p.id == id).copied()),
                // A map model copies as a prop of the same model; map
                // geometry cannot be copied.
                Sel::Host(i) => match self.host_as_prop(i) {
                    Some(prop) => clip.props.push(prop),
                    None => skipped += 1,
                },
            }
        }
        let n = clip.blocks.len() + clip.spawns.len() + clip.markers.len() + clip.props.len();
        if n == 0 {
            self.status = "map geometry can't be copied (map models can)".into();
            return false;
        }
        self.clipboard = Some(clip);
        self.status = if skipped > 0 {
            format!("copied {n}; {skipped} map geometry pieces can't be copied")
        } else {
            format!("copied {n}")
        };
        true
    }

    /// Pastes the clipboard with its bottom centre at a point (snapped).
    pub(crate) fn paste(&mut self, at: Vec3) {
        let Some(clip) = self.clipboard.clone() else {
            self.status = "nothing copied".into();
            return;
        };
        self.paste_from(clip, at);
        self.status = "pasted".into();
    }

    /// The selection as a prefab: positions from its bottom middle.
    pub(crate) fn selection_prefab(&mut self, catalog: Option<&assets::sandbox::SandboxPropCatalog>) -> Option<layout::Prefab> {
        let saved = self.clipboard.take();
        let copied = self.copy_selection(catalog);
        let clip = std::mem::replace(&mut self.clipboard, saved)?;
        if !copied {
            return None;
        }
        let base = clip.base;
        let back = |p: [f32; 3]| [0, 1, 2].map(|a| ((p[a] - base[a]) * 10.0).round() / 10.0);
        let mut prefab = layout::Prefab {
            blocks: clip
                .blocks
                .iter()
                .map(|b| layout::Block { min: back(b.min), max: back(b.max), ..b.clone() })
                .collect(),
            spawns: clip.spawns.iter().map(|s| layout::Spawn { origin: back(s.origin), ..*s }).collect(),
            ..Default::default()
        };
        if let Some(catalog) = catalog {
            prefab.props = placed_props(&clip.props, catalog, &self.prop_groups, &self.prop_movers, &self.prop_loose)
                .into_iter()
                .map(|p| PlacedProp { origin: back(p.origin), ..p })
                .collect();
        }
        let mut markers = clip.markers.clone();
        for m in &mut markers {
            m.shift(-base);
        }
        let mut file = layout::SandboxMap::default();
        markers::into_map(&markers, &mut file);
        prefab.objectives = file.objectives;
        prefab.pickups = file.pickups;
        prefab.volumes = file.volumes;
        prefab.lights = file.lights;
        prefab.effects = file.effects;
        prefab.sounds = file.sounds;
        Some(prefab)
    }

    /// A prefab by name, read once while it is being placed.
    pub(crate) fn prefab(&mut self, name: &str) -> Option<layout::Prefab> {
        if self.prefab_cache.as_ref().is_none_or(|(n, _)| n != name) {
            match layout::load_prefab(name) {
                Ok(prefab) => self.prefab_cache = Some((name.to_owned(), prefab)),
                Err(e) => {
                    self.status = e;
                    return None;
                }
            }
        }
        self.prefab_cache.as_ref().map(|(_, p)| p.clone())
    }

    /// The prefab names, read from disk once (and after a save).
    pub(crate) fn prefabs(&mut self) -> Vec<String> {
        self.prefab_list.get_or_insert_with(layout::list_prefabs).clone()
    }

    /// Saves the selection as a prefab and takes its picture.
    pub(crate) fn save_selection_prefab(&mut self, name: &str, catalog: Option<&assets::sandbox::SandboxPropCatalog>) {
        match self.selection_prefab(catalog) {
            Some(prefab) if !prefab.is_empty() => match layout::save_prefab(name, &prefab) {
                Ok(_) => {
                    self.prefab_cache = None;
                    self.prefab_list = None;
                    // Framed, with nothing drawn over it, for its picture.
                    if let Some((lo, hi)) = selection_bounds(self, catalog) {
                        thumbs::aim_at(self, lo, hi);
                    }
                    let selection = std::mem::take(&mut self.selection);
                    self.prefab_shot = Some(thumbs::PrefabShot { name: name.to_owned(), path: None, since: None, selection, done: Default::default(), taken: false });
                    self.status = format!("saved prefab `{name}` — place it from Assets → Prefabs");
                }
                Err(e) => self.status = e,
            },
            _ => self.status = "nothing in the selection a prefab can hold (map geometry stays in its map)".into(),
        }
    }

    /// Places a prefab with its bottom middle at a point (snapped).
    pub(crate) fn place_prefab(&mut self, prefab: &layout::Prefab, at: Vec3, catalog: Option<&assets::sandbox::SandboxPropCatalog>) {
        let file = layout::SandboxMap {
            objectives: prefab.objectives.clone(),
            pickups: prefab.pickups.clone(),
            volumes: prefab.volumes.clone(),
            lights: prefab.lights.clone(),
            effects: prefab.effects.clone(),
            sounds: prefab.sounds.clone(),
            ..Default::default()
        };
        let markers = markers::from_map(&file);
        let mut missing = 0;
        let props = prefab
            .props
            .iter()
            .filter_map(|p| {
                let def = catalog.and_then(|c| c.0.iter().position(|d| d.name == p.model));
                if def.is_none() {
                    missing += 1;
                }
                let def = u16::try_from(def?).ok()?;
                let scale = sim::SANDBOX_PROP_SCALES
                    .iter()
                    .enumerate()
                    .min_by(|a, b| (a.1 - p.scale).abs().total_cmp(&(b.1 - p.scale).abs()))
                    .map_or(sim::SANDBOX_PROP_SCALE_ONE, |(i, _)| i as u8);
                Some(PropState { id: 0, def, origin: p.origin, angles: [p.pitch, p.yaw, p.roll], scale })
            })
            .collect();
        let clip = Clipboard { blocks: prefab.blocks.clone(), spawns: prefab.spawns.clone(), markers, props, base: Vec3::ZERO };
        self.paste_from(clip, at);
        self.status = if missing > 0 {
            format!("placed the prefab; {missing} of its props are not models of this map")
        } else {
            "placed the prefab".into()
        };
    }

    fn paste_from(&mut self, clip: Clipboard, at: Vec3) {
        self.change();
        let grid = self.grid();
        let raw = at - clip.base;
        let offset = Vec3::new(view::snap(raw.x, grid), view::snap(raw.y, grid), view::snap(raw.z, grid.min(8.0)));
        let mut selection = Vec::new();
        for b in &clip.blocks {
            let mut b = b.clone();
            for a in 0..3 {
                b.min[a] += offset[a];
                b.max[a] += offset[a];
            }
            self.blocks.push(b);
            selection.push(Sel::Block(self.blocks.len() - 1));
        }
        for s in &clip.spawns {
            let mut s = s.clone();
            for a in 0..3 {
                s.origin[a] += offset[a];
            }
            self.spawns.push(s);
            selection.push(Sel::Spawn(self.spawns.len() - 1));
        }
        for m in &clip.markers {
            let mut m = m.clone();
            m.shift(offset);
            self.markers.push(m);
            selection.push(Sel::Marker(self.markers.len() - 1));
        }
        for p in &clip.props {
            let prop = PropState { origin: [0, 1, 2].map(|a| p.origin[a] + offset[a]), ..*p };
            self.ops.push(PropOp::Place { prop, select: true, replaces: None });
        }
        self.selection = selection;
        self.grouping = false;
    }
}

impl Drop for Editor {
    /// A play test window goes when the editor does.
    fn drop(&mut self) {
        self.stop_playtest();
    }
}

/// Turning around a point.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Orbit {
    pub pivot: Vec3,
    pub distance: f32,
    pub button: MouseButton,
}

/// Editor settings kept between runs (`Settings/Sandbox/editor.cfg`).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Prefs {
    fov: f32,
    speed: f32,
    ambience: f32,
    grid: usize,
    angle_step: usize,
    snap: bool,
    orbit_mode: bool,
    outlines: bool,
    spawns: bool,
    autosave_on: bool,
    editor_sound: bool,
    test_sound: bool,
}

fn prefs_path() -> std::path::PathBuf {
    diag::home::sandbox_settings().join("editor.cfg")
}

impl Editor {
    fn prefs(&self) -> Prefs {
        Prefs {
            fov: self.fov,
            speed: self.camera.speed,
            ambience: self.ambience,
            grid: self.grid,
            angle_step: self.angle_step,
            snap: self.snap,
            orbit_mode: self.orbit_mode,
            outlines: self.show_outlines,
            spawns: self.show_spawns,
            autosave_on: self.autosave_on,
            editor_sound: self.editor_sound,
            test_sound: self.test_sound,
        }
    }

    fn load_prefs(&mut self) {
        let Ok(text) = std::fs::read_to_string(prefs_path()) else { return };
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else { continue };
            let (key, value) = (key.trim(), value.trim());
            let f = value.parse::<f32>().ok();
            let b = value == "true";
            match key {
                "fov" => self.fov = f.unwrap_or(self.fov).clamp(20.0, 150.0),
                "speed" => self.camera.speed = f.unwrap_or(self.camera.speed).clamp(50.0, 8000.0),
                "ambience" => self.ambience = f.unwrap_or(self.ambience).clamp(0.0, 1.0),
                "grid" => self.grid = value.parse::<usize>().unwrap_or(self.grid).min(GRIDS.len() - 1),
                "angle_step" => self.angle_step = value.parse::<usize>().unwrap_or(self.angle_step).min(ANGLE_STEPS.len() - 1),
                "snap" => self.snap = b,
                "orbit_mode" => self.orbit_mode = b,
                "outlines" => self.show_outlines = b,
                "spawns" => self.show_spawns = b,
                "autosave" => self.autosave_on = b,
                "editor_sound" => self.editor_sound = b,
                "test_sound" => self.test_sound = b,
                _ => {}
            }
        }
        self.prefs_saved = Some(self.prefs());
    }

    fn save_prefs(&mut self) {
        let prefs = self.prefs();
        if self.prefs_saved == Some(prefs) {
            return;
        }
        self.prefs_saved = Some(prefs);
        let text = format!(
            "fov={}\nspeed={}\nambience={}\ngrid={}\nangle_step={}\nsnap={}\norbit_mode={}\noutlines={}\nspawns={}\nautosave={}\neditor_sound={}\ntest_sound={}\n",
            prefs.fov, prefs.speed, prefs.ambience, prefs.grid, prefs.angle_step, prefs.snap, prefs.orbit_mode, prefs.outlines, prefs.spawns, prefs.autosave_on, prefs.editor_sound, prefs.test_sound
        );
        if let Err(e) = std::fs::write(prefs_path(), text) {
            diag::warn!(Console, "editor: preferences not saved — {e}");
        }
    }

    /// Opens the current draft in a second, local game window.
    pub(crate) fn start_playtest(&mut self, catalog: Option<&assets::sandbox::SandboxPropCatalog>, how: PlayHow) {
        if self.playtest.is_some() {
            self.stop_playtest();
            return;
        }
        let Some(name) = self.map.clone() else { return };
        let draft = match self.make_playtest_draft(&name, catalog) {
            Ok(path) => path,
            Err(error) => {
                self.status = error;
                return;
            }
        };
        self.playtest_draft = Some(draft.clone());
        let exe = match std::env::current_exe() {
            Ok(exe) => exe,
            Err(e) => {
                self.remove_playtest_draft();
                self.status = format!("cannot find the game: {e}");
                return;
            }
        };
        let mut command = std::process::Command::new(exe);
        let zone = in_place::zone_of(&name).unwrap_or_else(|| layout::sandbox_zone_for_map(&name));
        let (gametype, cmds) = match how {
            // Test: in at once, where asked.
            PlayHow::Test(at) => {
                let mut cmds = vec!["wait spawn".to_owned()];
                if let Some((p, yaw)) = at {
                    cmds.push(format!("force_spawn at {:.1} {:.1} {:.1} {:.0}", p[0], p[1], p[2], yaw));
                }
                // Something to shoot with: Sandbox starts unarmed.
                cmds.push("wait 0.5".into());
                cmds.push("give glock".into());
                ("sandbox", cmds)
            }
            PlayHow::Play => {
                let mut cmds = vec!["spawn".to_owned()];
                if self.play_bots > 0 {
                    cmds.push("wait world".into());
                    cmds.push(format!("bot add {}", self.play_bots));
                }
                (PLAY_MODES[self.play_mode.min(PLAY_MODES.len() - 1)].1, cmds)
            }
        };
        command.arg("--cmds").arg(cmds.join("; ")).arg("map").arg(zone).env("JMOD_GAMETYPE", gametype).env("JMOD_LOCAL_DRAFT", draft);
        // Every game's guns again, when only the editor left them out.
        if std::env::var_os("JMOD_EDITOR_GUNS_OFF").is_some() {
            command.env_remove("JMOD_IW5_WEAPONS").env_remove("JMOD_T6_WEAPONS").env_remove("JMOD_EDITOR_GUNS_OFF");
        }
        if !self.test_sound {
            command.env("JMOD_MUTE", "1");
        }
        let child = command
            .env_remove("JMOD_EDITOR")
            .env_remove("JMOD_EDITOR_ZONE")
            .env_remove("JMOD_ORIGINAL_MAP")
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
        match child {
            Ok(child) => {
                diag::info!(Console, "editor: play test of `{name}` (pid {})", child.id());
                self.playtest = Some(child);
                self.status = match how {
                    PlayHow::Test(_) => format!("testing `{name}` in a new window — close it (or Stop, F5) to come back"),
                    PlayHow::Play => format!(
                        "playing `{name}` as {} in a new window — close it (or Stop) to come back",
                        PLAY_MODES[self.play_mode.min(PLAY_MODES.len() - 1)].0
                    ),
                };
            }
            Err(e) => {
                self.remove_playtest_draft();
                self.status = format!("play test did not start: {e}");
            }
        }
    }

    fn make_playtest_draft(&self, name: &str, catalog: Option<&assets::sandbox::SandboxPropCatalog>) -> Result<std::path::PathBuf, String> {
        if !valid_name(name) {
            return Err("Map name must contain only letters, digits, and underscores".into());
        }
        let mut file = self.file_now(name, catalog)?;
        file.props.extend(self.pending_library.iter().cloned());
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
            .map_err(|error| error.to_string())?;
        let dir = std::env::temp_dir().join(format!("jmod-draft-{}-{}", std::process::id(), now.as_nanos()));
        std::fs::create_dir(&dir).map_err(|error| format!("Could not create playtest draft: {error}"))?;
        let path = dir.join(format!("{name}.json"));
        if let Err(error) = layout::write_atomic(&path, layout::to_text(&file).as_bytes()) {
            let _ = std::fs::remove_dir(&dir);
            return Err(format!("Could not write playtest draft: {error}"));
        }
        Ok(path)
    }

    fn remove_playtest_draft(&mut self) {
        if let Some(path) = self.playtest_draft.take() {
            let _ = std::fs::remove_file(&path);
            if let Some(dir) = path.parent() {
                let _ = std::fs::remove_dir(dir);
            }
        }
    }

    pub(crate) fn stop_playtest(&mut self) {
        if let Some(mut child) = self.playtest.take() {
            let _ = child.kill();
            let _ = child.wait();
            self.status = "play test stopped".into();
        }
        self.remove_playtest_draft();
    }
}

/// The File > New dialog.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct NewMap {
    pub name: String,
    pub template: usize,
    /// For a retail copy: the MW2 map.
    pub retail: String,
}

pub(crate) const TEMPLATES: [&str; 5] =
    ["Flat grass", "Empty (one floor)", "Copy of this map", "Copy of an MW2 map", "Edit an MW2 map itself (every mode)"];
/// The template that copies a retail map.
pub(crate) const RETAIL_TEMPLATE: usize = 3;
/// Edits to a retail map itself, loaded in every mode (`in_place`).
pub(crate) const EDIT_TEMPLATE: usize = 4;

/// A Sandbox map that is the whole of a retail MW2 map: its world as one
/// piece, its static models, and its spawns.
pub(crate) fn retail_copy(title: &str, zone: &str) -> layout::SandboxMap {
    const EDGE: f32 = 65536.0;
    layout::SandboxMap {
        title: title.to_owned(),
        host: zone.to_owned(),
        pieces: vec![layout::Piece { from: [-EDGE; 3], to: [EDGE; 3], offset: [0.0; 3] }],
        host_models: true,
        ..Default::default()
    }
}

impl Default for Editor {
    fn default() -> Self {
        Self {
            active: false,
            open_on_spawn: std::env::var_os("JMOD_EDITOR").is_some_and(|v| v == "1"),
            map: None,
            blocks: Vec::new(),
            spawns: Vec::new(),
            markers: Vec::new(),
            prop_names: Vec::new(),
            asset_sort: 0,
            asset_size: 0,
            favourites: load_favourites(),
            recent_props: Vec::new(),
            prop_groups: std::collections::HashMap::new(),
            prop_movers: std::collections::HashMap::new(),
            settings: layout::MapSettings::default(),
            prop_loose: std::collections::HashSet::new(),
            unresolved_props: Vec::new(),
            check_map: false,
            map_checks: None,
            locked: std::collections::HashSet::new(),
            outliner_by_area: false,
            outliner_edited: false,
            group_name: None,
            new_weapon: markers::PICKUP_WEAPONS[0].to_owned(),
            fx_names: Vec::new(),
            pending_library: Vec::new(),
            library: None,
            library_zones: Vec::new(),
            library_map: String::new(),
            sound_names: Vec::new(),
            new_fx: String::new(),
            new_sound: String::new(),
            picker_search: String::new(),
            props: Vec::new(),
            built: Vec::new(),
            host: Vec::new(),
            host_edits: Vec::new(),
            host_built: Vec::new(),
            world: None,
            world_objects: std::collections::HashMap::new(),
            face_owner: std::collections::HashMap::new(),
            no_object: std::collections::HashSet::new(),
            host_models: 0,
            show_hidden: true,
            saved: None,
            saved_pending: false,
            selection: Vec::new(),
            undo: Vec::new(),
            redo: Vec::new(),
            grouping: false,
            tool: Tool::Move,
            snap: true,
            grid: 3,
            angle_step: 1,
            camera: EditorCamera::default(),
            flying: false,
            pointer_over_ui: false,
            drag: None,
            band: None,
            placing: None,
            new_size: [128.0, 128.0, 64.0],
            new_look: LOOKS[0].to_owned(),
            new_ramp: 0,
            new_shape: None,
            sculpt: None,
            sculpt_radius: 192.0,
            sculpt_strength: 160.0,
            sculpt_at: None,
            ops: Vec::new(),
            touched: Vec::new(),
            status: String::new(),
            show_outlines: true,
            show_spawns: true,
            show_bot_paths: false,
            camera_scripted: false,
            sure: None,
            trace_down: None,
            measuring: false,
            measure: (None, None),
            lan_players: None,
            watchers: Vec::new(),
            watchers_held: None,
            watchers_at: 0.0,
            watchers_alive: Vec::new(),
            bot_graph: None,
            view_mode: ViewMode::Lit,
            show_collision: false,
            view_applied: false,
            collision: Default::default(),
            show_help: false,
            asset_search: String::new(),
            asset_category: String::new(),
            outliner_search: String::new(),
            new_dialog: None,
            save_as: None,
            prefab_name: None,
            viewport: bevy_egui::egui::Rect::NOTHING,
            screen: bevy_egui::egui::Rect::NOTHING,
            thumbs: thumbs::ThumbCache::default(),
            make_thumbs: None,
            make_thumbs_every: false,
            thumbs_set: String::new(),
            show_thumbs: true,
            play_mode: 0,
            play_bots: 0,
            context: None,
            right_press: None,
            pending_action: None,
            thumbs_running: false,
            prefab_cache: None,
            prefab_shot: None,
            prefab_list: None,
            now: 0.0,
            play_after_build: false,
            rebuild: 0,
            last_autosave: 0.0,
            show_history: false,
            autosave_offer: None,
            autosave_on: true,
            fov: 90.0,
            ambience: 1.0,
            editor_sound: true,
            test_sound: false,
            orbit_mode: false,
            orbit: None,
            focus_point: None,
            settle: 0,
            playtest: None,
            playtest_draft: None,
            hid_hud: false,
            prefs_saved: None,
            clipboard: None,
            cursor_point: None,
            rebuilt_props: None,
            found_world: Vec::new(),
            reselect: Vec::new(),
            find_after: 0,
            pick_center: false,
            clicks: std::collections::VecDeque::new(),
            asset_drag: false,
            confirm: None,
            save_then: false,
            stuck_since: None,
        }
    }
}

impl Editor {
    pub(crate) fn grid(&self) -> f32 {
        if self.snap { GRIDS[self.grid] } else { 0.0 }
    }

    pub(crate) fn angle(&self) -> f32 {
        if self.snap { ANGLE_STEPS[self.angle_step] } else { 0.0 }
    }

    fn step(&self) -> Step {
        Step {
            blocks: self.blocks.clone(),
            spawns: self.spawns.clone(),
            markers: self.markers.clone(),
            prop_groups: self.prop_groups.clone(),
            prop_movers: self.prop_movers.clone(),
            settings: self.settings.clone(),
            prop_loose: self.prop_loose.clone(),
            props: self.props.clone(),
            host_edits: self.host_edits.clone(),
            selection: self.selection.clone(),
        }
    }

    /// Before a change: one undo step per gesture.
    pub(crate) fn change(&mut self) {
        if self.grouping {
            return;
        }
        self.grouping = true;
        let step = self.step();
        self.undo.push(step);
        if self.undo.len() > HISTORY {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    /// What each undo step did, oldest first, then what each redo step
    /// would do, nearest first.
    pub(crate) fn history(&self) -> (Vec<String>, Vec<String>) {
        let now = self.step();
        let undone: Vec<String> = (0..self.undo.len())
            .map(|k| describe(&self.undo[k], self.undo.get(k + 1).unwrap_or(&now)))
            .collect();
        let redone: Vec<String> = (0..self.redo.len())
            .rev()
            .map(|k| {
                let before = if k + 1 < self.redo.len() { &self.redo[k + 1] } else { &now };
                describe(before, &self.redo[k])
            })
            .collect();
        (undone, redone)
    }

    pub(crate) fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub(crate) fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub(crate) fn undo(&mut self) {
        if let Some(step) = self.undo.pop() {
            let now = self.step();
            self.redo.push(now);
            self.restore(step);
            self.status = "undo".into();
        }
    }

    pub(crate) fn redo(&mut self) {
        if let Some(step) = self.redo.pop() {
            let now = self.step();
            self.undo.push(now);
            self.restore(step);
            self.status = "redo".into();
        }
    }

    fn restore(&mut self, step: Step) {
        self.blocks = step.blocks;
        self.spawns = step.spawns;
        self.markers = step.markers;
        self.prop_groups = step.prop_groups;
        self.prop_movers = step.prop_movers;
        self.settings = step.settings;
        self.prop_loose = step.prop_loose;
        self.host_edits = step.host_edits;
        self.selection = step.selection;
        self.drag = None;
        // Props: pose the ones still there, put back the deleted ones, and
        // delete the ones added since.
        let current = std::mem::take(&mut self.props);
        for prop in &step.props {
            match current.iter().find(|p| p.id == prop.id) {
                Some(now) if now != prop => self.ops.push(PropOp::Pose(*prop)),
                Some(_) => {}
                None => self.ops.push(PropOp::Place { prop: *prop, select: false, replaces: Some(prop.id) }),
            }
        }
        for prop in &current {
            if !step.props.iter().any(|p| p.id == prop.id) {
                self.ops.push(PropOp::Remove(prop.id));
            }
        }
        self.props = step.props;
        let now = self.now;
        for prop in &self.props {
            self.touched.push((prop.id, now));
        }
        self.trim_selection();
    }

    fn match_authored_props(&mut self, authored: &[(usize, u32)]) {
        let mut index = 0;
        self.unresolved_props.retain(|placed| {
            let row = index;
            index += 1;
            let Some(id) = authored.iter().find_map(|&(source, id)| (source == row).then_some(id)) else {
                return true;
            };
            if !self.props.iter().any(|prop| prop.id == id) {
                return true;
            }
            if !placed.group.is_empty() {
                self.prop_groups.insert(id, placed.group.clone());
            }
            if let Some(mover) = &placed.mover {
                self.prop_movers.insert(id, mover.clone());
            }
            if placed.loose {
                self.prop_loose.insert(id);
            }
            false
        });
    }

    /// The folder something is in.
    pub(crate) fn group_of(&self, sel: Sel) -> Option<&str> {
        let g = match sel {
            Sel::Block(i) => self.blocks.get(i).map(|b| b.group.as_str()),
            Sel::Marker(i) => self.markers.get(i).map(Marker::group),
            Sel::Prop(id) => self.prop_groups.get(&id).map(String::as_str),
            _ => None,
        }?;
        (!g.is_empty()).then_some(g)
    }

    /// Puts the selection in a folder (empty: out of any).
    pub(crate) fn set_group(&mut self, name: &str) {
        self.change();
        for sel in self.selection.clone() {
            match sel {
                Sel::Block(i) => {
                    if let Some(b) = self.blocks.get_mut(i) {
                        b.group = name.to_owned();
                    }
                }
                Sel::Marker(i) => {
                    if let Some(m) = self.markers.get_mut(i) {
                        m.set_group(name);
                    }
                }
                Sel::Prop(id) if name.is_empty() => {
                    self.prop_groups.remove(&id);
                }
                Sel::Prop(id) => {
                    self.prop_groups.insert(id, name.to_owned());
                }
                _ => {}
            }
        }
        self.grouping = false;
        self.status = if name.is_empty() { "ungrouped".into() } else { format!("grouped as `{name}`") };
    }

    /// Everything in a folder.
    pub(crate) fn group_members(&self, name: &str) -> Vec<Sel> {
        (0..self.blocks.len())
            .map(Sel::Block)
            .chain((0..self.markers.len()).map(Sel::Marker))
            .chain(self.props.iter().map(|p| Sel::Prop(p.id)))
            .filter(|&s| self.group_of(s) == Some(name))
            .collect()
    }

    /// A prop put back by undo has a new id: follow it everywhere.
    fn remap(&mut self, old: u32, new: u32) {
        let fix_sel = |s: &mut Sel| {
            if *s == Sel::Prop(old) {
                *s = Sel::Prop(new);
            }
        };
        let fix_prop = |p: &mut PropState| {
            if p.id == old {
                p.id = new;
            }
        };
        self.selection.iter_mut().for_each(fix_sel);
        self.props.iter_mut().for_each(fix_prop);
        if let Some(group) = self.prop_groups.remove(&old) {
            self.prop_groups.insert(new, group);
        }
        if let Some(mover) = self.prop_movers.remove(&old) {
            self.prop_movers.insert(new, mover);
        }
        if self.prop_loose.remove(&old) {
            self.prop_loose.insert(new);
        }
        if self.locked.remove(&Sel::Prop(old)) {
            self.locked.insert(Sel::Prop(new));
        }
        for step in self.undo.iter_mut().chain(self.redo.iter_mut()) {
            step.selection.iter_mut().for_each(fix_sel);
            step.props.iter_mut().for_each(fix_prop);
        }
        for (id, _) in &mut self.touched {
            if *id == old {
                *id = new;
            }
        }
    }

    pub(crate) fn trim_selection(&mut self) {
        let (blocks, spawns, hosts) = (self.blocks.len(), self.spawns.len(), self.host.len());
        let markers = self.markers.len();
        let props: Vec<u32> = self.props.iter().map(|p| p.id).collect();
        self.selection.retain(|s| match *s {
            Sel::Block(i) => i < blocks,
            Sel::Spawn(i) => i < spawns,
            Sel::Marker(i) => i < markers,
            Sel::Prop(id) => props.contains(&id),
            Sel::Host(i) => i < hosts,
        });
        let mut seen = Vec::new();
        self.selection.retain(|s| {
            let fresh = !seen.contains(s);
            seen.push(*s);
            fresh
        });
    }

    pub(crate) fn touch(&mut self, id: u32) {
        let now = self.now;
        match self.touched.iter_mut().find(|(t, _)| *t == id) {
            Some(entry) => entry.1 = now,
            None => self.touched.push((id, now)),
        }
    }

    pub(crate) fn set_prop(&mut self, prop: PropState) {
        if let Some(p) = self.props.iter_mut().find(|p| p.id == prop.id) {
            *p = prop;
        }
        self.touch(prop.id);
        self.ops.retain(|op| !matches!(op, PropOp::Pose(p) if p.id == prop.id));
        self.ops.push(PropOp::Pose(prop));
    }

    /// The match's props, keeping the ones the editor just changed.
    fn merge_props(&mut self, live: Vec<PropState>) {
        let now = self.now;
        self.touched.retain(|(_, at)| now - at < TOUCH_SECONDS);
        let mut merged = Vec::with_capacity(live.len());
        for prop in live {
            let local = self.props.iter().find(|p| p.id == prop.id);
            match local {
                Some(local) if self.touched.iter().any(|(id, _)| *id == prop.id) => merged.push(*local),
                _ => merged.push(prop),
            }
        }
        // Ones just placed or put back, not in the snapshot yet.
        for prop in &self.props {
            if !merged.iter().any(|p| p.id == prop.id) && self.touched.iter().any(|(id, _)| *id == prop.id) {
                merged.push(*prop);
            }
        }
        self.props = merged;
        self.trim_selection();
    }

    /// Moves the selection by an offset (no undo step of its own).
    pub(crate) fn offset_selection(&mut self, offset: Vec3) {
        for sel in self.selection.clone() {
            match sel {
                Sel::Block(i) => {
                    if let Some(b) = self.blocks.get_mut(i) {
                        for a in 0..3 {
                            b.min[a] += offset[a];
                            b.max[a] += offset[a];
                        }
                    }
                }
                Sel::Spawn(i) => {
                    if let Some(s) = self.spawns.get_mut(i) {
                        for a in 0..3 {
                            s.origin[a] += offset[a];
                        }
                    }
                }
                Sel::Marker(i) => {
                    if let Some(m) = self.markers.get_mut(i) {
                        m.shift(offset);
                    }
                }
                Sel::Prop(id) => {
                    if let Some(mut p) = self.props.iter().find(|p| p.id == id).copied() {
                        for a in 0..3 {
                            p.origin[a] += offset[a];
                        }
                        self.set_prop(p);
                    }
                }
                Sel::Host(i) if i < self.host.len() => {
                    let (origin, angles, scale) = self.host_pose(i);
                    self.set_host_pose(i, [0, 1, 2].map(|a| origin[a] + offset[a]), angles, scale);
                }
                Sel::Host(_) => {}
            }
        }
    }

    pub(crate) fn delete_selection(&mut self) {
        if self.selection.is_empty() {
            return;
        }
        self.change();
        let mut blocks: Vec<usize> = Vec::new();
        let mut spawns: Vec<usize> = Vec::new();
        let mut markers: Vec<usize> = Vec::new();
        for sel in std::mem::take(&mut self.selection) {
            match sel {
                Sel::Block(i) => blocks.push(i),
                Sel::Spawn(i) => spawns.push(i),
                Sel::Marker(i) => markers.push(i),
                Sel::Prop(id) => {
                    self.props.retain(|p| p.id != id);
                    self.ops.push(PropOp::Remove(id));
                }
                // A map model is hidden, so it can be shown again.
                Sel::Host(i) => self.set_host(i, |e| e.hidden = true),
            }
        }
        blocks.sort_unstable();
        spawns.sort_unstable();
        for i in blocks.into_iter().rev() {
            if i < self.blocks.len() {
                self.blocks.remove(i);
            }
        }
        for i in spawns.into_iter().rev() {
            if i < self.spawns.len() {
                self.spawns.remove(i);
            }
        }
        markers.sort_unstable();
        for i in markers.into_iter().rev() {
            if i < self.markers.len() {
                self.markers.remove(i);
            }
        }
        self.locked.retain(|s| matches!(s, Sel::Prop(_) | Sel::Host(_)));
        self.status = "deleted".into();
        self.grouping = false;
    }

    /// Copies of the selection, a grid step over, selected instead.
    pub(crate) fn duplicate_selection(&mut self) {
        if self.selection.is_empty() {
            return;
        }
        self.change();
        let offset = GRIDS[self.grid].max(16.0);
        let mut new_sel = Vec::new();
        for sel in self.selection.clone() {
            match sel {
                Sel::Block(i) => {
                    let mut block = self.blocks[i].clone();
                    block.min[0] += offset;
                    block.max[0] += offset;
                    self.blocks.push(block);
                    new_sel.push(Sel::Block(self.blocks.len() - 1));
                }
                Sel::Spawn(i) => {
                    let mut spawn = self.spawns[i].clone();
                    spawn.origin[0] += offset;
                    self.spawns.push(spawn);
                    new_sel.push(Sel::Spawn(self.spawns.len() - 1));
                }
                Sel::Marker(i) => {
                    let mut marker = self.markers[i].clone();
                    marker.shift(Vec3::new(offset, 0.0, 0.0));
                    self.markers.push(marker);
                    new_sel.push(Sel::Marker(self.markers.len() - 1));
                }
                Sel::Prop(id) => {
                    if let Some(mut prop) = self.props.iter().find(|p| p.id == id).copied() {
                        prop.origin[0] += offset;
                        self.ops.push(PropOp::Place { prop, select: true, replaces: None });
                    }
                }
                // A map model duplicates as a prop of its model.
                Sel::Host(i) => {
                    if let Some(mut prop) = self.host_as_prop(i) {
                        prop.origin[0] += offset;
                        self.ops.push(PropOp::Place { prop, select: true, replaces: None });
                    }
                }
            }
        }
        self.selection = new_sel;
        self.grouping = false;
        self.status = "duplicated".into();
    }

    /// Whether the file is behind the editor.
    pub(crate) fn unsaved(&self) -> bool {
        self.saved.as_ref().is_none_or(|s| {
            s.blocks != self.blocks
                || s.spawns != self.spawns
                || s.markers != self.markers
                || s.prop_groups != self.prop_groups
                || s.prop_movers != self.prop_movers
                || s.settings != self.settings
                || s.prop_loose != self.prop_loose
                || s.host_edits != self.host_edits
                || !same_props(&s.props, &self.props)
        })
    }

    /// Whether the world is behind the editor's blocks.
    pub(crate) fn unbuilt(&self) -> bool {
        self.built != self.blocks || self.host_built != self.host_edits
    }

    /// The edit for a map model, if it has one.
    pub(crate) fn host_edit(&self, i: usize) -> Option<&HostModelEdit> {
        host::edit_for(&self.host_edits, self.host.get(i)?)
    }

    /// Where a map model stands now: origin, angles, scale.
    /// What a new marker of a kind is made with: a pickup's weapon, an
    /// effect's or a sound's name.
    pub(crate) fn default_name(&self, kind: MarkerKind) -> String {
        match kind {
            MarkerKind::Effect => self.new_fx.clone(),
            MarkerKind::Sound => self.new_sound.clone(),
            _ => self.new_weapon.clone(),
        }
    }

    /// A map model as a prop to place: the catalog's prop of its model, posed
    /// as the model stands. `None` for map geometry or a model the catalog
    /// does not have.
    pub(crate) fn host_as_prop(&self, i: usize) -> Option<PropState> {
        if i >= self.host_models.min(self.host.len()) {
            return None;
        }
        let def = u16::try_from(self.prop_names.iter().position(|n| *n == self.host[i].model)?).ok()?;
        let (origin, angles, scale) = self.host_pose(i);
        let scale = sim::SANDBOX_PROP_SCALES
            .iter()
            .enumerate()
            .min_by(|a, b| (a.1 - scale).abs().total_cmp(&(b.1 - scale).abs()))
            .map_or(sim::SANDBOX_PROP_SCALE_ONE, |(k, _)| k as u8);
        Some(PropState { id: 0, def, origin, angles, scale })
    }

    pub(crate) fn host_pose(&self, i: usize) -> ([f32; 3], [f32; 3], f32) {
        host::pose(&self.host[i], self.host_edit(i))
    }

    fn clear_world(&mut self) {
        self.host.truncate(self.host_models.min(self.host.len()));
        self.world = None;
        self.world_objects.clear();
        self.face_owner.clear();
        self.no_object.clear();
    }

    /// The world object holding a face, found now if need be: its place in
    /// `host`. `None` for faces that make no object (ground).
    pub(crate) fn world_object(&mut self, face: u32) -> Option<usize> {
        if let Some(&i) = self.face_owner.get(&face) {
            return Some(i);
        }
        if self.no_object.contains(&face) {
            return None;
        }
        match self.world.as_ref()?.0.model(face) {
            Ok((model, object)) => {
                let i = self.host.len();
                for &f in &object.faces {
                    self.face_owner.entry(f).or_insert(i);
                }
                self.face_owner.insert(face, i);
                self.world_objects.insert(i, object);
                self.host.push(model);
                Some(i)
            }
            Err(seen) => {
                self.no_object.extend(seen);
                self.no_object.insert(face);
                None
            }
        }
    }

    /// Adds the map geometry touching the selected geometry to the
    /// selection (a long pipe's next lengths, a building's next walls).
    pub(crate) fn select_touching(&mut self) {
        let Some(world) = self.world.clone() else { return };
        let mut faces = Vec::new();
        for sel in &self.selection {
            if let Sel::Host(i) = *sel
                && let Some(object) = self.world_objects.get(&i)
            {
                faces.extend_from_slice(&object.faces);
            }
        }
        let before = self.selection.len();
        for face in world.0.touching(&faces) {
            if let Some(i) = self.world_object(face)
                && !self.host_hidden(i)
                && !self.selection.contains(&Sel::Host(i))
            {
                self.selection.push(Sel::Host(i));
            }
        }
        self.status = format!("{} touching pieces added", self.selection.len() - before);
    }

    pub(crate) fn host_hidden(&self, i: usize) -> bool {
        self.host_edit(i).is_some_and(|e| e.hidden)
    }

    /// Changes a map model's edit (made if missing, dropped if it changes
    /// nothing).
    pub(crate) fn set_host(&mut self, i: usize, change: impl FnOnce(&mut HostModelEdit)) {
        let Some(model) = self.host.get(i).cloned() else { return };
        let at = self.host_edits.iter().position(|e| e.kind == model.kind && e.index == model.index && e.model == model.model);
        let mut edit = at.map(|k| self.host_edits[k].clone()).unwrap_or(HostModelEdit {
            kind: model.kind,
            index: model.index,
            model: model.model.clone(),
            hidden: false,
            origin: None,
            angles: None,
            scale: None,
        });
        change(&mut edit);
        let near = |a: [f32; 3], b: [f32; 3]| (0..3).all(|k| (a[k] - b[k]).abs() < 0.01);
        if edit.origin.is_some_and(|o| near(o, model.origin)) {
            edit.origin = None;
        }
        if edit.angles.is_some_and(|o| near(o, model.angles)) {
            edit.angles = None;
        }
        if edit.scale.is_some_and(|s| (s - model.scale).abs() < 1e-4) {
            edit.scale = None;
        }
        let empty = !edit.hidden && edit.origin.is_none() && edit.angles.is_none() && edit.scale.is_none();
        match (at, empty) {
            (Some(k), true) => {
                self.host_edits.remove(k);
            }
            (Some(k), false) => self.host_edits[k] = edit,
            (None, false) => self.host_edits.push(edit),
            (None, true) => {}
        }
    }

    pub(crate) fn set_host_pose(&mut self, i: usize, origin: [f32; 3], angles: [f32; 3], scale: f32) {
        self.set_host(i, |e| {
            e.origin = Some(origin);
            e.angles = Some(angles);
            e.scale = Some(scale);
        });
    }

    /// Reads the map file back after a rebuild of the same map. The undo
    /// history stays; its props get the rebuilt match's ids once they come.
    fn reload(&mut self, source: Option<&assets::sandbox::SandboxSource>) {
        let (undo, redo, selection) = (std::mem::take(&mut self.undo), std::mem::take(&mut self.redo), self.selection.clone());
        let old_props = self.props.clone();
        let first = self.host_models.min(self.host.len());
        let world: Vec<usize> = self.host[first..].iter().map(|m| m.index).collect();
        let map = self.map.take();
        let locked = std::mem::take(&mut self.locked);
        self.track(map, source);
        // Locks stay, but on the world pieces (found again by seed).
        self.locked = locked.into_iter().filter(|s| !matches!(*s, Sel::Host(i) if i >= first)).collect();
        self.undo = undo;
        self.redo = redo;
        // Selected world objects are selected again by their seed once the
        // rebuilt match's world is in.
        self.reselect = selection
            .iter()
            .filter_map(|s| match *s {
                Sel::Host(i) if i >= first => Some(world[i - first]),
                _ => None,
            })
            .collect();
        self.selection = selection.into_iter().filter(|s| !matches!(*s, Sel::Host(i) if i >= first)).collect();
        self.rebuilt_props = Some(old_props);
        self.found_world = world;
    }

    /// The props before a rebuild, matched to the rebuilt match's by model
    /// and pose, so the undo history and selection follow their new ids.
    fn follow_rebuilt_props(&mut self, live: &[PropState]) {
        let Some(old) = self.rebuilt_props.take() else { return };
        let key = |p: &PropState| (p.def, p.origin.map(|v| (v * 4.0).round() as i32), p.scale);
        let mut free: Vec<&PropState> = live.iter().collect();
        let mut pairs = Vec::new();
        for p in &old {
            if let Some(k) = free.iter().position(|n| key(n) == key(p)) {
                pairs.push((p.id, free.remove(k).id));
            }
        }
        // Through a temporary id, so swapped ids do not collide.
        for &(from, _) in &pairs {
            self.remap(from, u32::MAX - from);
        }
        for &(from, to) in &pairs {
            self.remap(u32::MAX - from, to);
        }
        self.trim_selection();
    }

    /// Loads the map file when the match's map changed (a new match, a
    /// rebuild).
    fn track(&mut self, map: Option<String>, source: Option<&assets::sandbox::SandboxSource>) {
        if map == self.map {
            return;
        }
        self.map = map.clone();
        self.map_checks = None;
        self.autosave_offer = None;
        self.undo.clear();
        self.redo.clear();
        self.rebuilt_props = None;
        self.found_world.clear();
        self.selection.clear();
        self.drag = None;
        self.placing = None;
        self.touched.clear();
        self.props.clear();
        let file = map.as_deref().and_then(|name| {
            source.filter(|source| source.name == name)
                .map(|source| source.map.clone())
                .or_else(|| layout::load(name).ok())
        });
        let markers = file.as_ref().map_or_else(Vec::new, markers::from_map);
        self.settings = file.as_ref().map(|f| f.settings.clone()).unwrap_or_default();
        self.prop_groups.clear();
        self.locked.clear();
        self.prop_movers.clear();
        self.prop_loose.clear();
        self.unresolved_props = file.as_ref().map_or_else(Vec::new, |file| file.props.clone());
        let (blocks, spawns, host_edits) =
            file.map_or_else(Default::default, |f| (f.blocks, f.spawns, f.host_edits));
        self.markers = markers;
        self.host_built = host_edits.clone();
        self.host_edits = host_edits;
        self.host.clear();
        self.clear_world();
        self.built = blocks.clone();
        self.blocks = blocks;
        self.spawns = spawns;
        self.saved = None;
        // The props come from the match; the saved mark is set once they do.
        self.saved_pending = true;
    }
}

/// What changed from one undo step to the next, in a few words.
fn describe(a: &Step, b: &Step) -> String {
    fn count<T: PartialEq>(what: &str, a: &[T], b: &[T], out: &mut Vec<String>) {
        if b.len() > a.len() {
            out.push(format!("added {} {what}", b.len() - a.len()));
        } else if b.len() < a.len() {
            out.push(format!("deleted {} {what}", a.len() - b.len()));
        } else {
            let changed = a.iter().zip(b).filter(|(x, y)| x != y).count();
            if changed > 0 {
                out.push(format!("changed {changed} {what}"));
            }
        }
    }
    let mut out = Vec::new();
    count("blocks", &a.blocks, &b.blocks, &mut out);
    count("spawns", &a.spawns, &b.spawns, &mut out);
    count("gameplay pieces", &a.markers, &b.markers, &mut out);
    count("props", &a.props, &b.props, &mut out);
    if a.host_edits != b.host_edits {
        out.push("changed map models".into());
    }
    if a.prop_groups != b.prop_groups {
        out.push("grouped".into());
    }
    let mut text = out.join(", ");
    if text.is_empty() {
        text = "selection".into();
    }
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}

fn same_props(a: &[PropState], b: &[PropState]) -> bool {
    let key = |p: &PropState| (p.def, p.origin.map(|v| (v * 10.0).round() as i32), p.angles.map(|v| (v * 10.0).round() as i32), p.scale);
    let mut a: Vec<_> = a.iter().map(key).collect();
    let mut b: Vec<_> = b.iter().map(key).collect();
    a.sort_unstable();
    b.sort_unstable();
    a == b
}

/// MW2's maps: the menu's map list, else the games found on disk (a launch
/// straight into a map has no menu list). Read from disk once.
pub(crate) fn retail_zones(menu: Option<&ui::MenuMapList>) -> Vec<String> {
    static DISK: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    let mut zones: Vec<String> = menu.map_or_else(Vec::new, |m| m.0.clone());
    if zones.is_empty() {
        zones = DISK
            .get_or_init(|| assets::games_root_from_env().map(|root| assets::list_mp_maps(&root)).unwrap_or_default())
            .clone();
    }
    // MW2's own (named bare or `iw4:`), not other games' nor shader zones.
    let mut zones: Vec<String> = zones
        .into_iter()
        .filter_map(|z| {
            let bare = z.strip_prefix("iw4:").unwrap_or(&z).to_owned();
            (bare.starts_with("mp_") && !bare.contains(':') && !bare.ends_with("_shaders")).then_some(bare)
        })
        .collect();
    zones.sort();
    zones.dedup();
    zones
}

fn favourites_path() -> std::path::PathBuf {
    diag::home::sandbox_settings().join("favourites.txt")
}

fn load_favourites() -> std::collections::BTreeSet<String> {
    std::fs::read_to_string(favourites_path())
        .map(|text| text.lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_owned).collect())
        .unwrap_or_default()
}

pub(crate) fn save_favourites(favourites: &std::collections::BTreeSet<String>) {
    let text: String = favourites.iter().map(|f| format!("{f}\n")).collect();
    if let Err(e) = std::fs::write(favourites_path(), text) {
        diag::warn!(Console, "editor: favourites not saved — {e}");
    }
}

/// Seconds between autosaves of unsaved work.
const AUTOSAVE_SECONDS: f64 = 60.0;

/// Where a map's unsaved work is kept: `Data/sandbox/autosave/`.
pub(crate) fn autosave_path(name: &str) -> std::path::PathBuf {
    layout::sandbox_data_dir().join("autosave").join(format!("{name}.json"))
}

pub(crate) fn built_from_code(name: &str) -> bool {
    layout::built_from_code(name)
}

/// The map file being edited: a sandbox map's, or for a retail map loaded
/// with its edits (see `in_place`), its edits file.
fn current_map(identity: Option<&LaunchIdentity>, source: Option<&assets::sandbox::SandboxSource>) -> Option<String> {
    let identity = identity?;
    layout::sandbox_map_name(&identity.zone).or_else(|| {
        let name = in_place::edits_name(&identity.zone);
        // Another game's map runs by its bare name (`mp_cracked`); its edits
        // name its game (`edits_t5_mp_cracked`).
        let bare = identity.zone.rsplit(':').next().unwrap_or(&identity.zone);
        source
            .filter(|s| {
                s.name == name
                    || in_place::zone_of(&s.name).is_some_and(|z| z.split_once(':').is_some_and(|(_, map)| map == bare))
            })
            .map(|s| s.name.clone())
    })
}

/// A prefab name: a name, or `folder/name`.
pub(crate) fn valid_prefab_name(name: &str) -> bool {
    let parts: Vec<&str> = name.split('/').collect();
    parts.len() <= 2 && parts.iter().all(|p| valid_name(p))
}

pub(crate) fn valid_name(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// The props as map-file entries.
pub(crate) fn placed_props(
    props: &[PropState],
    catalog: &assets::sandbox::SandboxPropCatalog,
    groups: &std::collections::HashMap<u32, String>,
    movers: &std::collections::HashMap<u32, layout::Mover>,
    loose: &std::collections::HashSet<u32>,
) -> Vec<PlacedProp> {
    let tenth = |v: f32| (v * 10.0).round() / 10.0;
    let signed = |v: f32| tenth((v + 180.0).rem_euclid(360.0) - 180.0);
    props
        .iter()
        .filter_map(|prop| {
            let def = catalog.0.get(usize::from(prop.def))?;
            Some(PlacedProp {
                model: def.name.clone(),
                origin: prop.origin.map(tenth),
                yaw: tenth(prop.angles[1].rem_euclid(360.0)),
                pitch: signed(prop.angles[0]),
                roll: signed(prop.angles[2]),
                scale: prop.scale_factor(),
                group: groups.get(&prop.id).cloned().unwrap_or_default(),
                mover: movers.get(&prop.id).cloned(),
                loose: loose.contains(&prop.id),
            })
        })
        .collect()
}

/// What Save / Build do, worked out in the UI and carried out here.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum FileAction {
    Save(Option<String>),
    Build(Option<String>),
    Open(String),
    New(NewMap),
    /// Play the map in a second window (or stop that).
    PlayTest(PlayHow),
    /// Put the newer autosave in the map's file.
    RestoreAutosave,
    /// Leave the game (asks about unsaved changes first).
    Quit,
    /// Throw away the changes since the last save and load the file again.
    RevertToSaved,
    /// A retail map's edits set aside (kept as a backup): the map as it
    /// shipped.
    RestoreOriginal,
    /// The edits set aside by RestoreOriginal, back.
    BringBackEdits,
}

/// How a second window plays the map.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum PlayHow {
    /// Sandbox rules, no countdown, cheats on; standing at a point facing a
    /// way, when given.
    Test(Option<([f32; 3], f32)>),
    /// The editor's chosen mode for real, with its bots.
    Play,
}

/// The modes Play offers: name and gametype.
pub(crate) const PLAY_MODES: [(&str, &str); 8] = [
    ("Free-for-all", "dm"),
    ("Team Deathmatch", "war"),
    ("Domination", "dom"),
    ("Demolition", "dd"),
    ("Search and Destroy", "sd"),
    ("Capture the Flag", "ctf"),
    ("Headquarters", "koth"),
    ("Gun Game", "gun"),
];

impl Editor {
    /// The map file as the editor has it now.
    fn file_now(&self, current: &str, catalog: Option<&assets::sandbox::SandboxPropCatalog>) -> Result<layout::SandboxMap, String> {
        let mut file = match (layout::load(current), in_place::zone_of(current)) {
            (Ok(file), _) => file,
            // A retail map's first edits.
            (Err(_), Some(zone)) if !layout::sandbox_map_path(current).exists() => in_place::new_map(&zone),
            (Err(e), _) => return Err(format!("cannot read `{current}`: {e}")),
        };
        file.blocks = self.blocks.clone();
        file.spawns = self.spawns.clone();
        markers::into_map(&self.markers, &mut file);
        // The Environment is set in the Environment panel ("Save as the
        // map's default"), not here: keep what the file has.
        let environment = std::mem::take(&mut file.settings.environment);
        file.settings = self.settings.clone();
        file.settings.environment = environment;
        file.host_edits = self.host_edits.clone();
        if let Some(catalog) = catalog.filter(|_| !self.saved_pending) {
            file.props = placed_props(&self.props, catalog, &self.prop_groups, &self.prop_movers, &self.prop_loose);
            file.props.extend(self.unresolved_props.iter().cloned());
        }
        Ok(file)
    }

    /// Writes unsaved work to the map's autosave every so often.
    pub(crate) fn autosave(&mut self, catalog: Option<&assets::sandbox::SandboxPropCatalog>) {
        if !self.autosave_on || self.now - self.last_autosave < AUTOSAVE_SECONDS || self.saved_pending {
            return;
        }
        self.last_autosave = self.now;
        let Some(current) = self.map.clone() else { return };
        if !self.unsaved() || built_from_code(&current) {
            return;
        }
        let path = autosave_path(&current);
        let result = self.file_now(&current, catalog).and_then(|file| {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
            }
            std::fs::write(&path, layout::to_text(&file)).map_err(|e| e.to_string())
        });
        match result {
            Ok(()) => diag::info!(Console, "editor: autosaved `{current}` to {}", path.display()),
            Err(e) => diag::warn!(Console, "editor: autosave of `{current}` failed — {e}"),
        }
    }

    /// An autosave newer than the map's file, when there is one.
    pub(crate) fn newer_autosave(&self) -> Option<std::path::PathBuf> {
        let current = self.map.as_deref()?;
        let auto = autosave_path(current);
        let saved = std::fs::metadata(layout::sandbox_map_path(current)).and_then(|m| m.modified()).ok();
        let modified = std::fs::metadata(&auto).and_then(|m| m.modified()).ok()?;
        saved.is_none_or(|s| modified > s).then_some(auto)
    }

    /// Puts the autosave in the map's file (the file goes to `.bak`) and
    /// loads it.
    pub(crate) fn restore_autosave(&mut self, queue: &mut ConsoleQueue) {
        let Some(current) = self.map.clone() else { return };
        let Some(auto) = self.newer_autosave() else {
            self.status = "no autosave newer than the file".into();
            return;
        };
        let path = layout::sandbox_map_path(&current);
        if path.exists() {
            let _ = std::fs::copy(&path, path.with_extension("json.bak"));
        }
        match std::fs::copy(&auto, &path) {
            Ok(_) => {
                let _ = std::fs::remove_file(&auto);
                queue.push_line("sandbox reload");
                self.rebuild = 1;
                self.status = format!("restoring the autosave of `{current}`…");
            }
            Err(e) => self.status = format!("autosave not restored: {e}"),
        }
    }

    /// Writes the map file (to `target`, or the map itself). The name written.
    pub(crate) fn write(&mut self, target: Option<String>, catalog: Option<&assets::sandbox::SandboxPropCatalog>) -> Result<String, String> {
        let current = self.map.clone().ok_or("not on a sandbox map")?;
        let target = target.unwrap_or_else(|| if built_from_code(&current) { format!("{current}_edit") } else { current.clone() });
        if !valid_name(&target) {
            return Err("map names are letters, digits and _".into());
        }
        if built_from_code(&target) {
            return Err(format!("`{target}` is rebuilt from code each load; Save As another name"));
        }
        if in_place::zone_of(&current).is_some() && target != current {
            return Err("a map's edits save under its own name; Save As makes no copy of them".into());
        }
        let mut file = self.file_now(&current, catalog)?;
        // Library props placed since: theirs to load with the rebuild.
        file.props.extend(self.pending_library.iter().cloned());
        // One step back, in case a save goes wrong.
        let path = layout::sandbox_map_path(&target);
        if path.exists() {
            let original = std::fs::read(&path).map_err(|e| format!("Could not read {target}: {e}"))?;
            if original != layout::to_text(&file).as_bytes() {
                layout::write_atomic(&path.with_extension("json.bak"), &original)
                    .map_err(|e| format!("Could not back up {target}: {e}"))?;
            }
        }
        layout::save(&target, &file)?;
        self.pending_library.clear();
        if target == current {
            self.saved = Some(self.step());
            // Saved: its autosave is behind now.
            let _ = std::fs::remove_file(autosave_path(&current));
        }
        Ok(target)
    }
}

/// The editor's own UI camera, drawn over everything.
#[derive(Component)]
pub(crate) struct EditorUiCamera;

pub(crate) fn setup_egui(mut settings: ResMut<EguiGlobalSettings>) {
    settings.auto_create_primary_context = false;
}

/// The camera egui draws on, while the editor is up.
pub(crate) fn sync_ui_camera(
    mut commands: Commands,
    editor: Res<Editor>,
    studio: Res<crate::studio::Studio>,
    gungame: Res<crate::gungame::GunGameOrder>,
    cameras: Query<Entity, With<EditorUiCamera>>,
) {
    let have = !cameras.is_empty();
    let want = editor.active || studio.wants_egui() || gungame.editor_open;
    if want && !have {
        commands.spawn((
            Camera2d,
            Camera { order: 400, clear_color: ClearColorConfig::None, ..default() },
            bevy::camera::visibility::RenderLayers::layer(30),
            PrimaryEguiContext,
            EditorUiCamera,
        ));
    } else if !want && have {
        for entity in &cameras {
            commands.entity(entity).try_despawn();
        }
    }
}

/// F6, the `editor` command, the map's file, the props from the match, and
/// the view and input handed over while editing.
#[allow(clippy::too_many_arguments)]
pub(crate) fn drive_editor(
    mut editor: ResMut<Editor>,
    mut events: MessageReader<ConsoleCommand>,
    keys: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    console: Res<crate::ConsoleState>,
    identity: Option<Res<LaunchIdentity>>,
    screen: Option<Res<AppScreen>>,
    presented: Res<PresentedSnapshot>,
    local: Res<LocalPresentClient>,
    catalog: Option<Res<assets::sandbox::SandboxPropCatalog>>,
    (mut sim_cam, mut gate, mut authority): (ResMut<SimCamera>, ResMut<net::AuthorityInputGate>, Option<ResMut<net::AuthorityWorld>>),
    (mut mode, mut ui_draw, has_world, source): (
        ResMut<frame::EditorMode>,
        ResMut<frame::UiDraw>,
        Option<Res<frame::HasWorld>>,
        Option<Res<assets::sandbox::SandboxSource>>,
    ),
    mut queue: ResMut<ConsoleQueue>,
    mut line: ResMut<ConsoleLine>,
) {
    editor.now = time.elapsed_secs_f64();
    let map = authority.is_some().then(|| current_map(identity.as_deref(), source.as_deref())).flatten();
    let in_game = screen.as_deref().is_some_and(|s| matches!(s, AppScreen::InGame));
    // The world is up even when no spawn point takes the player: give the
    // spawn 20 seconds, then edit anyway.
    let stuck = has_world.as_deref().is_some_and(|w| w.0)
        && screen.as_deref().is_some_and(|s| matches!(s, AppScreen::ClassSelect));
    let now = editor.now;
    let since = *editor.stuck_since.get_or_insert(now);
    if !stuck {
        editor.stuck_since = None;
    }
    let ready = in_game || (stuck && now - since > 20.0);
    let mut want: Option<bool> = None;
    // A rebuild: the match goes away, then comes back with the new world.
    match editor.rebuild {
        1 if !in_game => editor.rebuild = 2,
        2 if in_game => {
            editor.rebuild = 0;
            // The same map again: read it back, keeping the undo history
            // (Undo after a Build takes the change back; Build again applies
            // that).
            if editor.map == map {
                editor.reload(source.as_deref());
            } else {
                editor.map = None;
            }
            editor.status = "built".into();
            if std::mem::take(&mut editor.play_after_build) {
                want = Some(false);
            }
        }
        _ => {}
    }
    if editor.rebuild == 0 {
        editor.track(map.clone(), source.as_deref());
    }
    // A retail copy's own models, from the match that was built, then the
    // world objects found so far and those the file edits.
    if let Some(source) = source.as_deref()
        && editor.map.as_deref() == Some(source.name.as_str())
        && (editor.host_models != source.host_models.len() || editor.world != source.world)
    {
        let first = editor.host_models.min(editor.host.len());
        let fresh = editor.world.is_some() && source.world.is_some();
        let mut found: Vec<usize> = editor.host[first..].iter().map(|m| m.index).filter(|_| fresh).collect();
        found.extend(std::mem::take(&mut editor.found_world));
        // Selected world objects, by seed, to select again after.
        let mut selected: Vec<usize> = editor
            .selection
            .iter()
            .filter_map(|s| match *s {
                Sel::Host(i) if i >= editor.host_models => editor.host.get(i).map(|m| m.index),
                _ => None,
            })
            .collect();
        selected.extend(std::mem::take(&mut editor.reselect));
        let models = editor.host_models;
        editor.selection.retain(|s| !matches!(*s, Sel::Host(i) if i >= models));
        editor.host = source.host_models.clone();
        editor.host_models = source.host_models.len();
        editor.clear_world();
        editor.world = source.world.clone();
        let edited: Vec<usize> = editor
            .host_edits
            .iter()
            .filter(|e| e.kind == layout::HostModelKind::World)
            .map(|e| e.index)
            .collect();
        // Edited objects first, so each edit finds the object it names.
        for seed in edited.into_iter().chain(found) {
            editor.world_object(seed as u32);
        }
        for seed in selected {
            if let Some(i) = editor.world_object(seed as u32) {
                editor.selection.push(Sel::Host(i));
            }
        }
        editor.trim_selection();
    }
    let sandbox = map.is_some();

    for cmd in events.read() {
        if cmd.name != "editor" {
            continue;
        }
        let arg = cmd.args.first().map(String::as_str).unwrap_or("toggle");
        match arg {
            "on" => want = Some(true),
            "off" => want = Some(false),
            "toggle" => want = Some(!editor.active),
            "save" => {
                let target = cmd.args.get(1).cloned();
                match editor.write(target, catalog.as_deref()) {
                    Ok(name) => editor.status = format!("saved `{name}`"),
                    Err(e) => editor.status = e,
                }
            }
            "build" => {
                let target = cmd.args.get(1).cloned();
                build(&mut editor, target, catalog.as_deref(), &mut queue);
            }
            "status" => {}
            _ => script(&mut editor, &cmd.args, catalog.as_deref()),
        }
        line.0 = format!(
            "editor: {} — `{}`, {} blocks, {} props, {} spawns{}",
            if editor.active || want == Some(true) { "on" } else { "off" },
            editor.map.as_deref().unwrap_or("-"),
            editor.blocks.len(),
            editor.props.len(),
            editor.spawns.len(),
            if editor.status.is_empty() { String::new() } else { format!(" ({})", editor.status) },
        );
        diag::info!(Console, "{}", line.0);
    }
    if keys.just_pressed(KeyCode::F6) && !console.open {
        want = Some(!editor.active);
    }
    if editor.open_on_spawn && sandbox && (ready && (presented.alive_player(local.0).is_some() || !in_game)) {
        editor.open_on_spawn = false;
        want = Some(true);
    }
    if want == Some(true) && !sandbox {
        editor.status = "the editor works on Sandbox maps".into();
        line.0 = format!("editor: {}", editor.status);
        want = None;
    }

    match want {
        Some(true) if !editor.active => {
            editor.active = true;
            editor.flying = false;
            // A camera a script set before the editor came on stays.
            if !std::mem::take(&mut editor.camera_scripted)
                && let Some(ps) = presented.alive_player(local.0)
            {
                let eye = Vec3::new(ps.origin[0], ps.origin[1], ps.origin[2] + 60.0);
                let mut cam = EditorCamera::look_from(&render_scene::transform_from_iw_view(render_scene::WorldCameraPose {
                    origin: eye.to_array(),
                    angles: ps.viewangles,
                }));
                cam.speed = editor.camera.speed;
                editor.camera = cam;
            }
            queue.push_line("sandbox unarm");
            editor.status = "editing — hold right mouse to fly".into();
            diag::info!(Console, "editor: on `{}`", editor.map.as_deref().unwrap_or("-"));
        }
        Some(false) if editor.active => {
            editor.active = false;
            editor.flying = false;
            editor.drag = None;
            editor.placing = None;
            sim_cam.enabled = true;
            sim_cam.freeze_fly = false;
            gate.local_cmds_enabled = true;
            diag::info!(Console, "editor: off");
        }
        _ => {}
    }

    if let Some(c) = catalog.as_deref()
        && editor.prop_names.len() != c.0.len()
    {
        editor.prop_names = c.0.iter().map(|d| d.name.clone()).collect();
    }

    if let Some(world) = authority.as_deref().map(|authority| &authority.0)
        && (editor.active || editor.saved_pending)
    {
        let live: Vec<PropState> = world.sandbox_props().iter()
            .map(|p| PropState { id: p.id, def: p.def, origin: p.origin, angles: [p.pitch, p.yaw, p.roll], scale: p.scale })
            .collect();
        let has_props = !live.is_empty() || editor.props.is_empty();
        if in_game && (has_props || editor.rebuilt_props.as_ref().is_some_and(Vec::is_empty)) {
            editor.follow_rebuilt_props(&live);
        }
        editor.merge_props(live);
        if editor.saved_pending && in_game && has_props {
            editor.saved_pending = false;
            editor.match_authored_props(world.sandbox_authored_props());
            editor.saved = Some(editor.step());
        }
    }

    // Prop changes go to the authority (the host's match).
    if !editor.ops.is_empty() {
        let ops = std::mem::take(&mut editor.ops);
        match authority.as_deref_mut() {
            Some(world) => {
                for op in ops {
                    match op {
                        PropOp::Place { prop, select, replaces } => {
                            if let Some(id) = world.0.editor_place_prop(prop.def, prop.origin, prop.angles, prop.scale) {
                                let placed = PropState { id, ..prop };
                                if let Some(old) = replaces {
                                    editor.remap(old, id);
                                } else {
                                    editor.props.push(placed);
                                }
                                editor.touch(id);
                                if select {
                                    editor.selection.push(Sel::Prop(id));
                                }
                            }
                        }
                        PropOp::Pose(prop) => {
                            world.0.editor_pose_prop(prop.id, prop.origin, prop.angles, prop.scale);
                        }
                        PropOp::Remove(id) => {
                            world.0.editor_remove_prop(id);
                        }
                    }
                }
            }
            None => editor.status = "props can only be edited on the host".into(),
        }
    }

    if editor.active {
        // The view is the editor's; the player stands still.
        sim_cam.enabled = false;
        sim_cam.freeze_fly = true;
        gate.local_cmds_enabled = false;
        // No HUD over the scene.
        if ui_draw.0 {
            ui_draw.0 = false;
            editor.hid_hud = true;
        }
        if editor.prefs_saved.is_none() {
            editor.load_prefs();
        }
        editor.save_prefs();
    } else if std::mem::take(&mut editor.hid_hud) {
        ui_draw.0 = true;
    }

    // A play test window closed by the player.
    if let Some(child) = editor.playtest.as_mut()
        && !matches!(child.try_wait(), Ok(None))
    {
        editor.playtest = None;
        editor.remove_playtest_draft();
        editor.status = "play test closed".into();
    }

    // Match sounds stay off from launch until the editor closes; the
    // ambience is quiet while a play test has the sound.
    let want = frame::EditorMode {
        active: editor.active || editor.open_on_spawn || editor.rebuild > 0,
        ambience: if editor.playtest.is_some() || !editor.editor_sound { 0.0 } else { editor.ambience },
    };
    if *mode != want {
        *mode = want;
    }
}

/// The editor driven from the console, for scripts and tests: `select`,
/// `nudge`, `tool`, `place`, `cam`, `delete`, `duplicate`, `undo`, `redo`,
/// `frame`.
fn script(editor: &mut Editor, args: &[String], catalog: Option<&assets::sandbox::SandboxPropCatalog>) {
    let num = |i: usize| args.get(i).and_then(|a| a.parse::<f32>().ok());
    let vec = |i: usize| Some([num(i)?, num(i + 1)?, num(i + 2)?]);
    match args.first().map(String::as_str).unwrap_or("") {
        "select" => {
            let index = args.get(2).and_then(|a| a.parse::<usize>().ok());
            let sel = match (args.get(1).map(String::as_str), index) {
                (Some("block"), Some(i)) if i < editor.blocks.len() => Some(Sel::Block(i)),
                (Some("spawn"), Some(i)) if i < editor.spawns.len() => Some(Sel::Spawn(i)),
                (Some("marker"), Some(i)) if i < editor.markers.len() => Some(Sel::Marker(i)),
                (Some("prop"), Some(i)) => editor.props.get(i).map(|p| Sel::Prop(p.id)),
                (Some("host"), Some(i)) if i < editor.host.len() => Some(Sel::Host(i)),
                _ => None,
            };
            match sel {
                Some(sel) => {
                    if args.get(3).is_some_and(|a| a == "add") {
                        editor.selection.push(sel);
                    } else {
                        editor.selection = vec![sel];
                    }
                    editor.status = format!("selected {sel:?}");
                }
                None => {
                    editor.selection.clear();
                    editor.status = "selection cleared".into();
                }
            }
        }
        "nudge" => match vec(1) {
            Some(offset) => {
                editor.change();
                editor.offset_selection(Vec3::from_array(offset));
                editor.grouping = false;
                editor.status = format!("moved by {offset:?}");
            }
            None => editor.status = "usage: editor nudge x y z".into(),
        },
        "tool" => {
            editor.tool = match args.get(1).map(String::as_str) {
                Some("select") => Tool::Select,
                Some("rotate") => Tool::Rotate,
                Some("scale") => Tool::Scale,
                _ => Tool::Move,
            };
        }
        "place" => {
            let what = args.get(1).map(String::as_str).unwrap_or("");
            editor.change();
            match (what, vec(2)) {
                ("block", Some(min)) => {
                    let size = editor.new_size;
                    editor.blocks.push(Block {
                        min,
                        max: [0, 1, 2].map(|a| min[a] + size[a]),
                        look: editor.new_look.clone(),
                        ramp: RAMPS[editor.new_ramp].map(str::to_owned),
                        shape: editor.new_shape,
                        ..Default::default()
                    });
                    editor.selection = vec![Sel::Block(editor.blocks.len() - 1)];
                }
                (word, Some(origin)) if MarkerKind::from_word(word).is_some() => {
                    let kind = MarkerKind::from_word(word).unwrap_or(MarkerKind::Pickup);
                    let weapon = args.get(5).cloned().unwrap_or_else(|| editor.new_weapon.clone());
                    editor.markers.push(kind.make(Vec3::from_array(origin), 0.0, &weapon));
                    editor.selection = vec![Sel::Marker(editor.markers.len() - 1)];
                }
                ("spawn", Some(origin)) => {
                    editor.spawns.push(Spawn { origin, yaw: num(5).unwrap_or(0.0), ..Default::default() });
                    editor.selection = vec![Sel::Spawn(editor.spawns.len() - 1)];
                }
                ("prop", _) => {
                    let want = args.get(2).cloned().unwrap_or_else(String::new);
                    let def = catalog.and_then(|c| c.0.iter().position(|d| d.name.contains(&want)));
                    match (def, vec(3)) {
                        (Some(def), Some(origin)) => editor.ops.push(PropOp::Place {
                            prop: PropState { id: 0, def: def as u16, origin, angles: [0.0; 3], scale: sim::SANDBOX_PROP_SCALE_ONE },
                            select: true,
                            replaces: None,
                        }),
                        _ => editor.status = "usage: editor place prop <model> x y z".into(),
                    }
                }
                _ => editor.status = "usage: editor place block|spawn|prop|flag|site|bomb|pickup|kill|teleport|pad …".into(),
            }
            editor.grouping = false;
        }
        // `editor library <model> x y z`: place a prop of another map's (saves
        // and builds).
        "library" => match (args.get(1), vec(2)) {
            (Some(name), Some(at)) => {
                editor.pending_library.push(PlacedProp::new(name, at, 0.0));
                editor.pending_action = Some(FileAction::Build(None));
            }
            _ => editor.status = "usage: editor library <model> x y z".into(),
        },
        "picture" => {
            if let Some(name) = editor.map.clone() {
                let selection = std::mem::take(&mut editor.selection);
                editor.prefab_shot = Some(thumbs::PrefabShot {
                    name: format!("map:{name}"),
                    path: Some(layout::sandbox_map_picture_path(&name)),
                    since: None,
                    selection,
                    done: Default::default(),
                    taken: false,
                });
            }
        }
        "thumbs" if args.get(1).is_some_and(|a| matches!(a.as_str(), "every" | "nx1" | "nx1sp")) => {
            editor.thumbs_set = args[1].clone();
            editor.make_thumbs_every = true;
        }
        // `editor thumbs maps <zone> …`: those maps' props.
        "thumbs" if args.get(1).is_some_and(|a| a == "maps") && args.len() > 2 => {
            editor.thumbs_set = format!("maps {}", args[2..].join(" "));
            editor.make_thumbs_every = true;
        }
        "thumbs" => editor.make_thumbs = Some(args.get(1).is_some_and(|a| a == "all")),
        "prefab" => match (args.get(1).map(String::as_str), args.get(2)) {
            (Some("save"), Some(name)) => editor.save_selection_prefab(&name.clone(), catalog),
            // A new picture for a prefab, of what is selected.
            (Some("picture"), Some(name)) => {
                if let Some((lo, hi)) = selection_bounds(editor, catalog) {
                    thumbs::aim_at(editor, lo, hi);
                }
                let selection = std::mem::take(&mut editor.selection);
                editor.prefab_shot = Some(thumbs::PrefabShot { name: name.clone(), path: None, since: None, selection, done: Default::default(), taken: false });
            }
            (Some("place"), Some(name)) => {
                let at = vec(3).map_or(editor.camera.position, Vec3::from_array);
                if let Some(prefab) = editor.prefab(&name.clone()) {
                    editor.place_prefab(&prefab, at, catalog);
                }
            }
            _ => editor.status = "usage: editor prefab save <name> | place <name> [x y z]".into(),
        },
        // `editor revert|restore|bringback`: the File menu's, without asking.
        "revert" => editor.pending_action = Some(FileAction::RevertToSaved),
        "restore" => editor.pending_action = Some(FileAction::RestoreOriginal),
        "bringback" => editor.pending_action = Some(FileAction::BringBackEdits),
        "measure" => {
            editor.measuring = !editor.measuring;
            editor.measure = (None, None);
        }
        "trace" => match vec(1) {
            Some(p) => editor.trace_down = Some(Vec3::from_array(p)),
            None => editor.status = "usage: editor trace <x> <y> <z>".into(),
        },
        // `editor view lit|unlit|shading|collision|botpaths [on|off]`
        "view" => {
            let on = args.get(2).is_none_or(|v| v != "off");
            match args.get(1).map(String::as_str) {
                Some("lit") => editor.view_mode = ViewMode::Lit,
                Some("unlit") => editor.view_mode = ViewMode::Unlit,
                Some("untextured") => editor.view_mode = ViewMode::Untextured,
                Some("shading") => editor.view_mode = ViewMode::Shading,
                Some("collision") => editor.show_collision = on,
                Some("botpaths") => editor.show_bot_paths = on,
                _ => editor.status = "usage: editor view lit|unlit|shading|collision|botpaths [on|off]".into(),
            }
        }
        "cam" => match vec(1) {
            Some(p) => {
                editor.camera.position = Vec3::from_array(p);
                editor.camera_scripted = !editor.active;
                if let Some(yaw) = num(4) {
                    editor.camera.yaw = yaw.to_radians();
                }
                if let Some(pitch) = num(5) {
                    editor.camera.pitch = pitch.to_radians();
                }
            }
            None => editor.status = "usage: editor cam x y z [yaw pitch]".into(),
        },
        "delete" => editor.delete_selection(),
        "duplicate" => editor.duplicate_selection(),
        "undo" => editor.undo(),
        "redo" => editor.redo(),
        "frame" => frame_selection(editor, catalog),
        "play" => editor.start_playtest(catalog, PlayHow::Play),
        "test" => {
            let at = vec(1).map(|p| (p, num(4).unwrap_or(0.0)));
            editor.start_playtest(catalog, PlayHow::Test(at));
        }
        "find" => {
            let want = args.get(1).cloned().unwrap_or_else(String::new);
            match editor.host.iter().position(|m| m.model.contains(&want)) {
                Some(i) => {
                    editor.selection = vec![Sel::Host(i)];
                    frame_selection(editor, catalog);
                    editor.status = format!("found {} (map model {i})", editor.host[i].model);
                }
                None => editor.status = format!("no map model named like `{want}`"),
            }
        }
        "copy" => match (args.get(1), args.get(2)) {
            (Some(zone), Some(name)) if valid_name(name) => {
                let map = retail_copy(name, zone);
                match layout::save(name, &map) {
                    Ok(_) => editor.status = format!("wrote `{name}` from `{zone}` — open it (sandbox map {})", layout::sandbox_zone_for_map(name)),
                    Err(e) => editor.status = e,
                }
            }
            _ => editor.status = "usage: editor copy <mw2 zone> <new name>".into(),
        },
        "pick" => editor.pick_center = true,
        "grow" => editor.select_touching(),
        // Map geometry by material name: the next piece made of it.
        "findgeo" => {
            let want = args.get(1).cloned().unwrap_or_else(String::new);
            let start = editor.find_after;
            let found = editor.world.clone().and_then(|w| {
                let mut at = start;
                for _ in 0..64 {
                    let face = w.0.find(&want, at)?;
                    if let Some(i) = editor.world_object(face) {
                        return Some((i, face));
                    }
                    at = face + 1;
                }
                None
            });
            match found {
                Some((i, face)) => {
                    editor.find_after = face + 1;
                    editor.selection = vec![Sel::Host(i)];
                    frame_selection(editor, catalog);
                    let material = editor.world.as_ref().map_or("", |w| w.0.material_name(face)).to_owned();
                    editor.status = format!("found map geometry of `{material}`");
                }
                None => editor.status = format!("no map geometry made of `{want}`"),
            }
        }
        "turn" => match num(1) {
            // Map models and geometry in the selection, about their own centres.
            Some(yaw) => {
                editor.change();
                for sel in editor.selection.clone() {
                    if let Sel::Host(i) = sel
                        && i < editor.host.len()
                    {
                        let (origin, mut angles, scale) = editor.host_pose(i);
                        angles[1] = (angles[1] + yaw).rem_euclid(360.0);
                        editor.set_host_pose(i, origin, angles, scale);
                    }
                }
            }
            None => editor.status = "usage: editor turn <degrees>".into(),
        },
        "click" => match (num(1), num(2)) {
            (Some(x), Some(y)) => editor.clicks.push_back((Vec2::new(x, y), 0)),
            _ => editor.status = "usage: editor click <x> <y> (window points)".into(),
        },
        "fov" => match num(1) {
            Some(fov) => editor.fov = fov.clamp(30.0, 130.0),
            None => editor.status = "usage: editor fov <degrees>".into(),
        },
        other => {
            editor.status = format!(
                "unknown `editor {other}` — on|off|toggle|save|build|status|select|nudge|tool|place|cam|delete|duplicate|undo|redo|frame|play|fov"
            )
        }
    }
}

/// Saves and rebuilds; the editor follows the rebuilt map.
pub(crate) fn build(editor: &mut Editor, target: Option<String>, catalog: Option<&assets::sandbox::SandboxPropCatalog>, queue: &mut ConsoleQueue) {
    let current = editor.map.clone();

    match editor.write(target, catalog) {
        Ok(name) => {
            if current.as_deref() == Some(name.as_str()) {
                queue.push_line("sandbox reload");
            } else {
                queue.push_line(&format!("sandbox map {}", layout::sandbox_zone_for_map(&name)));
            }
            // Read the file again once the rebuilt match is up.
            editor.rebuild = 1;
            editor.status = format!("building `{name}`…");
            diag::info!(Console, "editor: building `{name}`");
        }
        Err(e) => {
            editor.status = e;
            editor.play_after_build = false;
        }
    }
}

/// Frames of mouse motion ignored as the mouse is caught, so taking hold of
/// the view never jerks it.
const SETTLE_FRAMES: u8 = 3;

/// The camera: right mouse held flies (or orbits, in orbit mode with a
/// selection), Alt + left drag orbits, wheel dollies, middle drag pans.
#[allow(clippy::too_many_arguments)]
pub(crate) fn fly_editor_camera(
    mut editor: ResMut<Editor>,
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    buttons: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    scroll: Res<AccumulatedMouseScroll>,
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    mut cameras: Query<&mut Transform, With<render_scene::FlyCamera>>,
    mut lenses: Query<&mut Projection, With<render_scene::FpvLens>>,
) {
    if !editor.active {
        return;
    }
    let window = windows.single().ok();
    let focused = window.is_some_and(|w| w.focused);
    let over_scene = !editor.pointer_over_ui && focused;
    let alt = keys.pressed(KeyCode::AltLeft) || keys.pressed(KeyCode::AltRight);

    // Taking hold of the view.
    if !editor.flying && editor.orbit.is_none() {
        let orbit_rmb = editor.orbit_mode && !editor.selection.is_empty() && buttons.just_pressed(MouseButton::Right);
        let orbit_alt = alt && buttons.just_pressed(MouseButton::Left);
        if over_scene && (orbit_rmb || orbit_alt) {
            let pivot = editor.focus_point.unwrap_or_else(|| editor.camera.position + *editor.camera.transform().forward() * 512.0);
            let distance = (editor.camera.position - pivot).length().max(32.0);
            editor.orbit = Some(Orbit { pivot, distance, button: if orbit_rmb { MouseButton::Right } else { MouseButton::Left } });
            editor.settle = SETTLE_FRAMES;
        } else if over_scene && buttons.just_pressed(MouseButton::Right) {
            editor.flying = true;
            editor.settle = SETTLE_FRAMES;
        }
    }
    if !buttons.pressed(MouseButton::Right) || !focused {
        editor.flying = false;
    }
    if let Some(orbit) = editor.orbit
        && (!buttons.pressed(orbit.button) || !focused)
    {
        editor.orbit = None;
    }

    let mut delta = motion.delta;
    if editor.settle > 0 {
        editor.settle -= 1;
        delta = Vec2::ZERO;
    }
    let dt = time.delta_secs().min(0.1);
    let wheel = match scroll.unit {
        MouseScrollUnit::Line => scroll.delta.y,
        MouseScrollUnit::Pixel => scroll.delta.y / 40.0,
    };
    let sensitivity = 0.0035;
    let mut cam = editor.camera;
    // WASD (Q/E down/up, Shift faster) while the view is held, flying or
    // orbiting: an orbit's centre moves along with the camera.
    let walk = |cam: &crate::map_editor::EditorCamera| {
        let t = cam.transform();
        let (fwd, right) = (*t.forward(), *t.right());
        let mut movement = Vec3::ZERO;
        let key = |k| keys.pressed(k);
        if key(KeyCode::KeyW) { movement += fwd; }
        if key(KeyCode::KeyS) { movement -= fwd; }
        if key(KeyCode::KeyD) { movement += right; }
        if key(KeyCode::KeyA) { movement -= right; }
        if key(KeyCode::KeyE) || key(KeyCode::Space) { movement += Vec3::Z; }
        if key(KeyCode::KeyQ) || key(KeyCode::ControlLeft) { movement -= Vec3::Z; }
        if movement == Vec3::ZERO {
            return Vec3::ZERO;
        }
        let fast = if key(KeyCode::ShiftLeft) || key(KeyCode::ShiftRight) { 3.0 } else { 1.0 };
        movement.normalize() * cam.speed * fast * dt
    };
    if let Some(mut orbit) = editor.orbit {
        cam.yaw -= delta.x * sensitivity;
        cam.pitch = (cam.pitch - delta.y * sensitivity).clamp(-1.55, 1.55);
        if wheel != 0.0 {
            orbit.distance = (orbit.distance * 0.85f32.powf(wheel)).clamp(16.0, 20000.0);
        }
        orbit.pivot += walk(&cam);
        cam.position = orbit.pivot - *cam.transform().forward() * orbit.distance;
        editor.orbit = Some(orbit);
    } else if editor.flying {
        cam.yaw -= delta.x * sensitivity;
        cam.pitch = (cam.pitch - delta.y * sensitivity).clamp(-1.55, 1.55);
        if wheel != 0.0 {
            cam.speed = (cam.speed * 1.2f32.powf(wheel)).clamp(50.0, 8000.0);
            editor.status = format!("camera speed {:.0}", cam.speed);
        }
        cam.position += walk(&cam);
    } else if wheel != 0.0 && over_scene {
        // Wheel over the scene dollies.
        let t = cam.transform();
        cam.position += *t.forward() * wheel * cam.speed * 0.15;
    }
    if buttons.pressed(MouseButton::Middle) && over_scene && editor.orbit.is_none() {
        // Middle drag pans.
        let t = cam.transform();
        let k = cam.speed * 0.0025;
        cam.position += (*t.right() * -delta.x + *t.up() * delta.y) * k;
    }
    editor.camera = cam;
    let transform = cam.transform();
    for mut camera in &mut cameras {
        *camera = transform;
    }
    // The field of view, set as horizontal degrees like the game's.
    if let Some(window) = window {
        let aspect = (window.width() / window.height().max(1.0)).max(0.1);
        let vertical = 2.0 * ((editor.fov.to_radians() * 0.5).tan() / aspect).atan();
        for mut lens in &mut lenses {
            if let Projection::Perspective(p) = &mut *lens
                && (p.fov - vertical).abs() > 1e-4
            {
                p.fov = vertical;
            }
        }
    }
}

/// Centres the camera on the selection.
pub(crate) fn frame_selection(editor: &mut Editor, catalog: Option<&assets::sandbox::SandboxPropCatalog>) {
    let Some((min, max)) = selection_bounds(editor, catalog) else {
        return;
    };
    let centre = (Vec3::from_array(min) + Vec3::from_array(max)) * 0.5;
    let radius = (Vec3::from_array(max) - Vec3::from_array(min)).length().max(64.0);
    let fwd = *editor.camera.transform().forward();
    editor.camera.position = centre - fwd * radius * 1.4;
}

/// The axis-aligned box around the selection.
pub(crate) fn selection_bounds(editor: &Editor, catalog: Option<&assets::sandbox::SandboxPropCatalog>) -> Option<([f32; 3], [f32; 3])> {
    bounds_of(editor, &editor.selection, catalog)
}

/// The axis-aligned box around some pieces.
pub(crate) fn bounds_of(editor: &Editor, sels: &[Sel], catalog: Option<&assets::sandbox::SandboxPropCatalog>) -> Option<([f32; 3], [f32; 3])> {
    let mut min = [f32::MAX; 3];
    let mut max = [f32::MIN; 3];
    let mut any = false;
    let mut grow = |p: Vec3| {
        for a in 0..3 {
            min[a] = min[a].min(p[a]);
            max[a] = max[a].max(p[a]);
        }
        any = true;
    };
    for sel in sels {
        match *sel {
            Sel::Block(i) => {
                if let Some(b) = editor.blocks.get(i) {
                    grow(Vec3::from_array(b.min));
                    grow(Vec3::from_array(b.max));
                }
            }
            Sel::Marker(i) => {
                if let Some(m) = editor.markers.get(i) {
                    let (lo, hi) = m.bounds();
                    grow(lo);
                    grow(hi);
                }
            }
            Sel::Spawn(i) => {
                if let Some(s) = editor.spawns.get(i) {
                    let o = Vec3::from_array(s.origin);
                    grow(o + Vec3::from_array(SPAWN_MINS));
                    grow(o + Vec3::from_array(SPAWN_MAXS));
                }
            }
            Sel::Prop(id) => {
                if let Some(p) = editor.props.iter().find(|p| p.id == id) {
                    match catalog.and_then(|c| c.0.get(usize::from(p.def))) {
                        Some(def) => {
                            for c in view::oriented_corners(Vec3::from_array(p.origin), p.rotation(), p.scale_factor(), def.mins, def.maxs) {
                                grow(c);
                            }
                        }
                        None => grow(Vec3::from_array(p.origin)),
                    }
                }
            }
            Sel::Host(i) => {
                if let Some(model) = editor.host.get(i) {
                    for c in model.corners(editor.host_edit(i)) {
                        grow(c);
                    }
                }
            }
        }
    }
    any.then_some((min, max))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(x: f32) -> Block {
        Block { min: [x, 0.0, 0.0], max: [x + 64.0, 64.0, 64.0], look: "concrete".into(), ..Default::default() }
    }

    #[test]
    fn one_gesture_is_one_undo_step() {
        let mut e = Editor::default();
        e.change();
        e.blocks.push(block(0.0));
        e.change(); // same gesture: no new step
        e.blocks.push(block(64.0));
        e.grouping = false;
        assert_eq!(e.blocks.len(), 2);
        e.undo();
        assert!(e.blocks.is_empty());
        e.redo();
        assert_eq!(e.blocks.len(), 2);
    }

    #[test]
    fn undo_puts_deleted_props_back_and_follows_their_new_id() {
        let mut e = Editor::default();
        let prop = PropState { id: 7, def: 2, origin: [1.0, 2.0, 3.0], angles: [0.0; 3], scale: 3 };
        e.props.push(prop);
        e.selection = vec![Sel::Prop(7)];
        e.delete_selection();
        assert!(matches!(e.ops.as_slice(), [PropOp::Remove(7)]));
        e.ops.clear();
        e.undo();
        assert!(matches!(e.ops.as_slice(), [PropOp::Place { replaces: Some(7), .. }]));
        e.remap(7, 9);
        assert_eq!(e.props[0].id, 9);
        assert_eq!(e.selection, vec![Sel::Prop(9)]);
    }

    #[test]
    fn paste_lands_the_copy_where_asked_and_selects_it() {
        let mut e = Editor::default();
        e.blocks = vec![block(0.0)];
        e.selection = vec![Sel::Block(0)];
        assert!(e.copy_selection(None));
        e.paste(Vec3::new(1000.0, 32.0, 0.0));
        assert_eq!(e.blocks.len(), 2);
        assert_eq!(e.selection, vec![Sel::Block(1)]);
        // Bottom centre (32, 32, 0) moved by 968 in x, snapped to the 16 grid.
        assert_eq!(e.blocks[1].min, [976.0, 0.0, 0.0]);
        e.undo();
        assert_eq!(e.blocks.len(), 1);
    }

    #[test]
    fn delete_and_duplicate_keep_indices_right() {
        let mut e = Editor::default();
        e.blocks = vec![block(0.0), block(100.0), block(200.0)];
        e.selection = vec![Sel::Block(0), Sel::Block(2)];
        e.delete_selection();
        assert_eq!(e.blocks, vec![block(100.0)]);
        e.selection = vec![Sel::Block(0)];
        e.duplicate_selection();
        assert_eq!(e.blocks.len(), 2);
        assert_eq!(e.selection, vec![Sel::Block(1)]);
    }
}

/// The map's lamps for the renderer: the editor's while it is up (so they
/// change as they are edited), else the map file's.
/// Starts a thumbnail run the browser asked for.
pub(crate) fn start_thumbnails(
    mut editor: ResMut<Editor>,
    mut bake: ResMut<thumbs::ThumbBake>,
    catalog: Option<Res<assets::sandbox::SandboxPropCatalog>>,
    maps: Option<Res<ui::MenuMapList>>,
) {
    if std::mem::take(&mut editor.make_thumbs_every) {
        // Already going through maps (a script asking again after each load).
        if bake.running() && bake.maps_total > 0 {
            editor.thumbs_set.clear();
            return;
        }
        if bake.running() {
            bake.stop(&mut editor);
        }
        let editing_nx1 = editor.map.as_deref().is_some_and(|m| m.starts_with("edits_nx_") || m.starts_with("nx_"));
        let set = std::mem::take(&mut editor.thumbs_set);
        let zones = match set.as_str() {
            listed if listed.starts_with("maps ") => listed.split_whitespace().skip(1).map(str::to_owned).collect(),
            "nx1sp" => asset_transport::nx1_maps::installed_campaign_maps(),
            "nx1" => asset_transport::nx1_maps::installed_maps(),
            "every" | "" if editing_nx1 => asset_transport::nx1_maps::installed_maps(),
            _ => retail_zones(maps.as_deref()),
        };
        editor.status = format!("photographing the props of {} maps — this takes a while; Esc stops", zones.len());
        bake.start_every_map(zones);
        return;
    }
    let Some(again) = editor.make_thumbs.take() else {
        // Pictures written by the run show as they arrive.
        for model in std::mem::take(&mut bake.written) {
            editor.thumbs.refresh(&model);
        }
        editor.thumbs_running = bake.running();
        return;
    };
    if bake.running() {
        bake.stop(&mut editor);
        editor.status = "thumbnails stopped".into();
        return;
    }
    let Some(catalog) = catalog else {
        editor.status = "the prop list has not loaded yet".into();
        return;
    };
    bake.start(&editor, &catalog, again);
    editor.status = if bake.running() {
        format!("making {} thumbnails — the camera is busy until they are done (Esc stops)", bake.total)
    } else {
        "every prop has a thumbnail".into()
    };
}

/// The pickers' lists: the match's effects and sounds.
pub(crate) fn sync_editor_names(
    mut editor: ResMut<Editor>,
    mut asked: Local<bool>,
    fx: Option<Res<render_fx::PreparedFxCatalog>>,
    sounds: Option<Res<audio::SoundBank>>,
) {
    if !editor.active {
        return;
    }
    // The library: every map's props, from the index (built in the
    // background the first time; a few minutes).
    if editor.library.is_none() {
        match assets::sandbox::skins::index() {
            Some(index) if index.zones.iter().any(|z| !z.props.is_empty()) => {
                editor.library = Some(index.library());
                editor.library_zones = index.zone_props();
            }
            _ if !*asked => {
                *asked = true;
                assets::sandbox::skins::build_index_in_background();
            }
            _ => {}
        }
    }
    if let Some(fx) = fx.filter(|f| f.is_changed() || editor.fx_names.is_empty()) {
        let mut names: Vec<String> = fx.0.names().filter(|n| !n.starts_with(',')).map(str::to_owned).collect();
        names.sort();
        names.dedup();
        if names != editor.fx_names {
            let fires: Vec<&String> = names.iter().filter(|n| n.contains("fire") || n.contains("smoke")).take(12).collect();
            diag::info!(Console, "editor: {} effects for the picker (e.g. {fires:?})", names.len());
            editor.fx_names = names;
        }
    }
    if let Some(bank) = sounds.filter(|b| b.is_changed() || editor.sound_names.is_empty()) {
        let mut names: Vec<String> = bank.0.sounds.iter().map(|s| s.name.clone()).collect();
        names.sort();
        names.dedup();
        if names != editor.sound_names {
            editor.sound_names = names;
        }
    }
}

pub(crate) fn sync_map_lights(
    editor: Res<Editor>,
    source: Option<Res<assets::sandbox::SandboxSource>>,
    mut lights: ResMut<render_fx::MapDlights>,
) {
    let want: Vec<lighting_iw4::GfxLightPack> = if editor.active {
        editor
            .markers
            .iter()
            .filter_map(|m| match m {
                Marker::Light(l) => Some(markers::light_pack(l)),
                _ => None,
            })
            .collect()
    } else {
        source.as_deref().map_or_else(Vec::new, |s| s.map.lights.iter().map(markers::light_pack).collect())
    };
    if lights.lights != want {
        lights.lights = want;
    }
}

/// Plays `editor click` as real window input (cursor move, press, release
/// on successive frames), so scripted tests go through egui like a mouse.
pub fn inject_clicks(
    mut editor: ResMut<Editor>,
    windows: Query<Entity, With<bevy::window::PrimaryWindow>>,
    mut window_events: MessageWriter<bevy::window::WindowEvent>,
    mut moved: MessageWriter<bevy::window::CursorMoved>,
    mut buttons: MessageWriter<bevy::input::mouse::MouseButtonInput>,
) {
    let Ok(window) = windows.single() else { return };
    let Some((at, step)) = editor.clicks.front_mut() else { return };
    let (at, now) = (*at, *step);
    *step += 1;
    if now == 0 {
        let msg = bevy::window::CursorMoved { window, position: at, delta: None };
        window_events.write(bevy::window::WindowEvent::CursorMoved(msg.clone()));
        moved.write(msg);
        return;
    }
    let state = if now == 1 { bevy::input::ButtonState::Pressed } else { bevy::input::ButtonState::Released };
    let msg = bevy::input::mouse::MouseButtonInput { button: MouseButton::Left, state, window };
    window_events.write(bevy::window::WindowEvent::MouseButtonInput(msg));
    buttons.write(msg);
    if now >= 2 {
        editor.clicks.pop_front();
    }
}

/// Hosting a LAN game from the editor: players who joined to watch are put
/// back where they stood after each Build (the rebuilt match spawns them
/// anew), by name.
pub(crate) fn keep_watchers_in_place(
    mut editor: ResMut<Editor>,
    authority: Option<Res<net::AuthorityWorld>>,
    local: Res<LocalPresentClient>,
    mut actions: ResMut<net::ClientActionInbox>,
    mut request_ids: ResMut<net::ActionRequestIds>,
    time: Res<Time<Real>>,
) {
    if !editor.active || std::env::var_os("JMOD_MASTER_HOST_NAME").is_none() {
        return;
    }
    let now = time.elapsed_secs_f64();
    let Some(world) = authority.as_deref() else { return };
    let alive = |snapshot: &sim::Snapshot| -> Vec<([u8; 16], [f32; 3], [f32; 3])> {
        snapshot
            .players
            .iter()
            .filter(|(id, _)| *id != local.0)
            .filter(|(id, _)| snapshot.meta.for_client(*id).is_some_and(|m| m.lifecycle == sim::ClientLifecycle::Alive))
            .map(|(id, ps)| (world.0.packed_client_name(*id), ps.origin, ps.viewangles))
            .collect()
    };
    if editor.rebuild == 0 && editor.watchers_held.is_none() {
        // Once a second is enough to know where they stand.
        if now - editor.watchers_at >= 1.0 {
            editor.watchers_at = now;
            editor.watchers = alive(&world.0.snapshot(sim::Tick(0)));
        }
        return;
    }
    if editor.rebuild != 0 {
        if editor.watchers_held.is_none() && !editor.watchers.is_empty() {
            editor.watchers_held = Some((std::mem::take(&mut editor.watchers), now));
        }
        return;
    }
    // Rebuilt: each one back as they come in (give up after half a minute).
    let Some((mut held, since)) = editor.watchers_held.take() else { return };
    let snapshot = world.0.snapshot(sim::Tick(0));
    for (id, _) in &snapshot.players {
        if *id == local.0 || !snapshot.meta.for_client(*id).is_some_and(|m| m.lifecycle == sim::ClientLifecycle::Alive) {
            continue;
        }
        let name = world.0.packed_client_name(*id);
        let Some(at) = held.iter().position(|(n, _, _)| *n == name) else { continue };
        // A second after they spawn, so their own spawn is settled first.
        let seen = match editor.watchers_alive.iter().find(|(n, _)| *n == name) {
            Some((_, t)) => *t,
            None => {
                editor.watchers_alive.push((name, now));
                now
            }
        };
        if now - seen < 1.0 {
            continue;
        }
        let (_, origin, angles) = held.remove(at);
        let request_id = request_ids.allocate();
        match actions.push(*id, sim::ClientAction::Move { request_id, origin, angles }) {
            Ok(()) => diag::info!(Console, "editor: put watcher {} back at ({:.0} {:.0} {:.0})", id.0, origin[0], origin[1], origin[2]),
            Err(e) => diag::warn!(Console, "editor: watcher {} not moved back — {e}", id.0),
        }
    }
    if !held.is_empty() && now - since < 30.0 {
        editor.watchers_held = Some((held, since));
    } else {
        editor.watchers_alive.clear();
    }
}

/// A map's name to show: `iw4:mp_rust` as "Rust", a campaign stem as is.
pub(crate) fn zone_title(zone: &str) -> String {
    let bare = zone.rsplit(':').next().unwrap_or(zone);
    let stem = bare.strip_prefix("mp_").unwrap_or(bare);
    stem.split('_')
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut c = w.chars();
            c.next().map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Where a retail map's edits go when the map is restored to how it shipped.
pub(crate) fn set_aside_path(name: &str) -> std::path::PathBuf {
    layout::sandbox_map_path(name).with_extension("json.removed")
}
