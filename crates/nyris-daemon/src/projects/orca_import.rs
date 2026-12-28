//! Import des projets d'Orca (tâche 9 ; spec §3, §5.6, décisions 19 et 20).
//!
//! SQLite n'ouvre jamais les fichiers d'Orca : `profile-state.db` et son `-wal` sont copiés dans un
//! dossier privé, et seule la copie est lue. L'import est relançable en ajout seul : ce que Nyris
//! connaît (par `orca_id` ou par chemin) n'est jamais modifié.
//!
//! Valeurs et règles d'Orca (MIT), code écrit pour Nyris : emplacement du profil (Electron
//! `userData`, paquet `orca`), domaines découpés (`profile-state-document-parts*.ts`), visibilité
//! externe (`external-worktree-visibility.ts:59-85`), métadonnées fortes (`ownership.ts:227-238`),
//! rangs (`project-groups.ts:163-183`), icônes (`repo-icon.ts`).

use std::collections::{HashMap, HashSet};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use nyris_protocol::v1;
use rusqlite::{Connection, OptionalExtension};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use super::mutate::{issue_link_ok, review_link_ok};
use super::{Projects, err, icon_ok, normalize_color, path_key, trust};
use crate::db::{CheckoutRow, Db, GroupRow, ProjectRow, WorkspaceRow, now_ms};
use v1::OrcaImportBucket::{Error as ERROR, Known as KNOWN, Missing as MISSING, New as NEW};

const DB: &str = "profile-state.db";
const WAL: &str = "profile-state.db-wal";
const SHM: &str = "profile-state.db-shm";
/// Marqueur d'Orca : la base fait foi, `orca-data.json` n'est plus qu'un historique.
const AUTHORITY: &str = "profile-state.db.authority";
const DOMAINS: [&str; 8] = [
    "repos",
    "projects",
    "projectGroups",
    "folderWorkspaces",
    "worktreeMeta",
    "worktreeLineageById",
    "ui",
    "settings",
];
const ATTEMPTS: u32 = 3;
const SIDEBAR: &str = "ui.sidebar";
/// Couleur neutre d'Orca, pour une couleur illisible.
const FALLBACK_COLOR: &str = "#737373";
/// Métadonnées « fortes » : l'espace a été créé par Orca (Orca `hasStrongOrcaMetadata`).
const STRONG: [&str; 8] = [
    "orcaCreatedAt",
    "orcaCreationWorkspaceLayout",
    "createdAt",
    "createdWithAgent",
    "pushTarget",
    "sparseBaseRef",
    "sparsePresetId",
    "preserveBranchOnDelete",
];
/// Clés d'un `worktreeMeta` ou d'un `folderWorkspace` reprises en colonnes ; les autres vont dans
/// `extra_json`.
const CONSUMED: [&str; 17] = [
    "instanceId",
    "displayName",
    "displayNameIsPinned",
    "comment",
    "isUnread",
    "isPinned",
    "workspaceStatus",
    "manualOrder",
    "sortOrder",
    "lastActivityAt",
    "createdAt",
    "baseRef",
    "preserveBranchOnDelete",
    "id",
    "name",
    "folderPath",
    "projectGroupId",
];

/// Domaines lus, par nom (`repos`, `worktreeMeta`…).
#[derive(Default)]
pub(crate) struct Domains(pub(crate) HashMap<String, Value>);

/// Noms des domaines seulement : `settings` porte `agentDefaultEnv`, dont les valeurs peuvent être des
/// clés d'API, jamais affichées.
impl std::fmt::Debug for Domains {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_set().entries(self.0.keys()).finish()
    }
}

impl Domains {
    fn get(&self, domain: &str) -> &Value {
        self.0.get(domain).unwrap_or(&Value::Null)
    }
}

/// Lignes Nyris lues avant le plan.
#[derive(Debug, Default)]
pub(crate) struct Existing {
    pub groups: Vec<GroupRow>,
    pub projects: Vec<ProjectRow>,
    pub checkouts: Vec<CheckoutRow>,
    pub workspaces: Vec<WorkspaceRow>,
    /// La disposition `ui.sidebar` et sa version, si elle existe.
    pub sidebar: Option<(String, u64)>,
    pub trust: trust::Known,
    /// Des réglages d'agent ont déjà été importés (`daemon_settings` clé `agents.orca`).
    pub agent_settings: bool,
}

/// Ce qu'un import écrirait, et le rapport de l'aperçu.
#[derive(Debug, Default)]
pub(crate) struct ImportPlan {
    pub items: Vec<v1::OrcaImportItem>,
    pub warnings: Vec<String>,
    /// Parents d'abord.
    groups: Vec<GroupRow>,
    projects: Vec<(ProjectRow, CheckoutRow)>,
    workspaces: Vec<WorkspaceRow>,
    /// `ui.sidebar` à écrire et la version attendue.
    sidebar: Option<(String, u64)>,
    trusts: Vec<trust::Import>,
    /// Réglages d'agent à poser (`agents.orca`), s'ils n'existent pas encore.
    agent_settings: Option<Value>,
}

