//! (being written)
use crate::{Ctx, Outcome, Request, Result};

pub fn convert(_req: &Request, _to: &str, _ctx: &mut Ctx) -> Result<Outcome> {
    Err("unsupported".into())
}

pub fn pack(_req: &Request, _to: &str, _ctx: &mut Ctx) -> Result<Outcome> {
    Err("unsupported".into())
}
