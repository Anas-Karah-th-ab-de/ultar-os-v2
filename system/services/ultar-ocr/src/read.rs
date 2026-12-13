//! Reading a line: the line is cut out, brought to the model's height and read from start to
//! end in thin columns; each column names a character or nothing, repeats collapse (CTC).
//! The model reads what it sees from left to right, so an Arabic line comes out backwards and
//! is turned into reading order - numbers and Latin words inside it keep their direction.

use crate::picture::{Picture, Rect};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tract_onnx::prelude::*;
use ultar_hal_npu::{Net, Npu};

/// Height of a line as the model takes it.
pub const HEIGHT: usize = 48;
/// The widths the model is prepared for; a line takes the narrowest that holds it.
pub const WIDTHS: [usize; 4] = [160, 320, 640, 1280];

type Model = std::sync::Arc<TypedRunnableModel>;

/// The model that reads lines, and its characters.
pub struct Reader {
    path: PathBuf,
    /// Prepared per width, on first use.
    models: HashMap<usize, Model>,
    /// Character of every class after "nothing" (class 0).
    chars: Vec<String>,
    /// The NPU, if the reading runs there (blobs `npu/<stem>-<width>.blob` beside the model).
    npu: Option<Arc<Npu>>,
    /// Loaded per width on first use; `None`: no blob for that width (then `tract`).
    nets: HashMap<usize, Option<Net>>,
}

/// The classes named along a line (`classes` per column, likelihoods) as characters: the best
/// class of every column, repeats and "nothing" removed; with the mean likelihood.
pub fn decode(probs: &[f32], classes: usize, chars: &[String]) -> (String, f32) {
    let (mut text, mut last, mut sum, mut n) = (String::new(), 0usize, 0.0f32, 0u32);
    for column in probs.chunks_exact(classes.max(1)) {
        let (best, p) =
            column.iter().enumerate().fold(
                (0, f32::MIN),
                |b, (i, p)| if *p > b.1 { (i, *p) } else { b },
            );
        if best != 0 && best != last {
            if let Some(c) = chars.get(best - 1) {
                text.push_str(c);
                sum += p;
                n += 1;
            }
        }
        last = best;
    }
    (text, if n == 0 { 0.0 } else { sum / n as f32 })
}

/// Whether `c` is an Arabic letter or digit.
pub fn arabic(c: char) -> bool {
    matches!(c as u32, 0x0600..=0x06FF | 0x0750..=0x077F | 0xFB50..=0xFDFF | 0xFE70..=0xFEFF)
}

/// Characters that keep their direction inside an Arabic line (Latin words, numbers).
fn upright(c: char) -> bool {
    c.is_ascii_alphanumeric() || ":*./%+-".contains(c)
}

/// A line as seen from left to right, in reading order: unchanged without Arabic letters,
/// else reversed with its Latin words and numbers kept as they are (a space belongs to such a
/// run only between two of its characters).
pub fn reading_order(seen: &str) -> String {
    if !seen.chars().any(arabic) {
        return seen.to_owned();
    }
    let chars: Vec<char> = seen.chars().collect();
    let mut parts: Vec<String> = Vec::new();
    let mut run = String::new();
    for (i, c) in chars.iter().enumerate() {
        let inner_space =
            *c == ' ' && !run.is_empty() && chars.get(i + 1).is_some_and(|next| upright(*next));
        if upright(*c) || inner_space {
            run.push(*c);
        } else {
            if !run.is_empty() {
                parts.push(std::mem::take(&mut run));
            }
            parts.push(c.to_string());
        }
    }
    if !run.is_empty() {
        parts.push(run);
    }
    parts.into_iter().rev().collect()
}

impl Reader {
    /// Loads the characters; the model is prepared per width when first needed.
    pub fn load(model: &Path, chars: &Path, npu: Option<&Arc<Npu>>) -> TractResult<Reader> {
        let text = std::fs::read_to_string(chars)?;
        let mut chars: Vec<String> = text.lines().map(str::to_owned).collect();
        // the last class is the space between words
        chars.push(" ".to_owned());
        Ok(Reader {
            path: model.to_owned(),
            models: HashMap::new(),
            chars,
            npu: npu.cloned(),
            nets: HashMap::new(),
        })
    }

