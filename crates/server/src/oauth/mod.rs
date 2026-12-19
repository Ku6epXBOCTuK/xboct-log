mod client;
mod origin;
pub(crate) mod protocol;
pub(crate) mod routes;
pub(crate) use crate::auth::oauth as store;

use std::sync::Arc;

pub use client::{ClientMetadata, ClientMetadataResolver, ReqwestClientMetadataResolver};
pub use origin::PublicOrigin;
pub use store::ConnectedApp;

pub struct OAuthRuntime {
    pub origin: PublicOrigin,
    pub clients: Arc<dyn ClientMetadataResolver>,
}

impl OAuthRuntime {
    pub fn new(origin: PublicOrigin, clients: Arc<dyn ClientMetadataResolver>) -> Arc<Self> {
        Arc::new(Self { origin, clients })
    }

    pub fn production(origin: PublicOrigin) -> Arc<Self> {
        Self::new(origin, Arc::new(ReqwestClientMetadataResolver::new()))
    }
}
