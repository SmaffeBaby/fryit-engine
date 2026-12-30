use kira::{sound::static_sound::StaticSoundData, AudioManager, Frame};

pub fn ventilation() -> Option<AudioManager> {
    let mut manager = AudioManager::new(Default::default()).ok()?;
    let mut seed = 1u32;
    let mut air = 0.;
    let frames = (0..48000)
        .map(|_| {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            air = air * 0.97 + (seed as f32 / u32::MAX as f32 - 0.5) * 0.009;
            Frame::from_mono(air)
        })
        .collect();
    let sound = StaticSoundData {
        sample_rate: 24000,
        frames,
        settings: Default::default(),
        slice: None,
    };
    manager.play(sound.loop_region(..)).ok()?;
    Some(manager)
}
