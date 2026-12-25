//! Profil Orca synthétique pour les tests d'import (jamais les vraies données d'Orca). Autonome :
//! rusqlite, sha2 et serde_json seulement ; inclus par `#[path]` depuis le démon et le CLI.
//! Format d'Orca (MIT), code écrit pour Nyris : `profile-state-document-parts*.ts`.
//!
//! Disposition reproduite : `<user_data>/orca-profile-index.json` (`activeProfileId`),
//! `<user_data>/profiles/<id>/profile-state.db` en WAL et son marqueur `profile-state.db.authority`.
#![allow(dead_code)]

use std::path::{Path, PathBuf};

use rusqlite::Connection;
use serde_json::Value;
use sha2::{Digest, Sha256};

/// Un profil ouvert : `conn` est la connexion d'écriture d'« Orca », gardée ouverte avec
/// `wal_autocheckpoint=0` (tout ce qui est écrit reste dans le `-wal` tant qu'elle vit).
pub struct OrcaProfile {
    pub user_data: PathBuf,
    pub dir: PathBuf,
    pub conn: Connection,
}

/// Crée le profil actif `id` sous `user_data`.
pub fn orca_profile(user_data: &Path, id: &str) -> OrcaProfile {
    let dir = user_data.join("profiles").join(id);
    std::fs::create_dir_all(&dir).unwrap();
    let index = serde_json::json!({
        "schemaVersion": 1,
        "activeProfileId": id,
        "profiles": [{ "id": id, "name": "Test", "kind": "local" }],
    });
    std::fs::write(user_data.join("orca-profile-index.json"), index.to_string()).unwrap();
    std::fs::write(dir.join("profile-state.db.authority"), "sqlite").unwrap();
    let conn = Connection::open(dir.join("profile-state.db")).unwrap();
    conn.query_row("PRAGMA journal_mode = WAL", [], |_| Ok(()))
        .unwrap();
    conn.query_row("PRAGMA wal_autocheckpoint = 0", [], |_| Ok(()))
        .unwrap();
    conn.execute_batch(include_str!("orca_schema.sql")).unwrap();
    OrcaProfile {
        user_data: user_data.to_path_buf(),
        dir,
        conn,
    }
}

/// SHA-256 en hexadécimal minuscule (Orca `hashProfileStatePayload`).
pub fn sha256_hex(text: &str) -> String {
    Sha256::digest(text.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Texte d'un domaine de profondeur 1 recomposé (Orca `emitProfileStateDomainPayload`).
pub fn assemble(parts: &[(&str, Value)]) -> String {
    let body: Vec<String> = parts
        .iter()
        .map(|(key, value)| format!("{}:{}", serde_json::to_string(key).unwrap(), value))
        .collect();
    format!("{{{}}}", body.join(","))
}

impl OrcaProfile {
    pub fn db_path(&self) -> PathBuf {
        self.dir.join("profile-state.db")
    }

    /// Écrit (ou remplace) le document du domaine `domain` à la révision `revision`.
    pub fn put_document(&self, domain: &str, payload: &Value, revision: i64) {
        let text = payload.to_string();
        self.conn
            .execute(
                "INSERT INTO profile_state_documents \
                 (domain, payload, domain_version, revision, updated_at, content_hash) \
                 VALUES (?1, ?2, 1, ?3, 0, ?4) ON CONFLICT(domain) DO UPDATE SET \
                 payload = excluded.payload, revision = excluded.revision, \
                 content_hash = excluded.content_hash",
                (domain, &text, revision, sha256_hex(&text)),
            )
            .unwrap();
    }

    /// Remplace les parties d'un domaine de profondeur 1 (clé → valeur, dans l'ordre des
    /// `ordinal`) et leur méta, empreinte du texte recomposé comprise.
    pub fn put_parts(&self, domain: &str, parts: &[(&str, Value)], legacy_revision: i64) {
        self.conn
            .execute(
                "DELETE FROM profile_state_document_parts WHERE domain = ?1",
                [domain],
            )
            .unwrap();
        for (ordinal, (key, value)) in parts.iter().enumerate() {
            let payload = value.to_string();
            self.conn
                .execute(
                    "INSERT INTO profile_state_document_parts \
                     (domain, part_key, ordinal, payload, content_hash) VALUES (?1, ?2, ?3, ?4, ?5)",
                    (
                        domain,
                        serde_json::json!([key]).to_string(),
                        i64::try_from(ordinal).unwrap(),
                        &payload,
                        sha256_hex(&payload),
                    ),
                )
                .unwrap();
        }
        self.conn
            .execute(
                "INSERT INTO profile_state_document_parts_meta \
                 (domain, domain_version, revision, updated_at, content_hash, legacy_revision) \
                 VALUES (?1, 1, ?2, 0, ?3, ?2) ON CONFLICT(domain) DO UPDATE SET \
                 revision = excluded.revision, content_hash = excluded.content_hash, \
                 legacy_revision = excluded.legacy_revision",
                (domain, legacy_revision, sha256_hex(&assemble(parts))),
            )
            .unwrap();
    }

    /// Ferme la connexion d'« Orca » : SQLite reporte le `-wal` dans la base et retire `-wal` et
    /// `-shm`, comme à la fermeture d'Orca.
    pub fn close(self) -> (PathBuf, PathBuf) {
        let OrcaProfile {
            user_data,
            dir,
            conn,
        } = self;
        conn.close().map_err(|(_, e)| e).unwrap();
        (user_data, dir)
    }
}

/// Fichiers du dossier `dir` (récursif) avec le SHA-256 de leur contenu, triés.
pub fn fingerprint(dir: &Path) -> Vec<(PathBuf, String)> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for entry in std::fs::read_dir(&d).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else {
                let bytes = std::fs::read(&path).unwrap();
                let hash: String = Sha256::digest(&bytes)
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect();
                out.push((path, hash));
            }
        }
    }
    out.sort();
    out
}
