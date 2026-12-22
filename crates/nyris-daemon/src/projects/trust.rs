//! Confiance des scripts du dépôt, par empreinte.

use nyris_protocol::v1;

use super::err;
use super::operations::OpCtx;

pub(crate) async fn approve(
    _ctx: &OpCtx,
    _req: v1::HookTrust,
) -> Result<v1::response::Result, v1::Error> {
    Err(err("unknown_method", "not implemented yet"))
}
