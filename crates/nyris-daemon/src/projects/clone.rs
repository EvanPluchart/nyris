//! Clonage d'un dépôt en nouveau projet.

use nyris_protocol::v1;

use super::err;
use super::operations::OpCtx;

pub(crate) async fn start(
    _ctx: &OpCtx,
    _req: v1::ProjectClone,
) -> Result<v1::response::Result, v1::Error> {
    Err(err("unknown_method", "not implemented yet"))
}