/// Dossier `userData` d'Orca (Electron, paquet `orca`) : macOS `~/Library/Application Support/orca`,
/// Linux `$XDG_CONFIG_HOME/orca` sinon `~/.config/orca`, Windows `%APPDATA%\orca`.
pub(crate) fn default_user_data() -> Option<PathBuf> {
    let var = |name| {
        std::env::var_os(name)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let base = if cfg!(target_os = "macos") {
        var("HOME")?.join("Library/Application Support")
    } else if cfg!(windows) {
        var("APPDATA")?
    } else {
        var("XDG_CONFIG_HOME")
            .filter(|p| p.is_absolute())
            .or_else(|| Some(var("HOME")?.join(".config")))?
    };
    Some(base.join("orca"))
}

/// Profil actif : `orca-profile-index.json` → `activeProfileId` → `<user_data>/profiles/<id>`.
pub(crate) fn locate(user_data: &Path) -> Result<(String, PathBuf), v1::Error> {
    let not_found = || {
        err(
            "orca_not_found",
            format!("no Orca profile under {}", user_data.display()),
        )
    };
    let text = std::fs::read_to_string(user_data.join("orca-profile-index.json"))
        .map_err(|_| not_found())?;
    let index: Value = serde_json::from_str(&text)
        .map_err(|e| err("orca_unreadable", format!("orca-profile-index.json: {e}")))?;
    // Un seul composant : l'identifiant ne sort pas de `profiles/`.
    let id = index["activeProfileId"]
        .as_str()
        .filter(|id| {
            let mut parts = Path::new(id).components();
            matches!(parts.next(), Some(std::path::Component::Normal(_))) && parts.next().is_none()
        })
        .ok_or_else(not_found)?;
    let dir = user_data.join("profiles").join(id);
    if !dir.is_dir() {
        return Err(not_found());
    }
    Ok((id.to_owned(), dir))
}

/// `(taille, mtime)` d'un fichier, `None` s'il n'existe pas.
fn stamp(path: &Path) -> Option<(u64, Option<SystemTime>)> {
    std::fs::metadata(path)
        .ok()
        .map(|m| (m.len(), m.modified().ok()))
}

/// Copie un fichier qu'Orca peut tenir ouvert en écriture : `File::open` partage lecture, écriture et
/// suppression sous Windows, où `std::fs::copy` (`CopyFileExW`) échouerait. Copie privée (0600).
fn copy_shared(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut source = std::fs::File::open(from)?;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    std::io::copy(&mut source, &mut crate::private::open(to, &mut options)?)?;
    Ok(())
}

/// Copie instantanée de `profile-state.db` et de son `-wal` (jamais le `-shm`) dans `into` : relevés
/// `(taille, mtime)` avant et après, puis `quick_check` sur la copie ouverte en lecture-écriture ;
/// trois essais au plus, puis `orca_busy`. Rend le nombre d'essais. `between` : crochet de test, entre
/// la copie de la base et celle du `-wal`.
pub(crate) fn snapshot_copy(
    profile: &Path,
    into: &Path,
    between: &dyn Fn(u32),
) -> Result<u32, v1::Error> {
    let (db, wal) = (profile.join(DB), profile.join(WAL));
    let io = |e: std::io::Error| err("orca_unreadable", format!("{}: {e}", db.display()));
    for attempt in 1..=ATTEMPTS {
        // Restes de l'essai précédent : un `-wal` d'avant ne doit jamais rejoindre une base neuve.
        for name in [DB, WAL, SHM] {
            match std::fs::remove_file(into.join(name)) {
                Err(e) if e.kind() != ErrorKind::NotFound => return Err(io(e)),
                _ => {}
            }
        }
        let before = (stamp(&db), stamp(&wal));
        if before.0.is_none() {
            return Err(err(
                "orca_not_found",
                format!("{} does not exist", db.display()),
            ));
        }
        copy_shared(&db, &into.join(DB)).map_err(io)?;
        between(attempt);
        match copy_shared(&wal, &into.join(WAL)) {
            // Orca fermé entre-temps : les relevés le verront.
            Err(e) if e.kind() != ErrorKind::NotFound => return Err(io(e)),
            _ => {}
        }
        if (stamp(&db), stamp(&wal)) != before {
            continue;
        }
        let ok = Connection::open(into.join(DB))
            .and_then(|c| c.query_row("PRAGMA quick_check", [], |r| r.get::<_, String>(0)))
            .is_ok_and(|check| check == "ok");
        if ok {
            return Ok(attempt);
        }
    }
    Err(err(
        "orca_busy",
        format!("Orca kept writing its profile during {ATTEMPTS} copies; try again"),
    ))
}

/// Texte d'un domaine de profondeur 1 recomposé de ses parties `(clé, payload brut)` (Orca
/// `emitProfileStateDomainPayload`).
fn assemble(parts: &[(String, String)]) -> String {
    let body: Vec<String> = parts
        .iter()
        .map(|(key, payload)| format!("{}:{payload}", Value::from(key.as_str())))
        .collect();
    format!("{{{}}}", body.join(","))
}

pub(crate) fn sha256_hex(text: &str) -> String {
    Sha256::digest(text.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Les domaines d'une copie, en une transaction ; avertissements pour les parties écartées.
pub(crate) fn read_domains(copy: &Path) -> Result<(Domains, Vec<String>), v1::Error> {
    let unreadable =
        |e: rusqlite::Error| err("orca_unreadable", format!("{}: {e}", copy.display()));
    let mut conn = Connection::open(copy).map_err(unreadable)?;
    let tx = conn.transaction().map_err(unreadable)?;
    // Base qu'aucun Orca récent n'a ouverte : pas de tables de parties, les documents font foi.
    let has_parts: bool = tx
        .query_row(
            "SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE type = 'table' \
             AND name = 'profile_state_document_parts_meta')",
            [],
            |r| r.get(0),
        )
        .map_err(unreadable)?;
    let mut domains = HashMap::new();
    let mut warnings = Vec::new();
    for domain in DOMAINS {
        let doc: Option<(String, i64)> = tx
            .query_row(
                "SELECT payload, revision FROM profile_state_documents WHERE domain = ?1",
                [domain],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(unreadable)?;
        let parts = if has_parts {
            read_parts(&tx, domain, doc.as_ref().map(|d| d.1), &mut warnings).map_err(unreadable)?
        } else {
            None
        };
        let Some(text) = parts.or(doc.map(|d| d.0)) else {
            continue;
        };
        match serde_json::from_str(&text) {
            Ok(value) => {
                domains.insert(domain.to_owned(), value);
            }
            Err(e) => warnings.push(format!("{domain}: unreadable JSON ({e}), skipped")),
        }
    }
    Ok((Domains(domains), warnings))
}

/// Texte recomposé des parties d'un domaine, si elles font foi : `legacy_revision` égale à la révision
/// du document, chaque clé un tableau d'un seul élément, empreinte vérifiée.
fn read_parts(
    tx: &Connection,
    domain: &str,
    revision: Option<i64>,
    warnings: &mut Vec<String>,
) -> rusqlite::Result<Option<String>> {
    let meta: Option<(Option<i64>, String)> = tx
        .query_row(
            "SELECT legacy_revision, content_hash FROM profile_state_document_parts_meta \
             WHERE domain = ?1",
            [domain],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let Some((legacy, hash)) = meta else {
        return Ok(None);
    };
    if legacy.is_none() || legacy != revision {
        return Ok(None);
    }
    let mut stmt = tx.prepare(
        "SELECT part_key, payload FROM profile_state_document_parts WHERE domain = ?1 \
         ORDER BY ordinal",
    )?;
    let rows = stmt
        .query_map([domain], |r| Ok((r.get::<_, String>(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<Vec<(String, String)>>>()?;
    let mut parts = Vec::with_capacity(rows.len());
    for (key, payload) in rows {
        match serde_json::from_str::<Vec<String>>(&key) {
            Ok(mut path) if path.len() == 1 => parts.push((path.remove(0), payload)),
            _ => {
                warnings.push(format!(
                    "{domain}: part key {key} is not a one-element path, document used"
                ));
                return Ok(None);
            }
        }
    }
    let text = assemble(&parts);
    if sha256_hex(&text) != hash {
        warnings.push(format!("{domain}: parts hash mismatch, document used"));
        return Ok(None);
    }
    Ok(Some(text))
}

/// `orca-data.json` d'un profil sans marqueur : mêmes clés racines que les domaines.
fn read_legacy(path: &Path) -> Result<Domains, v1::Error> {
    let unreadable = |e: String| err("orca_unreadable", format!("{}: {e}", path.display()));
    let text = std::fs::read_to_string(path).map_err(|e| unreadable(e.to_string()))?;
    match serde_json::from_str(&text).map_err(|e| unreadable(e.to_string()))? {
        Value::Object(map) => Ok(Domains(
            map.into_iter()
                .filter(|(k, _)| DOMAINS.contains(&k.as_str()))
                .collect(),
        )),
        _ => Err(unreadable("not a JSON object".into())),
    }
}

/// Visibilité externe effective (Orca `effectiveExternalWorktreeVisibility`) : champ du dépôt, sinon
/// défaut des réglages, sinon `show` pour un dépôt hérité (absent = hérité).
fn external_visibility(repo: &Value, settings: &Value) -> &'static str {
    let pick = |v: &Value| match v.as_str() {
        Some("show") => Some("show"),
        Some("hide") => Some("hide"),
        _ => None,
    };
    pick(&repo["externalWorktreeVisibility"])
        .or_else(|| pick(&settings["worktreeVisibilityDefaults"]["external"]))
        .unwrap_or(
            if repo["externalWorktreeVisibilityLegacy"]
                .as_bool()
                .unwrap_or(true)
            {
                "show"
            } else {
                "hide"
            },
        )
}

/// Vérité au sens de JavaScript (`Boolean(v)`).
fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

fn text(v: &Value) -> Option<String> {
    v.as_str().filter(|s| !s.is_empty()).map(str::to_owned)
}

pub(super) fn int(v: &Value) -> Option<i64> {
    v.as_i64().or_else(|| v.as_f64().map(|f| f as i64))
}

/// Dépôt de cette machine (Orca `isRepoOnCatalogHost`) : ni `connectionId` ni autre hôte. Valeur
/// illisible : non.
fn on_local_host(repo: &Value) -> bool {
    let host = |key: &str| match &repo[key] {
        Value::Null => Some(""),
        v => v.as_str().map(str::trim),
    };
    host("connectionId") == Some("") && matches!(host("executionHostId"), Some("" | "local"))
}

fn array(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}

/// Objet JSON gardé tel quel en texte.
fn object_json(v: &Value) -> Option<String> {
    v.is_object().then(|| v.to_string())
}

/// `orca_id` de l'élément « Réglages des agents » du rapport : jamais celui d'un dépôt ni d'un groupe
/// d'Orca (des identifiants générés).
pub(crate) const AGENT_SETTINGS_ID: &str = "agents";

/// Réglages d'agent d'Orca (J6a, spec §5.19), dans la forme que lit `agents::settings::read` :
/// `defaultTuiAgent` → `default`, `disabledTuiAgents` → `disabled`, `agentCmdOverrides` → `commands`,
/// `agentDefaultArgs` → `args` ; rangés pour J6b et J6c, sans code ici : `agentStatusHooksEnabled`,
/// `notifications` (`enabled`, `agentTaskComplete`, `agentNeedsInput`, `terminalBell`, `suppressWhenFocused`,
/// `dockUnreadBadge`), `keepComputerAwakeWhileAgentsRun`, `autoRenameBranchFromWork`. De `agentDefaultEnv`
/// (valeurs possiblement secrètes), seulement les noms des variables, jamais importés. `None` : aucun
/// réglage d'agent dans le profil.
pub(crate) fn agent_settings(settings: &Value) -> (Option<Value>, Vec<String>) {
    let mut out = serde_json::Map::new();
    let mut copy = |from: &str, to: &str| {
        let v = &settings[from];
        if !v.is_null() {
            out.insert(to.to_owned(), v.clone());
        }
    };
    // `blank` (« aucun agent ») n'a pas d'équivalent en J6a : non importé (avertissement par l'appelant).
    if settings["defaultTuiAgent"] != "blank" {
        copy("defaultTuiAgent", "default");
    }
    // La liste vide est le défaut d'Orca : elle ne dit rien.
    if settings["disabledTuiAgents"]
        .as_array()
        .is_some_and(|a| !a.is_empty())
    {
        copy("disabledTuiAgents", "disabled");
    }
    copy("agentCmdOverrides", "commands");
    copy("agentDefaultArgs", "args");
    copy("agentStatusHooksEnabled", "hooks_enabled");
    copy("keepComputerAwakeWhileAgentsRun", "keep_awake");
    copy("autoRenameBranchFromWork", "auto_rename_branch");
    let notifications: serde_json::Map<String, Value> = [
        "enabled",
        "agentTaskComplete",
        "agentNeedsInput",
        "terminalBell",
        "suppressWhenFocused",
        "dockUnreadBadge",
    ]
    .into_iter()
    .filter_map(|k| Some((k.to_owned(), settings["notifications"].get(k)?.clone())))
    .collect();
    if !notifications.is_empty() {
        out.insert("notifications".into(), Value::Object(notifications));
    }
    // Noms seulement, toutes agents confondus, triés et sans doublon.
    let mut names: Vec<String> = settings["agentDefaultEnv"]
        .as_object()
        .into_iter()
        .flat_map(|by_agent| by_agent.values())
        .filter_map(Value::as_object)
        .flat_map(|vars| vars.keys().cloned())
        .collect();
    names.sort();
    names.dedup();
    ((!out.is_empty()).then_some(Value::Object(out)), names)
}

fn new_id() -> String {
    Uuid::now_v7().to_string()
}

fn item(
    kind: &str,
    orca_id: &str,
    name: &str,
    path: &str,
    bucket: v1::OrcaImportBucket,
) -> v1::OrcaImportItem {
    v1::OrcaImportItem {
        orca_id: orca_id.into(),
        kind: kind.into(),
        name: name.into(),
        path: path.into(),
        bucket: bucket.into(),
        error: String::new(),
    }
}

fn error_item(kind: &str, orca_id: &str, path: &str, error: &str) -> v1::OrcaImportItem {
    v1::OrcaImportItem {
        error: error.into(),
        ..item(kind, orca_id, "", path, ERROR)
    }
}

/// Espace découvert par la relecture et jamais touché : il peut recevoir les métadonnées d'Orca.
fn blank(w: &WorkspaceRow) -> bool {
    w.origin == "external"
        && w.orca_id.is_none()
        && w.imported_at.is_none()
        && w.display_name.is_none()
        && w.comment.is_empty()
        && w.status.is_none()
        && w.parent_id.is_none()
        && w.manual_order.is_none()
        && !w.pinned
        && !w.unread
        && !w.muted
}

#[cfg(test)]
#[test]
fn muted_space_is_not_blank() {
    let w = WorkspaceRow {
        origin: "external".into(),
        ..Default::default()
    };
    assert!(blank(&w));
    assert!(
        !blank(&WorkspaceRow { muted: true, ..w }),
        "sourdine posée : touché"
    );
}

/// Espace tiré d'un `worktreeMeta` ou d'un `folderWorkspace` (champs absents = défauts d'Orca).
fn workspace_row(meta: &Value, orca_id: &str, now: i64) -> WorkspaceRow {
    let created_at = int(&meta["createdAt"])
        .or_else(|| int(&meta["orcaCreatedAt"]))
        .unwrap_or(now);
    let extra: Map<String, Value> = meta
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(k, _)| !CONSUMED.contains(&k.as_str()))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    let flag = |key: &str| meta[key].as_bool().unwrap_or(false);
    WorkspaceRow {
        id: new_id(),
        // Gardé tel quel (C25) : la lignée importée s'y réfère.
        instance_id: text(&meta["instanceId"]).unwrap_or_else(new_id),
        origin: if STRONG.iter().any(|k| truthy(&meta[*k])) {
            "orca"
        } else {
            "external"
        }
        .into(),
        display_name: text(&meta["displayName"]).or_else(|| text(&meta["name"])),
        display_name_pinned: flag("displayNameIsPinned"),
        comment: meta["comment"].as_str().unwrap_or_default().into(),
        pinned: flag("isPinned"),
        unread: flag("isUnread"),
        status: text(&meta["workspaceStatus"]),
        manual_order: meta["manualOrder"].as_f64(),
        sort_order: int(&meta["sortOrder"]).unwrap_or(0),
        last_activity_at: int(&meta["lastActivityAt"]).unwrap_or(created_at),
        created_at,
        base_ref: text(&meta["baseRef"]),
        preserve_branch: flag("preserveBranchOnDelete"),
        extra_json: Value::Object(extra).to_string(),
        orca_id: Some(orca_id.into()),
        imported_at: Some(now),
        ..Default::default()
    }
}

impl Existing {
    pub(crate) fn read(db: &Db) -> rusqlite::Result<Existing> {
        let checkouts = db.checkouts()?;
        Ok(Existing {
            groups: db.groups()?,
            projects: db.projects()?,
            trust: trust::Known::read(db, &checkouts)?,
            checkouts,
            workspaces: db.workspaces()?,
            sidebar: Some(db.layout_get(SIDEBAR)?).filter(|(_, v)| *v > 0),
            agent_settings: db.setting_get(crate::agents::ORCA_SETTINGS_KEY)?.is_some(),
        })
    }
}

/// Un dépôt d'Orca résolu vers Nyris.
struct RepoPlan {
    /// Emplacement Nyris et sa clé de chemin.
    checkout: Option<(String, String)>,
    /// Ses espaces sont importables.
    follow: bool,
    /// Projet `folder` : sa racine est un espace `folder`.
    folder: bool,
}

/// Groupes à créer, parents d'abord.
struct Groups<'a> {
    orca: HashMap<&'a str, &'a Value>,
    /// Identifiant d'Orca → identifiant Nyris (connus et créés).
    ids: HashMap<String, String>,
    visiting: HashSet<String>,
    collapsed: HashSet<String>,
    rows: Vec<GroupRow>,
    now: i64,
}

impl Groups<'_> {
    /// Identifiant Nyris du groupe d'Orca `id`, créé avec ses ancêtres au besoin ; `None` s'il est
    /// inconnu ou s'il ferme un cycle (le groupe en cause va alors à la racine).
    fn ensure(&mut self, id: &str) -> Option<String> {
        if let Some(known) = self.ids.get(id) {
            return Some(known.clone());
        }
        let g = *self.orca.get(id)?;
        if !self.visiting.insert(id.to_owned()) {
            return None;
        }
        let parent = g["parentGroupId"].as_str().and_then(|p| self.ensure(p));
        self.visiting.remove(id);
        let nyris_id = new_id();
        self.rows.push(GroupRow {
            id: nyris_id.clone(),
            name: g["name"].as_str().unwrap_or_default().into(),
            parent_group_id: parent,
            path: text(&g["parentPath"]),
            created_from: "orca".into(),
            rank: g["rootProjectOrder"].as_f64(),
            tab_order: int(&g["tabOrder"]).unwrap_or(0),
            collapsed: g["isCollapsed"].as_bool().unwrap_or(false)
                || self.collapsed.contains(&format!("project-group:{id}")),
            color: text(&g["color"]),
            hook_settings_json: object_json(&g["hookSettings"]),
            orca_id: Some(id.into()),
            imported_at: Some(self.now),
            created_at: int(&g["createdAt"]).unwrap_or(self.now),
            updated_at: self.now,
        });
        self.ids.insert(id.to_owned(), nyris_id.clone());
        Some(nyris_id)
    }
}

/// Plan d'import, sans écriture (lit seulement le disque : chemins présents, `path_key`). `selected`
/// vide : tous les `NEW` ; sinon exactement ces dépôts et dossiers, `MISSING` compris ; les groupes
/// nécessaires suivent, les espaces suivent leur projet.
pub(crate) fn plan(domains: &Domains, nyris: &Existing, selected: &[String]) -> ImportPlan {
    let now = now_ms();
    let explicit = !selected.is_empty();
    let chosen = |id: &str| selected.iter().any(|s| s == id);
    let imported = |bucket, id: &str| match bucket {
        NEW => !explicit || chosen(id),
        MISSING => explicit && chosen(id),
        _ => false,
    };
    let ui = domains.get("ui");
    let mut plan = ImportPlan::default();

    // Groupes : seaux par `orca_id`.
    let orca_groups = array(domains.get("projectGroups"));
    let mut groups = Groups {
        orca: orca_groups
            .iter()
            .filter_map(|g| Some((g["id"].as_str()?, g)))
            .collect(),
        ids: nyris
            .groups
            .iter()
            .filter_map(|g| Some((g.orca_id.clone()?, g.id.clone())))
            .collect(),
        visiting: HashSet::new(),
        collapsed: array(&ui["collapsedGroups"])
            .iter()
            .filter_map(|k| k.as_str().map(str::to_owned))
            .collect(),
        rows: Vec::new(),
        now,
    };
    for g in orca_groups {
        let id = g["id"].as_str().unwrap_or_default();
        let known = groups.ids.contains_key(id);
        plan.items.push(item(
            "group",
            id,
            g["name"].as_str().unwrap_or_default(),
            g["parentPath"].as_str().unwrap_or_default(),
            if known { KNOWN } else { NEW },
        ));
    }

    // Dépôts : connus par `orca_id`, puis par chemin ; absents du disque ; sinon nouveaux.
    let by_orca: HashMap<&str, &ProjectRow> = nyris
        .projects
        .iter()
        .filter_map(|p| Some((p.orca_id.as_deref()?, p)))
        .collect();
    let mut by_path: HashMap<String, (String, String)> = nyris
        .checkouts
        .iter()
        .map(|c| {
            (
                path_key(Path::new(&c.path)),
                (c.project_id.clone(), c.id.clone()),
            )
        })
        .collect();
    let orca_projects = array(domains.get("projects"));
    let mut trusted = nyris.trust.clone();
    let mut repos: HashMap<String, RepoPlan> = HashMap::new();
    // `Project.id` et `Repo.id` d'Orca → projet Nyris, pour `ui.collapsedGroups`.
    let mut project_ids: HashMap<String, String> = HashMap::new();
    for (index, repo) in array(domains.get("repos")).iter().enumerate() {
        let (Some(id), Some(path)) = (text(&repo["id"]), text(&repo["path"])) else {
            plan.items.push(error_item(
                "project",
                repo["id"].as_str().unwrap_or_default(),
                repo["path"].as_str().unwrap_or_default(),
                "repo without id or path",
            ));
            continue;
        };
        // `kind` absent : `git` ; inconnu : rien d'importé pour ce dépôt.
        let kind = match &repo["kind"] {
            Value::Null => "git",
            Value::String(k) if k == "git" || k == "folder" => k.as_str(),
            other => {
                plan.items.push(error_item(
                    "project",
                    &id,
                    &path,
                    &format!("unknown repo kind {other}"),
                ));
                continue;
            }
        };
        let name = text(&repo["displayName"]).unwrap_or_else(|| {
            Path::new(&path)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.clone())
        });
        let key = path_key(Path::new(&path));
        let orca_project_id = orca_projects
            .iter()
            .find(|p| array(&p["sourceRepoIds"]).iter().any(|r| r == id.as_str()))
            .and_then(|p| text(&p["id"]));
        let known = if let Some(p) = by_orca.get(id.as_str()) {
            let checkout = nyris
                .checkouts
                .iter()
                .filter(|c| c.project_id == p.id)
                .map(|c| (c.id.clone(), path_key(Path::new(&c.path))))
                .max_by_key(|(_, k)| *k == key);
            Some((p.id.clone(), checkout))
        } else {
            by_path
                .get(&key)
                .map(|(project, checkout)| (project.clone(), Some((checkout.clone(), key.clone()))))
        };
        let bucket = if known.is_some() {
            KNOWN
        } else if Path::new(&path).is_dir() {
            NEW
        } else {
            MISSING
        };
        plan.items.push(item("project", &id, &name, &path, bucket));
        let label = name.clone();
        let (project, checkout) = if let Some((project, checkout)) = known {
            (Some(project), checkout)
        } else if imported(bucket, &id) {
            let group_id = repo["projectGroupId"]
                .as_str()
                .and_then(|g| groups.ensure(g));
            let project = ProjectRow {
                id: new_id(),
                name,
                kind: kind.into(),
                badge_color: repo["badgeColor"]
                    .as_str()
                    .and_then(normalize_color)
                    .unwrap_or_else(|| FALLBACK_COLOR.into()),
                icon_json: Some(&repo["repoIcon"])
                    .filter(|i| icon_ok(i))
                    .map(Value::to_string),
                group_id,
                group_rank: Some(
                    repo["projectGroupOrder"]
                        .as_f64()
                        .unwrap_or(index as f64 * 1000.0),
                ),
                hidden_at: int(&repo["hiddenAt"]),
                external_visibility: external_visibility(repo, domains.get("settings")).into(),
                agent_trust: text(&repo["agentWorkspaceTrust"]),
                orca_id: Some(id.clone()),
                orca_project_id: orca_project_id.clone(),
                imported_at: Some(now),
                created_at: int(&repo["addedAt"]).unwrap_or(now),
                updated_at: now,
            };
            // Scripts et politiques écrits pour cette machine seulement. Dépôt d'un autre hôte : ceux du
            // dépôt local importé au même chemin, qui sera tenu pour connu.
            let hooks_of = std::iter::once(repo)
                .chain(array(domains.get("repos")).iter().filter(|r| {
                    let (id, path) = (text(&r["id"]), text(&r["path"]));
                    id.is_some_and(|id| imported(bucket, &id))
                        && path.is_some_and(|p| path_key(Path::new(&p)) == key)
                }))
                .find(|r| on_local_host(r));
            let checkout = CheckoutRow {
                id: new_id(),
                project_id: project.id.clone(),
                host_id: "local".into(),
                path: path.clone(),
                setup_method: text(&repo["projectHostSetupMethod"])
                    .unwrap_or_else(|| "legacy-repo".into()),
                base_ref: text(&repo["worktreeBaseRef"]),
                // Relatif : résolu depuis le dépôt (`join` garde un chemin absolu tel quel).
                worktree_root: text(&repo["worktreeBasePath"])
                    .map(|r| Path::new(&path).join(r).display().to_string()),
                git_username: text(&repo["gitUsername"]),
                hook_settings_json: hooks_of
                    .and_then(|r| object_json(&r["hookSettings"]))
                    .unwrap_or_else(|| "{}".into()),
                shown_external_paths_json: Some(&repo["importedExternalWorktreePaths"])
                    .filter(|v| v.is_array())
                    .map_or_else(|| "[]".into(), Value::to_string),
                ..Default::default()
            };
            // Deux dépôts d'Orca au même chemin : le second est connu.
            by_path.insert(key.clone(), (project.id.clone(), checkout.id.clone()));
            let ids = (
                Some(project.id.clone()),
                Some((checkout.id.clone(), key.clone())),
            );
            plan.projects.push((project, checkout));
            ids
        } else {
            (None, None)
        };
        let follow = project.is_some() && (!explicit || chosen(&id));
        // Confiances des scripts, dépôt déjà connu compris ; elles suivent leur dépôt. Celles d'un autre
        // hôte n'ont pas été données pour le checkout d'ici, même au même chemin.
        if let Some((c, _)) = checkout.as_ref().filter(|_| on_local_host(repo)) {
            let mut same = array(domains.get("repos"))
                .iter()
                .filter(|r| r["id"] == id.as_str());
            let one_host = same.nth(1).is_none();
            let entry = &ui["trustedOrcaHooks"][&id];
            // Non choisi : montré sans être retenu, un autre dépôt au même chemin peut les apporter.
            let import = if follow {
                trusted.learn(c, entry, one_host)
            } else {
                trusted.clone().learn(c, entry, one_host)
            };
            if let Some(import) = import {
                plan.items.push(item("trust", &id, &label, &path, NEW));
                if follow {
                    plan.trusts.push(import);
                }
            }
        }
        // Un projet connu garde son genre.
        let folder = project.as_ref().map_or(kind == "folder", |p| {
            nyris
                .projects
                .iter()
                .chain(plan.projects.iter().map(|(p, _)| p))
                .any(|r| &r.id == p && r.kind == "folder")
        });
        if let Some(nyris_id) = &project {
            project_ids.insert(id.clone(), nyris_id.clone());
            if let Some(p) = orca_project_id {
                project_ids.insert(p, nyris_id.clone());
            }
        }
        repos.insert(
            id,
            RepoPlan {
                checkout,
                follow,
                folder,
            },
        );
    }

    // Espaces des dépôts. `orca_id` d'abord, disparus compris (C19) ; puis chemin d'un espace vivant
    // de l'emplacement, sauf un découvert vierge, qui est adopté.
    let known_ws: HashSet<&str> = nyris
        .workspaces
        .iter()
        .filter_map(|w| w.orca_id.as_deref())
        .collect();
    let mut live: HashMap<(String, String), &WorkspaceRow> = nyris
        .workspaces
        .iter()
        // Racines `folder` comprises (les espaces dossier des groupes n'ont pas d'emplacement).
        .filter(|w| w.gone_at.is_none())
        .filter_map(|w| Some(((w.checkout_id.clone()?, path_key(Path::new(&w.path))), w)))
        .collect();
    let mut planned: HashSet<(String, String)> = HashSet::new();
    let no_meta = Map::new();
    let metas = domains.get("worktreeMeta").as_object().unwrap_or(&no_meta);
    for (key, meta) in metas {
        let Some((repo_id, path)) = key.split_once("::") else {
            plan.items.push(error_item(
                "workspace",
                key,
                "",
                "key is not <repoId>::<path>",
            ));
            continue;
        };
        // Métadonnées d'un dépôt retiré d'Orca : ignorées sans bruit.
        let Some(repo) = repos.get(repo_id) else {
            continue;
        };
        let name = text(&meta["displayName"]).unwrap_or_default();
        let wkey = path_key(Path::new(path));
        let slot = repo
            .checkout
            .as_ref()
            .map(|(c, _)| (c.clone(), wkey.clone()));
        let mut adopt = None;
        let bucket = if known_ws.contains(key.as_str()) {
            KNOWN
        } else if let Some(w) = slot.as_ref().and_then(|s| live.get(s)) {
            if blank(w) {
                adopt = Some(*w);
                NEW
            } else {
                KNOWN
            }
        } else if slot.as_ref().is_some_and(|s| planned.contains(s)) {
            KNOWN
        } else if !Path::new(path).is_dir() {
            MISSING
        } else {
            NEW
        };
        plan.items.push(item("workspace", key, &name, path, bucket));
        let (Some(slot), true, NEW) = (slot, repo.follow, bucket) else {
            continue;
        };
        let mut row = workspace_row(meta, key, now);
        row.checkout_id = Some(slot.0.clone());
        row.path = path.into();
        // Indice provisoire d'un dépôt git (racine de l'emplacement : `main`) : la relecture qui suit
        // l'import le corrige d'après git (`main` seulement pour le checkout principal, comme `add`).
        // Une relecture qui échoue ne cache donc pas la racine.
        let root = repo.checkout.as_ref().is_some_and(|(_, k)| *k == wkey);
        row.kind = match (repo.folder, root) {
            (true, _) => "folder",
            (false, true) => "main",
            (false, false) => "worktree",
        }
        .into();
        if let Some(w) = adopt {
            row.id = w.id.clone();
            row.path = w.path.clone();
            row.kind = w.kind.clone();
            row.links_json = w.links_json.clone();
            if text(&meta["instanceId"]).is_none() {
                row.instance_id = w.instance_id.clone();
            }
            live.remove(&slot);
        }
        planned.insert(slot);
        plan.workspaces.push(row);
    }

    // Racine d'un projet dossier suivi qui n'en a pas (la relecture n'en crée jamais) : comme `add`.
    for repo in repos.values().filter(|r| r.folder && r.follow) {
        let Some((checkout, key)) = &repo.checkout else {
            continue;
        };
        let slot = (checkout.clone(), key.clone());
        if live.contains_key(&slot) || planned.contains(&slot) {
            continue;
        }
        let path = nyris
            .checkouts
            .iter()
            .chain(plan.projects.iter().map(|(_, c)| c))
            .find(|c| &c.id == checkout)
            .map(|c| c.path.clone())
            .unwrap_or_default();
        planned.insert(slot);
        plan.workspaces.push(WorkspaceRow {
            id: new_id(),
            checkout_id: Some(checkout.clone()),
            path,
            kind: "folder".into(),
            instance_id: new_id(),
            origin: "orca".into(),
            last_activity_at: now,
            created_at: now,
            imported_at: Some(now),
            ..Default::default()
        });
    }

    // Espaces dossier des groupes, connus par `orca_id` seulement.
    for f in array(domains.get("folderWorkspaces")) {
        let (Some(id), Some(path)) = (text(&f["id"]), text(&f["folderPath"])) else {
            plan.items.push(error_item(
                "workspace",
                f["id"].as_str().unwrap_or_default(),
                f["folderPath"].as_str().unwrap_or_default(),
                "folder workspace without id or path",
            ));
            continue;
        };
        let group = f["projectGroupId"].as_str().unwrap_or_default();
        if !groups.ids.contains_key(group) && !groups.orca.contains_key(group) {
            plan.items
                .push(error_item("workspace", &id, &path, "unknown group"));
            continue;
        }
        let bucket = if known_ws.contains(id.as_str()) {
            KNOWN
        } else if Path::new(&path).is_dir() {
            NEW
        } else {
            MISSING
        };
        plan.items.push(item(
            "workspace",
            &id,
            f["name"].as_str().unwrap_or_default(),
            &path,
            bucket,
        ));
        if !imported(bucket, &id) {
            continue;
        }
        let mut row = workspace_row(f, &id, now);
        row.group_id = groups.ensure(group);
        row.path = path;
        row.kind = "folder".into();
        plan.workspaces.push(row);
    }

    // Sans choix explicite, tous les groupes nouveaux.
    if !explicit {
        for g in orca_groups {
            if let Some(id) = g["id"].as_str() {
                groups.ensure(id);
            }
        }
    }

    // Lignée : parent connu de Nyris ou importé dans ce passage, par `orca_id`.
    let lineage = domains.get("worktreeLineageById");
    let parent_of: HashMap<String, String> = nyris
        .workspaces
        .iter()
        .chain(&plan.workspaces)
        .filter_map(|w| Some((w.orca_id.clone()?, w.id.clone())))
        .collect();
    for w in &mut plan.workspaces {
        let link = &lineage[w.orca_id.as_deref().unwrap_or_default()];
        // Lignée d'un worktree recréé au même chemin : instance différente, lien ignoré.
        if link["worktreeInstanceId"]
            .as_str()
            .is_some_and(|i| i != w.instance_id)
        {
            continue;
        }
        if let Some(parent) = link["parentWorktreeId"]
            .as_str()
            .and_then(|p| parent_of.get(p))
        {
            w.parent_id = Some(parent.clone());
            w.parent_instance_id = text(&link["parentWorktreeInstanceId"]);
        }
    }

    if ui.is_object() {
        let collapsed: Vec<String> = array(&ui["collapsedGroups"])
            .iter()
            .filter_map(Value::as_str)
            .filter_map(|k| {
                if let Some(g) = k.strip_prefix("project-group:") {
                    Some(format!("group:{}", groups.ids.get(g)?))
                } else {
                    let p = k.strip_prefix("project:")?;
                    Some(format!("project:{}", project_ids.get(p)?))
                }
            })
            .collect();
        let orca = json!({
            "groupBy": ui["groupBy"],
            "sortBy": ui["sortBy"],
            "projectOrderBy": ui["projectOrderBy"],
            "collapsed": collapsed,
            "workspaceStatuses": ui["workspaceStatuses"],
            "worktreeCardProperties": ui["worktreeCardProperties"],
        });
        // Document existant (créé par la barre) : la clé `orca` ajoutée si elle manque, le reste gardé ;
        // déjà là, Nyris fait foi (décision 20) : rien d'écrit.
        match &nyris.sidebar {
            None => {
                let tree = json!({ "version": 1, "orca": orca });
                plan.sidebar = Some((tree.to_string(), 0));
            }
            Some((tree, version)) => match serde_json::from_str::<Value>(tree) {
                Ok(Value::Object(mut doc)) => {
                    if !doc.contains_key("orca") {
                        doc.insert("orca".into(), orca);
                        plan.sidebar = Some((Value::Object(doc).to_string(), *version));
                    }
                }
                _ => plan
                    .warnings
                    .push("ui.sidebar is not a JSON object: Orca's sidebar state skipped".into()),
            },
        }
    }
    plan.groups = groups.rows;
    // Réglages d'agent : un élément à part (`orca_id` `AGENT_SETTINGS_ID`), importé avec la sélection
    // par défaut ou nommé dans une liste explicite, comme un projet ; ajout seul, jamais d'écrasement.
    let (agents, env_names) = agent_settings(domains.get("settings"));
    if let Some(agents) = agents {
        let bucket = if nyris.agent_settings { KNOWN } else { NEW };
        plan.items.push(item(
            "agent_settings",
            AGENT_SETTINGS_ID,
            "Réglages des agents",
            "",
            bucket,
        ));
        if imported(bucket, AGENT_SETTINGS_ID) {
            plan.agent_settings = Some(agents);
        }
    }
    if domains.get("settings")["defaultTuiAgent"] == "blank" {
        plan.warnings.push(
            "Agent par défaut d'Orca « aucun » non importé : Nyris choisit l'agent installé".into(),
        );
    }
    if !env_names.is_empty() {
        plan.warnings.push(format!(
            "Variables d'environnement des agents non importées : {}",
            env_names.join(", ")
        ));
    }
    plan
}

/// Écrit le plan en une transaction. Rend les emplacements à relire et si `ui.sidebar` a été écrite
/// (sa clé `orca` seulement, si elle existait).
pub(crate) fn apply(db: &Db, plan: &ImportPlan) -> rusqlite::Result<(Vec<String>, bool)> {
    db.in_transaction(|db| {
        // Date d'écriture, après tout `stat` du plan : une relecture dont la liste a commencé avant ne
        // retire jamais ces espaces (`discovery::join`).
        let imported_at = Some(now_ms());
        for g in &plan.groups {
            db.group_upsert(&GroupRow {
                imported_at,
                ..g.clone()
            })?;
        }
        for (p, c) in &plan.projects {
            db.project_upsert(&ProjectRow {
                imported_at,
                ..p.clone()
            })?;
            db.checkout_upsert(c)?;
        }
        // Parents avant enfants (`parent_id` est une clé étrangère) : tout sans parent, puis les liens.
        for w in &plan.workspaces {
            db.workspace_upsert(&WorkspaceRow {
                parent_id: None,
                imported_at,
                ..w.clone()
            })?;
        }
        for w in plan.workspaces.iter().filter(|w| w.parent_id.is_some()) {
            db.workspace_upsert(&WorkspaceRow {
                imported_at,
                ..w.clone()
            })?;
        }
        copy_links(db, &plan.workspaces)?;
        for t in &plan.trusts {
            trust::import(db, t)?;
        }
        if let Some(agents) = &plan.agent_settings
            && db.setting_get(crate::agents::ORCA_SETTINGS_KEY)?.is_none()
        {
            db.setting_put(crate::agents::ORCA_SETTINGS_KEY, agents)?;
        }
        let sidebar = match &plan.sidebar {
            Some((tree, version)) => db.layout_set(SIDEBAR, tree, Some(*version))?.is_ok(),
            None => false,
        };
        let mut seen = HashSet::new();
        let checkouts = plan
            .projects
            .iter()
            .map(|(_, c)| c.id.clone())
            .chain(plan.workspaces.iter().filter_map(|w| w.checkout_id.clone()))
            .filter(|c| seen.insert(c.clone()))
            .collect();
        Ok((checkouts, sidebar))
    })
}

/// Import complet (bloquant : la tâche 6 l'appelle dans `spawn_blocking`) : rapport, emplacements à
/// relire, et si `ui.sidebar` a été écrite (C21).
pub(crate) fn import(
    projects: &Projects,
    req: v1::ImportOrca,
) -> Result<(v1::OrcaImportReport, Vec<String>, bool), v1::Error> {
    import_with(projects, req, &|_| {})
}

/// Dossier privé (0700) sous le dossier temporaire, effacé en sortie.
struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// `import` avec le crochet de `snapshot_copy` (C10).
pub(crate) fn import_with(
    projects: &Projects,
    req: v1::ImportOrca,
    between: &dyn Fn(u32),
) -> Result<(v1::OrcaImportReport, Vec<String>, bool), v1::Error> {
    let user_data = if req.user_data.is_empty() {
        default_user_data()
            .ok_or_else(|| err("orca_not_found", "no Orca user data folder on this system"))?
    } else {
        PathBuf::from(&req.user_data)
    };
    let (profile_id, profile) = locate(&user_data)?;
    // C9 : le marqueur et le JSON hérité se lisent dans le profil, avant toute copie.
    let legacy = profile.join("orca-data.json");
    let (domains, warnings) =
        if std::fs::symlink_metadata(profile.join(AUTHORITY)).is_err() && legacy.is_file() {
            (read_legacy(&legacy)?, Vec::new())
        } else {
            let scratch = Scratch(std::env::temp_dir().join(format!("nyris-orca-{}", new_id())));
            crate::private::dir(&scratch.0)
                .map_err(|e| err("orca_unreadable", format!("{}: {e}", scratch.0.display())))?;
            snapshot_copy(&profile, &scratch.0, between)?;
            read_domains(&scratch.0.join(DB))?
        };
    let db_err = |e: rusqlite::Error| err("db", e.to_string());
    // Lecture, plan et écriture sous un seul verrou : aucun ajout concurrent entre les deux. Ni git ni
    // `await` ici, seulement des `stat`.
    let db = projects.db();
    let existing = Existing::read(&db).map_err(db_err)?;
    let plan = plan(&domains, &existing, &req.orca_ids);
    let (checkouts, sidebar) = if req.dry_run {
        (Vec::new(), false)
    } else {
        apply(&db, &plan).map_err(db_err)?
    };
    drop(db);
    let report = v1::OrcaImportReport {
        dry_run: req.dry_run,
        profile_id,
        items: plan.items,
        warnings: warnings.into_iter().chain(plan.warnings).collect(),
    };
    Ok((report, checkouts, sidebar))
}

/// Marqueur (`daemon_settings`) : les liens d'Orca ont été recopiés ; jamais refait (décision 14).
pub(crate) const ORCA_LINKS_COPIED: &str = "forge.orca_links_copied";
/// `extra_json` plus gros : ignoré par la recopie (donnée d'Orca, non fiable).
const LINKS_EXTRA_MAX: usize = 64 * 1024;

/// Recopie, une seule fois, les liens d'Orca gardés dans `extra_json` des espaces déjà importés (premier
/// démarrage J5d) ; les imports suivants recopient les leurs dans `apply`. Rend le nombre d'espaces touchés.
pub(crate) fn copy_orca_links(db: &Db) -> rusqlite::Result<usize> {
    db.in_transaction(|db| {
        if db.setting_get(ORCA_LINKS_COPIED)?.is_some() {
            return Ok(0);
        }
        let copied = copy_links(db, &db.workspaces()?)?;
        db.setting_put(ORCA_LINKS_COPIED, &json!(true))?;
        Ok(copied)
    })
}

/// Liens d'Orca de `extra_json` vers `linked_review` / `linked_issue` (sans transaction : l'appelant la
/// tient) : `linkedPR` → `github:<n>`, sinon `linkedGitLabMR` → `gitlab:<n>` ; `linkedIssue` →
/// `github:<n>`, sinon `linkedGitLabIssue` → `gitlab:<n>`. Donnée d'Orca, non fiable : `extra_json` borné,
/// numéro entier positif seulement (ni flottant, ni texte), lien passé au validateur de `WorkspaceUpdate` ;
/// un lien déjà posé n'est jamais remplacé.
fn copy_links(db: &Db, workspaces: &[WorkspaceRow]) -> rusqlite::Result<usize> {
    let mut copied = 0;
    for w in workspaces {
        if w.extra_json.len() > LINKS_EXTRA_MAX {
            continue;
        }
        let Ok(extra) = serde_json::from_str::<Value>(&w.extra_json) else {
            continue;
        };
        let link = |key: &str, provider: &str, ok: fn(&str) -> bool| {
            Some(format!("{provider}:{}", extra[key].as_u64()?)).filter(|l| ok(l))
        };
        let review = link("linkedPR", "github", review_link_ok)
            .or_else(|| link("linkedGitLabMR", "gitlab", review_link_ok));
        let issue = link("linkedIssue", "github", issue_link_ok)
            .or_else(|| link("linkedGitLabIssue", "gitlab", issue_link_ok));
        if review.is_none() && issue.is_none() {
            continue;
        }
        let old = db.workspace_links(&w.id)?;
        let new = (old.0.clone().or(review), old.1.clone().or(issue));
        if new != old {
            db.set_links(&w.id, new.0.as_deref(), new.1.as_deref())?;
            copied += 1;
        }
    }
    Ok(copied)
}

#[cfg(test)]
#[path = "../../tests/fixtures/orca_profile.rs"]
mod orca_profile;

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use serde_json::json;
    use tokio::sync::broadcast;
    use v1::OrcaImportBucket::{Known, Missing, New};

    use super::orca_profile::{OrcaProfile, fingerprint, orca_profile};
    use super::*;
    use crate::projects::path_key;

    fn nyris(dir: &Path) -> Arc<Projects> {
        let db = crate::db::open(&dir.join("nyris.db")).unwrap();
        Projects::new(Arc::new(Mutex::new(db)), broadcast::channel(16).0)
    }

    fn req(user_data: &Path, dry_run: bool, ids: &[&str]) -> v1::ImportOrca {
        v1::ImportOrca {
            dry_run,
            orca_ids: ids.iter().map(|s| s.to_string()).collect(),
            user_data: user_data.display().to_string(),
        }
    }

    fn run(
        projects: &Projects,
        user_data: &Path,
        dry_run: bool,
        ids: &[&str],
    ) -> (v1::OrcaImportReport, Vec<String>, bool) {
        import(projects, req(user_data, dry_run, ids)).unwrap()
    }

    fn bucket(report: &v1::OrcaImportReport, orca_id: &str) -> v1::OrcaImportBucket {
        let item = report
            .items
            .iter()
            .find(|i| i.orca_id == orca_id)
            .unwrap_or_else(|| panic!("{orca_id} absent : {:?}", report.items));
        item.bucket()
    }

    fn dir(root: &Path, name: &str) -> String {
        let d = root.join(name);
        std::fs::create_dir_all(&d).unwrap();
        d.display().to_string()
    }

    fn repo(id: &str, path: &str) -> Value {
        json!({ "id": id, "path": path, "displayName": id, "badgeColor": "#123456", "kind": "git" })
    }

    fn project_by_orca<'a>(projects: &'a [ProjectRow], id: &str) -> &'a ProjectRow {
        projects
            .iter()
            .find(|p| p.orca_id.as_deref() == Some(id))
            .unwrap_or_else(|| panic!("projet {id} absent"))
    }

    fn ws_by_orca<'a>(workspaces: &'a [WorkspaceRow], id: &str) -> &'a WorkspaceRow {
        workspaces
            .iter()
            .find(|w| w.orca_id.as_deref() == Some(id))
            .unwrap_or_else(|| panic!("espace {id} absent"))
    }

    fn counts(projects: &Projects) -> (usize, usize, usize, usize) {
        let db = projects.db();
        (
            db.groups().unwrap().len(),
            db.projects().unwrap().len(),
            db.checkouts().unwrap().len(),
            db.workspaces().unwrap().len(),
        )
    }

    /// Projet Nyris déclaré au chemin `path` (sans provenance d'Orca).
    fn declare(projects: &Projects, id: &str, path: &str) {
        let db = projects.db();
        db.project_upsert(&ProjectRow {
            id: id.into(),
            name: id.into(),
            kind: "git".into(),
            badge_color: "#8b5cf6".into(),
            ..Default::default()
        })
        .unwrap();
        db.checkout_upsert(&CheckoutRow {
            id: format!("{id}-c"),
            project_id: id.into(),
            host_id: "local".into(),
            path: path.into(),
            setup_method: "added".into(),
            ..Default::default()
        })
        .unwrap();
    }

    /// Espace découvert vierge, tel que la relecture git l'insère.
    fn discovered(id: &str, checkout: &str, path: &str) -> WorkspaceRow {
        WorkspaceRow {
            id: id.into(),
            checkout_id: Some(checkout.into()),
            path: path.into(),
            kind: "worktree".into(),
            instance_id: format!("{id}-i"),
            origin: "external".into(),
            last_activity_at: 1,
            created_at: 1,
            ..Default::default()
        }
    }

    fn copy_and_read(profile: &OrcaProfile) -> (Domains, Vec<String>) {
        let into = tempfile::tempdir().unwrap();
        snapshot_copy(&profile.dir, into.path(), &|_| {}).unwrap();
        read_domains(&into.path().join("profile-state.db")).unwrap()
    }

    #[test]
    fn default_user_data_ends_with_orca() {
        // Jamais lu : seul le nom du dossier est vérifié.
        assert!(default_user_data().is_none_or(|p| p.ends_with("orca")));
    }

    #[test]
    fn locate_reads_active_profile() {
        let tmp = tempfile::tempdir().unwrap();
        orca_profile(tmp.path(), "p1");
        orca_profile(tmp.path(), "p2");
        let (id, dir) = locate(tmp.path()).unwrap();
        assert_eq!(id, "p2");
        assert_eq!(dir, tmp.path().join("profiles").join("p2"));
    }

    #[test]
    fn missing_profile_is_orca_not_found() {
        let tmp = tempfile::tempdir().unwrap();
        assert_eq!(locate(tmp.path()).unwrap_err().code, "orca_not_found");
        // Index présent, profil actif absent.
        std::fs::write(
            tmp.path().join("orca-profile-index.json"),
            r#"{"activeProfileId":"gone"}"#,
        )
        .unwrap();
        assert_eq!(locate(tmp.path()).unwrap_err().code, "orca_not_found");
        let projects = nyris(tmp.path());
        let e = import(&projects, req(&tmp.path().join("rien"), true, &[])).unwrap_err();
        assert_eq!(e.code, "orca_not_found");
    }

    #[test]
    fn assembled_depth1_matches_orca_text() {
        let parts = [
            ("a".to_owned(), r#"{"x":1}"#.to_owned()),
            ("b".to_owned(), "2".to_owned()),
        ];
        let text = assemble(&parts);
        assert_eq!(text, r#"{"a":{"x":1},"b":2}"#);
        let golden = "d5980dfbdaa0860a88426506d9e4e532770d5020d4fe71bd71ea065b0e322e21";
        assert_eq!(sha256_hex(&text), golden);
        let fixture = [("a", json!({"x": 1})), ("b", json!(2))];
        assert_eq!(orca_profile::assemble(&fixture), text);
        assert_eq!(orca_profile::sha256_hex(&text), golden);
        let empty = assemble(&[]);
        assert_eq!(empty, "{}");
        assert_eq!(
            sha256_hex(&empty),
            "44136fa355b3678a1146ad16f7e8649e94fb4fc21fe77e8310c060f61caaff8a"
        );
    }

    fn split_profile(tmp: &Path, legacy_revision: i64) -> OrcaProfile {
        let profile = orca_profile(tmp, "p");
        profile.put_document("worktreeMeta", &json!({"old": {"displayName": "doc"}}), 7);
        profile.put_parts(
            "worktreeMeta",
            &[
                ("k1", json!({"displayName": "un"})),
                ("k2", json!({"displayName": "deux"})),
            ],
            legacy_revision,
        );
        profile
    }

    #[test]
    fn parts_win_when_legacy_revision_matches() {
        let tmp = tempfile::tempdir().unwrap();
        let profile = split_profile(tmp.path(), 7);
        let (domains, warnings) = copy_and_read(&profile);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(
            domains.0["worktreeMeta"],
            json!({"k1": {"displayName": "un"}, "k2": {"displayName": "deux"}})
        );
    }

    #[test]
    fn base_without_parts_tables_reads_documents() {
        let tmp = tempfile::tempdir().unwrap();
        let profile = orca_profile(tmp.path(), "p");
        profile
            .conn
            .execute_batch(
                "DROP TABLE profile_state_document_parts; \
                 DROP TABLE profile_state_document_parts_meta;",
            )
            .unwrap();
        profile.put_document("repos", &json!([repo("r", "/x")]), 1);
        let (domains, warnings) = copy_and_read(&profile);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(domains.0["repos"], json!([repo("r", "/x")]));
    }

    #[test]
    fn lineage_needs_the_child_instance() {
        let tmp = tempfile::tempdir().unwrap();
        let user_data = tmp.path().join("orca");
        let a = dir(tmp.path(), "a");
        let parent = format!("ra::{}", dir(tmp.path(), "p"));
        let same = format!("ra::{}", dir(tmp.path(), "same"));
        let stale = format!("ra::{}", dir(tmp.path(), "stale"));
        let profile = orca_profile(&user_data, "p");
        profile.put_document("repos", &json!([repo("ra", &a)]), 1);
        profile.put_document(
            "worktreeMeta",
            &json!({
                parent.clone(): { "instanceId": "ip" },
                same.clone(): { "instanceId": "is" },
                stale.clone(): { "instanceId": "new" },
            }),
            1,
        );
        let link = |child: &str, instance: &str| {
            json!({ "worktreeId": child, "worktreeInstanceId": instance,
                    "parentWorktreeId": parent, "parentWorktreeInstanceId": "ip" })
        };
        profile.put_document(
            "worktreeLineageById",
            &json!({ same.clone(): link(&same, "is"), stale.clone(): link(&stale, "old") }),
            1,
        );
        let projects = nyris(tmp.path());
        run(&projects, &user_data, false, &[]);
        let wss = projects.db().workspaces().unwrap();
        let p = ws_by_orca(&wss, &parent);
        assert_eq!(
            ws_by_orca(&wss, &same).parent_id.as_deref(),
            Some(p.id.as_str())
        );
        let s = ws_by_orca(&wss, &stale);
        assert_eq!(
            (s.parent_id.as_deref(), s.parent_instance_id.as_deref()),
            (None, None)
        );
    }

    #[test]
    fn stale_parts_fall_back_to_document() {
        let tmp = tempfile::tempdir().unwrap();
        let profile = split_profile(tmp.path(), 6);
        let (domains, warnings) = copy_and_read(&profile);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(
            domains.0["worktreeMeta"],
            json!({"old": {"displayName": "doc"}})
        );
    }

    #[test]
    fn bad_parts_hash_falls_back_to_document() {
        let tmp = tempfile::tempdir().unwrap();
        let profile = split_profile(tmp.path(), 7);
        profile
            .conn
            .execute(
                "UPDATE profile_state_document_parts_meta SET content_hash = 'faux'",
                [],
            )
            .unwrap();
        let (domains, warnings) = copy_and_read(&profile);
        assert_eq!(
            domains.0["worktreeMeta"],
            json!({"old": {"displayName": "doc"}})
        );
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].contains("worktreeMeta"), "{warnings:?}");
    }

    #[test]
    fn wal_only_rows_are_read_and_orca_dir_untouched() {
        let tmp = tempfile::tempdir().unwrap();
        let user_data = tmp.path().join("orca");
        let a = dir(tmp.path(), "a");
        let projects = nyris(tmp.path());
        // Orca ouvert : la ligne n'existe que dans le `-wal`.
        let profile = orca_profile(&user_data, "p");
        profile.put_document("repos", &json!([repo("ra", &a)]), 1);
        let wal = profile.dir.join("profile-state.db-wal");
        assert!(wal.metadata().unwrap().len() > 0);
        let before = fingerprint(&user_data);
        let (report, _, _) = run(&projects, &user_data, false, &[]);
        assert_eq!(bucket(&report, "ra"), New);
        assert_eq!(fingerprint(&user_data), before);
        assert_eq!(counts(&projects).1, 1);
        // Orca fermé : ni `-wal` ni `-shm`, et toujours aucun après.
        let (_, profile_dir) = profile.close();
        assert!(!wal.exists());
        let shm = profile_dir.join("profile-state.db-shm");
        assert!(!shm.exists());
        let before = fingerprint(&user_data);
        let (report, _, _) = run(&projects, &user_data, true, &[]);
        assert_eq!(bucket(&report, "ra"), Known);
        assert_eq!(fingerprint(&user_data), before);
        assert!(!wal.exists() && !shm.exists());
    }

    #[test]
    fn copy_retries_when_source_changes() {
        let tmp = tempfile::tempdir().unwrap();
        let profile = orca_profile(tmp.path(), "p");
        profile.put_document("repos", &json!([repo("r1", "/x")]), 1);
        let into = tempfile::tempdir().unwrap();
        let attempts = snapshot_copy(&profile.dir, into.path(), &|n| {
            if n == 1 {
                profile.put_document("repos", &json!([repo("r1", "/x"), repo("r2", "/y")]), 2);
            }
        })
        .unwrap();
        assert_eq!(attempts, 2);
        let (domains, _) = read_domains(&into.path().join("profile-state.db")).unwrap();
        assert_eq!(domains.0["repos"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn copy_gives_up_after_three_attempts() {
        let tmp = tempfile::tempdir().unwrap();
        let user_data = tmp.path().join("orca");
        let a = dir(tmp.path(), "a");
        let profile = orca_profile(&user_data, "p");
        profile.put_document("repos", &json!([repo("ra", &a)]), 1);
        let projects = nyris(tmp.path());
        let calls = std::cell::Cell::new(0);
        let e = import_with(&projects, req(&user_data, false, &[]), &|n| {
            calls.set(n);
            profile.put_document("repos", &json!([repo("ra", &a)]), i64::from(n) + 1);
        })
        .unwrap_err();
        assert_eq!(e.code, "orca_busy");
        assert_eq!(calls.get(), 3);
        assert_eq!(counts(&projects), (0, 0, 0, 0));
    }

    #[test]
    fn legacy_json_without_authority_replaces_the_base() {
        let tmp = tempfile::tempdir().unwrap();
        let user_data = tmp.path().join("orca");
        let a = dir(tmp.path(), "a");
        let profile = orca_profile(&user_data, "p");
        profile.put_document("repos", &json!([repo("from-db", &a)]), 1);
        let (_, profile_dir) = profile.close();
        let legacy = json!({ "repos": [repo("from-json", &a)] });
        std::fs::write(profile_dir.join("orca-data.json"), legacy.to_string()).unwrap();
        let projects = nyris(tmp.path());
        // Marqueur présent : le JSON est ignoré.
        let (report, _, _) = run(&projects, &user_data, true, &[]);
        assert_eq!(bucket(&report, "from-db"), New);
        assert!(report.items.iter().all(|i| i.orca_id != "from-json"));
        // Marqueur en lien cassé : il compte encore (Orca fait un `lstat`).
        #[cfg(unix)]
        {
            let marker = profile_dir.join("profile-state.db.authority");
            std::fs::remove_file(&marker).unwrap();
            std::os::unix::fs::symlink(profile_dir.join("absent"), &marker).unwrap();
            let (report, _, _) = run(&projects, &user_data, true, &[]);
            assert_eq!(bucket(&report, "from-db"), New);
        }
        // Marqueur absent : le JSON remplace la base.
        std::fs::remove_file(profile_dir.join("profile-state.db.authority")).unwrap();
        let (report, _, _) = run(&projects, &user_data, true, &[]);
        assert_eq!(bucket(&report, "from-json"), New);
        assert!(report.items.iter().all(|i| i.orca_id != "from-db"));
    }

    #[test]
    fn preview_buckets() {
        let tmp = tempfile::tempdir().unwrap();
        let user_data = tmp.path().join("orca");
        let here = dir(tmp.path(), "here");
        let known = dir(tmp.path(), "known");
        let gone = tmp.path().join("gone").display().to_string();
        let projects = nyris(tmp.path());
        declare(&projects, "nyris-known", &known);
        let profile = orca_profile(&user_data, "p");
        profile.put_document(
            "repos",
            &json!([
                repo("r-new", &here),
                repo("r-missing", &gone),
                repo("r-known", &known)
            ]),
            1,
        );
        profile.put_document(
            "projectGroups",
            &json!([
                { "id": "g-outer", "name": "Dehors", "parentGroupId": null },
                { "id": "g-inner", "name": "Dedans", "parentGroupId": "g-outer" },
            ]),
            1,
        );
        let wt_gone = format!("{here}-absent");
        let wt_key = format!("r-new::{wt_gone}");
        profile.put_document(
            "worktreeMeta",
            &json!({
                wt_key.clone(): { "displayName": "x" },
                // Dépôt retiré d'Orca : ignoré, pas une erreur.
                format!("r-removed::{here}"): { "displayName": "vieux" },
            }),
            1,
        );
        let before = counts(&projects);
        let (report, checkouts, sidebar) = run(&projects, &user_data, true, &[]);
        assert!(report.dry_run);
        assert_eq!(report.profile_id, "p");
        assert_eq!(bucket(&report, "r-new"), New);
        assert_eq!(bucket(&report, "r-missing"), Missing);
        assert_eq!(bucket(&report, "r-known"), Known);
        assert_eq!(bucket(&report, "g-outer"), New);
        assert_eq!(bucket(&report, "g-inner"), New);
        assert_eq!(bucket(&report, &wt_key), Missing);
        assert!(
            report
                .items
                .iter()
                .all(|i| !i.orca_id.starts_with("r-removed")),
            "{:?}",
            report.items
        );
        let kinds: Vec<_> = report.items.iter().map(|i| i.kind.as_str()).collect();
        assert!(kinds.contains(&"group") && kinds.contains(&"project"));
        assert!(kinds.contains(&"workspace"));
        assert!(checkouts.is_empty() && !sidebar);
        assert_eq!(counts(&projects), before);
    }

    #[test]
    fn import_maps_fields() {
        let tmp = tempfile::tempdir().unwrap();
        let user_data = tmp.path().join("orca");
        let a = dir(tmp.path(), "a");
        let b = dir(tmp.path(), "b");
        let c = dir(tmp.path(), "c");
        let d = dir(tmp.path(), "d");
        let wt = dir(tmp.path(), "a-wt");
        let wt2 = dir(tmp.path(), "a-wt2");
        let folder = dir(tmp.path(), "folder");
        let big = format!("data:image/png;base64,{}", "A".repeat(400 * 1024));
        let profile = orca_profile(&user_data, "p");
        profile.put_document(
            "projectGroups",
            &json!([
                { "id": "g1", "name": "Parent", "parentGroupId": null, "parentPath": "/x",
                  "rootProjectOrder": 5, "tabOrder": 2, "isCollapsed": false, "color": "#fff",
                  "hookSettings": { "mode": "auto" }, "createdAt": 10 },
                { "id": "g2", "name": "Enfant", "parentGroupId": "g1", "tabOrder": 0,
                  "isCollapsed": false },
            ]),
            1,
        );
        profile.put_document(
            "repos",
            &json!([
                { "id": "ra", "path": a, "displayName": "Alpha", "badgeColor": "#ABC",
                  "kind": "git", "addedAt": 1000,
                  "repoIcon": { "type": "image", "src": "data:image/png;base64,AAAA", "source": "file" },
                  "projectGroupId": "g2", "projectGroupOrder": 7.5,
                  "externalWorktreeVisibility": "hide", "agentWorkspaceTrust": "pre-trust",
                  "projectHostSetupMethod": "imported-existing-folder", "worktreeBaseRef": "origin/main",
                  "worktreeBasePath": "../wts", "gitUsername": "eve",
                  "hookSettings": { "scripts": { "setup": "make" } },
                  "importedExternalWorktreePaths": ["/p"] },
                { "id": "rb", "path": b, "displayName": "Beta", "badgeColor": "red", "kind": "folder",
                  "repoIcon": { "type": "image", "src": "https://www.google.com/s2/favicons?domain=x",
                                "source": "favicon" } },
                { "id": "rc", "path": c, "displayName": "Gamma", "badgeColor": "#a1B2c3",
                  "repoIcon": { "type": "image", "src": "data:image/gif;base64,R0lG", "source": "file" } },
                { "id": "rd", "path": d, "displayName": "Delta", "badgeColor": "#123",
                  "repoIcon": { "type": "image", "src": big, "source": "file" } },
            ]),
            1,
        );
        profile.put_document(
            "projects",
            &json!([{ "id": "github:o/a", "sourceRepoIds": ["ra"] }]),
            1,
        );
        profile.put_document(
            "settings",
            &json!({ "worktreeVisibilityDefaults": { "external": "show" } }),
            1,
        );
        let k_main = format!("ra::{a}");
        let k_wt = format!("ra::{wt}");
        let k_wt2 = format!("ra::{wt2}");
        profile.put_document("worktreeMeta", &json!({}), 3);
        profile.put_parts(
            "worktreeMeta",
            &[
                (
                    k_main.as_str(),
                    json!({ "instanceId": "inst-main", "displayName": "Main", "comment": "note",
                            "isUnread": true, "isPinned": true, "workspaceStatus": "in-progress",
                            "manualOrder": 3.0, "sortOrder": 4, "lastActivityAt": 50,
                            "linkedPR": 12 }),
                ),
                (
                    k_wt.as_str(),
                    json!({ "instanceId": "inst-wt", "createdAt": 77, "displayName": "WT",
                            "baseRef": "main", "preserveBranchOnDelete": true }),
                ),
                (k_wt2.as_str(), json!({ "displayName": "Seul" })),
            ],
            3,
        );
        profile.put_document("worktreeLineageById", &json!({}), 1);
        profile.put_parts(
            "worktreeLineageById",
            &[(
                k_wt2.as_str(),
                json!({ "worktreeId": k_wt2, "parentWorktreeId": k_wt,
                        "parentWorktreeInstanceId": "inst-wt" }),
            )],
            1,
        );
        profile.put_document(
            "folderWorkspaces",
            &json!([{ "id": "f1", "projectGroupId": "g1", "name": "Dossier", "folderPath": folder,
                      "comment": "", "isArchived": false, "isUnread": false, "isPinned": false,
                      "sortOrder": 0, "lastActivityAt": 1, "createdAt": 2, "updatedAt": 3 }]),
            1,
        );
        profile.put_document("ui", &json!({ "collapsedGroups": ["project-group:g2"] }), 1);
        let projects = nyris(tmp.path());
        let (report, checkouts, _) = run(&projects, &user_data, false, &[]);
        assert!(report.warnings.is_empty(), "{:?}", report.warnings);
        let db = projects.db();
        let groups = db.groups().unwrap();
        let ps = db.projects().unwrap();
        let cks = db.checkouts().unwrap();
        let wss = db.workspaces().unwrap();
        drop(db);

        let g1 = groups
            .iter()
            .find(|g| g.orca_id.as_deref() == Some("g1"))
            .unwrap();
        let g2 = groups
            .iter()
            .find(|g| g.orca_id.as_deref() == Some("g2"))
            .unwrap();
        assert_eq!(g2.parent_group_id.as_deref(), Some(g1.id.as_str()));
        assert_eq!(
            (
                g1.name.as_str(),
                g1.created_from.as_str(),
                g1.path.as_deref()
            ),
            ("Parent", "orca", Some("/x"))
        );
        assert_eq!((g1.rank, g1.tab_order, g1.collapsed), (Some(5.0), 2, false));
        assert_eq!(g1.color.as_deref(), Some("#fff"));
        assert_eq!(g1.hook_settings_json.as_deref(), Some(r#"{"mode":"auto"}"#));
        assert_eq!(g1.created_at, 10);
        assert!(g1.imported_at.is_some());
        assert!(g2.collapsed, "repli lu dans ui.collapsedGroups");

        let pa = project_by_orca(&ps, "ra");
        assert_eq!((pa.name.as_str(), pa.kind.as_str()), ("Alpha", "git"));
        assert_eq!(pa.badge_color, "#abc");
        assert!(pa.icon_json.as_deref().unwrap().contains("data:image/png"));
        assert_eq!(pa.group_id.as_deref(), Some(g2.id.as_str()));
        assert_eq!(pa.group_rank, Some(7.5));
        assert_eq!(pa.external_visibility, "hide");
        assert_eq!(pa.agent_trust.as_deref(), Some("pre-trust"));
        assert_eq!(pa.orca_project_id.as_deref(), Some("github:o/a"));
        assert_eq!(pa.created_at, 1000);
        assert!(pa.imported_at.is_some());
        let pb = project_by_orca(&ps, "rb");
        assert_eq!(
            (pb.kind.as_str(), pb.badge_color.as_str()),
            ("folder", "#737373")
        );
        assert!(pb.icon_json.as_deref().unwrap().contains("https://"));
        assert_eq!(pb.group_id, None);
        assert_eq!(pb.group_rank, Some(1000.0), "index × 1000");
        assert_eq!(pb.external_visibility, "show", "défaut des réglages");
        let pc = project_by_orca(&ps, "rc");
        assert_eq!(
            (pc.kind.as_str(), pc.badge_color.as_str()),
            ("git", "#a1b2c3")
        );
        assert_eq!(pc.icon_json, None, "GIF retirée");
        assert_eq!(
            project_by_orca(&ps, "rd").icon_json,
            None,
            "> 400 Kio retirée"
        );
        // Visibilité héritée, sans réglage.
        let none = json!({});
        assert_eq!(external_visibility(&json!({}), &none), "show");
        assert_eq!(
            external_visibility(&json!({ "externalWorktreeVisibilityLegacy": false }), &none),
            "hide"
        );
        assert_eq!(
            external_visibility(&json!({ "externalWorktreeVisibility": "show" }), &none),
            "show"
        );

        let ca = cks.iter().find(|c| c.project_id == pa.id).unwrap();
        assert_eq!(
            (ca.host_id.as_str(), ca.path.as_str()),
            ("local", a.as_str())
        );
        assert_eq!(ca.setup_method, "imported-existing-folder");
        assert_eq!(ca.base_ref.as_deref(), Some("origin/main"));
        assert_eq!(
            ca.worktree_root.as_deref().map(|r| path_key(Path::new(r))),
            Some(path_key(&tmp.path().join("wts")))
        );
        assert_eq!(ca.git_username.as_deref(), Some("eve"));
        assert!(ca.hook_settings_json.contains("make"));
        assert_eq!(ca.shown_external_paths_json, r#"["/p"]"#);
        let cb = cks.iter().find(|c| c.project_id == pb.id).unwrap();
        assert_eq!(cb.setup_method, "legacy-repo");
        // Dossier sans `worktreeMeta` : son espace racine, comme `add`.
        let rb_ws: Vec<_> = wss
            .iter()
            .filter(|w| w.checkout_id.as_deref() == Some(cb.id.as_str()))
            .collect();
        assert_eq!(rb_ws.len(), 1, "{rb_ws:?}");
        assert_eq!(
            (rb_ws[0].kind.as_str(), rb_ws[0].path.as_str()),
            ("folder", b.as_str())
        );
        assert!(rb_ws[0].gone_at.is_none() && rb_ws[0].imported_at.is_some());
        assert!(checkouts.contains(&ca.id) && checkouts.contains(&cb.id));

        let main = ws_by_orca(&wss, &k_main);
        assert_eq!(main.checkout_id.as_deref(), Some(ca.id.as_str()));
        // Indice provisoire (chemin du dépôt) ; la relecture git le corrige au besoin (`a` n'est pas
        // un dépôt ici).
        assert_eq!(
            (main.kind.as_str(), main.origin.as_str()),
            ("main", "external")
        );
        assert_eq!(main.instance_id, "inst-main");
        assert_eq!(
            (main.display_name.as_deref(), main.comment.as_str()),
            (Some("Main"), "note")
        );
        assert!(main.unread && main.pinned);
        assert_eq!(main.status.as_deref(), Some("in-progress"));
        assert_eq!((main.manual_order, main.sort_order), (Some(3.0), 4));
        assert_eq!(main.last_activity_at, 50);
        let extra: Value = serde_json::from_str(&main.extra_json).unwrap();
        assert_eq!(extra, json!({ "linkedPR": 12 }));
        assert!(main.imported_at.is_some());
        let w = ws_by_orca(&wss, &k_wt);
        assert_eq!((w.kind.as_str(), w.origin.as_str()), ("worktree", "orca"));
        assert_eq!((w.created_at, w.instance_id.as_str()), (77, "inst-wt"));
        assert_eq!(w.base_ref.as_deref(), Some("main"));
        assert!(w.preserve_branch);
        let w2 = ws_by_orca(&wss, &k_wt2);
        assert_eq!(w2.origin, "external");
        assert!(!w2.pinned && !w2.unread && w2.comment.is_empty());
        assert!(!w2.instance_id.is_empty() && w2.instance_id != "inst-wt");
        assert_eq!(w2.parent_id.as_deref(), Some(w.id.as_str()));
        assert_eq!(w2.parent_instance_id.as_deref(), Some("inst-wt"));
        let f = ws_by_orca(&wss, "f1");
        assert_eq!(f.kind, "folder");
        assert_eq!(f.group_id.as_deref(), Some(g1.id.as_str()));
        assert_eq!(f.checkout_id, None);
        assert_eq!(
            (f.path.as_str(), f.display_name.as_deref()),
            (folder.as_str(), Some("Dossier"))
        );
        assert_eq!(bucket(&report, "f1"), New);
    }

    #[test]
    fn reimport_never_overwrites_known_fields() {
        let tmp = tempfile::tempdir().unwrap();
        let user_data = tmp.path().join("orca");
        let a = dir(tmp.path(), "a");
        let e = dir(tmp.path(), "e");
        let wt = dir(tmp.path(), "a-wt");
        let k_wt = format!("ra::{wt}");
        let profile = orca_profile(&user_data, "p");
        profile.put_document("projectGroups", &json!([{ "id": "g", "name": "G" }]), 1);
        profile.put_document("repos", &json!([repo("ra", &a)]), 1);
        profile.put_document(
            "worktreeMeta",
            &json!({ k_wt.clone(): { "comment": "orca" } }),
            1,
        );
        let projects = nyris(tmp.path());
        run(&projects, &user_data, false, &[]);
        {
            let db = projects.db();
            let mut p = db.projects().unwrap().remove(0);
            p.name = "Nom Nyris".into();
            db.project_upsert(&p).unwrap();
            let mut w = ws_by_orca(&db.workspaces().unwrap(), &k_wt).clone();
            w.comment = "note Nyris".into();
            db.workspace_upsert(&w).unwrap();
        }
        let mut renamed = repo("ra", &a);
        renamed["displayName"] = json!("Nom Orca");
        profile.put_document("repos", &json!([renamed, repo("re", &e)]), 2);
        let (report, _, _) = run(&projects, &user_data, false, &[]);
        assert_eq!(bucket(&report, "ra"), Known);
        assert_eq!(bucket(&report, "g"), Known);
        assert_eq!(bucket(&report, &k_wt), Known);
        assert_eq!(bucket(&report, "re"), New);
        let db = projects.db();
        let ps = db.projects().unwrap();
        assert_eq!(project_by_orca(&ps, "ra").name, "Nom Nyris");
        assert_eq!(project_by_orca(&ps, "re").name, "re");
        assert_eq!(
            ws_by_orca(&db.workspaces().unwrap(), &k_wt).comment,
            "note Nyris"
        );
        assert_eq!(db.groups().unwrap().len(), 1);
    }

    fn trusts(report: &v1::OrcaImportReport) -> Vec<(&str, v1::OrcaImportBucket)> {
        let items = report.items.iter().filter(|i| i.kind == "trust");
        items.map(|i| (i.orca_id.as_str(), i.bucket())).collect()
    }

    /// Emplacement du projet Nyris importé du dépôt d'Orca `id`.
    fn checkout_of(db: &Db, id: &str) -> CheckoutRow {
        let project = project_by_orca(&db.projects().unwrap(), id).id.clone();
        let mut all = db.checkouts().unwrap().into_iter();
        all.find(|c| c.project_id == project).unwrap()
    }

    fn agent_item(report: &v1::OrcaImportReport) -> Option<v1::OrcaImportBucket> {
        let item = report.items.iter().find(|i| i.kind == "agent_settings")?;
        Some(item.bucket())
    }

    /// Profil avec des réglages d'agent : `agents.orca` posé sans aucune valeur de variable, avertissement
    /// avec les seuls noms ; aperçu sans écriture ; un second import ne remplace rien (`KNOWN`).
    #[test]
    fn imports_agent_settings() {
        let tmp = tempfile::tempdir().unwrap();
        let user_data = tmp.path().join("orca");
        let profile = orca_profile(&user_data, "p");
        profile.put_document(
            "settings",
            &json!({
                "defaultTuiAgent": "codex",
                "disabledTuiAgents": ["gemini"],
                "agentCmdOverrides": {"claude": "/opt/claude --x"},
                "agentDefaultArgs": {"codex": "--search"},
                "agentDefaultEnv": {"claude": {"ANTHROPIC_API_KEY": "sk-secret", "FOO": "1"}},
                "agentStatusHooksEnabled": true,
                "notifications": {"enabled": true, "terminalBell": false, "autre": 1},
                "keepComputerAwakeWhileAgentsRun": true,
                "autoRenameBranchFromWork": false
            }),
            1,
        );
        let projects = nyris(tmp.path());
        // Aperçu : rien d'écrit.
        let (preview, _, _) = run(&projects, &user_data, true, &[]);
        assert_eq!(agent_item(&preview), Some(New));
        assert!(
            projects
                .db()
                .setting_get(crate::agents::ORCA_SETTINGS_KEY)
                .unwrap()
                .is_none()
        );
        let (report, _, _) = run(&projects, &user_data, false, &[]);
        assert_eq!(agent_item(&report), Some(New));
        let warning = report
            .warnings
            .iter()
            .find(|w| w.starts_with("Variables d'environnement"))
            .unwrap();
        assert!(warning.ends_with("ANTHROPIC_API_KEY, FOO"), "{warning}");
        let stored = projects
            .db()
            .setting_get(crate::agents::ORCA_SETTINGS_KEY)
            .unwrap()
            .unwrap();
        assert_eq!(stored["default"], "codex");
        assert_eq!(stored["commands"]["claude"], "/opt/claude --x");
        assert_eq!(
            stored["notifications"],
            json!({"enabled": true, "terminalBell": false})
        );
        let text = format!("{report:?}{stored}");
        assert!(!text.contains("sk-"), "{text}");
        // Les réglages du démon : aucune valeur de variable.
        let all: String = projects
            .db()
            .conn()
            .query_row("SELECT group_concat(json) FROM daemon_settings", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert!(!all.contains("sk-secret"), "{all}");
        // Lu par les réglages d'agent.
        let read = crate::agents::settings::read(&tmp.path().join("absent.json"), Some(&stored));
        assert_eq!(read.default.as_deref(), Some("codex"));
        assert_eq!(read.commands["claude"], ["/opt/claude", "--x"]);
        // Second import : connu, valeur inchangée même si Orca a changé.
        profile.put_document("settings", &json!({"defaultTuiAgent": "aider"}), 2);
        let (again, _, _) = run(&projects, &user_data, false, &[]);
        assert_eq!(agent_item(&again), Some(Known));
        let kept = projects
            .db()
            .setting_get(crate::agents::ORCA_SETTINGS_KEY)
            .unwrap()
            .unwrap();
        assert_eq!(kept["default"], "codex");
    }

    /// Liste explicite : les réglages d'agent ne s'importent que nommés (`agents`), comme un projet.
    #[test]
    fn agent_settings_follow_selection() {
        let tmp = tempfile::tempdir().unwrap();
        let user_data = tmp.path().join("orca");
        let profile = orca_profile(&user_data, "p");
        profile.put_document("settings", &json!({"defaultTuiAgent": "codex"}), 1);
        let projects = nyris(tmp.path());
        let stored = || {
            projects
                .db()
                .setting_get(crate::agents::ORCA_SETTINGS_KEY)
                .unwrap()
        };
        run(&projects, &user_data, false, &["autre"]);
        assert!(stored().is_none(), "non nommés : rien d'écrit");
        let (report, _, _) = run(&projects, &user_data, false, &[AGENT_SETTINGS_ID]);
        assert_eq!(agent_item(&report), Some(New));
        assert_eq!(stored().unwrap()["default"], "codex");
    }

    /// Sans réglage d'agent dans le profil : aucun élément, rien d'écrit.
    #[test]
    fn no_agent_settings_no_item() {
        let (out, names) = agent_settings(&json!({"theme": "dark"}));
        assert!(out.is_none() && names.is_empty());
    }

    #[test]
    fn imports_orca_trust() {
        let tmp = tempfile::tempdir().unwrap();
        let user_data = tmp.path().join("orca");
        let [a, b, c] = ["a", "b", "c"].map(|n| dir(tmp.path(), n));
        let profile = orca_profile(&user_data, "p");
        // `rb` : même identifiant sur deux hôtes.
        let mut remote = repo("rb", "/ailleurs/b");
        remote["executionHostId"] = json!("ssh:box");
        profile.put_document(
            "repos",
            &json!([repo("ra", &a), repo("rb", &b), remote, repo("rc", &c)]),
            1,
        );
        let long = "x".repeat(129);
        profile.put_document(
            "ui",
            &json!({ "trustedOrcaHooks": {
                "ra": {
                    "all": { "approvedAt": 7 },
                    "setup": { "contentHash": "s2", "approvedAt": 100,
                               "previousContentHashes": ["s1", "s2", "", 3, long] },
                    "archive": { "contentHash": "a1", "approvedAt": 50 },
                    "issueCommand": { "contentHash": "i1", "approvedAt": 50 },
                },
                "rb": { "all": { "approvedAt": 7 },
                        "commands": { "contentHash": "c1", "approvedAt": 1 } },
                "rc": { "setup": "illisible" },
                "inconnu": { "all": { "approvedAt": 7 } },
            } }),
            1,
        );
        let projects = nyris(tmp.path());
        let (preview, _, _) = run(&projects, &user_data, true, &[]);
        assert_eq!(trusts(&preview), [("ra", New), ("rb", New)]);
        assert!(projects.db().checkouts().unwrap().is_empty());
        run(&projects, &user_data, false, &[]);
        {
            let db = projects.db();
            let (ra, rb) = (checkout_of(&db, "ra"), checkout_of(&db, "rb"));
            let hashes = |c: &CheckoutRow, kind| db.trust_hashes(&c.id, "orca.yaml", kind).unwrap();
            assert_eq!(hashes(&ra, "setup"), ["s2", "s1"]);
            assert_eq!(hashes(&ra, "archive"), ["a1"]);
            assert_eq!(hashes(&rb, "commands"), ["c1"]);
            assert_eq!(ra.always_trusted_at, Some(7));
            assert_eq!(rb.always_trusted_at, None);
            assert_eq!(checkout_of(&db, "rc").always_trusted_at, None);
            let n: i64 = db
                .conn()
                .query_row("SELECT count(*) FROM hook_trust", [], |r| r.get(0))
                .unwrap();
            assert_eq!(n, 4);
        }
        // Tout est connu : plus rien à proposer.
        let (again, _, _) = run(&projects, &user_data, true, &[]);
        assert_eq!(trusts(&again), []);
    }

    /// Dépôt d'un autre hôte : rien n'est accordé au checkout local, même au même chemin, même quand il
    /// est seul à le porter. L'aperçu n'en dit rien.
    #[test]
    fn remote_repos_grant_no_trust() {
        let tmp = tempfile::tempdir().unwrap();
        let user_data = tmp.path().join("orca");
        let [a, b, c] = ["a", "b", "c"].map(|n| dir(tmp.path(), n));
        let on = |id: &str, path: &str, connection: Value, host: Value| {
            let mut r = repo(id, path);
            r["connectionId"] = connection;
            r["executionHostId"] = host;
            r
        };
        let no = Value::Null;
        let profile = orca_profile(&user_data, "p");
        profile.put_document(
            "repos",
            &json!([
                on("avant", &a, json!("box"), no.clone()),
                on("local", &a, json!(" "), json!("local")),
                on("ssh", &a, no.clone(), json!("ssh:box")),
                on("runtime", &a, json!(""), json!("runtime:env")),
                // Reste d'une connexion à côté de `local` : pas prouvé local.
                on("reste", &a, json!("box"), json!("local")),
                on("illisible", &a, no.clone(), json!(3)),
                on("seul-connexion", &b, json!("box"), no.clone()),
                on("seul-hote", &c, no, json!("ssh:box")),
            ]),
            1,
        );
        let entry = json!({ "all": { "approvedAt": 7 },
                            "setup": { "contentHash": "h", "approvedAt": 5 } });
        let ids = [
            "avant",
            "ssh",
            "runtime",
            "reste",
            "illisible",
            "seul-connexion",
            "seul-hote",
        ];
        let hooks: Map<String, Value> = ids
            .map(|id| (id.to_owned(), entry.clone()))
            .into_iter()
            .collect();
        profile.put_document("ui", &json!({ "trustedOrcaHooks": hooks }), 1);
        let projects = nyris(tmp.path());
        // Import, puis relance sur des projets connus.
        for _ in 0..2 {
            for dry_run in [true, false] {
                let (report, _, _) = run(&projects, &user_data, dry_run, &[]);
                assert_eq!(trusts(&report), []);
            }
            let db = projects.db();
            for c in db.checkouts().unwrap() {
                assert_eq!(c.always_trusted_at, None, "{}", c.path);
                assert!(
                    db.trust_hashes(&c.id, "orca.yaml", "setup")
                        .unwrap()
                        .is_empty()
                );
            }
        }
        // Le dépôt local du même chemin garde les siennes.
        let hooks = json!({ "trustedOrcaHooks": { "avant": entry, "local": entry } });
        profile.put_document("ui", &hooks, 1);
        let (report, _, _) = run(&projects, &user_data, false, &[]);
        assert_eq!(trusts(&report), [("local", New)]);
    }

    /// Scripts et politiques d'un dépôt d'un autre hôte : écrits pour une autre machine, jamais repris. Un
    /// dépôt local du même chemin garde les siens, quel que soit l'ordre, relance comprise.
    #[test]
    fn remote_hook_settings_are_ignored() {
        let setup = |id: &str, path: &str, script: &str, host: Value| {
            let mut r = repo(id, path);
            r["executionHostId"] = host;
            r["hookSettings"] = json!({ "commandSourcePolicy": "local-only",
                                        "scripts": { "setup": script } });
            r
        };
        for remote_first in [true, false] {
            let tmp = tempfile::tempdir().unwrap();
            let user_data = tmp.path().join("orca");
            let [a, b] = ["a", "b"].map(|n| dir(tmp.path(), n));
            let mut repos = vec![
                setup("distant", &a, "distant", json!("ssh:box")),
                setup("local", &a, "ici", Value::Null),
            ];
            if !remote_first {
                repos.reverse();
            }
            repos.push(setup("seul", &b, "distant", json!("runtime:env")));
            let profile = orca_profile(&user_data, "p");
            profile.put_document("repos", &json!(repos), 1);
            let projects = nyris(tmp.path());
            for _ in 0..2 {
                run(&projects, &user_data, false, &[]);
                let checkouts = projects.db().checkouts().unwrap();
                assert_eq!(checkouts.len(), 2);
                let settings = |path: &str| {
                    let c = checkouts.iter().find(|c| c.path == path).unwrap();
                    c.hook_settings_json.as_str()
                };
                assert!(settings(&a).contains("ici"), "{}", settings(&a));
                assert_eq!(settings(&b), "{}");
            }
        }
    }

    /// Deux dépôts locaux au même chemin : les confiances des deux arrivent, et celles du seul choisi ne
    /// se perdent pas dans l'autre.
    #[test]
    fn two_repos_on_one_path_keep_both_trusts() {
        let tmp = tempfile::tempdir().unwrap();
        let user_data = tmp.path().join("orca");
        let a = dir(tmp.path(), "a");
        let profile = orca_profile(&user_data, "p");
        profile.put_document("repos", &json!([repo("ra", &a), repo("rb", &a)]), 1);
        let projects = nyris(tmp.path());
        run(&projects, &user_data, false, &[]);
        let entry = |own: &str| json!({ "setup": { "contentHash": "h", "approvedAt": 5, "previousContentHashes": [own] } });
        let hooks = json!({ "trustedOrcaHooks": { "ra": entry("a"), "rb": entry("b") } });
        profile.put_document("ui", &hooks, 1);
        let hashes = || {
            let db = projects.db();
            let c = &db.checkouts().unwrap()[0].id;
            let mut all = db.trust_hashes(c, "orca.yaml", "setup").unwrap();
            all.sort();
            all
        };
        run(&projects, &user_data, false, &["rb"]);
        assert_eq!(hashes(), ["b", "h"]);
        run(&projects, &user_data, false, &[]);
        assert_eq!(hashes(), ["a", "b", "h"]);
    }

    /// Dépôt déjà connu de Nyris : ses confiances arrivent à la relance, en ajout seul, et seulement s'il
    /// est choisi.
    #[test]
    fn reimport_adds_trust_for_known_project() {
        let tmp = tempfile::tempdir().unwrap();
        let user_data = tmp.path().join("orca");
        let [a, b] = ["a", "b"].map(|n| dir(tmp.path(), n));
        let profile = orca_profile(&user_data, "p");
        profile.put_document("repos", &json!([repo("ra", &a), repo("rb", &b)]), 1);
        let projects = nyris(tmp.path());
        // `rb` déclaré dans Nyris, connu par son chemin.
        declare(&projects, "local", &b);
        run(&projects, &user_data, false, &[]);
        let entry = json!({ "setup": { "contentHash": "h", "approvedAt": 5 } });
        profile.put_document(
            "ui",
            &json!({ "trustedOrcaHooks": { "ra": entry, "rb": entry } }),
            1,
        );
        let (preview, _, _) = run(&projects, &user_data, true, &[]);
        assert_eq!(trusts(&preview), [("ra", New), ("rb", New)]);
        let ra = checkout_of(&projects.db(), "ra").id;
        let hashes = |c: &str| {
            let db = projects.db();
            db.trust_hashes(c, "orca.yaml", "setup").unwrap()
        };
        run(&projects, &user_data, false, &["rb"]);
        assert_eq!((hashes(&ra).len(), hashes("local-c").len()), (0, 1));
        run(&projects, &user_data, false, &[]);
        assert_eq!(hashes(&ra), ["h"]);
    }

    /// Une confiance connue n'est ni réécrite ni évincée, et « toujours » retiré dans Nyris ne revient
    /// pas.
    #[test]
    fn reimport_keeps_existing_trust() {
        let tmp = tempfile::tempdir().unwrap();
        let user_data = tmp.path().join("orca");
        let a = dir(tmp.path(), "a");
        let profile = orca_profile(&user_data, "p");
        profile.put_document("repos", &json!([repo("ra", &a)]), 1);
        let ui = |all: bool, latest: &str, previous: Vec<String>| {
            let mut entry = json!({ "setup": { "contentHash": latest, "approvedAt": 1000,
                                               "previousContentHashes": previous } });
            if all {
                entry["all"] = json!({ "approvedAt": 7 });
            }
            json!({ "trustedOrcaHooks": { "ra": entry } })
        };
        profile.put_document("ui", &ui(true, "h", Vec::new()), 1);
        let projects = nyris(tmp.path());
        run(&projects, &user_data, false, &[]);
        let id = {
            let db = projects.db();
            let mut c = checkout_of(&db, "ra");
            assert_eq!(c.always_trusted_at, Some(7));
            trust::clear_always(&db, &mut c).unwrap();
            db.checkout_upsert(&c).unwrap();
            // Approuvés dans Nyris, plus anciens que ceux d'Orca.
            for i in 0..18 {
                db.trust_add(&c.id, "orca.yaml", "setup", &format!("n{i}"), i)
                    .unwrap();
            }
            c.id
        };
        let previous = ["h", "o1", "o2"].map(str::to_owned).to_vec();
        profile.put_document("ui", &ui(true, "o0", previous), 2);
        run(&projects, &user_data, false, &[]);
        let (report, _, _) = run(&projects, &user_data, true, &[]);
        assert_eq!(trusts(&report), [], "plus de place : rien à proposer");
        let db = projects.db();
        assert_eq!(checkout_of(&db, "ra").always_trusted_at, None);
        let hashes = db.trust_hashes(&id, "orca.yaml", "setup").unwrap();
        assert_eq!(hashes.len(), 20);
        let has = |h: &str| hashes.iter().any(|x| x == h);
        assert!(
            has("o0") && has("h") && has("n0") && !has("o1"),
            "{hashes:?}"
        );
        let at: i64 = db
            .conn()
            .query_row(
                "SELECT approved_at FROM hook_trust WHERE hash = 'h'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(at, 1000);
    }

    #[test]
    fn reimport_adopts_blank_discovered_worktree() {
        let tmp = tempfile::tempdir().unwrap();
        let user_data = tmp.path().join("orca");
        let a = dir(tmp.path(), "a");
        let wt = dir(tmp.path(), "a-wt");
        let wt3 = dir(tmp.path(), "a-wt3");
        let projects = nyris(tmp.path());
        declare(&projects, "pa", &a);
        let k_wt3 = format!("ra::{wt3}");
        {
            let db = projects.db();
            db.workspace_upsert(&discovered("blank", "pa-c", &wt))
                .unwrap();
            // C19 : `orca_id` déjà tenu par une ligne disparue ; la ligne vivante au même chemin
            // reste vierge.
            db.workspace_upsert(&WorkspaceRow {
                gone_at: Some(5),
                orca_id: Some(k_wt3.clone()),
                ..discovered("old", "pa-c", &wt3)
            })
            .unwrap();
            db.workspace_upsert(&discovered("again", "pa-c", &wt3))
                .unwrap();
        }
        let profile = orca_profile(&user_data, "p");
        profile.put_document("repos", &json!([repo("ra", &a)]), 1);
        let k_wt = format!("ra::{wt}");
        profile.put_document(
            "worktreeMeta",
            &json!({
                k_wt.clone(): { "instanceId": "inst", "displayName": "Repris", "isPinned": true },
                k_wt3.clone(): { "displayName": "Jamais" },
            }),
            1,
        );
        let (report, checkouts, _) = run(&projects, &user_data, false, &[]);
        assert_eq!(bucket(&report, "ra"), Known);
        assert_eq!(bucket(&report, &k_wt), New);
        assert_eq!(bucket(&report, &k_wt3), Known);
        assert_eq!(checkouts, ["pa-c"]);
        let db = projects.db();
        let adopted = db.workspace("blank").unwrap().unwrap();
        assert_eq!(adopted.orca_id.as_deref(), Some(k_wt.as_str()));
        assert_eq!(adopted.display_name.as_deref(), Some("Repris"));
        assert_eq!(adopted.instance_id, "inst");
        assert!(adopted.pinned && adopted.imported_at.is_some());
        assert_eq!(
            db.workspace("again").unwrap().unwrap(),
            discovered("again", "pa-c", &wt3)
        );
        assert_eq!(db.workspaces().unwrap().len(), 3);
        assert_eq!(db.projects().unwrap().len(), 1);
    }

    /// `kind` hors de `git`/`folder` : élément en erreur, ni projet ni espace ; absent : `git`.
    #[test]
    fn unknown_repo_kind_is_an_error_item() {
        let tmp = tempfile::tempdir().unwrap();
        let user_data = tmp.path().join("orca");
        let a = dir(tmp.path(), "a");
        let b = dir(tmp.path(), "b");
        let profile = orca_profile(&user_data, "p");
        profile.put_document(
            "repos",
            &json!([
                { "id": "rx", "path": a, "kind": "svn" },
                { "id": "ry", "path": b },
            ]),
            1,
        );
        profile.put_document(
            "worktreeMeta",
            &json!({ format!("rx::{a}"): { "displayName": "X" } }),
            1,
        );
        let projects = nyris(tmp.path());
        let (report, _, _) = run(&projects, &user_data, false, &[]);
        assert_eq!(bucket(&report, "rx"), v1::OrcaImportBucket::Error);
        let ps = projects.db().projects().unwrap();
        assert_eq!(ps.len(), 1, "{ps:?}");
        assert_eq!(project_by_orca(&ps, "ry").kind, "git");
        assert!(projects.db().workspaces().unwrap().is_empty());
    }

    /// Dossier déjà déclaré dans Nyris, avec sa racine : la métadonnée d'Orca à ce chemin n'en fait
    /// pas une seconde.
    #[test]
    fn known_folder_root_is_not_duplicated() {
        let tmp = tempfile::tempdir().unwrap();
        let user_data = tmp.path().join("orca");
        let f = dir(tmp.path(), "f");
        let projects = nyris(tmp.path());
        declare(&projects, "pf", &f);
        {
            let db = projects.db();
            let mut p = db.projects().unwrap().remove(0);
            p.kind = "folder".into();
            db.project_upsert(&p).unwrap();
            db.workspace_upsert(&WorkspaceRow {
                id: "root".into(),
                checkout_id: Some("pf-c".into()),
                path: f.clone(),
                kind: "folder".into(),
                instance_id: "i".into(),
                origin: "nyris".into(),
                ..Default::default()
            })
            .unwrap();
        }
        let profile = orca_profile(&user_data, "p");
        profile.put_document(
            "repos",
            &json!([{ "id": "rf", "path": f, "kind": "folder" }]),
            1,
        );
        profile.put_document(
            "worktreeMeta",
            &json!({ format!("rf::{f}"): { "displayName": "F" } }),
            1,
        );
        run(&projects, &user_data, false, &[]);
        let wss = projects.db().workspaces().unwrap();
        assert_eq!(wss.len(), 1, "{wss:?}");
        assert_eq!(wss[0].id, "root");
    }

    /// Libellés d'une racine importée, fixés par la relecture git (règle de la tâche 5) : `main`
    /// seulement pour le checkout principal. Dépôt d'Orca sur un worktree lié : un seul `main`.
    #[tokio::test]
    async fn imported_roots_are_labelled_by_git() {
        use crate::projects::discovery::refresh_checkout;
        use crate::projects::git::set_env;
        use crate::projects::test_git::{isolated_env, repo as git_repo, sh_git};
        let tmp = tempfile::tempdir().unwrap();
        let m = git_repo(tmp.path());
        set_env(isolated_env(tmp.path()));
        let l = tmp.path().join("wt");
        sh_git(
            &m,
            &["worktree", "add", "-q", "-b", "feat", l.to_str().unwrap()],
        );
        let (m, l) = (m.display().to_string(), l.display().to_string());
        for (i, (root, other)) in [(&m, &l), (&l, &m)].into_iter().enumerate() {
            let user_data = tmp.path().join(format!("orca{i}"));
            let profile = orca_profile(&user_data, "p");
            profile.put_document("repos", &json!([repo("r", root)]), 1);
            profile.put_document(
                "worktreeMeta",
                &json!({
                    format!("r::{root}"): { "displayName": "Racine" },
                    format!("r::{other}"): { "displayName": "Autre" },
                }),
                1,
            );
            let base = tempfile::tempdir().unwrap();
            let projects = nyris(base.path());
            let (_, checkouts, _) = run(&projects, &user_data, false, &[]);
            refresh_checkout(&projects, &checkouts[0]).await.unwrap();
            let wss = projects.db().workspaces().unwrap();
            let kind_at = |path: &str| {
                let at: Vec<_> = wss
                    .iter()
                    .filter(|w| path_key(Path::new(&w.path)) == path_key(Path::new(path)))
                    .collect();
                assert_eq!(at.len(), 1, "{path} : {wss:?}");
                assert!(at[0].orca_id.is_some() && at[0].gone_at.is_none(), "{at:?}");
                at[0].kind.clone()
            };
            assert_eq!(wss.len(), 2, "{wss:?}");
            assert_eq!(
                (kind_at(&m), kind_at(&l)),
                ("main".into(), "worktree".into())
            );
        }
    }

    #[test]
    fn selection_rules() {
        let tmp = tempfile::tempdir().unwrap();
        let user_data = tmp.path().join("orca");
        let here = dir(tmp.path(), "here");
        let other = dir(tmp.path(), "other");
        let gone = tmp.path().join("gone").display().to_string();
        let profile = orca_profile(&user_data, "p");
        profile.put_document(
            "repos",
            &json!([
                repo("r-here", &here),
                repo("r-other", &other),
                repo("r-gone", &gone)
            ]),
            1,
        );
        // Défaut : tous les NEW, pas le MISSING.
        let first = tempfile::tempdir().unwrap();
        let projects = nyris(first.path());
        run(&projects, &user_data, false, &[]);
        let ps = projects.db().projects().unwrap();
        let ids: Vec<_> = ps.iter().filter_map(|p| p.orca_id.as_deref()).collect();
        assert_eq!(ids, ["r-here", "r-other"]);
        // Choix explicite : exactement ceux-là, MISSING compris.
        let second = tempfile::tempdir().unwrap();
        let projects = nyris(second.path());
        let (_, checkouts, _) = run(&projects, &user_data, false, &["r-gone", "r-here"]);
        let ps = projects.db().projects().unwrap();
        let ids: Vec<_> = ps.iter().filter_map(|p| p.orca_id.as_deref()).collect();
        assert_eq!(ids, ["r-here", "r-gone"]);
        assert_eq!(checkouts.len(), 2);
    }

    #[test]
    fn ui_sidebar_merges_orca_key() {
        let tmp = tempfile::tempdir().unwrap();
        let user_data = tmp.path().join("orca");
        let a = dir(tmp.path(), "a");
        let profile = orca_profile(&user_data, "p");
        profile.put_document("projectGroups", &json!([{ "id": "g1", "name": "G" }]), 1);
        profile.put_document("repos", &json!([repo("ra", &a)]), 1);
        profile.put_document(
            "projects",
            &json!([{ "id": "github:o/a", "sourceRepoIds": ["ra"] }]),
            1,
        );
        let ui = json!({
            "groupBy": "repo", "sortBy": "manual", "projectOrderBy": "manual",
            "collapsedGroups": ["project-group:g1", "project:github:o/a", "bots"],
            "workspaceStatuses": [{ "id": "todo", "label": "À faire" }],
            "worktreeCardProperties": ["status"],
        });
        profile.put_document("ui", &ui, 1);
        let projects = nyris(tmp.path());
        let (_, _, written) = run(&projects, &user_data, false, &[]);
        assert!(written);
        let db = projects.db();
        let g = db.groups().unwrap().remove(0);
        let p = db.projects().unwrap().remove(0);
        let (tree, version) = db.layout_get("ui.sidebar").unwrap();
        assert_eq!(version, 1);
        let tree: Value = serde_json::from_str(&tree).unwrap();
        assert_eq!(
            tree,
            json!({ "version": 1, "orca": {
                "groupBy": "repo", "sortBy": "manual", "projectOrderBy": "manual",
                "collapsed": [format!("group:{}", g.id), format!("project:{}", p.id)],
                "workspaceStatuses": ui["workspaceStatuses"],
                "worktreeCardProperties": ["status"],
            }})
        );
        drop(db);
        // Document existant sans clé `orca` (J3b le crée avant l'import) : seule cette clé est
        // ajoutée, le reste gardé.
        let other = tempfile::tempdir().unwrap();
        let projects = nyris(other.path());
        projects
            .db()
            .layout_set("ui.sidebar", r#"{"mine":true}"#, None)
            .unwrap()
            .unwrap();
        let (_, _, written) = run(&projects, &user_data, false, &[]);
        assert!(written);
        let (merged, version) = projects.db().layout_get("ui.sidebar").unwrap();
        assert_eq!(version, 2);
        let merged: Value = serde_json::from_str(&merged).unwrap();
        assert_eq!(merged["mine"], json!(true));
        assert_eq!(merged["orca"]["groupBy"], json!("repo"));
        assert_eq!(merged.as_object().unwrap().len(), 2, "{merged}");
        // Clé `orca` déjà là (import précédent) : Nyris fait foi (décision 20), rien d'écrit.
        let kept = tempfile::tempdir().unwrap();
        let projects = nyris(kept.path());
        let doc = r#"{"mine":true,"orca":"ancien"}"#;
        projects
            .db()
            .layout_set("ui.sidebar", doc, None)
            .unwrap()
            .unwrap();
        let (_, _, written) = run(&projects, &user_data, false, &[]);
        assert!(!written);
        assert_eq!(
            projects.db().layout_get("ui.sidebar").unwrap(),
            (doc.to_owned(), 1)
        );
        // Document qui n'est pas un objet : intact, avertissement.
        let third = tempfile::tempdir().unwrap();
        let projects = nyris(third.path());
        projects
            .db()
            .layout_set("ui.sidebar", "[1]", None)
            .unwrap()
            .unwrap();
        let (report, _, written) = run(&projects, &user_data, false, &[]);
        assert!(!written && !report.warnings.is_empty());
        assert_eq!(
            projects.db().layout_get("ui.sidebar").unwrap(),
            ("[1]".to_owned(), 1)
        );
    }

    /// Liens d'Orca gardés dans `extra_json` recopiés une seule fois : numéros entiers positifs seulement,
    /// `linkedIssue` avant `linkedGitLabIssue`, un `extra_json` trop gros ou illisible ignoré, un lien déjà
    /// posé gardé. Au second démarrage, rien n'est réécrit : le lien changé par l'utilisateur reste.
    #[test]
    fn orca_links_copied_once() {
        let tmp = tempfile::tempdir().unwrap();
        let projects = nyris(tmp.path());
        declare(&projects, "p", "/r");
        let seeds = [
            ("a", json!({ "linkedPR": 12, "linkedIssue": 7 }).to_string()),
            (
                "b",
                json!({ "linkedGitLabIssue": 45, "other": "x" }).to_string(),
            ),
            (
                "c",
                json!({ "linkedPR": 0, "linkedIssue": -1, "linkedGitLabIssue": 12.5 }).to_string(),
            ),
            (
                "d",
                json!({ "linkedIssue": 3, "linkedGitLabIssue": 4, "linkedPR": "5" }).to_string(),
            ),
            ("e", json!({ "linkedPR": 12_345_678_901_u64 }).to_string()),
            (
                "f",
                json!({ "linkedPR": 5, "pad": "x".repeat(LINKS_EXTRA_MAX) }).to_string(),
            ),
            ("g", "pas du JSON".to_owned()),
            ("h", json!({ "linkedPR": 9, "linkedIssue": 8 }).to_string()),
            ("i", "{}".to_owned()),
            ("j", json!({ "linkedGitLabMR": 33 }).to_string()),
            (
                "k",
                json!({ "linkedPR": 2, "linkedGitLabMR": 3 }).to_string(),
            ),
            (
                "l",
                json!({ "linkedPR": 4_294_967_296_u64, "linkedIssue": 4_294_967_295_u64 })
                    .to_string(),
            ),
        ];
        {
            let db = projects.db();
            for (id, extra) in &seeds {
                db.workspace_upsert(&WorkspaceRow {
                    extra_json: extra.clone(),
                    ..discovered(id, "p-c", &format!("/r/{id}"))
                })
                .unwrap();
            }
            db.set_links("h", Some("github:100"), None).unwrap();
        }
        let links = |id: &str| projects.db().workspace_links(id).unwrap();
        let some = |a: Option<&str>, b: Option<&str>| (a.map(str::to_owned), b.map(str::to_owned));
        assert_eq!(copy_orca_links(&projects.db()).unwrap(), 7);
        assert_eq!(links("a"), some(Some("github:12"), Some("github:7")));
        assert_eq!(links("j"), some(Some("gitlab:33"), None));
        assert_eq!(links("k"), some(Some("github:2"), None));
        assert_eq!(links("l"), some(None, Some("github:4294967295")));
        assert_eq!(links("b"), some(None, Some("gitlab:45")));
        assert_eq!(links("d"), some(None, Some("github:3")));
        assert_eq!(links("h"), some(Some("github:100"), Some("github:8")));
        for id in ["c", "e", "f", "g", "i"] {
            assert_eq!(links(id), (None, None), "{id}");
        }
        assert_eq!(
            projects.db().setting_get(ORCA_LINKS_COPIED).unwrap(),
            Some(json!(true))
        );
        // L'utilisateur délie et relie ensuite ; second démarrage : rien de réécrit.
        projects
            .db()
            .set_links("a", None, Some("linear:acme/ABC-1"))
            .unwrap();
        assert_eq!(copy_orca_links(&projects.db()).unwrap(), 0);
        assert_eq!(links("a"), some(None, Some("linear:acme/ABC-1")));
    }

    /// Un import d'Orca fait après le premier démarrage J5d (marqueur déjà posé) recopie aussi les liens de
    /// ses espaces : ils ne restent pas dans `extra_json`. Un lien déjà posé n'est pas remplacé.
    #[test]
    fn orca_links_copied_on_import() {
        let tmp = tempfile::tempdir().unwrap();
        let projects = nyris(tmp.path());
        declare(&projects, "p", "/r");
        assert_eq!(copy_orca_links(&projects.db()).unwrap(), 0);
        projects
            .db()
            .workspace_upsert(&discovered("b", "p-c", "/r/b"))
            .unwrap();
        projects
            .db()
            .set_links("b", Some("github:100"), None)
            .unwrap();
        let row = |id: &str, extra: Value| WorkspaceRow {
            extra_json: extra.to_string(),
            ..discovered(id, "p-c", &format!("/r/{id}"))
        };
        let plan = ImportPlan {
            workspaces: vec![
                row("a", json!({ "linkedGitLabMR": 4, "linkedGitLabIssue": 5 })),
                row("b", json!({ "linkedPR": 9, "linkedIssue": 8 })),
            ],
            ..Default::default()
        };
        apply(&projects.db(), &plan).unwrap();
        let links = |id: &str| projects.db().workspace_links(id).unwrap();
        let some = |a: &str, b: &str| (Some(a.to_owned()), Some(b.to_owned()));
        assert_eq!(links("a"), some("gitlab:4", "gitlab:5"));
        assert_eq!(links("b"), some("github:100", "github:8"));
    }
}
