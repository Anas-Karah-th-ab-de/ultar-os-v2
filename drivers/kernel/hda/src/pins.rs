//! What is behind a pin of a codec, from its configuration default (HDA 1.0a, section 7.3.3.31): the words in which the
//! kernel's report on the sound nodes (`/proc/ultar/ton`) says where the built-in card plays and what it hears.

/// The default device of a configuration word (bits 20 to 23).
fn device(config: u32) -> u32 {
    config >> 20 & 0xf
}

/// Where an output pin leads: `lautsprecher`, `kopfhoerer`, `line-out` or `digital`; empty: it does not say.
pub fn out_word(config: u32) -> &'static str {
    match device(config) {
        0x0 => "line-out",
        0x1 => "lautsprecher",
        0x2 => "kopfhoerer",
        0x4 | 0x5 => "digital",
        _ => "",
    }
}

/// What an input pin hears: `mikrofon` (built in), `mikrofon-buchse` or `line-in`; empty: it does not say.
pub fn in_word(config: u32) -> &'static str {
    // bits 30 and 31: 2 is a part of the device itself, 0 a socket, 3 both
    let built_in = config >> 31 == 1;
    match device(config) {
        0x8 => "line-in",
        0xa if built_in => "mikrofon",
        0xa => "mikrofon-buchse",
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_configuration_of_real_codecs_says_what_is_behind_the_pin() {
        // a laptop's speakers and microphone, its two sockets, the back of a PC, a digital output
        for (config, word) in [
            (0x9017_0110, "lautsprecher"),
            (0x0321_1020, "kopfhoerer"),
            (0x0101_4010, "line-out"),
            (0x0145_1130, "digital"),
            (0x4180_0000, ""),
        ] {
            assert_eq!(out_word(config), word, "{config:#x}");
        }
        for (config, word) in [
            (0x90a6_0130, "mikrofon"),
            (0x03a1_1040, "mikrofon-buchse"),
            (0x0181_3051, "line-in"),
            (0x4000_0000, ""),
        ] {
            assert_eq!(in_word(config), word, "{config:#x}");
        }
    }
}
