//! Base des nouveaux espaces : détection, résolution et recherche des références.

use nyris_protocol::v1;

use super::err;
use super::operations::OpCtx;

pub(crate) async fn search(
    _ctx: &OpCtx,
    _req: v1::RefSearch,
) -> Result<v1::response::Result, v1::Error> {
    Err(err("unknown_method", "not implemented yet"))
}
