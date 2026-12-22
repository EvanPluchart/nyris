//! Scripts de setup et d'archive lancés dans un terminal.

use nyris_protocol::v1;
use tokio::task::JoinHandle;

use super::err;
use super::operations::OpCtx;

pub(crate) async fn setup_run(
    _ctx: &OpCtx,
    _req: v1::SetupRun,
) -> Result<v1::response::Result, v1::Error> {
    Err(err("unknown_method", "not implemented yet"))
}

/// Suit les terminaux de setup jusqu'à l'arrêt (étape 4 : avortée avec la veille).
pub(crate) fn watch_setups(ctx: OpCtx) -> JoinHandle<()> {
    tokio::spawn(async move { drop(ctx) })
}
