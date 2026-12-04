//! Clips of the bus (`audio.play`): resampled to the card's rate and handed to the mixer as
//! prompts as fast as it takes them.

use super::{Clip, Engine, Event};
use crate::resample::Resampler;
use std::collections::VecDeque;
use ultar_audio_stream::{Class, CARD_RATE};

impl Engine {
    /// Plays a clip of the bus (mono, `rate`) as a prompt; `ClipDone` follows.
    pub fn play_clip(&mut self, request: u64, rate: u32, samples: &[i16]) {
        let ok_rate = (ultar_audio_stream::MIN_RATE..=ultar_audio_stream::MAX_RATE).contains(&rate);
        if self.card.device.is_none() || !ok_rate || samples.is_empty() {
            self.events.push(Event::ClipDone { request, ok: false });
            return;
        }
        let id = self.next_id;
        self.next_id += 1;
        let mut res = Resampler::new(rate, CARD_RATE);
        let mut out = Vec::new();
        res.process(&crate::resample::to_f32(samples), &mut out);
        let frames: Vec<(f32, f32)> = out.into_iter().map(|s| (s, s)).collect();
        self.mix.add(id, Class::Prompt, ultar_audio_stream::UNITY);
        let rest: VecDeque<(f32, f32)> = frames.into();
        self.clips.insert(id, Clip { request, rest });
    }

    /// Hands the mixer what of the clips it has room for; a clip that is all given ends.
    pub(super) fn feed_clips(&mut self) {
        for (id, clip) in &mut self.clips {
            let n = self.mix.room(*id).min(clip.rest.len());
            let chunk: Vec<(f32, f32)> = clip.rest.drain(..n).collect();
            self.mix.push(*id, &chunk);
            if clip.rest.is_empty() {
                self.mix.end(*id);
            }
        }
    }
}
