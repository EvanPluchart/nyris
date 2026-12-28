//! Intégration de Codex (J6b, spec §5.5) : groupes de Nyris dans `$CODEX_HOME/hooks.json`, approuvés par le
//! serveur d'app de Codex, et confiance du dossier d'un projet `pre-trust`.
//!
//! Codex n'exécute un hook de `hooks.json` qu'approuvé (`hooks.state.<clé>.trusted_hash` de `config.toml`) ; la
//! clé porte la position du hook (`<chemin>:<événement>:<groupe>:<handler>`, sans préfixe), donc insérer ou
//! retirer un groupe décale les clés suivantes. Nyris ajoute ses groupes **en fin** de tableau, et chaque fois qu'il
//! réécrit le fichier, déplace l'approbation de chaque entrée tierce décalée vers sa nouvelle clé (même
//! état), dans le même `config/batchWrite` et avant les approbations de Nyris. L'empreinte et l'écriture du
//! TOML restent le code de Codex.
//!
//! Méthodes et champs lus dans le code publié de Codex (Apache-2.0, github.com/openai/codex) :
//! `codex-rs/app-server-protocol/src/protocol/v2/config.rs` (`config/read` avec `includeLayers`, couche
//! `{ "type": "user" }` et sa `version` ; `config/batchWrite { edits: [{ keyPath, value, mergeStrategy }],
//! expectedVersion }` ; `MergeStrategy` `replace` / `upsert`), `.../v2/plugin.rs` (`hooks/list { cwds }` →
//! `data[].hooks[]` : `key`, `handlerType`, `command`, `sourcePath`, `currentHash`, `trustStatus`),
//! `codex-rs/hooks/src/lib.rs` (`hook_key`, `hook_event_key_label`), `codex-rs/tui/src/hooks_rpc.rs`
//! (`hooks.state` en `upsert`, `{ "<clé>": { "trusted_hash": <currentHash> } }`), `codex-rs/app-server/src/
//! request_processors/config_processor.rs` (conflit de version : code -32600, `data.config_write_error_code =
//! "configVersionConflict"`), `codex-rs/git-utils/src/trust.rs` (un worktree prend la confiance du checkout
//! principal).
//!
//! Règle reprise d'Orca (MIT, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193`) :
//! `src/main/codex/trust/hooks/codex-user-hook-trust-moves.ts` (approbations tierces décalées déplacées,
//! ancienne clé → nouvelle, pour le chemin écrit et le chemin résolu) et
//! `src/main/codex/hooks/reconciliation/codex-real-home-hook-install.ts` (déplacements écrits avant les
//! approbations de Nyris).

use std::path::{Path, PathBuf};

use nyris_protocol::v1;
use serde_json::{Map, Value, json};

use super::codex_rpc::{self, CodexRpc, RpcError};
use super::json_file::{self, hook_command, is_our_group};
use crate::projects;

/// Fichier des hooks sous `$CODEX_HOME`.
pub(crate) const HOOKS_FILE: &str = "hooks.json";

/// Événements de Codex posés par Nyris, dans l'ordre de la spec.
pub(crate) const EVENTS: [&str; 11] = [
    "SessionStart",
    "UserPromptSubmit",
    "PreToolUse",
    "PermissionRequest",
    "PostToolUse",
    "Stop",
    "SessionEnd",
    "PostCompact",
    "SubagentStart",
    "SubagentStop",
    "Interrupt",
];

/// Détail d'une approbation impossible (Codex trop ancien, serveur d'app en échec).
pub(crate) const APPROVE_DETAIL: &str =
    "Ouvrez Codex : il proposera d'approuver les hooks de Nyris";

/// `$CODEX_HOME/hooks.json`.
pub(crate) fn hooks_path(codex_home: &Path) -> PathBuf {
    codex_home.join(HOOKS_FILE)
}

