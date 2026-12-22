use bevy::prelude::*;

const FONT_BYTES: &[u8] = include_bytes!("../../ui/assets/Oxanium-Regular.ttf");
const UPDATE_PERIOD_SECS: f32 = 0.25;

#[derive(Component)]
pub(crate) struct FpsCounter;

#[derive(Default)]
pub(crate) struct FpsSample {
    elapsed: f32,
    frames: u32,
}

pub(crate) fn spawn(root: &mut ChildSpawnerCommands, fonts: &mut Assets<Font>) {
    let font = fonts.add(Font::from_bytes(FONT_BYTES.to_vec()));
    // CoD Online's HUD has the player's score in the right corner.
    let (left, right) = if crate::codol_hud::active() {
        (Val::Vh(26.0), Val::Auto)
    } else {
        (Val::Auto, Val::Px(12.0))
    };
    root.spawn((
        FpsCounter,
        Text::new("-- FPS"),
        TextFont {
            font: font.into(),
            font_size: bevy::text::FontSize::Px(17.0),
            ..default()
        },
        TextColor(Color::srgb(0.94, 0.96, 0.98)),
        TextShadow {
            offset: Vec2::splat(1.5),
            color: Color::srgba(0.0, 0.0, 0.0, 0.85),
            ..default()
        },
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(10.0),
            left,
            right,
            ..default()
        },
        Pickable::IGNORE,
    ));
}

pub(crate) fn update(
    time: Res<Time>,
    mut sample: Local<FpsSample>,
    mut counters: Query<&mut Text, With<FpsCounter>>,
) {
    let delta = time.delta_secs();
    if !delta.is_finite() || delta <= 0.0 {
        return;
    }
    sample.elapsed += delta;
    sample.frames = sample.frames.saturating_add(1);
    if sample.elapsed < UPDATE_PERIOD_SECS {
        return;
    }
    let fps = sample.frames as f32 / sample.elapsed;
    let frame_ms = 1000.0 / fps.max(0.001);
    for mut text in &mut counters {
        *text = Text::new(format!("{fps:.0} FPS  {frame_ms:.1} ms"));
    }
    sample.elapsed = 0.0;
    sample.frames = 0;
}
