//! Création d'un espace (worktree) : aperçu et opération.

use nyris_protocol::v1;

use super::err;
use super::operations::OpCtx;

pub(crate) async fn preview(
    _ctx: &OpCtx,
    _req: v1::WorkspaceCreatePreview,
) -> Result<v1::response::Result, v1::Error> {
    Err(err("unknown_method", "not implemented yet"))
}

pub(crate) async fn start(
    _ctx: &OpCtx,
    _req: v1::WorkspaceCreate,
) -> Result<v1::response::Result, v1::Error> {
    Err(err("unknown_method", "not implemented yet"))
}