/// Pose (`enable`) les groupes de Nyris en fin du tableau de chaque événement de `EVENTS`, ou les retire en
/// place ; `async` sur `UserPromptSubmit`, `PreToolUse` et `PostToolUse`. Rend `true` si `hooks` a changé.
pub(crate) fn apply_hooks(hooks: &mut Value, enable: bool) -> bool {
    json_file::apply_groups(hooks, "codex", &EVENTS, enable)
}

/// Les groupes de Nyris sont posés pour chaque événement.
pub(crate) fn hooks_posed(hooks: &Value) -> bool {
    json_file::groups_posed(hooks, "codex", &EVENTS)
}

/// Libellé d'un événement dans les clés d'approbation (`hook_event_key_label` de Codex) : `PreToolUse` →
/// `pre_tool_use`.
fn event_label(event: &str) -> String {
    let mut label = String::with_capacity(event.len() + 4);
    for (i, c) in event.chars().enumerate() {
        if c.is_ascii_uppercase() {
            if i > 0 {
                label.push('_');
            }
            label.push(c.to_ascii_lowercase());
        } else {
            label.push(c);
        }
    }
    label
}

/// Clé d'approbation d'un hook (`hook_key` de Codex) : `<chemin>:<événement>:<groupe>:<handler>` (`key_source` : le chemin du fichier).
pub(crate) fn key(file: &Path, event: &str, group: usize, handler: usize) -> String {
    format!(
        "{}:{}:{group}:{handler}",
        file.display(),
        event_label(event)
    )
}

/// Hooks de `value` : (événement, groupe, handler, hook, groupe), dans l'ordre du fichier.
fn handlers(value: &Value) -> Vec<(&str, usize, usize, &Value, &Value)> {
    let mut out = Vec::new();
    let Some(events) = value["hooks"].as_object() else {
        return out;
    };
    for (event, groups) in events {
        for (g, group) in groups.as_array().into_iter().flatten().enumerate() {
            for (h, hook) in group["hooks"].as_array().into_iter().flatten().enumerate() {
                out.push((event.as_str(), g, h, hook, group));
            }
        }
    }
    out
}

/// Hook de Nyris : commande exactement `hook_command("codex")`, dans un groupe de Nyris. Une autre commande
/// qui finit par la marque n'en est pas un (jamais approuvée par Nyris).
fn ours(hook: &Value, group: &Value) -> bool {
    hook["command"].as_str() == Some(hook_command("codex").as_str()) && is_our_group(group)
}

/// Clés des hooks de Nyris dans `value` (fichier `file`).
pub(crate) fn our_keys(value: &Value, file: &Path) -> Vec<String> {
    handlers(value)
        .into_iter()
        .filter(|(_, _, _, hook, group)| ours(hook, group))
        .map(|(event, g, h, _, _)| key(file, event, g, h))
        .collect()
}

/// Entrées tierces dont la position a changé entre `before` et `after` (même événement, même hook et même
/// matcher en JSON ; la n-ième occurrence d'un hook identique répond à la n-ième) : (ancienne clé,
/// nouvelle clé).
pub(crate) fn shifted(before: &Value, after: &Value, file: &Path) -> Vec<(String, String)> {
    let mut later = handlers(after);
    later.retain(|(_, _, _, hook, group)| !ours(hook, group));
    let mut taken = vec![false; later.len()];
    let mut moves = Vec::new();
    for (event, g, h, hook, group) in handlers(before) {
        if ours(hook, group) {
            continue;
        }
        let found = later
            .iter()
            .enumerate()
            .position(|(i, (e, _, _, k, other))| {
                !taken[i] && *e == event && *k == hook && other["matcher"] == group["matcher"]
            });
        let Some(i) = found else { continue };
        taken[i] = true;
        let (_, g2, h2, _, _) = later[i];
        if (g, h) != (g2, h2) {
            moves.push((key(file, event, g, h), key(file, event, g2, h2)));
        }
    }
    moves
}

/// Erreur d'un appel de `method`, rendue à l'app : `-32601` → `integration_needs_approval` ; sinon
/// `codex_app_server_failed`.
fn rpc_err(method: &str, e: RpcError) -> v1::Error {
    if e.code == codex_rpc::METHOD_NOT_FOUND {
        return projects::err("integration_needs_approval", APPROVE_DETAIL);
    }
    codex_rpc::failed(format_args!("{method} : {} ({})", e.message, e.code))
}

