//! The menu's pictures out of the player's own Black Ops: decoded on worker
//! threads, each shown as soon as it is ready.

use std::path::{Path, PathBuf};

use bevy::prelude::*;
use bevy::tasks::{Task, futures_lite::future};

struct Picture {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

struct MapArt {
    zone: &'static str,
    full: Handle<Image>,
    card: Handle<Image>,
}

enum Loaded {
    Logo(Picture),
    Map(&'static str, Picture),
}

#[derive(Resource, Default)]
pub(super) struct MenuArt {
    pub(super) logo: Option<Handle<Image>>,
    maps: Vec<MapArt>,
    tasks: Vec<Task<Option<Loaded>>>,
    asked: bool,
    pub(super) revision: u64,
}

impl MenuArt {
    fn map(&self, zone: &str) -> Option<&MapArt> {
        self.maps.iter().find(|art| art.zone == zone)
    }

    /// A map's whole picture.
    pub(super) fn full(&self, zone: &str) -> Option<Handle<Image>> {
        Some(self.map(zone)?.full.clone())
    }

    /// A map's picture cut to a card.
    pub(super) fn card(&self, zone: &str) -> Option<Handle<Image>> {
        Some(self.map(zone)?.card.clone())
    }
}

/// Where a map's picture is: a load screen, or a loading movie's frame. The
/// movies of Verrückt and the rest open on their page; Call of the Dead's is
/// a film, `16 s` into it.
enum Source {
    Screen(&'static str),
    Movie(&'static str, usize),
}

/// Each map's picture, and where across it its card is cut (0 left, 1 right).
const SOURCES: [(&str, Source, f32); 10] = [
    (
        "zombie_theater",
        Source::Screen("loadscreen_zombie_theater"),
        0.5,
    ),
    (
        "zombie_pentagon",
        Source::Screen("loadscreen_zombie_pentagon"),
        0.62,
    ),
    (
        "zombie_cod5_prototype",
        Source::Movie("zombie_cod5_prototype_load", 0),
        0.72,
    ),
    (
        "zombie_cod5_asylum",
        Source::Movie("zombie_cod5_asylum_load", 0),
        0.95,
    ),
    (
        "zombie_cod5_sumpf",
        Source::Movie("zombie_cod5_sumpf_load", 0),
        0.98,
    ),
    (
        "zombie_cod5_factory",
        Source::Movie("zombie_cod5_factory_load", 0),
        0.97,
    ),
    (
        "zombie_cosmodrome",
        Source::Movie("zombie_cosmodrome_load", 0),
        1.0,
    ),
    ("zombie_coast", Source::Movie("zombie_coast_load", 480), 0.5),
    (
        "zombie_temple",
        Source::Movie("zombie_temple_load", 0),
        0.62,
    ),
    ("zombie_moon", Source::Movie("zombie_moon_load", 0), 0.75),
];

/// A card's width to its height.
const CARD_ASPECT: f32 = 0.8;
const CARD_HEIGHT: u32 = 480;

pub(super) fn load(
    screen: Res<frame::AppScreen>,
    identity: Option<Res<frame::LaunchIdentity>>,
    mut art: ResMut<MenuArt>,
    mut images: ResMut<Assets<Image>>,
) {
    if *screen != frame::AppScreen::MainMenu {
        return;
    }
    if !art.asked {
        let Some(identity) = identity else { return };
        art.asked = true;
        let games = identity.games_root.clone();
        let root = games.clone();
        let mut tasks =
            vec![assets::load_pool().spawn(async move {
                Some(Loaded::Logo(screen_picture(&root, "logo_small_cod5")?))
            })];
        let install = asset_transport::find_game_install(&games, super::NAMESPACE);
        tasks.extend(SOURCES.iter().map(|(zone, source, _)| {
            let (games, install) = (games.clone(), install.clone());
            assets::load_pool().spawn(async move {
                let picture = match source {
                    Source::Screen(name) => screen_picture(&games, name)?,
                    Source::Movie(name, frame) => {
                        let path = install?.join(format!("main/video/{name}.bik"));
                        movie_picture(path, *frame)?
                    }
                };
                Some(Loaded::Map(zone, picture))
            })
        }));
        art.tasks = tasks;
    }
    if art.tasks.is_empty() {
        return;
    }
    let mut ready = Vec::new();
    art.tasks.retain_mut(|task| {
        let Some(loaded) = future::block_on(future::poll_once(task)) else {
            return true;
        };
        ready.extend(loaded);
        false
    });
    for loaded in ready {
        art.revision += 1;
        match loaded {
            Loaded::Logo(picture) => art.logo = Some(images.add(image(picture))),
            Loaded::Map(zone, picture) => {
                let across = SOURCES
                    .iter()
                    .find(|(name, ..)| *name == zone)
                    .map_or(0.5, |(.., across)| *across);
                let card = images.add(image(cut(&picture, across)));
                let full = images.add(image(picture));
                art.maps.push(MapArt { zone, full, card });
            }
        }
    }
}

fn screen_picture(games: &Path, name: &str) -> Option<Picture> {
    let bytes = asset_transport::read_iwd_named(games, &format!("images/{name}.iwi"))?;
    match asset_material::decode_iwi_rgba(&bytes) {
        Ok((width, height, rgba)) => Some(Picture {
            width,
            height,
            rgba,
        }),
        Err(error) => {
            diag::warn!(Ui, "menu picture {name}: {error}");
            None
        }
    }
}

fn movie_picture(path: PathBuf, frame: usize) -> Option<Picture> {
    let decode = || -> Result<Picture, String> {
        let file = bink::BinkFile::parse(std::fs::read(&path).map_err(|err| err.to_string())?)?;
        let mut video = bink::VideoDecoder::new(&file);
        let last = frame.min(file.frame_count() - 1);
        // Each picture builds on the one before it.
        for index in 0..last {
            video.decode(file.frame(index)?.1)?;
        }
        let mut rgba = Vec::new();
        video.decode(file.frame(last)?.1)?.to_rgba(&mut rgba);
        Ok(without_bars(Picture {
            width: file.width,
            height: file.height,
            rgba,
        }))
    };
    decode()
        .map_err(|error| diag::warn!(Ui, "menu picture {}: {error}", path.display()))
        .ok()
}

/// A film's picture without its black bars, its sides cut to the same shape.
fn without_bars(picture: Picture) -> Picture {
    let row = (picture.width * 4) as usize;
    let dark = |line: &&[u8]| {
        let light = line
            .chunks_exact(4)
            .filter(|pixel| pixel[..3].iter().any(|value| *value > 24))
            .count();
        light * 50 < picture.width as usize
    };
    let top = picture.rgba.chunks_exact(row).take_while(dark).count();
    let bottom = picture
        .rgba
        .chunks_exact(row)
        .rev()
        .take_while(dark)
        .count();
    let bar = top.min(bottom) as u32;
    if bar == 0 || bar * 4 >= picture.height {
        return picture;
    }
    let height = picture.height - bar * 2;
    let width = picture.width * height / picture.height;
    let left = ((picture.width - width) / 2 * 4) as usize;
    let rgba = picture
        .rgba
        .chunks_exact(row)
        .skip(bar as usize)
        .take(height as usize)
        .flat_map(|line| &line[left..left + (width * 4) as usize])
        .copied()
        .collect();
    Picture {
        width,
        height,
        rgba,
    }
}

/// A card's cut of a picture shown 16:9, averaged down to the card's size.
fn cut(picture: &Picture, across: f32) -> Picture {
    let (width, height) = (picture.width as f32, picture.height as f32);
    let cut_width = width * CARD_ASPECT * 9.0 / 16.0;
    let left = (width - cut_width) * across;
    let (out_h, out_w) = (CARD_HEIGHT, (CARD_HEIGHT as f32 * CARD_ASPECT) as u32);
    let span = |index: u32, start: f32, size: f32, count: u32, end: u32| {
        let step = size / count as f32;
        let from = (start + step * index as f32) as u32;
        let to = ((start + step * (index + 1) as f32).ceil() as u32).min(end);
        from.min(end - 1)..to.max(from.min(end - 1) + 1)
    };
    let mut rgba = Vec::with_capacity((out_w * out_h * 4) as usize);
    for y in 0..out_h {
        let rows = span(y, 0.0, height, out_h, picture.height);
        for x in 0..out_w {
            let columns = span(x, left, cut_width, out_w, picture.width);
            let mut sum = [0u32; 3];
            let mut count = 0;
            for row in rows.clone() {
                for column in columns.clone() {
                    let at = ((row * picture.width + column) * 4) as usize;
                    for (sum, value) in sum.iter_mut().zip(&picture.rgba[at..at + 3]) {
                        *sum += u32::from(*value);
                    }
                    count += 1;
                }
            }
            rgba.extend(sum.map(|sum| (sum / count) as u8));
            rgba.push(255);
        }
    }
    Picture {
        width: out_w,
        height: out_h,
        rgba,
    }
}

fn image(picture: Picture) -> Image {
    use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
    let mut image = Image::new(
        Extent3d {
            width: picture.width,
            height: picture.height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        picture.rgba,
        TextureFormat::Rgba8UnormSrgb,
        bevy::asset::RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = bevy::image::ImageSampler::linear();
    image
}

#[cfg(test)]
#[test]
fn a_card_is_cut_from_the_asked_side() {
    let (width, height) = (160, 90);
    let rgba = (0..height)
        .flat_map(|_| (0..width).flat_map(|x| [if x < 80 { 0 } else { 200 }, 0, 0, 255]))
        .collect();
    let picture = Picture {
        width,
        height,
        rgba,
    };
    let red = |across| cut(&picture, across).rgba[0];
    assert_eq!((red(0.0), red(1.0)), (0, 200));
    assert_eq!(cut(&picture, 0.5).rgba.len(), 384 * 480 * 4);
}

#[cfg(test)]
#[test]
fn a_films_bars_are_cut_and_its_shape_kept() {
    let rgba = (0..90)
        .flat_map(|y| {
            let value = if (10..80).contains(&y) { 90 } else { 0 };
            [value, value, value, 255].repeat(160)
        })
        .collect();
    let cut = without_bars(Picture {
        width: 160,
        height: 90,
        rgba,
    });
    assert_eq!((cut.width, cut.height), (124, 70));
    assert_eq!(cut.rgba.len(), 124 * 70 * 4);
    assert!(cut.rgba.chunks(4).all(|pixel| pixel[0] == 90));
}
