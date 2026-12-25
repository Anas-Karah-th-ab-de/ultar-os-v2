//! The virtual input devices of this process, on files opened ahead.
//!
//! Once this process drives a disk, the kernel runs it on whichever processor waits for a block
//! request, and there it may make calls on its device handle and on input devices it already
//! holds open (docs/archiv/integration/block-bruecke.md) – but it may not open a file. The nodes are
//! therefore opened at the start; a keyboard that is plugged in later takes one of them.

use std::fs::File;
use std::io;
use std::path::PathBuf;
use ultar_hal_linux::uinput::{Shape, VirtualInput};

/// Nodes opened ahead: input devices that can come and go before a file must be opened again.
const AHEAD: usize = 16;

/// Creates input devices.
pub struct Inputs {
    node: PathBuf,
    ahead: Vec<File>,
}

/// One input device; dropping it removes it.
pub type Out = VirtualInput;

impl Inputs {
    /// Opens the nodes; `node` is the kernel's node for virtual input devices.
    pub fn start(node: PathBuf) -> io::Result<Inputs> {
        let ahead = (0..AHEAD)
            .map(|_| VirtualInput::open_node(&node))
            .collect::<io::Result<Vec<_>>>()?;
        Ok(Inputs { node, ahead })
    }

    /// An input device of `shape` named `name`. When the nodes opened ahead are used up one more
    /// is opened: with a disk request waiting on a machine with one processor that call is put
    /// off until the request ran out of time.
    pub fn create(&mut self, shape: Shape, name: &str) -> io::Result<Out> {
        let file = match self.ahead.pop() {
            Some(f) => f,
            None => VirtualInput::open_node(&self.node)?,
        };
        VirtualInput::create_on(file, shape, name)
    }
}