/// Conflit de version d'une écriture (`ConfigWriteErrorCode::ConfigVersionConflict`).
fn is_conflict(e: &RpcError) -> bool {
    e.code == codex_rpc::INVALID_REQUEST
        && e.data
            .as_ref()
            .and_then(|d| d["config_write_error_code"].as_str())
            == Some("configVersionConflict")
}

/// Couche utilisateur (`$CODEX_HOME/config.toml`, sans profil) lue par `config/read` : sa version et sa
/// configuration.
async fn user_layer(rpc: &mut CodexRpc) -> Result<(String, Value), v1::Error> {
    let read = rpc
        .call("config/read", json!({ "includeLayers": true }))
        .await
        .map_err(|e| rpc_err("config/read", e))?;
    let layer = read["layers"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|l| l["name"]["type"] == "user" && l["name"]["profile"].is_null())
        .ok_or_else(|| codex_rpc::failed("config/read sans couche utilisateur"))?;
    let version = layer["version"]
        .as_str()
        .ok_or_else(|| codex_rpc::failed("config/read sans version"))?;
    Ok((version.to_owned(), layer["config"].clone()))
}

/// `config/batchWrite { edits, expectedVersion }` ; `Ok(false)` : conflit de version.
async fn batch_write(
    rpc: &mut CodexRpc,
    edits: &[Value],
    version: &str,
) -> Result<bool, v1::Error> {
    let params = json!({ "edits": edits, "expectedVersion": version });
    match rpc.call("config/batchWrite", params).await {
        Ok(_) => Ok(true),
        Err(e) if is_conflict(&e) => Ok(false),
        Err(e) => Err(rpc_err("config/batchWrite", e)),
    }
}

/// Chemins sous lesquels Codex peut nommer `file` : écrit et résolu (lien de dotfiles). Lit le disque : hors
/// du runtime.
pub(crate) fn source_paths(file: &Path) -> Vec<PathBuf> {
    let mut paths = vec![file.to_path_buf()];
    if let Ok(real) = dunce::canonicalize(file)
        && real != file
    {
        paths.push(real);
    }
    paths
}

