//! The online servers the source project calls communities. jmod's Zombies
//! plays offline, so there are none. The source project's `updater` crate,
//! which held this and downloaded new game builds, is left out on purpose:
//! nothing in jmod updates itself.

use std::path::{Path, PathBuf};

pub type Result<T> = std::result::Result<T, String>;

#[derive(Clone, Debug)]
pub struct CommunityFile {
    pub path: PathBuf,
    pub name: String,
}

#[derive(Clone, Debug)]
pub struct Community {
    pub name: String,
    pub master: Master,
    pub updates: Updates,
}

#[derive(Clone, Debug)]
pub struct Master {
    pub address: String,
    pub server_name: String,
}

#[derive(Clone, Debug)]
pub struct Updates {
    pub ca_pem: String,
}

impl Community {
    pub fn parse(_bytes: &[u8]) -> Result<Self> {
        Err("jmod's Zombies has no online servers".into())
    }
}

pub fn communities() -> &'static [CommunityFile] {
    &[]
}

pub fn selected() -> Option<&'static Community> {
    None
}

pub fn selected_path() -> Option<&'static Path> {
    None
}

pub fn restart_with_community(_path: &Path) -> Result<()> {
    Err("jmod's Zombies has no online servers".into())
}

/// The certificates a server's connection is checked against.
pub fn trust_roots(pem: &str) -> Result<rustls::RootCertStore> {
    let mut roots = rustls::RootCertStore::empty();
    for cert in rustls_pemfile::certs(&mut std::io::Cursor::new(pem.as_bytes())) {
        roots
            .add(cert.map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    }
    if roots.is_empty() {
        return Err("no certificates".into());
    }
    Ok(roots)
}
