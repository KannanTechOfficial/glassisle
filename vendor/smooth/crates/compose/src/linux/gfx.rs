//! What draws, without a screen: into memory.
use super::painter::{Painter, Pixmap, Shared};
use std::cell::RefCell;
use std::io::{Error, Result};
use std::rc::Rc;

/// Microsoft's open icons; their licence lies next to them.
static ICONS: &[u8] = include_bytes!("../../res/FluentSystemIcons-Regular.ttf");

pub struct Gfx {
    pub shared: Shared,
}

impl Gfx {
    pub fn new() -> Result<Rc<Gfx>> {
        Ok(Rc::new(Gfx { shared: Self::fonts()? }))
    }
    pub fn fonts() -> Result<Shared> {
        Ok(Shared::new(ICONS))
    }
    /// Premultiplied BGRA pixels of what `draw` paints.
    pub fn offscreen(&self, w: u32, h: u32, scale: f32, draw: impl FnOnce(&mut Painter)) -> Result<Vec<u8>> {
        let px = RefCell::new(Pixmap::new(w, h).ok_or_else(|| Error::other("size"))?);
        draw(&mut Painter::new(&px, &self.shared, scale));
        let mut out = px.into_inner().take();
        out.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p.swap(0, 2));
        Ok(out)
    }
}
