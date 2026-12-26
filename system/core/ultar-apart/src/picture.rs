//! A picture as an answer: its width, its height, its pixels one row after the other.

/// `picture` as an answer; nothing when there is none.
pub fn put(picture: Option<(u32, u32, Vec<u8>)>) -> Vec<u8> {
    let Some((width, height, mut answer)) = picture else {
        return Vec::new();
    };
    let size = [width.to_le_bytes(), height.to_le_bytes()].concat();
    // (in front of the pixels where they are: a large picture is not there twice)
    answer.splice(..0, size);
    answer
}

/// The size and the pixels in an answer that is a picture with `depth` bytes for each pixel;
/// `None`: there is none, or it is no such picture.
pub fn take(answer: Vec<u8>, depth: usize) -> Option<(u32, u32, Vec<u8>)> {
    let number = |at: usize| Some(u32::from_le_bytes(answer.get(at..at + 4)?.try_into().ok()?));
    let (width, height) = (number(0)?, number(4)?);
    let all = (width as usize).checked_mul(height as usize)?;
    let long = all.checked_mul(depth)?;
    let mut answer = answer;
    let pixels = answer.split_off(8);
    (long > 0 && pixels.len() == long).then_some((width, height, pixels))
}

/// The longest answer that is a picture of at most `most` pixels with `depth` bytes for each.
pub const fn longest(most: usize, depth: usize) -> usize {
    8 + most * depth
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_comes_over_and_nonsense_is_none() {
        let sent = |w, h, bytes: &[u8]| put(Some((w, h, bytes.to_vec())));
        assert_eq!(take(sent(2, 1, &[7; 6]), 3), Some((2, 1, vec![7; 6])));
        assert_eq!(sent(2, 1, &[7; 6]).len(), longest(2, 3));
        assert_eq!(take(put(None), 3), None);
        for (bad, depth) in [
            (sent(2, 1, &[7; 6]), 4),
            (sent(0, 0, &[]), 4),
            (sent(u32::MAX, u32::MAX, &[7; 6]), 4),
            (vec![1, 0, 0, 0, 1], 1),
        ] {
            assert_eq!(take(bad, depth), None);
        }
    }
}
