//! (being written)
use crate::{Ctx, Outcome, Request, Result};

pub fn convert(_req: &Request, _to: &str, _ctx: &mut Ctx) -> Result<Outcome> {
    Err("unsupported".into())
}

pub fn from_images(_req: &Request, _ctx: &mut Ctx) -> Result<Outcome> {
    Err("unsupported".into())
}
