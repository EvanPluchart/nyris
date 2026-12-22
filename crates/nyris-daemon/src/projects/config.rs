//! Réglages d'un projet : base, scripts locaux, politique de setup, fichier `nyris.yaml`/`orca.yaml`.

use nyris_protocol::v1;

use super::err;
use super::operations::OpCtx;

pub(crate) async fn settings_get(
    _ctx: &OpCtx,
    _req: v1::ProjectSettingsGet,
) -> Result<v1::response::Result, v1::Error> {
    Err(err("unknown_method", "not implemented yet"))
}

pub(crate) async fn settings_set(
    _ctx: &OpCtx,
    _req: v1::ProjectSettingsSet,
) -> Result<v1::response::Result, v1::Error> {
    Err(err("unknown_method", "not implemented yet"))
}
