//! Suppression d'un espace et de sa branche : vérification et opération.

use nyris_protocol::v1;

use super::err;
use super::operations::OpCtx;

pub(crate) async fn check(
    _ctx: &OpCtx,
    _req: v1::WorkspaceDeleteCheck,
) -> Result<v1::response::Result, v1::Error> {
    Err(err("unknown_method", "not implemented yet"))
}

pub(crate) async fn start(
    _ctx: &OpCtx,
    _req: v1::WorkspaceDelete,
) -> Result<v1::response::Result, v1::Error> {
    Err(err("unknown_method", "not implemented yet"))
}

pub(crate) async fn branch_delete(
    _ctx: &OpCtx,
    _req: v1::BranchDelete,
) -> Result<v1::response::Result, v1::Error> {
    Err(err("unknown_method", "not implemented yet"))
}