    /// The NPU net for `width`, loaded on first use (`None`: no NPU or no blob for this width).
    fn net(&mut self, width: usize) -> Option<&mut Net> {
        if !self.nets.contains_key(&width) {
            let net = self.npu.as_ref().and_then(|npu| {
                let dir = self.path.parent()?;
                let stem = self.path.file_stem()?.to_str()?;
                crate::npu::load(npu, dir, &format!("{stem}-{width}"))
            });
            self.nets.insert(width, net);
        }
        self.nets.get_mut(&width).and_then(Option::as_mut)
    }

    fn model(&mut self, width: usize) -> TractResult<&Model> {
        if !self.models.contains_key(&width) {
            let model = tract_onnx::onnx()
                // the file names sizes that only hold for its own free input size
                .with_ignore_output_shapes(true)
                .with_ignore_value_info(true)
                .model_for_path(&self.path)?
                .with_input_fact(0, f32::fact([1, 3, HEIGHT, width]).into())?
                .into_optimized()?
                .into_runnable()?;
            self.models.insert(width, model);
        }
        Ok(&self.models[&width])
    }

    /// Reads the line in `rect` of `picture`: its text in reading order and how sure it is.
    pub fn read(&mut self, picture: &Picture, rect: Rect) -> TractResult<(String, f32)> {
        let wide = (rect.w * HEIGHT as f32 / rect.h.max(1.0)).ceil() as usize;
        let width = WIDTHS
            .iter()
            .copied()
            .find(|w| *w >= wide)
            .unwrap_or(WIDTHS[3]);
        let used = wide.clamp(1, width);
        let mut t = tract_ndarray::Array4::<f32>::zeros((1, 3, HEIGHT, width));
        for y in 0..HEIGHT {
            for x in 0..used {
                let px = rect.x + (x as f32 + 0.5) * rect.w / used as f32 - 0.5;
                let py = rect.y + (y as f32 + 0.5) * rect.h / HEIGHT as f32 - 0.5;
                let c = picture.sample(px, py);
                for k in 0..3 {
                    t[[0, k, y, x]] = c[2 - k] / 127.5 - 1.0;
                }
            }
        }
        let chars = self.chars.clone();
        let (flat, classes) = match self.net(width) {
            Some(net) => {
                let flat = crate::npu::run(net, t.as_slice().unwrap_or(&[]))?;
                let classes = net
                    .args()
                    .filter(|a| a.output)
                    .find_map(|a| a.dims.last().copied());
                (flat, classes.unwrap_or(1))
            }
            None => {
                let out = self.model(width)?.run(tvec!(t.into_tensor().into()))?;
                let probs = out[0].to_plain_array_view::<f32>()?;
                let classes = probs.shape().last().copied().unwrap_or(1);
                (probs.iter().copied().collect::<Vec<f32>>(), classes)
            }
        };
        let (seen, sure) = decode(&flat, classes, &chars);
        Ok((reading_order(&seen), sure))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_become_characters_once() {
        let chars: Vec<String> = ["a", "b", " "].iter().map(|s| (*s).to_owned()).collect();
        // classes: nothing, a, b, space; columns: a a - b b - b space
        let col = |i: usize| {
            (0..4)
                .map(|k| if k == i { 0.9 } else { 0.03 })
                .collect::<Vec<f32>>()
        };
        let probs: Vec<f32> = [1, 1, 0, 2, 2, 0, 2, 3]
            .iter()
            .flat_map(|i| col(*i))
            .collect();
        let (text, sure) = decode(&probs, 4, &chars);
        assert_eq!(text, "abb ");
        assert!((sure - 0.9).abs() < 1e-6);
        assert_eq!(decode(&[], 4, &chars), (String::new(), 0.0));
    }

    #[test]
    fn an_arabic_line_is_turned_and_its_numbers_stay() {
        let seen = |logical: &str| logical.chars().rev().collect::<String>();
        assert_eq!(reading_order("Ultar OS 2.0"), "Ultar OS 2.0");
        let word = "\u{633}\u{644}\u{627}\u{645}";
        assert_eq!(reading_order(&seen(word)), word);
        // word, space, number: seen from the left the number comes first and reads forwards
        let release = "\u{627}\u{644}\u{625}\u{635}\u{62f}\u{627}\u{631}";
        let line = format!("2.0 {}", seen(release));
        assert_eq!(reading_order(&line), format!("{release} 2.0"));
        // a Latin name of two words inside an Arabic line keeps its order and its space
        let line = format!("Ultar OS {}", seen(word));
        assert_eq!(reading_order(&line), format!("{word} Ultar OS"));
    }
}