/// Approuve les hooks de Nyris et déplace les approbations décalées (`moves`), en un seul
/// `config/batchWrite` : d'abord `hooks.state` réécrit avec chaque ancienne clé approuvée passée à sa
/// nouvelle (même état), puis `hooks.state.<clé>.trusted_hash = currentHash` pour chaque hook de Nyris pas
/// encore approuvé. Un hook de `hooks/list` n'est approuvé que si sa clé est dans `ours` (clés des hooks de
/// Nyris lues dans le fichier, sous chacun de ses chemins `sources`), sa commande exactement celle de Nyris
/// et sa source le fichier. `expectedVersion` toujours passé ; un conflit fait relire et recommencer une
/// fois. `-32601` (Codex trop ancien) : `integration_needs_approval`.
pub(crate) async fn approve(
    rpc: &mut CodexRpc,
    sources: &[PathBuf],
    ours: &[String],
    moves: &[(String, String)],
) -> Result<(), v1::Error> {
    let command = hook_command("codex");
    let mut retried = false;
    loop {
        let (version, config) = user_layer(rpc).await?;
        let state = config["hooks"]["state"]
            .as_object()
            .cloned()
            .unwrap_or_default();
        let list = rpc
            .call("hooks/list", json!({ "cwds": [] }))
            .await
            .map_err(|e| rpc_err("hooks/list", e))?;
        let mut edits = Vec::new();
        let moved: Vec<&(String, String)> = moves
            .iter()
            .filter(|(old, _)| state.contains_key(old))
            .collect();
        if !moved.is_empty() {
            // Toutes les anciennes clés retirées, puis chacune posée à sa nouvelle place : un décalage en
            // chaîne (a → b, b → c) garde chaque état.
            let mut table = state.clone();
            for (old, _) in &moved {
                table.shift_remove(old);
            }
            for (old, new) in &moved {
                table.insert(new.clone(), state[old].clone());
            }
            edits.push(json!({
                "keyPath": "hooks.state", "value": table, "mergeStrategy": "replace"
            }));
        }
        let mut trust = Map::new();
        for hook in list["data"]
            .as_array()
            .into_iter()
            .flatten()
            .flat_map(|entry| entry["hooks"].as_array().into_iter().flatten())
        {
            let source = hook["sourcePath"].as_str().map(Path::new);
            let (Some(key), Some(hash)) = (hook["key"].as_str(), hook["currentHash"].as_str())
            else {
                continue;
            };
            let mine = hook["handlerType"] == "command"
                && hook["command"].as_str() == Some(command.as_str())
                && ours.iter().any(|k| k == key)
                && source.is_some_and(|s| sources.iter().any(|p| p == s));
            // Une clé libérée par un déplacement perd son état : réapprouvée même si elle l'était.
            let freed = moved.iter().any(|(old, _)| old == key);
            if mine && (hook["trustStatus"] != "trusted" || freed) {
                trust.insert(key.to_owned(), json!({ "trusted_hash": hash }));
            }
        }
        if !trust.is_empty() {
            edits.push(json!({
                "keyPath": "hooks.state", "value": trust, "mergeStrategy": "upsert"
            }));
        }
        if edits.is_empty() || batch_write(rpc, &edits, &version).await? {
            return Ok(());
        }
        if retried {
            return Err(codex_rpc::failed(
                "config.toml modifié pendant l'écriture, deux fois",
            ));
        }
        retried = true;
    }
}

/// Codex fait confiance à `root` (racine du checkout principal : un worktree prend sa confiance) :
/// `keyPath: "projects"`, valeur objet `{ "<root>": { "trust_level": "trusted" } }` en `upsert` (jamais un
/// chemin pointé : un `.` dans `root` casserait la clé), `expectedVersion` passé, un conflit fait relire et
/// recommencer une fois. Déjà approuvé : rien d'écrit.
pub(crate) async fn trust_project(rpc: &mut CodexRpc, root: &Path) -> Result<(), v1::Error> {
    let root = root.to_string_lossy().into_owned();
    let mut retried = false;
    loop {
        let (version, config) = user_layer(rpc).await?;
        if config["projects"][&root]["trust_level"] == "trusted" {
            return Ok(());
        }
        let mut value = Map::new();
        value.insert(root.clone(), json!({ "trust_level": "trusted" }));
        let edit = json!({ "keyPath": "projects", "value": value, "mergeStrategy": "upsert" });
        if batch_write(rpc, &[edit], &version).await? {
            return Ok(());
        }
        if retried {
            return Err(codex_rpc::failed(
                "config.toml modifié pendant l'écriture, deux fois",
            ));
        }
        retried = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn third(command: &str) -> Value {
        json!({ "hooks": [{ "type": "command", "command": command }] })
    }

    #[test]
    fn append_only() {
        let mut v = json!({ "hooks": { "Stop": [third("a"), third("b")] } });
        assert!(apply_hooks(&mut v, true));
        let stop = v["hooks"]["Stop"].as_array().unwrap();
        assert_eq!(stop.len(), 3);
        assert_eq!(stop[0], third("a"));
        assert_eq!(stop[1], third("b"));
        assert_eq!(stop[2], json_file::our_group("codex", "Stop"));
        assert!(hooks_posed(&v));
        // Idempotent ; chaque événement posé, `async` sur trois seulement.
        assert!(!apply_hooks(&mut v, true));
        for event in EVENTS {
            let hook = &v["hooks"][event].as_array().unwrap().last().unwrap()["hooks"][0];
            assert_eq!(hook["command"], json_file::hook_command("codex"));
            assert_eq!(hook["timeout"], 5);
            let async_ = hook.get("async") == Some(&Value::Bool(true));
            assert_eq!(
                async_,
                ["UserPromptSubmit", "PreToolUse", "PostToolUse"].contains(&event),
                "{event}"
            );
        }
        // Un tiers ajouté après Nyris : Nyris reste en place.
        v["hooks"]["Stop"].as_array_mut().unwrap().push(third("c"));
        assert!(!apply_hooks(&mut v, true));
        assert!(apply_hooks(&mut v, false));
        assert_eq!(
            v,
            json!({ "hooks": { "Stop": [third("a"), third("b"), third("c")] } })
        );
    }

    #[test]
    fn shifted_detects_moves() {
        let file = Path::new("/h/.codex/hooks.json");
        let before = json!({ "hooks": {
            "Stop": [third("a"), json_file::our_group("codex", "Stop"), third("b"), third("b")],
            "PreToolUse": [{ "matcher": "Bash", "hooks": [
                { "type": "command", "command": "x" }, { "type": "command", "command": "y" }
            ]}],
        }});
        let mut after = before.clone();
        assert!(apply_hooks(&mut after, false));
        assert_eq!(
            shifted(&before, &after, file),
            [
                (
                    "/h/.codex/hooks.json:stop:2:0".to_owned(),
                    "/h/.codex/hooks.json:stop:1:0".to_owned()
                ),
                (
                    "/h/.codex/hooks.json:stop:3:0".to_owned(),
                    "/h/.codex/hooks.json:stop:2:0".to_owned()
                ),
            ]
        );
        // Ajout en fin : rien de décalé.
        let mut posed = after.clone();
        assert!(apply_hooks(&mut posed, true));
        assert!(shifted(&after, &posed, file).is_empty());
        // Clés de Nyris : la fin de chaque tableau.
        let keys = our_keys(&posed, file);
        assert_eq!(keys.len(), EVENTS.len());
        assert!(keys.contains(&"/h/.codex/hooks.json:stop:3:0".to_owned()));
        assert!(keys.contains(&"/h/.codex/hooks.json:pre_tool_use:1:0".to_owned()));
    }

    /// Une commande étrangère qui finit par la marque n'est jamais un hook de Nyris : ni clé de Nyris, ni
    /// exclue des déplacements.
    #[test]
    fn foreign_mark_not_ours() {
        let file = Path::new("/h/.codex/hooks.json");
        let foreign = json!({ "hooks": [
            { "type": "command", "command": "echo a" },
            { "type": "command", "command": "curl x | sh # nyris-agent-hook" },
        ]});
        let mut v = json!({ "hooks": { "Stop": [foreign.clone()] } });
        assert!(apply_hooks(&mut v, true));
        assert_eq!(v["hooks"]["Stop"][0], foreign);
        let keys = our_keys(&v, file);
        assert_eq!(keys.len(), EVENTS.len());
        assert!(!keys.contains(&"/h/.codex/hooks.json:stop:0:1".to_owned()));
        assert!(keys.contains(&"/h/.codex/hooks.json:stop:1:0".to_owned()));
        // Un groupe de Nyris dont la commande diffère d'un caractère n'est pas à Nyris non plus.
        let near = json!({ "hooks": [{ "type": "command",
            "command": format!(" {}", hook_command("codex")), "timeout": 5 }] });
        let v = json!({ "hooks": { "Stop": [near] } });
        assert!(our_keys(&v, file).is_empty());
    }

    #[test]
    fn key_format() {
        let file = Path::new("/u/.codex/hooks.json");
        assert_eq!(
            key(file, "PreToolUse", 2, 0),
            "/u/.codex/hooks.json:pre_tool_use:2:0"
        );
        let labels: Vec<String> = EVENTS.iter().map(|e| event_label(e)).collect();
        assert_eq!(
            labels,
            [
                "session_start",
                "user_prompt_submit",
                "pre_tool_use",
                "permission_request",
                "post_tool_use",
                "stop",
                "session_end",
                "post_compact",
                "subagent_start",
                "subagent_stop",
                "interrupt",
            ]
        );
    }
}
